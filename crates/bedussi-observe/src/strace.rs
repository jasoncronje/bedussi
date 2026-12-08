//! Reading the strace log `tools/capture/capture-frank.sh` records.
//!
//! The script runs, on the hub:
//!
//! ```text
//! strace -f -tt -xx -s 65535 -e trace=read,write,recv,recvfrom,recvmsg,send,sendto,sendmsg -p <frank pids>
//! ```
//!
//! so each line looks like one of:
//!
//! ```text
//! 22:01:02.123456 read(7, "\x31\x34\x0a\x0a", 4096) = 4
//! [pid  812] 22:01:02.130001 write(7, "\x68\x65", 2) = 2
//! [pid  812] 22:01:03.000000 read(7,  <unfinished ...>
//! [pid  812] 22:01:03.000100 <... read resumed>"\x31\x0a", 4096) = 2
//! 22:01:04.000000 sendmsg(7, {msg_name=NULL, msg_iov=[{iov_base="\x61", iov_len=1}], ...}, 0) = 1
//! ```
//!
//! From `frank`'s side, a read is a request from the hub software and a write
//! is `frank`'s reply. The log also holds `frank`'s traffic with its serial
//! ports and anything else it reads or writes, so the `dac.sock` descriptor
//! has to be picked out: by `--fd`, by a `-y`/`-yy` annotation naming
//! `dac.sock`, or by finding the descriptor whose reads decode as requests.
//! The script doesn't pass `-y`, so the last one is what normally applies.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use frank_proto::capture::{RequestRecord, ResponseRecord, decode_requests, decode_responses};
use frank_proto::{Command, DeviceStatus};

/// Which way bytes went, seen from `frank`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// `frank` read them: a request from the hub software.
    In,
    /// `frank` wrote them: a reply.
    Out,
}

/// One completed read or write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Io {
    /// Line number in the log (1-based) where the call completed.
    pub line: usize,
    /// The strace timestamp, as printed.
    pub time: String,
    pub fd: u32,
    /// The `-y`/`-yy` annotation after the descriptor, if any.
    pub annotation: Option<String>,
    pub dir: Dir,
    pub bytes: Vec<u8>,
    /// strace cut the data short (`-s` limit): bytes are missing.
    pub truncated: bool,
}

const SYSCALLS: [(&str, Dir); 8] = [
    ("read", Dir::In),
    ("recv", Dir::In),
    ("recvfrom", Dir::In),
    ("recvmsg", Dir::In),
    ("write", Dir::Out),
    ("send", Dir::Out),
    ("sendto", Dir::Out),
    ("sendmsg", Dir::Out),
];

/// Parses a whole log. Lines that aren't completed data calls (other
/// syscalls, signals, `strace:` messages, errors, `= 0`) are skipped.
pub fn parse_log(text: &str) -> Vec<Io> {
    let mut out = Vec::new();
    // Unfinished calls by pid: (syscall name, text after the opening paren).
    let mut pending: HashMap<String, (String, String)> = HashMap::new();
    for (i, raw) in text.lines().enumerate() {
        let (pid, rest) = split_pid(raw);
        // Without -t/-tt there is no timestamp; keep going without one.
        let (time, rest) = split_time(rest).unwrap_or(("", rest));
        let (name, args) = if let Some(r) = rest.strip_prefix("<... ") {
            let Some((name, after)) = r.split_once(" resumed>") else {
                continue;
            };
            let Some((pname, head)) = pending.remove(pid) else {
                continue;
            };
            if pname != name {
                continue;
            }
            (pname, format!("{head}{after}"))
        } else {
            let Some(open) = rest.find('(') else { continue };
            let name = &rest[..open];
            if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                continue;
            }
            let args = &rest[open + 1..];
            if let Some(head) = args.strip_suffix("<unfinished ...>") {
                pending.insert(pid.to_owned(), (name.to_owned(), head.to_owned()));
                continue;
            }
            (name.to_owned(), args.to_owned())
        };
        let Some(&(_, dir)) = SYSCALLS.iter().find(|(n, _)| *n == name) else {
            continue;
        };
        if let Some(io) = parse_call(&name, dir, &args, i + 1, time) {
            out.push(io);
        }
    }
    out
}

/// Strips a leading `[pid N] `. Returns the pid text ("" without one).
fn split_pid(line: &str) -> (&str, &str) {
    let t = line.trim_start();
    if let Some(r) = t.strip_prefix("[pid")
        && let Some((pid, rest)) = r.split_once(']')
    {
        return (pid.trim(), rest.trim_start());
    }
    ("", t)
}

/// Splits off a `-tt` (`HH:MM:SS.micro`), `-ttt` (epoch) or `-t` timestamp.
fn split_time(s: &str) -> Option<(&str, &str)> {
    let (time, rest) = s.split_once(' ')?;
    let ok = !time.is_empty()
        && time.as_bytes()[0].is_ascii_digit()
        && time
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b':' || b == b'.');
    ok.then_some((time, rest.trim_start()))
}

fn parse_call(name: &str, dir: Dir, args: &str, line: usize, time: &str) -> Option<Io> {
    // Descriptor, with an optional `<...>` annotation.
    let digits = args.bytes().take_while(u8::is_ascii_digit).count();
    let fd: u32 = args[..digits].parse().ok()?;
    let mut rest = &args[digits..];
    let mut annotation = None;
    if let Some(r) = rest.strip_prefix('<') {
        let end = annotation_end(r)?;
        annotation = Some(r[..end].to_owned());
        rest = &r[end + 1..];
    }
    // Return value: the text after the last `) = `.
    let ret_at = rest.rfind(") = ")?;
    let ret_text = rest[ret_at + 4..].split_whitespace().next()?;
    let ret: usize = ret_text.parse().ok()?;
    if ret == 0 {
        return None;
    }
    let body = &rest[..ret_at];
    let mut bytes = Vec::new();
    let mut truncated = false;
    if name.ends_with("msg") {
        let mut s = body;
        while let Some(i) = s.find("iov_base=\"") {
            let (b, used, cut) = unquote(&s[i + 9..])?;
            bytes.extend(b);
            truncated |= cut;
            s = &s[i + 9 + used..];
        }
    } else {
        let q = body.find('"')?;
        let (b, _, cut) = unquote(&body[q..])?;
        bytes = b;
        truncated = cut;
    }
    if bytes.len() > ret {
        // A write shows its whole buffer; only `ret` bytes went out.
        bytes.truncate(ret);
    } else if bytes.len() < ret {
        truncated = true;
    }
    Some(Io {
        line,
        time: time.to_owned(),
        fd,
        annotation,
        dir,
        bytes,
        truncated,
    })
}

/// Index of the `>` closing an annotation, allowing quoted text, `[...]` and
/// nested angle brackets inside it.
fn annotation_end(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if quoted {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => quoted = false,
                _ => {}
            }
            continue;
        }
        // `->` inside `[...]` (socket peers) is not a closing bracket.
        match c {
            '"' => quoted = true,
            '<' | '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '>' if depth == 0 => return Some(i),
            '>' if !s[..i].ends_with('-') => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Decodes a C-style quoted string starting at `s[0] == '"'`. Returns the
/// bytes, how many chars of `s` were used, and whether strace marked it as
/// cut short with a trailing `...`.
fn unquote(s: &str) -> Option<(Vec<u8>, usize, bool)> {
    let b = s.as_bytes();
    if b.first() != Some(&b'"') {
        return None;
    }
    let mut out = Vec::new();
    let mut i = 1;
    while i < b.len() {
        match b[i] {
            b'"' => {
                let cut = s[i + 1..].starts_with("...");
                return Some((out, i + 1, cut));
            }
            b'\\' => {
                let c = *b.get(i + 1)?;
                i += 2;
                match c {
                    b'x' => {
                        let hex = s.get(i..i + 2)?;
                        out.push(u8::from_str_radix(hex, 16).ok()?);
                        i += 2;
                    }
                    b'0'..=b'7' => {
                        let mut v = u32::from(c - b'0');
                        let mut n = 1;
                        while n < 3 && b.get(i).is_some_and(|d| (b'0'..=b'7').contains(d)) {
                            v = v * 8 + u32::from(b[i] - b'0');
                            i += 1;
                            n += 1;
                        }
                        out.push(u8::try_from(v).ok()?);
                    }
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'v' => out.push(0x0b),
                    b'f' => out.push(0x0c),
                    b'a' => out.push(0x07),
                    b'b' => out.push(0x08),
                    other => out.push(other),
                }
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    None
}

/// The traffic of one descriptor, split by direction.
#[derive(Debug, Default)]
pub struct FdTraffic {
    pub annotation: Option<String>,
    pub reads: Vec<Io>,
    pub writes: Vec<Io>,
}

impl FdTraffic {
    fn stream(ios: &[Io]) -> Vec<u8> {
        ios.iter().flat_map(|io| io.bytes.iter().copied()).collect()
    }

    /// How many complete frames read on this descriptor parse as requests.
    pub fn request_score(&self) -> usize {
        decode_requests(&Self::stream(&self.reads))
            .records
            .iter()
            .filter(|r| r.request.is_ok())
            .count()
    }

    pub fn names_dac_sock(&self) -> bool {
        self.annotation
            .as_deref()
            .is_some_and(|a| a.contains("dac.sock"))
    }
}

pub fn by_fd(ios: Vec<Io>) -> BTreeMap<u32, FdTraffic> {
    let mut map: BTreeMap<u32, FdTraffic> = BTreeMap::new();
    for io in ios {
        let t = map.entry(io.fd).or_default();
        if t.annotation.is_none() {
            t.annotation.clone_from(&io.annotation);
        }
        match io.dir {
            Dir::In => t.reads.push(io),
            Dir::Out => t.writes.push(io),
        }
    }
    map
}

/// Picks the `dac.sock` descriptor: one annotated with `dac.sock`, otherwise
/// the one with the most reads that decode as requests (at least one).
pub fn pick_fd(map: &BTreeMap<u32, FdTraffic>) -> Option<u32> {
    if let Some((fd, _)) = map.iter().find(|(_, t)| t.names_dac_sock()) {
        return Some(*fd);
    }
    map.iter()
        .map(|(fd, t)| (t.request_score(), *fd))
        .filter(|(score, _)| *score > 0)
        .max()
        .map(|(_, fd)| fd)
}

/// For each frame (by end offset in the concatenated stream), the call that
/// delivered its last byte.
fn locate(ios: &[Io], end_offset: u64) -> Option<&Io> {
    let mut pos = 0u64;
    for io in ios {
        pos += io.bytes.len() as u64;
        if end_offset <= pos {
            return Some(io);
        }
    }
    ios.last()
}

enum Event<'a> {
    Request(&'a RequestRecord, &'a Io),
    Response(&'a ResponseRecord, &'a Io),
}

impl Event<'_> {
    fn key(&self) -> usize {
        match self {
            Event::Request(_, io) | Event::Response(_, io) => io.line,
        }
    }
}

/// Prints the conversation on one descriptor, requests and replies in the
/// order they completed.
pub fn render(t: &FdTraffic, fd: u32) -> String {
    let reqs = decode_requests(&FdTraffic::stream(&t.reads));
    let resps = decode_responses(&FdTraffic::stream(&t.writes));
    let mut events: Vec<Event> = Vec::new();
    for r in &reqs.records {
        if let Some(io) = locate(&t.reads, r.offset + r.body.len() as u64 + 2) {
            events.push(Event::Request(r, io));
        }
    }
    for r in &resps.records {
        if let Some(io) = locate(&t.writes, r.offset + r.response.as_bytes().len() as u64 + 2) {
            events.push(Event::Response(r, io));
        }
    }
    // Stable: a request and reply completing on the same line keep their order.
    events.sort_by_key(Event::key);

    let mut s = String::new();
    let _ = writeln!(
        s,
        "fd {fd}{}: {} requests, {} replies",
        t.annotation
            .as_deref()
            .map(|a| format!(" <{a}>"))
            .unwrap_or_default(),
        reqs.records.len(),
        resps.records.len()
    );
    if t.reads.iter().chain(&t.writes).any(|io| io.truncated) {
        let _ = writeln!(
            s,
            "warning: strace cut some data short (-s limit); frames after that point may be wrong"
        );
    }
    let mut last_request: Option<Command> = None;
    for e in &events {
        match e {
            Event::Request(r, io) => {
                let text = match (&r.request, r.command()) {
                    (Ok(_), Some(Ok(c))) => {
                        let t = c.to_string();
                        last_request = Some(c);
                        t
                    }
                    (Ok(req), Some(Err(err))) => {
                        last_request = None;
                        format!(
                            "#{} {} (argument not understood: {err})",
                            req.number,
                            escape(req.arg.as_deref().unwrap_or_default())
                        )
                    }
                    (Err(err), _) => {
                        last_request = None;
                        format!("?? {} ({err})", escape(&r.body))
                    }
                    (Ok(_), None) => unreachable!("command() is Some for a parsed request"),
                };
                let _ = writeln!(s, "{} -> {text}", io.time);
            }
            Event::Response(r, io) => {
                let body = r.response.as_bytes();
                if matches!(last_request, Some(Command::DeviceStatus)) {
                    let _ = writeln!(s, "{} <- status: {}", io.time, status_line(body));
                    for l in body.split(|&b| b == b'\n') {
                        let _ = writeln!(s, "{:w$}      {}", "", escape(l), w = io.time.len());
                    }
                } else {
                    let _ = writeln!(s, "{} <- {}", io.time, escape(body));
                }
                last_request = None;
            }
        }
    }
    if let Some(tr) = &reqs.trailing {
        let _ = writeln!(s, "unfinished request at the end: {}", escape(&tr.bytes));
    }
    if let Some(tr) = &resps.trailing {
        let _ = writeln!(s, "unfinished reply at the end: {}", escape(&tr.bytes));
    }
    if reqs.records.len() != resps.records.len() {
        let _ = writeln!(
            s,
            "note: {} requests but {} replies; the recording may start or end mid-exchange",
            reqs.records.len(),
            resps.records.len()
        );
    }
    s
}

fn status_line(body: &[u8]) -> String {
    match DeviceStatus::parse(body) {
        Ok(st) => {
            let side = |name: &str, s: &frank_proto::SideStatus| {
                format!(
                    "{name} {} level {}->{} ({} s left)",
                    match s.is_on() {
                        Some(true) => "on",
                        Some(false) => "off",
                        None => "?",
                    },
                    s.current_level.map_or("?".into(), |v| v.to_string()),
                    s.target_level.map_or("?".into(), |v| v.to_string()),
                    s.seconds_remaining.map_or("?".into(), |v| v.to_string()),
                )
            };
            format!(
                "{}; {}; priming {}",
                side("L", &st.left),
                side("R", &st.right),
                st.priming.map_or("?".into(), |p| p.to_string())
            )
        }
        Err(e) => format!("does not parse as DEVICE_STATUS: {e}"),
    }
}

/// Printable ASCII as is, everything else escaped.
pub fn escape(b: &[u8]) -> String {
    let mut s = String::new();
    for &c in b {
        match c {
            b'\n' => s.push_str("\\n"),
            b'\\' => s.push_str("\\\\"),
            0x20..=0x7e => s.push(c as char),
            _ => {
                let _ = write!(s, "\\x{c:02x}");
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unquote_escapes() {
        let (b, used, cut) = unquote(r#""\x31\x0a\n\t\\\"\0\177ab"..., 5"#).unwrap();
        assert_eq!(b, b"1\n\n\t\\\"\0\x7fab");
        assert!(cut);
        assert_eq!(&r#""\x31\x0a\n\t\\\"\0\177ab"..., 5"#[used..], "..., 5");
        assert!(unquote("\"abc").is_none());
    }

    #[test]
    fn annotations() {
        let ios = parse_log(
            "10:00:00.000001 read(7<UNIX-STREAM:[123->124,\"/persistent/deviceinfo/dac.sock\"]>, \"\\x31\\x34\\x0a\\x0a\", 4096) = 4\n",
        );
        assert_eq!(ios.len(), 1);
        assert_eq!(ios[0].fd, 7);
        assert!(ios[0].annotation.as_deref().unwrap().contains("dac.sock"));
        assert_eq!(ios[0].bytes, b"14\n\n");
    }

    #[test]
    fn skips_errors_and_noise() {
        let ios = parse_log(
            "strace: Process 812 attached\n\
             10:00:00.000001 read(7, 0xffff, 4096) = -1 EAGAIN (Resource temporarily unavailable)\n\
             10:00:00.000002 read(7, \"\", 4096) = 0\n\
             --- SIGCHLD {si_signo=SIGCHLD} ---\n\
             10:00:00.000003 ioctl(3, TCGETS, 0x1) = 0\n\
             +++ exited with 0 +++\n",
        );
        assert!(ios.is_empty());
    }
}
