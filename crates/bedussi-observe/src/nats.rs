//! A read-only NATS client: one plain (core NATS) subscription, nothing else.
//!
//! # Why a plain subscription
//!
//! The hub's `raw` JetStream stream stores whatever is published on its
//! subjects. Every way of reading it through JetStream touches its state:
//!
//! - A durable consumer is stored in the stream and survives us.
//! - An ephemeral or ordered consumer (what `nats sub --stream` and
//!   free-sleep's `js.subscribe` create) is still a consumer on the stream for
//!   as long as it lives. Under `interest` retention, consumers decide when
//!   messages are deleted; under `workqueue` retention a second consumer can be
//!   refused or take messages away from Eight Sleep's own reader.
//! - Direct get / `STREAM.MSG.GET` reads by sequence without a consumer, but
//!   is one API request per message and needs JSON and base64 handling.
//!
//! A core subscription to `raw.>` creates no consumer and sends no JetStream
//! API request at all. The server delivers a copy of each message as it is
//! published, the same way it delivers to any listener; the stream, its
//! consumers and its retention are untouched. The only thing visible on the
//! server is one more client connection with one subscription.
//!
//! The cost: messages published while we are not connected are not recorded
//! (they stay in the stream, subject to its own retention). Backfilling from
//! the stream with direct get is a possible later addition.
//!
//! Untested against the hub's server: whether it needs credentials or TLS
//! (free-sleep connects with neither), and its version. A server that asks
//! for either is reported and not retried quickly.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Largest message accepted. Piezo records are about 8 KB.
pub const MAX_PAYLOAD: usize = 16 * 1024 * 1024;

/// A message or control line from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerOp {
    Info(String),
    Msg {
        subject: String,
        sid: String,
        payload: Vec<u8>,
    },
    Ping,
    Pong,
    Ok,
    Err(String),
}

/// Reads one server operation. Returns `Ok(None)` at end of stream.
///
/// `HMSG` (messages with headers) is accepted too, with the headers dropped,
/// in case a server sends it although we don't ask for headers.
pub fn read_op<R: BufRead>(r: &mut R) -> io::Result<Option<ServerOp>> {
    let mut line = Vec::new();
    if r.read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if line.last() != Some(&b'\n') {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    let line = String::from_utf8_lossy(&line).into_owned();
    let (verb, rest) = line.split_once([' ', '\t']).unwrap_or((&line, ""));
    let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("{what}: {line}"));
    Ok(Some(match verb.to_ascii_uppercase().as_str() {
        "INFO" => ServerOp::Info(rest.trim().to_owned()),
        "PING" => ServerOp::Ping,
        "PONG" => ServerOp::Pong,
        "+OK" => ServerOp::Ok,
        "-ERR" => ServerOp::Err(rest.trim().trim_matches('\'').to_owned()),
        "MSG" | "HMSG" => {
            let f: Vec<&str> = rest.split_ascii_whitespace().collect();
            let headers = verb.eq_ignore_ascii_case("HMSG");
            // MSG <subject> <sid> [reply] <size>
            // HMSG <subject> <sid> [reply] <header size> <total size>
            let n_sizes = if headers { 2 } else { 1 };
            if f.len() < 2 + n_sizes || f.len() > 3 + n_sizes {
                return Err(bad("bad message line"));
            }
            let sizes: Vec<usize> = f[f.len() - n_sizes..]
                .iter()
                .map(|s| s.parse().map_err(|_| bad("bad size")))
                .collect::<io::Result<_>>()?;
            let total = *sizes.last().expect("n_sizes >= 1");
            let header_len = if headers { sizes[0] } else { 0 };
            if total > MAX_PAYLOAD || header_len > total {
                return Err(bad("message too large or inconsistent"));
            }
            let mut body = vec![0; total + 2];
            r.read_exact(&mut body)?;
            if &body[total..] != b"\r\n" {
                return Err(bad("message not followed by CRLF"));
            }
            body.truncate(total);
            body.drain(..header_len);
            ServerOp::Msg {
                subject: f[0].to_owned(),
                sid: f[1].to_owned(),
                payload: body,
            }
        }
        _ => return Err(bad("unknown server operation")),
    }))
}

/// Looks up a boolean field in the server's `INFO` JSON. A tiny scan, not a
/// JSON parser: enough for the flags we refuse.
pub fn info_flag(info: &str, key: &str) -> bool {
    let needle = format!("\"{key}\"");
    let Some(i) = info.find(&needle) else {
        return false;
    };
    let rest = info[i + needle.len()..].trim_start();
    rest.strip_prefix(':')
        .is_some_and(|r| r.trim_start().starts_with("true"))
}

/// Why a session ended.
#[derive(Debug)]
pub enum SessionEnd {
    /// Shutdown was requested.
    Shutdown,
    /// Something went wrong; try again later.
    Failed(io::Error),
    /// The server wants something we don't support (credentials, TLS).
    Unsupported(String),
}

#[derive(Debug, Clone)]
pub struct NatsConfig {
    pub addr: SocketAddr,
    pub subject: String,
    /// Reconnect if the server sends nothing for this long. The server pings
    /// every two minutes by default.
    pub idle_timeout: Duration,
}

/// Connects, subscribes, and hands each message to `on_msg` until shutdown
/// or an error. Never publishes anything.
pub fn run_session(
    cfg: &NatsConfig,
    shutdown: &AtomicBool,
    on_connected: &mut dyn FnMut(&str),
    on_msg: &mut dyn FnMut(&str, &[u8]),
) -> SessionEnd {
    if !cfg.addr.ip().is_loopback() {
        return SessionEnd::Unsupported(format!(
            "{} is not a loopback address; this program only talks to the local server",
            cfg.addr
        ));
    }
    let stream = match TcpStream::connect_timeout(&cfg.addr, Duration::from_secs(2)) {
        Ok(s) => s,
        Err(e) => return SessionEnd::Failed(e),
    };
    match session(cfg, stream, shutdown, on_connected, on_msg) {
        Ok(end) => end,
        Err(e) => SessionEnd::Failed(e),
    }
}

fn session(
    cfg: &NatsConfig,
    stream: TcpStream,
    shutdown: &AtomicBool,
    on_connected: &mut dyn FnMut(&str),
    on_msg: &mut dyn FnMut(&str, &[u8]),
) -> io::Result<SessionEnd> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let _ = stream.set_nodelay(true);
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::with_capacity(64 * 1024, stream);

    let info = match read_op(&mut reader)? {
        Some(ServerOp::Info(i)) => i,
        other => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("expected INFO, got {other:?}"),
            ));
        }
    };
    if info_flag(&info, "auth_required") {
        return Ok(SessionEnd::Unsupported(
            "the NATS server requires credentials".into(),
        ));
    }
    if info_flag(&info, "tls_required") {
        return Ok(SessionEnd::Unsupported(
            "the NATS server requires TLS".into(),
        ));
    }
    let connect = format!(
        "CONNECT {{\"verbose\":false,\"pedantic\":false,\"tls_required\":false,\"name\":\"bedussi-observe\",\"lang\":\"rust\",\"version\":\"{}\",\"protocol\":1,\"echo\":false,\"headers\":false}}\r\nSUB {} 1\r\nPING\r\n",
        env!("CARGO_PKG_VERSION"),
        cfg.subject
    );
    writer.write_all(connect.as_bytes())?;

    // Wait for the PONG that confirms CONNECT and SUB were accepted.
    loop {
        match read_op(&mut reader)? {
            Some(ServerOp::Pong) => break,
            Some(ServerOp::Ping) => writer.write_all(b"PONG\r\n")?,
            Some(ServerOp::Err(e)) => {
                return Ok(SessionEnd::Unsupported(format!("server refused: {e}")));
            }
            Some(ServerOp::Info(_) | ServerOp::Ok) => {}
            Some(ServerOp::Msg {
                subject, payload, ..
            }) => on_msg(&subject, &payload),
            None => return Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }
    on_connected(&info);

    reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(500)))?;
    let mut last_heard = Instant::now();
    loop {
        if shutdown.load(Ordering::Relaxed) {
            let _ = writer.write_all(b"UNSUB 1\r\n");
            return Ok(SessionEnd::Shutdown);
        }
        // Only block when no buffered bytes remain, so a timeout can't strike
        // in the middle of a message.
        if reader.buffer().is_empty() {
            match reader.fill_buf() {
                Ok([]) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(_) => {}
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    if last_heard.elapsed() > cfg.idle_timeout {
                        return Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "no data or ping from the server",
                        ));
                    }
                    continue;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        // Read the whole operation with a longer timeout.
        reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(10)))?;
        let op = read_op(&mut reader);
        reader
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(500)))?;
        last_heard = Instant::now();
        match op? {
            Some(ServerOp::Ping) => writer.write_all(b"PONG\r\n")?,
            Some(ServerOp::Msg {
                subject, payload, ..
            }) => on_msg(&subject, &payload),
            Some(ServerOp::Err(e)) => {
                return Err(io::Error::other(format!("server error: {e}")));
            }
            Some(ServerOp::Info(_) | ServerOp::Pong | ServerOp::Ok) => {}
            None => return Err(io::ErrorKind::UnexpectedEof.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ops(bytes: &[u8]) -> Vec<ServerOp> {
        let mut r = BufReader::new(bytes);
        let mut out = Vec::new();
        while let Some(op) = read_op(&mut r).unwrap() {
            out.push(op);
        }
        out
    }

    #[test]
    fn parses_server_ops() {
        let got = ops(b"INFO {\"server_id\":\"x\"}\r\nPING\r\n+OK\r\nMSG raw.log 1 5\r\nhe\r\no\r\nMSG raw.a 1 _INBOX.x 0\r\n\r\nHMSG raw.b 1 12 14\r\nNATS/1.0\r\n\r\nhi\r\n-ERR 'Slow Consumer'\r\npong\r\n");
        assert_eq!(
            got,
            vec![
                ServerOp::Info("{\"server_id\":\"x\"}".into()),
                ServerOp::Ping,
                ServerOp::Ok,
                ServerOp::Msg {
                    subject: "raw.log".into(),
                    sid: "1".into(),
                    payload: b"he\r\no".to_vec()
                },
                ServerOp::Msg {
                    subject: "raw.a".into(),
                    sid: "1".into(),
                    payload: vec![]
                },
                ServerOp::Msg {
                    subject: "raw.b".into(),
                    sid: "1".into(),
                    payload: b"hi".to_vec()
                },
                ServerOp::Err("Slow Consumer".into()),
                ServerOp::Pong,
            ]
        );
    }

    #[test]
    fn rejects_bad_messages() {
        for bad in [
            &b"MSG raw 1 5\r\nhello!!"[..],
            b"MSG raw 1 x\r\n",
            b"MSG raw\r\n",
            b"WHAT\r\n",
            b"MSG raw 1 999999999999\r\n",
            b"PING",
        ] {
            assert!(read_op(&mut BufReader::new(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn info_flags() {
        assert!(info_flag("{\"auth_required\" : true}", "auth_required"));
        assert!(!info_flag("{\"auth_required\":false}", "auth_required"));
        assert!(!info_flag("{}", "tls_required"));
    }
}
