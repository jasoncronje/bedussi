//! Admin routes for the app's settings (PRD 5.16): the hub's recent log
//! lines with how `frank` stands, and a restart of the hub program.
//!
//! A restart only restarts `bedussi-hub.service`. `frank` keeps running and
//! keeps the bed at its last setting until the hub is back (PRD 5.10); the
//! bed is never switched off.

use std::io;
use std::process::Command;
use std::sync::OnceLock;

/// Reads the last `n` journal lines of the hub service. In tests: a fake.
pub type Journal = fn(usize) -> io::Result<Vec<String>>;
/// Restarts the hub service a moment after the reply goes out. In tests: a fake.
pub type Restart = fn() -> io::Result<()>;

pub const DEFAULT_LINES: usize = 200;
pub const MAX_LINES: usize = 2000;
/// How long the restart waits, so the API reply reaches the phone first.
pub const RESTART_DELAY_S: u64 = 2;

static STARTED_MS: OnceLock<u64> = OnceLock::new();

/// Notes when this process started serving, for the uptime the app shows.
pub fn mark_started(now_ms: u64) {
    let _ = STARTED_MS.set(now_ms);
}

#[must_use]
pub fn started_ms() -> Option<u64> {
    STARTED_MS.get().copied()
}

/// `?lines=` within 1 and [`MAX_LINES`]; [`DEFAULT_LINES`] when absent.
/// None for a value that is not a number.
#[must_use]
pub fn parse_lines(value: Option<&str>) -> Option<usize> {
    match value {
        None | Some("") => Some(DEFAULT_LINES),
        Some(v) => v.parse::<usize>().ok().map(|n| n.clamp(1, MAX_LINES)),
    }
}

/// The hub service's last `n` journal lines, oldest first, as
/// `journalctl -o short-iso` prints them.
pub fn journal(n: usize) -> io::Result<Vec<String>> {
    let out = Command::new("journalctl")
        .args(["-u", crate::update::SERVICE, "-n", &n.to_string(), "--no-pager", "-q", "-o", "short-iso"])
        .output()?;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(io::Error::other(if text.is_empty() { format!("journalctl exited with {}", out.status) } else { text }));
    }
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(str::to_owned).collect())
}

/// Restarts the hub service from a transient systemd unit, so the restart
/// outlives the process it stops. Waits [`RESTART_DELAY_S`] first.
pub fn spawn_restart() -> io::Result<()> {
    let unit = format!("bedussi-restart-{}", crate::now_ms());
    let script = format!("sleep {RESTART_DELAY_S}; systemctl restart {}", crate::update::SERVICE);
    let out = Command::new("systemd-run")
        .args(["--unit", &unit, "--collect", "--quiet", "/bin/sh", "-c", &script])
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn fake_journal(n: usize) -> io::Result<Vec<String>> {
        Ok((0..n.min(3)).map(|i| format!("2026-12-09T22:00:0{i}+0000 pod bedussi-hub[1]: line {i}")).collect())
    }

    pub fn no_restart() -> io::Result<()> {
        Ok(())
    }

    #[test]
    fn lines_are_clamped() {
        assert_eq!(parse_lines(None), Some(DEFAULT_LINES));
        assert_eq!(parse_lines(Some("")), Some(DEFAULT_LINES));
        assert_eq!(parse_lines(Some("50")), Some(50));
        assert_eq!(parse_lines(Some("0")), Some(1));
        assert_eq!(parse_lines(Some("999999")), Some(MAX_LINES));
        assert_eq!(parse_lines(Some("-3")), None);
        assert_eq!(parse_lines(Some("ten")), None);
    }
}
