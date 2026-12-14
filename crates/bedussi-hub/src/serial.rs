//! The serial tap: records what `frank` sends to and gets from the two STM32s
//! (ttyS1 thermal at 38,400 baud, ttyS2 sensor at 921,600), so the protocol
//! can be rebuilt on an ESP32 replacement board (docs/notes/serial-tap.md).
//!
//! Off unless `<dir>/serial-tap` names ports, any of `ttyS1 ttyS2` and the
//! I2C buses `i2c-0` … `i2c-3` (frank opens those only now and then).
//! The hub checks the file every few seconds. When on, it runs
//! `bedussi-hub serial-tap <frank pid> <ports>` as a child process, which
//! ptrace-attaches to frank (crate `ptrace-tap`: read-only, and frank carries
//! on untraced if the child dies). The child prints one line per call; the
//! hub keeps them in a feed like the raw one and serves it at
//! `GET /v1/serial` (same wire format as `/v1/raw`, raw.rs), which the data
//! logger stores. Nothing is written to the hub's eMMC.
//!
//! Subjects: `serial.<port>.r` (bytes frank read), `serial.<port>.w` (bytes
//! frank wrote), `serial.<port>.ioctl` (request u32 LE, argument u64 LE, then the termios it
//! set), and `serial.tap` (ASCII notes: started, stopped, why).

use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::raw::Feed;

/// How long the feed keeps records, and how many payload bytes: ttyS2 alone
/// runs at up to ~92 KB/s, so with it on the window is shorter than 10 min.
pub const KEEP_MS: u64 = 10 * 60 * 1000;
pub const KEEP_BYTES: usize = 48 << 20;

/// The child gives up when frank's syscall stops pass this rate (per second),
/// so tracing never turns into a load frank notices.
const MAX_STOPS_PER_S: u64 = 20_000;

const CONFIG: &str = "serial-tap";
const PORTS: &[&str] = &["ttyS1", "ttyS2", "i2c-0", "i2c-1", "i2c-2", "i2c-3"];

/// The ports `<dir>/serial-tap` asks for, known names only, in order.
pub fn wanted(dir: &Path) -> Vec<String> {
    let text = fs::read_to_string(dir.join(CONFIG)).unwrap_or_default();
    PORTS.iter().filter(|p| text.split_whitespace().any(|w| w == **p)).map(|p| (*p).to_owned()).collect()
}

fn pids() -> io::Result<impl Iterator<Item = i32>> {
    Ok(fs::read_dir("/proc")?.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()))
}

fn named(pid: i32, comm: &str) -> bool {
    fs::read_to_string(format!("/proc/{pid}/comm")).is_ok_and(|name| name.trim_end_matches('\n') == comm)
}

fn wait_for_new(comm: &str) -> io::Result<i32> {
    // Skip old processes cheaply. Recheck new PIDs until exec sets their comm.
    let existing: HashSet<_> = pids()?.collect();
    eprintln!("bedussi-hub: serial-tap: waiting for new {comm}");
    loop {
        if let Some(pid) = pids()?.find(|pid| !existing.contains(pid) && named(*pid, comm)) {
            eprintln!("bedussi-hub: serial-tap: found {comm} pid={pid} at {}", crate::now_ms());
            return Ok(pid);
        }
        thread::sleep(Duration::from_millis(1));
    }
}

/// A record line from the child: `<unix ms> <subject> <hex>`.
pub fn parse_line(line: &str) -> Option<(u64, &str, Vec<u8>)> {
    let mut it = line.splitn(3, ' ');
    let ms = it.next()?.parse().ok()?;
    let subject = it.next()?;
    let hex = it.next().unwrap_or("");
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect::<Option<_>>()?;
    Some((ms, subject, bytes))
}

pub fn subject(path: &str, op: &ptrace_tap::Op) -> String {
    let port = path.rsplit('/').next().unwrap_or(path);
    let op = match op {
        ptrace_tap::Op::Read => "r",
        ptrace_tap::Op::Write => "w",
        ptrace_tap::Op::Ioctl => "ioctl",
    };
    format!("serial.{port}.{op}")
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// `bedussi-hub serial-tap <pid> <port>...` or `serial-tap --wait <comm> <port>...`. Ends when frank
/// exits, the hub goes away (stdout closes) or the stop rate is too high.
pub fn tap_main(args: &[String]) -> i32 {
    let usage = || {
        eprintln!("usage: bedussi-hub serial-tap (<pid> | --wait <comm>) <port>...");
        2
    };
    let (pid, ports) = match args {
        [flag, comm, ports @ ..] if flag == "--wait" && (1..=15).contains(&comm.len()) && !ports.is_empty() => {
            match wait_for_new(comm) {
                Ok(pid) => (pid, ports),
                Err(e) => {
                    eprintln!("bedussi-hub: serial-tap: {e}");
                    return 1;
                }
            }
        }
        [pid, ports @ ..] if !ports.is_empty() => {
            let Ok(pid) = pid.parse::<i32>() else { return usage() };
            (pid, ports)
        }
        _ => return usage(),
    };
    let ports: Vec<String> = ports.iter().map(|p| format!("/dev/{p}")).collect();
    let out = io::stdout();
    let mut out = io::LineWriter::new(out.lock());
    let broken = std::cell::Cell::new(false);
    let started = Instant::now();
    let r = ptrace_tap::run(
        pid,
        |path| ports.iter().any(|p| p == path),
        |e| {
            if broken.get() {
                return;
            }
            let line = format!("{} {} {}\n", crate::now_ms(), subject(&e.path, &e.op), hex(&e.data));
            broken.set(out.write_all(line.as_bytes()).is_err());
        },
        |s| {
            let secs = s.over.as_secs_f64().max(0.001);
            let rate = (s.stops as f64 / secs) as u64;
            if started.elapsed() < Duration::from_secs(70) || rate > MAX_STOPS_PER_S / 2 {
                eprintln!(
                    "bedussi-hub: serial-tap: {} threads, {rate} stops/s, {} events in {:.0} s",
                    s.threads, s.events, secs
                );
            }
            if broken.get() || rate > MAX_STOPS_PER_S {
                if !broken.get() {
                    eprintln!("bedussi-hub: serial-tap: {rate} stops/s is over {MAX_STOPS_PER_S}; detaching");
                }
                ptrace_tap::Verdict::Stop
            } else {
                ptrace_tap::Verdict::Go
            }
        },
        Duration::from_secs(10),
    );
    match r {
        Ok(why) => {
            eprintln!("bedussi-hub: serial-tap: ended: {why}");
            0
        }
        Err(e) => {
            eprintln!("bedussi-hub: serial-tap: {e}");
            1
        }
    }
}

fn note(feed: &Feed, text: &str) {
    eprintln!("bedussi-hub: serial tap: {text}");
    feed.push("serial.tap", text.as_bytes(), crate::now_ms());
}

/// Starts and stops the child as `<dir>/serial-tap` says, for the life of the hub.
pub fn spawn(dir: PathBuf, feed: Arc<Feed>) {
    thread::spawn(move || {
        let mut child: Option<(Child, Vec<String>)> = None;
        let mut retry_at = Instant::now();
        loop {
            let want = wanted(&dir);
            if let Some((c, ports)) = &mut child {
                let exited = c.try_wait().ok().flatten();
                if want != *ports || exited.is_some() {
                    let _ = c.kill(); // the kernel detaches it from frank
                    let _ = c.wait();
                    note(&feed, &format!("stopped ({})", exited.map_or("ports changed".into(), |s| s.to_string())));
                    child = None;
                    if exited.is_some() {
                        retry_at = Instant::now() + Duration::from_secs(60);
                    }
                }
            }
            if child.is_none() && !want.is_empty() && Instant::now() >= retry_at {
                match start(&want, &feed) {
                    Ok(c) => child = Some((c, want)),
                    Err(e) => {
                        note(&feed, &format!("not started: {e}"));
                        retry_at = Instant::now() + Duration::from_secs(60);
                    }
                }
            }
            thread::sleep(Duration::from_secs(5));
        }
    });
}

fn start(ports: &[String], feed: &Arc<Feed>) -> io::Result<Child> {
    let pid = pids()?.find(|pid| named(*pid, "frankenfirmware"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "frank is not running"))?;
    let mut child = Command::new(std::env::current_exe()?)
        .arg("serial-tap")
        .arg(pid.to_string())
        .args(ports)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| io::Error::other("no stdout"))?;
    note(feed, &format!("started pid={pid} ports={}", ports.join(",")));
    let feed = feed.clone();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Some((ms, subject, data)) = parse_line(&line) {
                feed.push(subject, &data, ms);
            }
        }
    });
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ports_asked_for() {
        let dir = std::env::temp_dir().join(format!("bedussi-serial-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(wanted(&dir).is_empty());
        fs::write(dir.join(CONFIG), "ttyS2\nttyS1 ttyS9 /dev/sda\n").unwrap();
        assert_eq!(wanted(&dir), ["ttyS1", "ttyS2"]);
        fs::write(dir.join(CONFIG), "").unwrap();
        assert!(wanted(&dir).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lines_round_trip() {
        let s = subject("/dev/ttyS1", &ptrace_tap::Op::Write);
        assert_eq!(s, "serial.ttyS1.w");
        let line = format!("1700000000000 {s} {}", hex(&[0x00, 0xab, 0xff]));
        assert_eq!(parse_line(&line), Some((1_700_000_000_000, "serial.ttyS1.w", vec![0x00, 0xab, 0xff])));
        assert_eq!(parse_line("5 serial.ttyS1.r "), Some((5, "serial.ttyS1.r", vec![])));
        assert_eq!(parse_line("5 serial.ttyS1.r abc"), None);
        assert_eq!(parse_line("x serial.ttyS1.r ab"), None);
        assert_eq!(subject("/dev/ttyS2", &ptrace_tap::Op::Ioctl), "serial.ttyS2.ioctl");
    }

    #[test]
    fn termios_setters_keep_their_struct() {
        assert_eq!(ptrace_tap::ioctl_arg_len(0x5402), 36);
        assert_eq!(ptrace_tap::ioctl_arg_len(0x5404), 36);
        assert_eq!(ptrace_tap::ioctl_arg_len(0x402c_542b), 44); // TCSETS2
        assert_eq!(ptrace_tap::ioctl_arg_len(0x5401), 0); // TCGETS
        assert_eq!(ptrace_tap::ioctl_arg_len(0x541b), 0); // FIONREAD
    }
}
