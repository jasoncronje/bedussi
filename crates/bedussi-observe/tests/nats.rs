//! NATS reading against a fake server on loopback. The fake speaks just
//! enough of the protocol: INFO, then MSG and PING. It also checks that the
//! client never publishes and never calls the JetStream API.
//!
//! Not tested against a real nats-server.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use bedussi_observe::record::{self, Source};
use common::*;
use raw_sensor::fixtures::{Model, records};
use raw_sensor::{Body, Options};

/// Runs a fake server for one connection. Returns every line the client sent.
fn fake_server(
    listener: TcpListener,
    payloads: Vec<Vec<u8>>,
    info: &'static str,
) -> thread::JoinHandle<Vec<String>> {
    thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut w = stream.try_clone().unwrap();
        let mut r = BufReader::new(stream);
        let mut seen = Vec::new();
        w.write_all(format!("INFO {info}\r\n").as_bytes()).unwrap();
        let mut line = String::new();
        // Read CONNECT, SUB, PING.
        loop {
            line.clear();
            if r.read_line(&mut line).unwrap_or(0) == 0 {
                return seen;
            }
            seen.push(line.trim_end().to_owned());
            if line.starts_with("PING") {
                break;
            }
        }
        w.write_all(b"+OK\r\nPONG\r\n").unwrap();
        for (i, p) in payloads.iter().enumerate() {
            let subject = if i % 2 == 0 {
                "raw.sens.piezo"
            } else {
                "raw.log"
            };
            w.write_all(format!("MSG {subject} 1 {}\r\n", p.len()).as_bytes())
                .unwrap();
            // Split the payload across writes, like a busy socket would.
            let (a, b) = p.split_at(p.len() / 2);
            w.write_all(a).unwrap();
            w.flush().unwrap();
            thread::sleep(Duration::from_millis(5));
            w.write_all(b).unwrap();
            w.write_all(b"\r\n").unwrap();
            if i == 1 {
                w.write_all(b"PING\r\n").unwrap();
            }
        }
        // Collect what the client sends until it hangs up.
        loop {
            line.clear();
            match r.read_line(&mut line) {
                Ok(0) | Err(_) => return seen,
                Ok(_) => seen.push(line.trim_end().to_owned()),
            }
        }
    })
}

fn payloads() -> Vec<Vec<u8>> {
    let mut p: Vec<Vec<u8>> = records(Model::Pod4, 1_736_506_822, 3)
        .iter()
        .map(|r| r.encode(&Options::default()))
        .collect();
    p.push(Vec::new()); // an empty message is kept as a placeholder
    p
}

fn cfg(t: &TempDir, port: u16) -> record::RecordConfig {
    let mut c = bedussi_observe::cli::default_record();
    c.out_dir = t.path().join("out");
    c.state_dir = t.path().join("state");
    c.source = Source::Nats;
    c.nats.addr = ([127, 0, 0, 1], port).into();
    c.min_free = 0;
    c.resume_free = 0;
    c.sync = Duration::from_millis(100);
    c.limits_every = Duration::from_millis(50);
    c
}

#[test]
fn records_messages_unchanged_and_answers_pings() {
    let t = TempDir::new("nats");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let sent = payloads();
    let server = fake_server(
        listener,
        sent.clone(),
        "{\"server_id\":\"fake\",\"jetstream\":true}",
    );
    let cfg = cfg(&t, port);
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = {
        let (cfg, s) = (cfg.clone(), shutdown.clone());
        thread::spawn(move || record::run(&cfg, s))
    };
    let got_all = wait_for(Duration::from_secs(10), || {
        outputs(&cfg.out_dir)
            .first()
            .is_some_and(|f| read_all(f).len() == sent.len())
    });
    shutdown.store(true, Ordering::Relaxed);
    handle.join().unwrap().unwrap();
    let client_lines = server.join().unwrap();
    assert!(got_all, "not every message was recorded");

    let files = outputs(&cfg.out_dir);
    assert_eq!(files.len(), 1);
    assert!(
        files[0]
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("nats-")
    );
    let entries = read_all(&files[0]);
    let file_bytes = std::fs::read(&files[0]).unwrap();
    for (i, (e, p)) in entries.iter().zip(&sent).enumerate() {
        assert_eq!(e.seq, Some(i as u64));
        // The wrapper's data is the message body, byte for byte.
        let want = raw_sensor::encode_wrapper(i as u64, p);
        let at = e.offset as usize;
        assert_eq!(&file_bytes[at..at + e.len], &want[..]);
    }
    assert!(matches!(entries[0].body, Body::Record(_)));
    assert_eq!(entries.last().unwrap().body, Body::Empty);

    // What the client said: CONNECT, one SUB to raw.>, PING, PONG, UNSUB.
    assert!(client_lines[0].starts_with("CONNECT {"));
    assert_eq!(client_lines[1], "SUB raw.> 1");
    assert!(client_lines.iter().any(|l| l == "PONG"));
    for l in &client_lines {
        assert!(
            !l.starts_with("PUB") && !l.starts_with("HPUB"),
            "published: {l}"
        );
        assert!(!l.contains("$JS."), "used the JetStream API: {l}");
    }

    // The next run continues the wrapper numbering.
    let st = std::fs::read_to_string(cfg.state_dir.join("nats.state")).unwrap();
    assert!(
        st.contains(&format!("nats-next-seq {}", sent.len())),
        "{st}"
    );
}

#[test]
fn refuses_a_server_that_wants_credentials() {
    let t = TempDir::new("nats-auth");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = fake_server(listener, vec![b"x".to_vec()], "{\"auth_required\":true}");
    let cfg = cfg(&t, port);
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = {
        let (cfg, s) = (cfg.clone(), shutdown.clone());
        thread::spawn(move || record::run(&cfg, s))
    };
    let client_lines = server.join().unwrap();
    shutdown.store(true, Ordering::Relaxed);
    handle.join().unwrap().unwrap();
    assert!(client_lines.is_empty(), "sent {client_lines:?}");
    assert!(outputs(&cfg.out_dir).is_empty());
}

#[test]
fn waits_quietly_when_no_server_is_there() {
    let t = TempDir::new("nats-none");
    // Bind and drop to get a port nothing listens on.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let cfg = cfg(&t, port);
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = {
        let (cfg, s) = (cfg.clone(), shutdown.clone());
        thread::spawn(move || record::run(&cfg, s))
    };
    thread::sleep(Duration::from_millis(300));
    shutdown.store(true, Ordering::Relaxed);
    handle.join().unwrap().unwrap();
    assert!(outputs(&cfg.out_dir).is_empty());
}

#[test]
fn drops_messages_while_paused() {
    let t = TempDir::new("nats-pause");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = fake_server(listener, payloads(), "{}");
    let mut cfg = cfg(&t, port);
    cfg.min_free = u64::MAX / 2;
    cfg.resume_free = u64::MAX / 2;
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = {
        let (cfg, s) = (cfg.clone(), shutdown.clone());
        thread::spawn(move || record::run(&cfg, s))
    };
    thread::sleep(Duration::from_millis(500));
    shutdown.store(true, Ordering::Relaxed);
    handle.join().unwrap().unwrap();
    let lines = server.join().unwrap();
    assert!(lines.iter().any(|l| l == "PONG"), "kept answering pings");
    assert!(outputs(&cfg.out_dir).is_empty());
}
