//! The local HTTP API.
//!
//! - `GET /v1/health`: no auth. Name, version, mode.
//! - `GET /v1/state`: the full [`HubState`] as JSON.
//! - `GET /v1/events`: Server-Sent Events. A `state` event with the full state
//!   on connect and after every change (at most one a second), and a comment
//!   line every 15 s to keep the connection open.
//! - `POST /v1/commands`: refused with 409 while in shadow mode.
//!
//! Every route but health needs `Authorization: Bearer <token>`.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use crate::state::HubState;

/// The state plus a counter bumped on every change, for SSE clients to wait on.
pub struct Shared {
    pub inner: Mutex<(HubState, u64)>,
    pub changed: Condvar,
}

impl Shared {
    #[must_use]
    pub fn new(state: HubState) -> Arc<Self> {
        Arc::new(Shared {
            inner: Mutex::new((state, 0)),
            changed: Condvar::new(),
        })
    }

    /// Runs `f` on the state; if it returns true, wakes the SSE clients.
    pub fn update(&self, f: impl FnOnce(&mut HubState) -> bool) {
        let mut g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if f(&mut g.0) {
            g.1 += 1;
            self.changed.notify_all();
        }
    }

    fn snapshot(&self) -> (String, u64) {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        (serde_json::to_string(&g.0).unwrap_or_default(), g.1)
    }

    fn health(&self) -> String {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        serde_json::json!({"ok": true, "name": g.0.hub.name, "version": g.0.hub.version, "mode": g.0.hub.mode})
            .to_string()
    }

    /// Waits up to `timeout` for the counter to move past `seen`.
    fn wait_change(&self, seen: u64, timeout: Duration) -> bool {
        let g = self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (g, _) = self
            .changed
            .wait_timeout_while(g, timeout, |g| g.1 == seen)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        g.1 != seen
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub bearer: Option<String>,
}

const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_CONNECTIONS: usize = 16;

/// Reads a request line and headers. The body, if any, is ignored.
pub fn read_request<R: BufRead>(r: &mut R) -> io::Result<Request> {
    let mut total = 0;
    let mut line = String::new();
    let mut next = |line: &mut String| -> io::Result<()> {
        line.clear();
        let n = r.read_line(line)?;
        total += n;
        if n == 0 || total > MAX_HEADER_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "bad request"));
        }
        Ok(())
    };
    next(&mut line)?;
    let mut parts = line.split_ascii_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "bad request line"));
    };
    let method = method.to_owned();
    let path = target.split('?').next().unwrap_or_default().to_owned();
    let mut bearer = None;
    loop {
        next(&mut line)?;
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':')
            && k.trim().eq_ignore_ascii_case("authorization")
            && let Some(t) = v.trim().get(7..).filter(|_| v.trim()[..7].eq_ignore_ascii_case("bearer "))
        {
            bearer = Some(t.trim().to_owned());
        }
    }
    Ok(Request { method, path, bearer })
}

/// Compares in time that depends only on the lengths.
fn token_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// What to send back: a plain response or the event stream.
#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Json(u16, String),
    Events,
}

pub fn route(req: &Request, token: &str, shared: &Shared) -> Reply {
    let err = |code, msg: &str| Reply::Json(code, serde_json::json!({ "error": msg }).to_string());
    if req.path == "/v1/health" {
        return match req.method.as_str() {
            "GET" => Reply::Json(200, shared.health()),
            _ => err(405, "method not allowed"),
        };
    }
    let authorized = req.bearer.as_deref().is_some_and(|b| token_eq(b, token));
    if !authorized {
        return err(401, "unauthorized");
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/v1/state") => Reply::Json(200, shared.snapshot().0),
        ("GET", "/v1/events") => Reply::Events,
        ("POST", "/v1/commands") => err(
            409,
            "shadow mode: Eight Sleep's software is running the bed, so this hub only reads",
        ),
        (_, "/v1/state" | "/v1/events" | "/v1/commands") => err(405, "method not allowed"),
        _ => err(404, "not found"),
    }
}

fn status_text(code: u16) -> &'static str {
    match code {
        200 => "OK",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        _ => "Bad Request",
    }
}

fn handle(stream: TcpStream, token: &str, shared: &Shared) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut w = stream.try_clone()?;
    let req = match read_request(&mut BufReader::new(stream)) {
        Ok(r) => r,
        Err(_) => {
            let body = r#"{"error":"bad request"}"#;
            return write!(
                w,
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    };
    match route(&req, token, shared) {
        Reply::Json(code, body) => write!(
            w,
            "HTTP/1.1 {code} {}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            status_text(code),
            body.len()
        ),
        Reply::Events => events(&mut w, shared),
    }
}

fn events(w: &mut TcpStream, shared: &Shared) -> io::Result<()> {
    w.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: keep-alive\r\n\r\n",
    )?;
    let (mut body, mut seen) = shared.snapshot();
    loop {
        w.write_all(format!("event: state\ndata: {body}\n\n").as_bytes())?;
        w.flush()?;
        // Coalesce bursts: at most one event a second.
        thread::sleep(Duration::from_secs(1));
        while !shared.wait_change(seen, Duration::from_secs(15)) {
            w.write_all(b": keepalive\n\n")?;
            w.flush()?;
        }
        (body, seen) = shared.snapshot();
    }
}

/// Serves until the listener fails.
pub fn serve(listener: &TcpListener, token: Arc<String>, shared: Arc<Shared>) -> io::Error {
    let active = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming() {
        let Ok(stream) = conn else { continue };
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            drop(stream);
            continue;
        }
        let (token, shared, active) = (token.clone(), shared.clone(), active.clone());
        thread::spawn(move || {
            let _ = handle(stream, &token, &shared);
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
    io::Error::other("listener closed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn req(raw: &str) -> Request {
        read_request(&mut Cursor::new(raw.as_bytes())).unwrap()
    }

    #[test]
    fn parses_request() {
        let r = req("GET /v1/state?x=1 HTTP/1.1\r\nHost: h\r\nauthorization: Bearer  abc \r\n\r\n");
        assert_eq!(
            r,
            Request { method: "GET".into(), path: "/v1/state".into(), bearer: Some("abc".into()) }
        );
        assert!(read_request(&mut Cursor::new(&b"GET\r\n\r\n"[..])).is_err());
        assert!(read_request(&mut Cursor::new(&b"GET / HTTP/1.1\r\n"[..])).is_err());
        let huge = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(9000));
        assert!(read_request(&mut Cursor::new(huge.as_bytes())).is_err());
    }

    #[test]
    fn routes_and_auth() {
        let shared = Shared::new(HubState::new("pod".into()));
        let r = |m: &str, p: &str, b: Option<&str>| {
            route(
                &Request { method: m.into(), path: p.into(), bearer: b.map(Into::into) },
                "secret",
                &shared,
            )
        };
        let code = |reply: Reply| match reply {
            Reply::Json(c, _) => c,
            Reply::Events => 0,
        };
        assert_eq!(code(r("GET", "/v1/health", None)), 200);
        assert_eq!(code(r("GET", "/v1/state", None)), 401);
        assert_eq!(code(r("GET", "/v1/state", Some("wrong!"))), 401);
        assert_eq!(code(r("GET", "/v1/state", Some("secret"))), 200);
        assert_eq!(r("GET", "/v1/events", Some("secret")), Reply::Events);
        assert_eq!(code(r("POST", "/v1/commands", Some("secret"))), 409);
        assert_eq!(code(r("DELETE", "/v1/state", Some("secret"))), 405);
        assert_eq!(code(r("GET", "/nope", Some("secret"))), 404);
        // Unknown paths reveal nothing without the token.
        assert_eq!(code(r("GET", "/nope", None)), 401);
    }

    #[test]
    fn change_wakes_waiters() {
        let shared = Shared::new(HubState::new("pod".into()));
        assert!(!shared.wait_change(0, Duration::from_millis(10)));
        shared.update(|_| false);
        assert!(!shared.wait_change(0, Duration::from_millis(10)));
        shared.update(|_| true);
        assert!(shared.wait_change(0, Duration::from_millis(10)));
    }

    #[test]
    fn token_compare() {
        assert!(token_eq("abc", "abc"));
        assert!(!token_eq("abc", "abd"));
        assert!(!token_eq("abc", "abcd"));
    }
}
