//! The only `unsafe` in the crate: ptrace and waitpid.

use std::io;
use std::ptr;

const PTRACE_SYSCALL: libc::c_uint = 24;
const PTRACE_SEIZE: libc::c_uint = 0x4206;
const PTRACE_INTERRUPT: libc::c_uint = 0x4207;
const PTRACE_LISTEN: libc::c_uint = 0x4208;
const PTRACE_GET_SYSCALL_INFO: libc::c_uint = 0x420e;

const O_TRACESYSGOOD: usize = 1;
const O_TRACECLONE: usize = 1 << 3;

/// `status >> 16` of a PTRACE_INTERRUPT or group stop.
pub const EVENT_STOP: i32 = 128;

const OP_ENTRY: u8 = 1;
const OP_EXIT: u8 = 2;

pub enum Info {
    Entry { nr: u64, args: [u64; 6] },
    Exit { rval: i64, is_error: bool },
    Other,
}

fn check(r: libc::c_long) -> io::Result<libc::c_long> {
    if r == -1 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

fn ptrace(req: libc::c_uint, tid: i32, addr: usize, data: usize) -> io::Result<libc::c_long> {
    // SAFETY: none of the requests used here write to our memory except
    // GET_SYSCALL_INFO, which is given a buffer of the size it is told.
    check(unsafe { libc::ptrace(req as _, tid, addr as *mut libc::c_void, data as *mut libc::c_void) })
}

/// Attaches without stopping the thread. No EXITKILL: if we die, it carries on.
pub fn seize(tid: i32) -> io::Result<()> {
    ptrace(PTRACE_SEIZE, tid, 0, O_TRACESYSGOOD | O_TRACECLONE).map(drop)
}

pub fn interrupt(tid: i32) -> io::Result<()> {
    ptrace(PTRACE_INTERRUPT, tid, 0, 0).map(drop)
}

pub fn listen(tid: i32) -> io::Result<()> {
    ptrace(PTRACE_LISTEN, tid, 0, 0).map(drop)
}

/// Resumes to the next syscall stop, delivering `sig` (0: none).
pub fn syscall(tid: i32, sig: i32) -> io::Result<()> {
    ptrace(PTRACE_SYSCALL, tid, 0, sig as usize).map(drop)
}

/// Blocks until a traced thread changes state.
pub fn wait_any() -> io::Result<(i32, i32)> {
    let mut st = 0;
    loop {
        // SAFETY: st is a valid int for waitpid to write.
        let r = unsafe { libc::waitpid(-1, ptr::addr_of_mut!(st), libc::__WALL) };
        if r >= 0 {
            return Ok((r, st));
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// struct ptrace_syscall_info (linux/ptrace.h), read as bytes.
pub fn syscall_info(tid: i32) -> io::Result<Option<Info>> {
    let mut buf = [0u8; 96];
    let r = match ptrace(PTRACE_GET_SYSCALL_INFO, tid, buf.len(), buf.as_mut_ptr() as usize) {
        Ok(r) => r,
        Err(e) if e.raw_os_error() == Some(libc::ESRCH) => return Ok(None),
        Err(e) => return Err(e),
    };
    let u = |o: usize| u64::from_le_bytes(buf[o..o + 8].try_into().unwrap_or_default());
    Ok(Some(match buf[0] {
        OP_ENTRY if r >= 80 => Info::Entry { nr: u(24), args: [u(32), u(40), u(48), u(56), u(64), u(72)] },
        OP_EXIT if r >= 33 => Info::Exit { rval: u(24) as i64, is_error: buf[32] != 0 },
        _ => Info::Other,
    }))
}
