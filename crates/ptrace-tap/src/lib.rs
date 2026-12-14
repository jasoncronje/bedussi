//! Watches the reads and writes another process makes on chosen files, the
//! way `strace -e read,write` does, without changing them. Bedussi uses it to
//! record what `frank` sends to and gets from the two STM32s over their serial
//! ports (ttyS1, ttyS2), the protocol an ESP32 replacement board must speak.
//!
//! How it stays out of the way:
//!
//! - It only reads: registers through `PTRACE_GET_SYSCALL_INFO`, memory
//!   through `/proc/<pid>/mem`. It never writes the tracee's memory or
//!   registers and never skips, changes or adds a syscall.
//! - `PTRACE_O_EXITKILL` is not set: if this process dies or is killed, the
//!   kernel detaches every thread and the tracee carries on untraced.
//! - Signals meant for the tracee are passed on unchanged; job-control stops
//!   are kept with `PTRACE_LISTEN`.
//!
//! The cost is a stop at every syscall of every traced thread (attaching can't
//! install a seccomp filter in someone else's process). [`Stats`] reports the
//! rate so the caller can decide it is too much.
//!
//! Linux only. Elsewhere [`run`] returns `Unsupported`, so code that uses the
//! crate still builds and tests on a Mac.

use std::io;
use std::time::Duration;

/// What happened on a watched file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Bytes the tracee read (`read`, `readv`, `pread64`).
    Read,
    /// Bytes the tracee wrote (`write`, `writev`, `pwrite64`).
    Write,
    /// An `ioctl`: `data` is the request (u32 LE), the argument (u64 LE),
    /// then for the termios setters the struct it points to (36 bytes, or 44
    /// for termios2), and for I2C_RDWR its messages (`addr u16, flags u16,
    /// len u16`, then the bytes of each write).
    Ioctl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The thread that made the call.
    pub tid: i32,
    pub op: Op,
    /// The file, as `/proc/<pid>/fd/<n>` points to it (`/dev/ttyS1`).
    pub path: String,
    pub data: Vec<u8>,
}

/// Counts, for the caller's guard and its log.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Syscall stops since the last report.
    pub stops: u64,
    /// Events delivered since the last report.
    pub events: u64,
    /// Threads traced now.
    pub threads: usize,
    /// How long the report covers.
    pub over: Duration,
}

/// What the caller says after a [`Stats`] report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Go,
    /// Detach from every thread and return.
    Stop,
}

/// Traces every thread of `pid` until it exits, or `on_stats` says stop.
/// `watch` picks the files by their path; `on_event` gets each read, write
/// and ioctl on them; `on_stats` is called at the first stop after each
/// `every` (never while the tracee is quiet: waiting is blocking, so a
/// caller that wants a hard stop kills this process instead).
/// Returns why it ended.
#[cfg(target_os = "linux")]
pub fn run(
    pid: i32,
    watch: impl Fn(&str) -> bool,
    on_event: impl FnMut(Event),
    on_stats: impl FnMut(Stats) -> Verdict,
    every: Duration,
) -> io::Result<String> {
    linux::run(pid, &watch, on_event, on_stats, every)
}

#[cfg(not(target_os = "linux"))]
pub fn run(
    _pid: i32,
    _watch: impl Fn(&str) -> bool,
    _on_event: impl FnMut(Event),
    _on_stats: impl FnMut(Stats) -> Verdict,
    _every: Duration,
) -> io::Result<String> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "ptrace-tap runs on Linux only"))
}

/// The bytes an ioctl's argument holds worth keeping, by request: the termios
/// setters (TCSETS, TCSETSW, TCSETSF: 36 bytes; their termios2 forms: 44).
pub fn ioctl_arg_len(req: u64) -> usize {
    match req & 0xffff_ffff {
        0x5402..=0x5404 => 36,
        r if (r & 0xffff) >= 0x542b && (r & 0xffff) <= 0x542d && (r >> 16) & 0x3fff == 44 => 44,
        _ => 0,
    }
}

#[cfg(target_os = "linux")]
mod sys;

#[cfg(target_os = "linux")]
mod linux {
    use super::{Event, Op, Stats, Verdict, ioctl_arg_len, sys};
    use std::collections::{HashMap, HashSet};
    use std::fs::{self, File};
    use std::io;
    use std::os::unix::fs::FileExt;
    use std::time::{Duration, Instant};

    // asm-generic syscall numbers (aarch64).
    const DUP: u64 = 23;
    const DUP3: u64 = 24;
    const FCNTL: u64 = 25;
    const IOCTL: u64 = 29;
    const OPENAT: u64 = 56;
    const CLOSE: u64 = 57;
    const READ: u64 = 63;
    const WRITE: u64 = 64;
    const READV: u64 = 65;
    const WRITEV: u64 = 66;
    const PREAD64: u64 = 67;
    const PWRITE64: u64 = 68;

    /// I2C_RDWR: a list of I2C messages (linux/i2c-dev.h).
    const I2C_RDWR: u64 = 0x0707;

    /// Most bytes kept from one call (a UART read is far smaller).
    const MAX_CALL: usize = 1 << 16;

    struct Pending {
        nr: u64,
        args: [u64; 6],
        path: String,
    }

    pub fn run(
        pid: i32,
        watch: &dyn Fn(&str) -> bool,
        mut on_event: impl FnMut(Event),
        mut on_stats: impl FnMut(Stats) -> Verdict,
        every: Duration,
    ) -> io::Result<String> {
        let mem = File::open(format!("/proc/{pid}/mem"))?;
        let mut threads: HashSet<i32> = HashSet::new();
        // Attach to every thread; repeat until a pass finds no new one (a
        // thread started meanwhile is caught by TRACECLONE or the next pass).
        loop {
            let mut new = 0;
            for tid in tasks(pid)? {
                if threads.contains(&tid) {
                    continue;
                }
                match sys::seize(tid) {
                    Ok(()) => {
                        sys::interrupt(tid)?;
                        threads.insert(tid);
                        new += 1;
                    }
                    // Gone between listing and attaching.
                    Err(e) if e.raw_os_error() == Some(libc::ESRCH) => {}
                    Err(e) => {
                        if threads.is_empty() {
                            return Err(e);
                        }
                        return Ok(format!("attaching thread {tid}: {e}"));
                    }
                }
            }
            if new == 0 {
                break;
            }
        }

        let mut fds: HashMap<u64, Option<String>> = HashMap::new();
        let mut pending: HashMap<i32, Pending> = HashMap::new();
        let mut fd_change: HashSet<i32> = HashSet::new();
        let mut stats = Stats::default();
        let mut since = Instant::now();

        loop {
            if since.elapsed() >= every {
                stats.threads = threads.len();
                stats.over = since.elapsed();
                if on_stats(stats) == Verdict::Stop {
                    return Ok("stopped by caller".into());
                }
                stats = Stats::default();
                since = Instant::now();
            }
            // Blocks: a tracee waits in its stop until we see it, so never poll.
            let (tid, st) = match sys::wait_any() {
                Ok(x) => x,
                Err(e) if e.raw_os_error() == Some(libc::ECHILD) => return Ok(format!("{pid} has no threads left")),
                Err(e) => return Err(e),
            };
            if libc::WIFEXITED(st) || libc::WIFSIGNALED(st) {
                threads.remove(&tid);
                pending.remove(&tid);
                fd_change.remove(&tid);
                if tid == pid || threads.is_empty() {
                    return Ok(format!("{pid} exited"));
                }
                continue;
            }
            if !libc::WIFSTOPPED(st) {
                continue;
            }
            threads.insert(tid); // a new thread can stop before its clone event
            let sig = libc::WSTOPSIG(st);
            let event = (st >> 16) & 0xff;
            let resume = if sig == libc::SIGTRAP | 0x80 {
                stats.stops += 1;
                if let Some(info) = sys::syscall_info(tid)? {
                    on_syscall(pid, tid, info, &mem, watch, &mut fds, &mut pending, &mut fd_change, &mut |e| {
                        stats.events += 1;
                        on_event(e);
                    });
                }
                sys::syscall(tid, 0)
            } else if event == sys::EVENT_STOP {
                match sig {
                    // A job-control stop: stay stopped, as untraced.
                    libc::SIGSTOP | libc::SIGTSTP | libc::SIGTTIN | libc::SIGTTOU => sys::listen(tid),
                    _ => sys::syscall(tid, 0),
                }
            } else if event != 0 {
                // clone, exec and the like: carry on.
                sys::syscall(tid, 0)
            } else {
                // A signal for the tracee: deliver it unchanged.
                sys::syscall(tid, sig)
            };
            if let Err(e) = resume
                && e.raw_os_error() != Some(libc::ESRCH)
            {
                return Err(e);
            }
        }
    }

    fn tasks(pid: i32) -> io::Result<Vec<i32>> {
        let mut v = Vec::new();
        for e in fs::read_dir(format!("/proc/{pid}/task"))? {
            if let Some(t) = e?.file_name().to_str().and_then(|s| s.parse().ok()) {
                v.push(t);
            }
        }
        Ok(v)
    }

    fn fd_path(pid: i32, fd: u64, fds: &mut HashMap<u64, Option<String>>) -> Option<String> {
        fds.entry(fd)
            .or_insert_with(|| fs::read_link(format!("/proc/{pid}/fd/{fd}")).ok().map(|p| p.to_string_lossy().into_owned()))
            .clone()
    }

    fn read_mem(mem: &File, addr: u64, len: usize) -> Vec<u8> {
        let mut buf = vec![0; len.min(MAX_CALL)];
        let mut got = 0;
        while got < buf.len() {
            match mem.read_at(&mut buf[got..], addr + got as u64) {
                Ok(0) | Err(_) => break,
                Ok(n) => got += n,
            }
        }
        buf.truncate(got);
        buf
    }

    /// The messages of an I2C_RDWR call: per message `addr u16, flags u16,
    /// len u16` (LE), then for writes (flags bit 0 clear) the bytes sent.
    fn read_i2c_msgs(mem: &File, arg: u64) -> Vec<u8> {
        let head = read_mem(mem, arg, 12);
        if head.len() < 12 {
            return Vec::new();
        }
        let msgs = u64::from_le_bytes(head[..8].try_into().unwrap_or_default());
        let n = u32::from_le_bytes(head[8..12].try_into().unwrap_or_default()).min(42) as usize;
        let mut out = Vec::new();
        for m in read_mem(mem, msgs, n * 16).chunks_exact(16) {
            out.extend(&m[..6]);
            let flags = u16::from_le_bytes([m[2], m[3]]);
            let len = u16::from_le_bytes([m[4], m[5]]) as usize;
            if flags & 1 == 0 {
                out.extend(read_mem(mem, u64::from_le_bytes(m[8..16].try_into().unwrap_or_default()), len));
            }
        }
        out
    }

    /// The first `total` bytes of the buffers an iovec array points to.
    fn read_iov(mem: &File, iov: u64, count: u64, mut total: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let raw = read_mem(mem, iov, (count.min(1024) as usize) * 16);
        for c in raw.chunks_exact(16) {
            if total == 0 {
                break;
            }
            let base = u64::from_le_bytes(c[..8].try_into().unwrap_or_default());
            let len = u64::from_le_bytes(c[8..].try_into().unwrap_or_default()) as usize;
            let take = len.min(total);
            out.extend(read_mem(mem, base, take));
            total -= take;
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn on_syscall(
        pid: i32,
        tid: i32,
        info: sys::Info,
        mem: &File,
        watch: &dyn Fn(&str) -> bool,
        fds: &mut HashMap<u64, Option<String>>,
        pending: &mut HashMap<i32, Pending>,
        fd_change: &mut HashSet<i32>,
        emit: &mut dyn FnMut(Event),
    ) {
        match info {
            sys::Info::Entry { nr, args } => {
                // The fd table may change: look paths up again from now on.
                if matches!(nr, CLOSE | DUP | DUP3 | FCNTL | OPENAT) {
                    fds.clear();
                    fd_change.insert(tid);
                    return;
                }
                if !matches!(nr, READ | WRITE | READV | WRITEV | PREAD64 | PWRITE64 | IOCTL) {
                    return;
                }
                let Some(path) = fd_path(pid, args[0], fds) else { return };
                if !watch(&path) {
                    return;
                }
                if nr == IOCTL {
                    // Recorded at entry: the argument is what frank asks for.
                    let mut data = (args[1] as u32).to_le_bytes().to_vec();
                    data.extend(args[2].to_le_bytes());
                    data.extend(read_mem(mem, args[2], ioctl_arg_len(args[1])));
                    if args[1] & 0xffff_ffff == I2C_RDWR {
                        data.extend(read_i2c_msgs(mem, args[2]));
                    }
                    emit(Event { tid, op: Op::Ioctl, path, data });
                    return;
                }
                pending.insert(tid, Pending { nr, args, path });
            }
            sys::Info::Exit { rval, is_error } => {
                if fd_change.remove(&tid) {
                    fds.clear();
                }
                let Some(p) = pending.remove(&tid) else { return };
                if is_error || rval <= 0 {
                    return;
                }
                let n = rval as usize;
                let (op, data) = match p.nr {
                    READ | PREAD64 => (Op::Read, read_mem(mem, p.args[1], n)),
                    WRITE | PWRITE64 => (Op::Write, read_mem(mem, p.args[1], n)),
                    READV => (Op::Read, read_iov(mem, p.args[1], p.args[2], n)),
                    WRITEV => (Op::Write, read_iov(mem, p.args[1], p.args[2], n)),
                    _ => return,
                };
                emit(Event { tid, op, path: p.path, data });
            }
            sys::Info::Other => {}
        }
    }
}
