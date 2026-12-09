//! The adjustable Base, through BlueZ on the hub (docs/PROTOCOLS.md §3).
//!
//! Eight Sleep's Capybara keeps the Bluetooth link to the Base and has
//! notifications switched on. The hub writes moves to the same characteristic
//! through BlueZ's D-Bus API (`busctl`) and reads the Base's position reports
//! from D-Bus signals (`dbus-monitor`). Both tools ship on the Pod, so this
//! needs no D-Bus library.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base_proto::{Axis, DEFAULT_SPEED, FRAME_LEN, Frame, Position};

use crate::api::Shared;

/// The highest the Eight Sleep app goes, in its own units (degrees).
pub const MAX_HEAD: f64 = 45.0;
pub const MAX_FEET: f64 = 20.0;

/// App value → raw motor target, from the app's own moves (2026-12-08/09).
/// Head is not linear.
const HEAD: &[(f64, f64)] = &[(0.0, 0.0), (10.0, 277.0), (20.0, 533.0), (30.0, 920.0), (40.0, 1393.0), (45.0, 1608.0)];
const FEET: &[(f64, f64)] = &[(0.0, 0.0), (10.0, 350.0), (20.0, 740.0)];

/// The Base's control characteristic.
const UUID: &str = "0000ffe1-0000-1000-8000-00805f9b34fb";
/// Gap between frames of one move; the app leaves about a second.
const GAP: Duration = Duration::from_millis(300);
/// No report for this long: the Base is gone. Capybara polls every 10 s.
const SILENT: Duration = Duration::from_secs(35);

fn table(axis: Axis) -> &'static [(f64, f64)] {
    match axis {
        Axis::Head => HEAD,
        Axis::Feet => FEET,
    }
}

/// Piecewise-linear lookup, clamped to the table's ends. `from` and `to`
/// pick the columns, so the same table maps both ways.
fn lookup(points: &[(f64, f64)], x: f64, from: fn(&(f64, f64)) -> f64, to: fn(&(f64, f64)) -> f64) -> f64 {
    let first = &points[0];
    let last = &points[points.len() - 1];
    if x <= from(first) {
        return to(first);
    }
    for pair in points.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if x <= from(b) {
            return to(a) + (x - from(a)) / (from(b) - from(a)) * (to(b) - to(a));
        }
    }
    to(last)
}

/// The raw motor target for an angle in the app's units.
#[must_use]
pub fn raw(axis: Axis, degrees: f64) -> u16 {
    let v = lookup(table(axis), degrees, |p| p.0, |p| p.1).round();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let v = v.clamp(0.0, f64::from(u16::MAX)) as u16;
    v
}

/// The angle in the app's units for a raw motor position, to 0.1.
#[must_use]
pub fn degrees(axis: Axis, raw: u16) -> f64 {
    (lookup(table(axis), f64::from(raw), |p| p.1, |p| p.0) * 10.0).round() / 10.0
}

/// The frames for one move, as the Eight Sleep app sends them.
#[must_use]
pub fn move_frames(head: u16, feet: u16) -> [Frame; 5] {
    [
        Frame::prepare(Axis::Head),
        Frame::keepalive(),
        Frame::move_to(Axis::Feet, feet, DEFAULT_SPEED),
        Frame::keepalive(),
        Frame::move_to(Axis::Head, head, DEFAULT_SPEED),
    ]
}

/// Reads `dbus-monitor` output: the 20-byte values the Base notifies on
/// `path`, as they arrive.
pub struct MonitorParser {
    path: String,
    in_signal: bool,
    bytes: Option<Vec<u8>>,
}

impl MonitorParser {
    #[must_use]
    pub fn new(path: &str) -> Self {
        MonitorParser { path: path.to_owned(), in_signal: false, bytes: None }
    }

    /// Feeds one line; returns a frame when one is complete.
    pub fn feed(&mut self, line: &str) -> Option<Frame> {
        let t = line.trim();
        if t.starts_with("signal ") {
            self.in_signal = t.contains(&format!("path={};", self.path));
            self.bytes = None;
            return None;
        }
        if !self.in_signal {
            return None;
        }
        if t.ends_with("array of bytes [") {
            self.bytes = Some(Vec::new());
            return None;
        }
        let bytes = self.bytes.as_mut()?;
        if t == "]" {
            let done = self.bytes.take()?;
            return (done.len() == FRAME_LEN).then(|| Frame::decode(&done).ok()).flatten();
        }
        for word in t.split_whitespace() {
            match u8::from_str_radix(word, 16) {
                Ok(b) => bytes.push(b),
                Err(_) => {
                    self.bytes = None;
                    return None;
                }
            }
        }
        None
    }
}

/// The position in a report from the Base. The hub's own polls (`22 a0`)
/// never arrive as notifications, so every `22` here is the Base's.
#[must_use]
pub fn report(frame: &Frame) -> Option<Position> {
    frame.as_position()
}

pub struct Base {
    path: Mutex<Option<String>>,
}

impl Default for Base {
    fn default() -> Self {
        Self::new()
    }
}

impl Base {
    #[must_use]
    pub fn new() -> Self {
        Base { path: Mutex::new(None) }
    }

    /// The BlueZ object path of the Base's control characteristic.
    fn path(&self) -> Result<String, String> {
        let mut cached = self.path.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(p) = cached.as_ref() {
            return Ok(p.clone());
        }
        let found = find_characteristic().ok_or("the Base is not connected")?;
        *cached = Some(found.clone());
        Ok(found)
    }

    fn forget(&self) {
        *self.path.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    /// Moves the Base to `head` and `feet`, in the app's units. Returns once
    /// the Base has the move; it takes a while to get there.
    ///
    /// # Errors
    /// The Base is not connected, or BlueZ refused a write.
    pub fn move_to(&self, head: f64, feet: f64) -> Result<(), String> {
        let path = self.path()?;
        let frames = move_frames(raw(Axis::Head, head), raw(Axis::Feet, feet));
        for (i, frame) in frames.iter().enumerate() {
            if i > 0 {
                thread::sleep(GAP);
            }
            if let Err(e) = write(&path, frame) {
                self.forget();
                return Err(e);
            }
        }
        Ok(())
    }
}

/// Writes one frame, waiting out a write of Capybara's ("In Progress").
fn write(path: &str, frame: &Frame) -> Result<(), String> {
    let bytes = frame.encode();
    let mut last = String::new();
    for _ in 0..5 {
        let mut cmd = Command::new("busctl");
        cmd.args(["call", "org.bluez", path, "org.bluez.GattCharacteristic1", "WriteValue", "aya{sv}"]);
        cmd.arg(FRAME_LEN.to_string());
        cmd.args(bytes.iter().map(u8::to_string));
        cmd.args(["1", "type", "s", "request"]);
        let out = cmd.output().map_err(|e| format!("busctl: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        last = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        if !last.contains("In Progress") {
            break;
        }
        thread::sleep(GAP);
    }
    Err(format!("the Base refused a move: {last}"))
}

fn busctl(args: &[&str]) -> Option<String> {
    let out = Command::new("busctl").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Looks for a connected device's characteristic with the Base's UUID.
fn find_characteristic() -> Option<String> {
    let tree = busctl(&["--list", "tree", "org.bluez"])?;
    tree.lines().map(str::trim).filter(|p| p.contains("/char") && !p.contains("/desc")).find_map(|p| {
        let uuid = busctl(&["get-property", "org.bluez", p, "org.bluez.GattCharacteristic1", "UUID"])?;
        uuid.contains(UUID).then(|| p.to_owned())
    })
}

/// Follows the Base's position reports into the hub state.
pub fn spawn_watch(shared: Arc<Shared>, base: Arc<Base>) {
    thread::spawn(move || {
        loop {
            match base.path() {
                Ok(path) => {
                    watch(&shared, &path);
                    base.forget();
                }
                Err(_) => shared.update(|s| s.set_base_connected(false)),
            }
            thread::sleep(Duration::from_secs(10));
        }
    });
}

/// Runs `dbus-monitor` until it ends or the Base goes quiet.
fn watch(shared: &Shared, path: &str) {
    let rule = format!(
        "type='signal',sender='org.bluez',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path='{path}'"
    );
    let child = Command::new("dbus-monitor")
        .args(["--system", &rule])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        eprintln!("bedussi-hub: cannot run dbus-monitor for the Base");
        return;
    };
    let Some(stdout) = child.stdout.take() else { return };
    let (tx, rx) = mpsc::channel();
    let path = path.to_owned();
    thread::spawn(move || {
        let mut parser = MonitorParser::new(&path);
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Some(p) = parser.feed(&line).as_ref().and_then(report)
                && tx.send(p).is_err()
            {
                break;
            }
        }
    });
    loop {
        match rx.recv_timeout(SILENT) {
            Ok(p) => shared.update(|s| s.set_base_position(&p)),
            Err(RecvTimeoutError::Timeout) => {
                shared.update(|s| s.set_base_connected(false));
                break;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_app_angles_both_ways() {
        assert_eq!(raw(Axis::Head, 10.0), 277);
        assert_eq!(raw(Axis::Head, 45.0), 1608);
        assert_eq!(raw(Axis::Head, 60.0), 1608);
        assert_eq!(raw(Axis::Head, -5.0), 0);
        assert_eq!(raw(Axis::Head, 25.0), 727);
        assert_eq!(raw(Axis::Feet, 20.0), 740);
        assert_eq!(degrees(Axis::Head, 277), 10.0);
        assert_eq!(degrees(Axis::Head, 920), 30.0);
        assert_eq!(degrees(Axis::Feet, 350), 10.0);
        assert_eq!(degrees(Axis::Feet, 2000), 20.0);
        for d in [0.0, 5.0, 12.5, 33.0, 45.0] {
            assert!((degrees(Axis::Head, raw(Axis::Head, d)) - d).abs() < 0.1);
        }
    }

    #[test]
    fn a_move_is_the_frames_that_moved_the_base() {
        let hex: Vec<String> = move_frames(277, 0)
            .iter()
            .map(|f| f.encode().iter().map(|b| format!("{b:02x}")).collect())
            .collect();
        assert_eq!(
            hex,
            [
                "ffffffff010023140f0600000000000000004904",
                "ffffffff01001914b0000000000000000000da04",
                "ffffffff01002114320500000000000000006904",
                "ffffffff01001914b0000000000000000000da04",
                "ffffffff01002114320615010000000000008004",
            ]
        );
    }

    #[test]
    fn reads_reports_from_dbus_monitor() {
        let path = "/org/bluez/hci0/dev_XX_XX_XX_XX_XX_XX/service0008/char0009";
        let out = format!(
            "signal time=1.5 sender=:1.8 -> destination=(null destination) serial=1 path={path}; interface=org.freedesktop.DBus.Properties; member=PropertiesChanged
   string \"org.bluez.GattCharacteristic1\"
   array [
      dict entry(
         string \"Value\"
         variant             array of bytes [
               ff ff ff ff 01 00 22 14 66 00 00 15 01 00 00 15 01 00
               c5 04
            ]
      )
   ]
signal time=1.6 sender=:1.8 -> destination=(null destination) serial=2 path=/org/bluez/hci0/other; interface=org.freedesktop.DBus.Properties; member=PropertiesChanged
         variant             array of bytes [
               ff ff ff ff 01 00 22 14 66 00 00 15 01 00 00 15 01 00 c5 04
            ]
"
        );
        let mut parser = MonitorParser::new(path);
        let frames: Vec<Frame> = out.lines().filter_map(|l| parser.feed(l)).collect();
        assert_eq!(frames.len(), 1);
        let p = report(&frames[0]).unwrap();
        assert_eq!((p.head, p.feet, p.flags), (277, 0, 0x66));
    }
}
