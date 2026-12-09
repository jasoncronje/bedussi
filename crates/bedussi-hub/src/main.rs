//! `bedussi-hub`, shadow mode.
//!
//! Reads the Pod's live state from the hub's local NATS server and serves it
//! over HTTP. It sends nothing to `frank`, the Base or the cloud, so Eight
//! Sleep's software keeps running the bed unchanged. See `docs/API.md`.

mod api;
mod level;
mod nats;
mod state;

use std::fs;
use std::io::{self, Read};
use std::net::TcpListener;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct Args {
    listen: String,
    nats: String,
    token_file: String,
    name: Option<String>,
}

const USAGE: &str = "usage: bedussi-hub [--listen ADDR] [--nats ADDR] [--token-file PATH] [--name NAME]
  --listen      HTTP address (default 0.0.0.0:8790)
  --nats        hub NATS server (default 127.0.0.1:4222)
  --token-file  API token; created if missing (default /persistent/bedussi/token)
  --name        hub name (default: hostname)";

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        listen: "0.0.0.0:8790".into(),
        nats: "127.0.0.1:4222".into(),
        token_file: "/persistent/bedussi/token".into(),
        name: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--listen" => a.listen = val()?,
            "--nats" => a.nats = val()?,
            "--token-file" => a.token_file = val()?,
            "--name" => a.name = Some(val()?),
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(a)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Reads the token, or makes one from 32 random bytes, readable by root only.
fn load_token(path: &str) -> io::Result<String> {
    if let Ok(t) = fs::read_to_string(path) {
        let t = t.trim().to_owned();
        if t.len() >= 32 {
            return Ok(t);
        }
    }
    let mut bytes = [0u8; 32];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if let Some(dir) = Path::new(path).parent() {
        fs::create_dir_all(dir)?;
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    io::Write::write_all(&mut f, format!("{token}\n").as_bytes())?;
    eprintln!("bedussi-hub: created a new API token in {path}");
    Ok(token)
}

fn hostname() -> String {
    fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_owned())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "bedussi-hub".into())
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("bedussi-hub: {e}");
            }
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    let token = match load_token(&args.token_file) {
        Ok(t) => Arc::new(t),
        Err(e) => {
            eprintln!("bedussi-hub: token file {}: {e}", args.token_file);
            std::process::exit(1);
        }
    };
    let name = args.name.unwrap_or_else(hostname);
    let shared = api::Shared::new(state::HubState::new(name));

    let reader = shared.clone();
    let nats_addr = args.nats.clone();
    thread::spawn(move || {
        let mut delay = Duration::from_secs(1);
        loop {
            let err = nats::run(&nats_addr, state::SUBJECTS, |m| {
                reader.update(|s| {
                    let first = !s.meta.nats_connected;
                    s.meta.nats_connected = true;
                    s.apply(&m.subject, &m.payload, now_ms()) || first
                });
                delay = Duration::from_secs(1);
            });
            reader.update(|s| std::mem::replace(&mut s.meta.nats_connected, false));
            eprintln!("bedussi-hub: nats {nats_addr}: {err}; retrying in {delay:?}");
            thread::sleep(delay);
            delay = (delay * 2).min(Duration::from_secs(30));
        }
    });

    let listener = match TcpListener::bind(&args.listen) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("bedussi-hub: listen {}: {e}", args.listen);
            std::process::exit(1);
        }
    };
    eprintln!(
        "bedussi-hub {} (shadow mode) on {}, reading nats {}",
        env!("CARGO_PKG_VERSION"),
        args.listen,
        args.nats
    );
    let err = api::serve(&listener, token, shared);
    eprintln!("bedussi-hub: {err}");
    std::process::exit(1);
}
