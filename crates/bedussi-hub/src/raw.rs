//! The raw-data feed ("deep metrics mode", docs/AUTOPILOT.md): every
//! `rawmem.>` message from the hub's local NATS, numbered and kept for a few
//! minutes in memory, so a paired logger can stream it over the HTTPS API
//! (`GET /v1/raw`) and resume after a dropped link without a gap. NATS itself
//! stays on 127.0.0.1.
//!
//! Wire format, one line per record, `text/plain`:
//!
//! ```text
//! # bedussi-raw epoch=<e> oldest=<seq> next=<seq> gap=<0|1>
//! <seq> <unix ms> <subject> <payload hex>
//! : keepalive
//! ```
//!
//! `epoch` changes each time the hub starts (sequence numbers start again
//! at 1). A client sends back the last `seq` it stored and the `epoch` it came
//! from (`?after=<seq>&epoch=<e>`); a different epoch means "from the oldest
//! record kept". `gap=1` says records the client asked for are gone.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// NATS subjects the feed carries.
pub const SUBJECTS: &[&str] = &["rawmem.>"];
/// How long records are kept.
pub const KEEP_MS: u64 = 10 * 60 * 1000;
/// And at most this many payload bytes (a night runs at ~10 KiB/s).
pub const KEEP_BYTES: usize = 16 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rec {
    pub seq: u64,
    pub ms: u64,
    pub subject: String,
    pub payload: Vec<u8>,
}

impl Rec {
    pub fn line(&self) -> String {
        let mut s = String::with_capacity(self.subject.len() + self.payload.len() * 2 + 32);
        s.push_str(&format!("{} {} {} ", self.seq, self.ms, self.subject));
        for b in &self.payload {
            s.push_str(&format!("{b:02x}"));
        }
        s.push('\n');
        s
    }
}

struct Ring {
    recs: VecDeque<Rec>,
    bytes: usize,
    next: u64,
}

pub struct Feed {
    epoch: String,
    ring: Mutex<Ring>,
    pushed: Condvar,
    keep_ms: u64,
    keep_bytes: usize,
}

/// Where a reader starts.
#[derive(Debug, PartialEq, Eq)]
pub struct Start {
    pub from: u64,
    pub oldest: u64,
    pub next: u64,
    pub gap: bool,
}

impl Feed {
    pub fn new(epoch: String) -> Arc<Self> {
        Self::with_limits(epoch, KEEP_MS, KEEP_BYTES)
    }

    pub fn with_limits(epoch: String, keep_ms: u64, keep_bytes: usize) -> Arc<Self> {
        Arc::new(Self {
            epoch,
            ring: Mutex::new(Ring { recs: VecDeque::new(), bytes: 0, next: 1 }),
            pushed: Condvar::new(),
            keep_ms,
            keep_bytes,
        })
    }

    pub fn epoch(&self) -> &str {
        &self.epoch
    }

    pub fn push(&self, subject: &str, payload: &[u8], now_ms: u64) {
        let mut r = self.ring.lock().unwrap_or_else(PoisonError::into_inner);
        let seq = r.next;
        r.next += 1;
        r.bytes += payload.len();
        r.recs.push_back(Rec { seq, ms: now_ms, subject: subject.to_owned(), payload: payload.to_vec() });
        let cutoff = now_ms.saturating_sub(self.keep_ms);
        while r.recs.len() > 1 && (r.bytes > self.keep_bytes || r.recs.front().is_some_and(|f| f.ms < cutoff)) {
            if let Some(old) = r.recs.pop_front() {
                r.bytes -= old.payload.len();
            }
        }
        drop(r);
        self.pushed.notify_all();
    }

    /// Where a client that last stored `after` (from `epoch`) starts.
    pub fn start(&self, after: Option<u64>, epoch: Option<&str>) -> Start {
        let r = self.ring.lock().unwrap_or_else(PoisonError::into_inner);
        let oldest = r.recs.front().map_or(r.next, |f| f.seq);
        let next = r.next;
        let same = epoch.is_none_or(|e| e == self.epoch);
        let (from, gap) = match after {
            // A new client: just what is kept.
            None => (oldest, false),
            Some(a) if !same => (oldest, a > 0),
            Some(a) if a >= next => (oldest, false), // ahead of us: start over
            Some(a) => ((a + 1).max(oldest), a + 1 < oldest),
        };
        Start { from, oldest, next, gap }
    }

    /// Records from `from` on, at most `max`; waits up to `wait` for one.
    pub fn read(&self, from: u64, max: usize, wait: Duration) -> Vec<Rec> {
        let r = self.ring.lock().unwrap_or_else(PoisonError::into_inner);
        let (r, _) = self
            .pushed
            .wait_timeout_while(r, wait, |r| r.next <= from)
            .unwrap_or_else(PoisonError::into_inner);
        let oldest = r.recs.front().map_or(r.next, |f| f.seq);
        let skip = usize::try_from(from.saturating_sub(oldest)).unwrap_or(usize::MAX);
        r.recs.iter().skip(skip).take(max).cloned().collect()
    }
}

/// Parses `after` and `epoch` from a query string.
pub fn parse_query(query: &str) -> Result<(Option<u64>, Option<String>), String> {
    let mut after = None;
    let mut epoch = None;
    for kv in query.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        match k {
            "after" => after = Some(v.parse().map_err(|_| "after must be a number".to_owned())?),
            "epoch" if v.bytes().all(|b| b.is_ascii_alphanumeric()) && v.len() <= 32 => epoch = Some(v.to_owned()),
            "epoch" => return Err("bad epoch".into()),
            _ => {}
        }
    }
    Ok((after, epoch))
}

/// Streams the feed to `w` until the client goes away. `wait` is how long to
/// wait for data before a keepalive.
/// Ends when the client goes away or `paired` turns false (device revoked).
pub fn stream<W: Write>(
    w: &mut W,
    feed: &Feed,
    after: Option<u64>,
    epoch: Option<&str>,
    wait: Duration,
    paired: impl Fn() -> bool,
) -> io::Result<()> {
    let s = feed.start(after, epoch);
    w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
    w.write_all(
        format!("# bedussi-raw epoch={} oldest={} next={} gap={}\n", feed.epoch(), s.oldest, s.next, u8::from(s.gap))
            .as_bytes(),
    )?;
    w.flush()?;
    let mut from = s.from;
    loop {
        let recs = feed.read(from, 512, wait);
        if !paired() {
            return Ok(());
        }
        if recs.is_empty() {
            w.write_all(b": keepalive\n")?;
        } else {
            if recs[0].seq > from {
                // Fell behind the ring: say so, then carry on.
                w.write_all(format!("# gap from={from} to={}\n", recs[0].seq).as_bytes())?;
            }
            let mut buf = String::new();
            for r in &recs {
                buf.push_str(&r.line());
            }
            w.write_all(buf.as_bytes())?;
            from = recs[recs.len() - 1].seq + 1;
        }
        w.flush()?;
    }
}

/// Subscribes to `rawmem.>` on its own NATS connection and fills `feed`,
/// reconnecting forever.
pub fn spawn(nats_addr: String, feed: Arc<Feed>) {
    thread::spawn(move || {
        let mut delay = Duration::from_secs(1);
        loop {
            let err = crate::nats::run(&nats_addr, SUBJECTS, |m| {
                feed.push(&m.subject, &m.payload, crate::now_ms());
                delay = Duration::from_secs(1);
            });
            eprintln!("bedussi-hub: raw feed: nats {nats_addr}: {err}; retrying in {delay:?}");
            thread::sleep(delay);
            delay = (delay * 2).min(Duration::from_secs(30));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(n: u64) -> Arc<Feed> {
        let f = Feed::with_limits("e1".into(), 1000, 1 << 20);
        for i in 0..n {
            f.push("rawmem.sens.piezo", &[i as u8, 0xab], 100 + i);
        }
        f
    }

    #[test]
    fn line_format() {
        let r = Rec { seq: 7, ms: 1_700_000_000_123, subject: "rawmem.a".into(), payload: vec![0, 0xff] };
        assert_eq!(r.line(), "7 1700000000123 rawmem.a 00ff\n");
    }

    #[test]
    fn resumes_after_seq() {
        let f = feed(5);
        assert_eq!(f.start(None, None), Start { from: 1, oldest: 1, next: 6, gap: false });
        assert_eq!(f.start(Some(3), Some("e1")), Start { from: 4, oldest: 1, next: 6, gap: false });
        let recs = f.read(4, 10, Duration::ZERO);
        assert_eq!(recs.iter().map(|r| r.seq).collect::<Vec<_>>(), [4, 5]);
        assert!(f.read(6, 10, Duration::ZERO).is_empty());
        assert_eq!(f.read(1, 2, Duration::ZERO).len(), 2);
    }

    #[test]
    fn other_epoch_or_ahead_starts_at_oldest() {
        let f = feed(3);
        assert_eq!(f.start(Some(2), Some("old")), Start { from: 1, oldest: 1, next: 4, gap: true });
        assert_eq!(f.start(Some(99), Some("e1")), Start { from: 1, oldest: 1, next: 4, gap: false });
    }

    #[test]
    fn drops_old_records_and_reports_gap() {
        let f = Feed::with_limits("e".into(), 50, 1 << 20);
        for i in 0..10 {
            f.push("rawmem.x", &[1], i * 20);
        }
        // Kept: records no older than 50 ms before the last (t=180).
        let s = f.start(Some(2), Some("e"));
        assert!(s.gap);
        assert_eq!(s.from, s.oldest);
        assert!(s.oldest > 3);
        let f = Feed::with_limits("e".into(), u64::MAX, 3);
        for i in 0..5 {
            f.push("rawmem.x", &[1, 2], i);
        }
        assert_eq!(f.start(None, None).oldest, 5, "byte cap keeps at least the newest");
    }

    #[test]
    fn waits_for_a_push() {
        let f = feed(1);
        let g = f.clone();
        let t = thread::spawn(move || g.read(2, 10, Duration::from_secs(5)));
        thread::sleep(Duration::from_millis(50));
        f.push("rawmem.y", b"z", 500);
        assert_eq!(t.join().unwrap()[0].subject, "rawmem.y");
    }

    #[test]
    fn query() {
        assert_eq!(parse_query("after=12&epoch=ab1"), Ok((Some(12), Some("ab1".into()))));
        assert_eq!(parse_query(""), Ok((None, None)));
        assert!(parse_query("after=x").is_err());
        assert!(parse_query("epoch=a%20b").is_err());
    }

    /// Stops after `n` writes, like a client hanging up.
    struct Cut {
        out: Vec<u8>,
        left: usize,
    }
    impl Write for Cut {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            if self.left == 0 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            self.left -= 1;
            self.out.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn streams_head_records_and_keepalive() {
        let f = feed(3);
        let mut w = Cut { out: Vec::new(), left: 4 };
        assert!(stream(&mut w, &f, Some(1), Some("e1"), Duration::ZERO, || true).is_err());
        let text = String::from_utf8(w.out).unwrap();
        let body = text.split("\r\n\r\n").nth(1).unwrap();
        let lines: Vec<&str> = body.lines().collect();
        assert_eq!(lines[0], "# bedussi-raw epoch=e1 oldest=1 next=4 gap=0");
        assert_eq!(lines[1], "2 101 rawmem.sens.piezo 01ab");
        assert_eq!(lines[2], "3 102 rawmem.sens.piezo 02ab");
        assert_eq!(lines[3], ": keepalive");
    }

    #[test]
    fn ends_when_the_device_is_revoked() {
        let f = feed(3);
        let mut w = Cut { out: Vec::new(), left: 100 };
        assert!(stream(&mut w, &f, Some(1), Some("e1"), Duration::ZERO, || false).is_ok());
        let text = String::from_utf8(w.out).unwrap();
        let body = text.split("\r\n\r\n").nth(1).unwrap();
        assert_eq!(body.lines().count(), 1, "{body}");
    }
}
