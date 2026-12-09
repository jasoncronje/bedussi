//! A minimal NATS client: connect, subscribe, read messages.
//!
//! Enough of the text protocol for a read-only subscriber on the hub's local,
//! unauthenticated server (`127.0.0.1:4222`). It never publishes.

use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

/// One message from the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Msg {
    pub subject: String,
    pub payload: Vec<u8>,
}

/// Payloads larger than this are refused (the biggest seen is ~4 KiB).
const MAX_PAYLOAD: usize = 1 << 20;

/// Reads the next message, answering `PING`s on `w` along the way.
/// Returns `Ok(None)` at end of stream.
pub fn next_msg<R: BufRead, W: Write>(r: &mut R, w: &mut W) -> io::Result<Option<Msg>> {
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let l = line.trim_end();
        if l == "PING" {
            w.write_all(b"PONG\r\n")?;
            w.flush()?;
            continue;
        }
        if let Some(err) = l.strip_prefix("-ERR") {
            return Err(io::Error::other(format!("nats: {}", err.trim())));
        }
        let mut parts = l.split_ascii_whitespace();
        let (headers, total) = match parts.next() {
            // MSG <subject> <sid> [reply-to] <#bytes>
            Some("MSG") => {
                let p: Vec<&str> = parts.collect();
                if !(3..=4).contains(&p.len()) {
                    return Err(bad(l));
                }
                (0, p[p.len() - 1].parse().map_err(|_| bad(l))?)
            }
            // HMSG <subject> <sid> [reply-to] <#header bytes> <#total bytes>
            Some("HMSG") => {
                let p: Vec<&str> = parts.collect();
                if !(4..=5).contains(&p.len()) {
                    return Err(bad(l));
                }
                let hdr: usize = p[p.len() - 2].parse().map_err(|_| bad(l))?;
                let tot: usize = p[p.len() - 1].parse().map_err(|_| bad(l))?;
                if hdr > tot {
                    return Err(bad(l));
                }
                (hdr, tot)
            }
            // INFO, +OK, PONG and anything newer: skip.
            _ => continue,
        };
        if total > MAX_PAYLOAD {
            return Err(io::Error::other(format!("nats: payload of {total} bytes")));
        }
        let subject = l.split_ascii_whitespace().nth(1).unwrap_or_default().to_owned();
        let mut buf = vec![0u8; total + 2];
        r.read_exact(&mut buf)?;
        buf.truncate(total);
        let payload = buf.split_off(headers);
        return Ok(Some(Msg { subject, payload }));
    }
}

fn bad(line: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("nats: bad line {line:?}"))
}

/// Connects, subscribes to `subjects` and calls `on_msg` for each message
/// until the connection fails. Always returns an error; the caller reconnects.
pub fn run(addr: &str, subjects: &[&str], mut on_msg: impl FnMut(Msg)) -> io::Error {
    match session(addr, subjects, &mut on_msg) {
        Ok(()) => io::Error::new(io::ErrorKind::UnexpectedEof, "nats: server closed"),
        Err(e) => e,
    }
}

fn session(addr: &str, subjects: &[&str], on_msg: &mut impl FnMut(Msg)) -> io::Result<()> {
    let stream = TcpStream::connect(addr)?;
    // The server pings every 2 minutes; silence for longer means it is gone.
    stream.set_read_timeout(Some(Duration::from_secs(300)))?;
    let mut w = stream.try_clone()?;
    let mut r = BufReader::new(stream);
    let mut hello = String::from(
        "CONNECT {\"verbose\":false,\"pedantic\":false,\"name\":\"bedussi-hub\",\"lang\":\"rust\",\"version\":\"0.1.0\",\"protocol\":1,\"headers\":true}\r\n",
    );
    for (i, s) in subjects.iter().enumerate() {
        hello.push_str(&format!("SUB {s} {}\r\n", i + 1));
    }
    hello.push_str("PING\r\n");
    w.write_all(hello.as_bytes())?;
    while let Some(m) = next_msg(&mut r, &mut w)? {
        on_msg(m);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_msgs_and_answers_pings() {
        let wire = b"INFO {\"x\":1}\r\n+OK\r\nPING\r\nMSG a.b 1 5\r\nhello\r\nHMSG c 2 _INBOX.x 12 15\r\nNATS/1.0\r\n\r\nabc\r\nMSG d 1 0\r\n\r\n";
        let mut r = Cursor::new(&wire[..]);
        let mut w = Vec::new();
        let m = next_msg(&mut r, &mut w).unwrap().unwrap();
        assert_eq!(m, Msg { subject: "a.b".into(), payload: b"hello".to_vec() });
        assert_eq!(w, b"PONG\r\n");
        let m = next_msg(&mut r, &mut w).unwrap().unwrap();
        assert_eq!(m, Msg { subject: "c".into(), payload: b"abc".to_vec() });
        let m = next_msg(&mut r, &mut w).unwrap().unwrap();
        assert_eq!(m.payload, b"");
        assert_eq!(next_msg(&mut r, &mut w).unwrap(), None);
    }

    #[test]
    fn binary_payload_with_crlf_inside() {
        let mut wire = b"MSG x 1 4\r\n".to_vec();
        wire.extend_from_slice(&[0x0d, 0x0a, 0xff, 0x00]);
        wire.extend_from_slice(b"\r\n");
        let m = next_msg(&mut Cursor::new(wire), &mut Vec::new()).unwrap().unwrap();
        assert_eq!(m.payload, [0x0d, 0x0a, 0xff, 0x00]);
    }

    #[test]
    fn errors() {
        let e = next_msg(&mut Cursor::new(b"-ERR 'Authorization Violation'\r\n"), &mut Vec::new());
        assert!(e.unwrap_err().to_string().contains("Authorization"));
        assert!(next_msg(&mut Cursor::new(b"MSG x 1 zz\r\n"), &mut Vec::new()).is_err());
        assert!(next_msg(&mut Cursor::new(b"MSG x 1 9\r\nshort"), &mut Vec::new()).is_err());
        assert!(next_msg(&mut Cursor::new(b"HMSG x 1 9 4\r\n"), &mut Vec::new()).is_err());
    }
}
