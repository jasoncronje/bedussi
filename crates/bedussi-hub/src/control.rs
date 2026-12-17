//! Control mode: the hub serves `dac.sock` in place of Eight Sleep's `dac`
//! and drives `frank` with free-sleep's numbered commands.
//!
//! One thread owns the socket. It polls `DEVICE_STATUS` once a second and
//! runs commands sent from the API over a channel. If `frank` drops, it waits
//! for the next connection; `frank` keeps the bed as it was meanwhile
//! (`captures/2026-12-08/cutover/FINDINGS.md`).

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use frank_proto::{AlarmPayload, Command, FrankConnection, Level, Settings, Side, VibrationPattern};
use serde::{Deserialize, Serialize};

use crate::api::Shared;
use crate::schedule::{BasePreset, Buzz, DailyPrime, Effect, Profile, TapEffect};
use crate::taps::{Gesture, TapAction};

pub const DAC_SOCKET: &str = "/persistent/deviceinfo/dac.sock";

/// How long a side stays on after `setPower on`. frank needs a duration; this
/// is long enough not to switch anyone off overnight. Schedules will set it.
pub const MANUAL_ON_SECONDS: u32 = 12 * 60 * 60;

const POLL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Zone {
    Left,
    Right,
    Both,
}

impl Zone {
    /// The zone of one side.
    #[must_use]
    pub fn of(side: Side) -> Zone {
        match side {
            Side::Left => Zone::Left,
            Side::Right => Zone::Right,
        }
    }

    #[must_use]
    pub fn sides(self) -> &'static [Side] {
        match self {
            Zone::Left => &[Side::Left],
            Zone::Right => &[Side::Right],
            Zone::Both => &Side::BOTH,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ProfileConflict {
    pub id: String,
    pub revision: String,
}

/// A command the API accepts, as JSON `{"type": ..., ...}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Cmd {
    #[serde(rename_all = "camelCase")]
    SetLevel { zone: Zone, level: i32 },
    #[serde(rename_all = "camelCase")]
    SetPower { zone: Zone, is_on: bool },
    Prime,
    /// Stops ringing alarms. With `alarmId`, only that alarm (and its
    /// snooze); without, every alarm on both sides and every snooze.
    #[serde(rename_all = "camelCase")]
    StopAlarm {
        #[serde(default)]
        alarm_id: Option<String>,
    },
    /// Stops a ringing alarm and rings it again after `minutes` (1 to 30).
    #[serde(rename_all = "camelCase")]
    SnoozeAlarm {
        alarm_id: String,
        #[serde(default = "nine")]
        minutes: i32,
    },
    /// Rings an alarm's vibration and sound on `zone` for a few seconds.
    PreviewAlarm {
        zone: Zone,
        #[serde(flatten)]
        preview: crate::schedule::Preview,
    },
    /// The hub light, 0 to 100.
    SetLedBrightness { level: i32 },
    /// Moves the Base, in the Eight Sleep app's units (head 0-45, feet 0-20).
    MoveBase { head: f64, feet: f64 },
    /// Speaker volume, 0 to 100.
    SetVolume { volume: i32 },
    /// Plays a soundscape until stopped, or for `minutes` (sleep timer).
    PlaySound {
        id: String,
        #[serde(default)]
        minutes: Option<i32>,
    },
    StopSound,
    /// Experimental: lists and plays Endel's soundscapes.
    SetEndel { enabled: bool },
    /// Runs the zone at the coldest level for a while, then hands back to the night.
    #[serde(rename_all = "camelCase")]
    CoolFast { zone: Zone, minutes: i32 },
    /// Adds a profile, or replaces the one with the same id.
    SaveProfile { profile: Box<Profile> },
    /// Pause the confirmed owners and activate this profile in one write.
    ClaimProfile { profile: Box<Profile>, conflicts: Vec<ProfileConflict> },
    DeleteProfile { id: String },
    /// Adds a Base preset, or replaces the one with the same id.
    SavePreset { preset: Box<BasePreset> },
    DeletePreset { id: String },
    #[serde(rename_all = "camelCase")]
    StartNap { profile_id: String, minutes: i32 },
    #[serde(rename_all = "camelCase")]
    CancelNap { profile_id: String },
    /// What a tap gesture does on a side (`both` sets both). No `action`
    /// (or null) clears it.
    #[serde(rename_all = "camelCase")]
    SetTapAction {
        zone: Zone,
        gesture: Gesture,
        #[serde(default)]
        action: Option<TapAction>,
    },
    /// The bed's IANA time zone, for schedules.
    #[serde(rename_all = "camelCase")]
    SetTimeZone { time_zone: String },
    /// Primes once a day at `time` (`{"minutes": ...}` after local midnight).
    SetDailyPrime(DailyPrime),
    /// Night start: `shadow` logs only, `on` starts the night early.
    SetNightStart { mode: crate::schedule::night_start::Mode },
    /// Any other `type`: known to the app, not built on the hub yet.
    #[serde(other)]
    Unsupported,
}

fn nine() -> i32 {
    9
}

/// frank commands to run in order, and where to send the outcome.
pub struct Request {
    pub cmds: Vec<Command>,
    pub reply: Sender<Result<(), String>>,
}

/// frank commands for what the schedule wants: the level first, then how
/// long the side runs (0 is off).
#[must_use]
pub fn effect_commands(effects: &[Effect], min_level: i32, max_level: i32) -> Vec<Command> {
    let mut out = Vec::new();
    for e in effects {
        if let Some(level) = e.level {
            out.push(Command::TempLevel { side: e.side, level: Level::clamped(level.clamp(min_level, max_level)) });
        }
        out.push(Command::TempDuration { side: e.side, seconds: e.seconds });
    }
    out
}

/// frank commands that start alarm vibrations.
#[must_use]
pub fn buzz_commands(buzzes: &[Buzz]) -> Vec<Command> {
    buzzes
        .iter()
        .map(|b| Command::Alarm {
            side: b.side,
            payload: AlarmPayload::new(
                i64::from(b.intensity.clamp(1, 100)),
                i64::from(b.seconds),
                VibrationPattern::parse(&b.pattern),
                b.at_ms.div_euclid(1000),
            ),
        })
        .collect()
}

/// frank commands for a tap's effect.
#[must_use]
pub fn tap_commands(effect: TapEffect) -> Vec<Command> {
    match effect {
        TapEffect::StopAlarm => vec![Command::AlarmClear],
        TapEffect::SetBoth { level, seconds } => {
            let mut commands = Vec::new();
            for (side, duration) in Side::BOTH.into_iter().zip(seconds) {
                commands.push(Command::TempLevel { side, level: Level::clamped(level) });
                if let Some(seconds) = duration {
                    commands.push(Command::TempDuration { side, seconds });
                }
            }
            commands
        }
        TapEffect::SetLevelFor { side, level, seconds } => vec![
            Command::TempLevel { side, level: Level::clamped(level) },
            Command::TempDuration { side, seconds },
        ],
        TapEffect::SetLevel { side, level } => vec![Command::TempLevel { side, level: Level::clamped(level) }],
    }
}

/// frank's settings command with the light changed. The rest of the map is
/// sent back as frank last reported it.
#[must_use]
pub fn led_command(current: &Settings, level: i32) -> Command {
    let mut settings = current.clone();
    settings.led_brightness = Some(i64::from(level.clamp(0, 100)));
    Command::SetSettings(settings)
}

/// Where the last light level set through the hub is kept. frank forgets it
/// at a reboot and comes back at 100.
fn led_file(dir: &Path) -> PathBuf {
    dir.join("led-brightness")
}

/// Remembers a light level the hub set, to put it back after a reboot.
pub fn save_led(dir: &Path, level: i32) -> io::Result<()> {
    crate::files::write_atomic(&led_file(dir), level.clamp(0, 100).to_string().as_bytes())
}

/// The light level the hub last set, if any.
#[must_use]
pub fn saved_led(dir: &Path) -> Option<i32> {
    fs::read_to_string(led_file(dir)).ok()?.trim().parse().ok()
}

/// The command that puts the saved light level back, when frank reports a
/// different one.
#[must_use]
pub fn restore_led(saved: Option<i32>, reported: &Settings) -> Option<Command> {
    let level = saved?.clamp(0, 100);
    (reported.led_brightness != Some(i64::from(level))).then(|| led_command(reported, level))
}

/// The frank commands for a direct API command, after the hub's hard limits.
/// Schedule commands have none.
pub fn frank_commands(cmd: &Cmd, min_level: i32, max_level: i32) -> Result<Vec<Command>, String> {
    Ok(match *cmd {
        Cmd::SetLevel { zone, level } => {
            let level = Level::clamped(level.clamp(min_level, max_level));
            zone.sides()
                .iter()
                .map(|&side| Command::TempLevel { side, level })
                .collect()
        }
        Cmd::SetPower { zone, is_on } => {
            let seconds = if is_on { MANUAL_ON_SECONDS } else { 0 };
            zone.sides()
                .iter()
                .map(|&side| Command::TempDuration { side, seconds })
                .collect()
        }
        Cmd::Prime => vec![Command::Prime],
        Cmd::StopAlarm { alarm_id: None } => vec![Command::AlarmClear],
        Cmd::Unsupported => return Err("not supported by the hub yet".into()),
        _ => Vec::new(),
    })
}

/// Starts the control thread. Returns the channel the API sends commands on.
/// `dir` is the state directory, for the saved light level.
pub fn spawn(socket: PathBuf, shared: Arc<Shared>, dir: PathBuf) -> Sender<Request> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || run(&socket, &shared, &dir, &rx));
    tx
}

fn run(socket: &Path, shared: &Shared, dir: &Path, rx: &Receiver<Request>) {
    loop {
        let listener = match bind(socket) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("bedussi-hub: cannot serve {}: {e}", socket.display());
                refuse_for(rx, Duration::from_secs(5), "cannot serve dac.sock");
                continue;
            }
        };
        eprintln!("bedussi-hub: serving {}, waiting for frank", socket.display());
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    eprintln!("bedussi-hub: frank connected");
                    let err = session(stream, shared, dir, rx);
                    shared.update(|s| s.set_frank_connected(false));
                    eprintln!("bedussi-hub: frank disconnected: {err}");
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    refuse_for(rx, Duration::from_millis(200), "frank is not connected");
                }
                Err(e) => {
                    eprintln!("bedussi-hub: accept on dac.sock: {e}");
                    break;
                }
            }
            if !socket.exists() {
                eprintln!("bedussi-hub: {} was removed; serving it again", socket.display());
                break;
            }
        }
    }
}

fn bind(socket: &Path) -> io::Result<UnixListener> {
    match fs::remove_file(socket) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let l = UnixListener::bind(socket)?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o755))?;
    l.set_nonblocking(true)?;
    Ok(l)
}

/// Answers every command that arrives within `wait` with an error.
fn refuse_for(rx: &Receiver<Request>, wait: Duration, why: &str) {
    let until = Instant::now() + wait;
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(r) => {
                let _ = r.reply.send(Err(why.into()));
            }
            Err(_) => break,
        }
    }
}

fn session(stream: UnixStream, shared: &Shared, dir: &Path, rx: &Receiver<Request>) -> io::Error {
    if let Err(e) = stream
        .set_nonblocking(false)
        .and_then(|()| stream.set_read_timeout(Some(Duration::from_secs(5))))
        .and_then(|()| stream.set_write_timeout(Some(Duration::from_secs(5))))
    {
        return e;
    }
    let mut conn = FrankConnection::new(stream);
    // Once per connection, after frank first reports its settings: a
    // rebooted frank is back at full light.
    let mut led_checked = false;
    loop {
        let settings = match poll(&mut conn, shared) {
            Ok(s) => s,
            Err(e) => return e,
        };
        if let (false, Some(reported)) = (led_checked, settings) {
            led_checked = true;
            if let Some(cmd) = restore_led(saved_led(dir), &reported) {
                eprintln!("bedussi-hub: frank reports light {:?}; putting back the saved level", reported.led_brightness);
                if let Err(e) = run_commands(&mut conn, &[cmd]) {
                    eprintln!("bedussi-hub: putting back the light level: {e}");
                    if e.starts_with("frank:") {
                        return io::Error::other("lost frank while setting the light");
                    }
                }
            }
        }
        // Wait for a command until the next poll is due. After a command,
        // poll at once so the app sees the change.
        match rx.recv_timeout(POLL) {
            Ok(req) => {
                let result = run_commands(&mut conn, &req.cmds);
                let io_failed = matches!(&result, Err(e) if e.starts_with("frank:"));
                let _ = req.reply.send(result);
                if io_failed {
                    return io::Error::other("lost frank while sending a command");
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return io::Error::other("hub is shutting down");
            }
        }
    }
}

fn run_commands(conn: &mut FrankConnection<UnixStream>, cmds: &[Command]) -> Result<(), String> {
    for c in cmds {
        let reply = conn.send(c).map_err(|e| format!("frank: {e}"))?;
        let body = String::from_utf8_lossy(reply.as_bytes());
        let req = c.to_request();
        eprintln!(
            "bedussi-hub: sent {} {} -> {body:?}",
            req.number,
            req.arg_lossy().unwrap_or_default()
        );
        if body.trim() != "0" {
            return Err(format!("frank answered {body:?} to {}", c.number()));
        }
    }
    Ok(())
}

/// Reads frank's status into the shared state. Returns the settings it
/// reported, if any.
fn poll(conn: &mut FrankConnection<UnixStream>, shared: &Shared) -> io::Result<Option<Settings>> {
    match conn.device_status() {
        Ok(status) => {
            shared.update(|s| s.apply_status(&status, crate::now_ms()));
            Ok(status.settings)
        }
        Err(frank_proto::ClientError::Io(e)) => Err(e),
        Err(e) => {
            eprintln!("bedussi-hub: unreadable status from frank: {e}");
            Ok(None)
        }
    }
}

/// Other programs that serve `dac.sock`: Eight Sleep's `dac`, and
/// free-sleep, which unlinks the socket and listens again every time it
/// starts (docs/proposals/free-sleep-migration.md, C2).
pub const OTHER_CONTROLLERS: [(&str, &str); 2] =
    [("dac.service", "Eight Sleep's dac.service"), ("free-sleep.service", "free-sleep")];

/// The first other `dac.sock` server that is running, by name. Control mode
/// refuses to start then, so two programs never fight over `dac.sock`.
#[must_use]
pub fn other_controller_active() -> Option<&'static str> {
    OTHER_CONTROLLERS.iter().find(|(unit, _)| unit_active(unit)).map(|(_, name)| *name)
}

fn unit_active(unit: &str) -> bool {
    std::process::Command::new("systemctl")
        .args(["is-active", "--quiet", unit])
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(json: &str) -> Cmd {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn reads_the_apps_alarm_commands() {
        assert_eq!(cmd(r#"{"type":"stopAlarm"}"#), Cmd::StopAlarm { alarm_id: None });
        assert_eq!(cmd(r#"{"type":"stopAlarm","alarmId":"W1"}"#), Cmd::StopAlarm { alarm_id: Some("W1".into()) });
        assert_eq!(cmd(r#"{"type":"snoozeAlarm","alarmId":"W1"}"#), Cmd::SnoozeAlarm { alarm_id: "W1".into(), minutes: 9 });
        let Cmd::PreviewAlarm { zone, preview } =
            cmd(r#"{"type":"previewAlarm","zone":"left","vibrationIntensity":70,"vibrationPattern":"double","soundID":"chimes"}"#)
        else {
            panic!("not a preview");
        };
        assert_eq!(zone, Zone::Left);
        assert_eq!((preview.vibrates, preview.vibration_intensity, preview.seconds), (true, 70, 10));
        assert_eq!((preview.vibration_pattern.as_str(), preview.sound_id.as_deref()), ("double", Some("chimes")));
        // One alarm's stop goes through the schedule, not straight to frank.
        assert_eq!(frank_commands(&cmd(r#"{"type":"stopAlarm","alarmId":"W1"}"#), -100, 100).unwrap(), vec![]);
    }

    #[test]
    fn the_light_keeps_the_other_settings() {
        let current = Settings { version: Some(1), gain_left: Some(400), gain_right: Some(410), led_brightness: Some(60), ..Settings::default() };
        let Command::SetSettings(sent) = led_command(&current, 150) else { panic!() };
        assert_eq!(sent, Settings { led_brightness: Some(100), ..current });
    }

    #[test]
    fn the_saved_light_level_comes_back() {
        let dir = crate::files::test_dir("led");
        assert_eq!(saved_led(&dir), None);
        let rebooted = Settings { version: Some(1), gain_left: Some(400), led_brightness: Some(100), ..Settings::default() };
        // Never set through the hub: frank's level stands.
        assert_eq!(restore_led(saved_led(&dir), &rebooted), None);
        save_led(&dir, 10).unwrap();
        assert_eq!(saved_led(&dir), Some(10));
        let Some(Command::SetSettings(sent)) = restore_led(saved_led(&dir), &rebooted) else { panic!() };
        assert_eq!(sent, Settings { led_brightness: Some(10), ..rebooted.clone() });
        // Already there: nothing to send.
        assert_eq!(restore_led(Some(10), &Settings { led_brightness: Some(10), ..rebooted }), None);
        save_led(&dir, 250).unwrap();
        assert_eq!(saved_led(&dir), Some(100));
    }

    #[test]
    fn a_buzz_is_the_frame_that_vibrated_the_pod() {
        // Sent by hand on 2026-12-09; the left side vibrated.
        let buzz = Buzz { side: Side::Left, intensity: 50, pattern: "double".into(), seconds: 10, at_ms: 1_796_822_923_000 };
        let frame = buzz_commands(&[buzz])[0].to_request().encode().unwrap();
        assert_eq!(
            String::from_utf8(frame).unwrap(),
            "5\na462706c18326264750a62706966646f75626c656274741a6b19578b\n\n"
        );
        assert_eq!(frank_commands(&cmd(r#"{"type":"stopAlarm"}"#), -100, 100).unwrap(), vec![Command::AlarmClear]);
    }

    #[test]
    fn parses_api_commands() {
        assert_eq!(
            cmd(r#"{"type":"setLevel","zone":"left","level":-20}"#),
            Cmd::SetLevel { zone: Zone::Left, level: -20 }
        );
        assert_eq!(
            cmd(r#"{"type":"setPower","zone":"both","isOn":true}"#),
            Cmd::SetPower { zone: Zone::Both, is_on: true }
        );
        assert_eq!(cmd(r#"{"type":"prime"}"#), Cmd::Prime);
        assert_eq!(
            cmd(r#"{"type":"setTapAction","zone":"right","gesture":"triple","action":{"type":"cooler","steps":2}}"#),
            Cmd::SetTapAction { zone: Zone::Right, gesture: Gesture::Triple, action: Some(TapAction::Cooler { steps: 2 }) }
        );
        assert_eq!(
            cmd(r#"{"type":"setTapAction","zone":"left","gesture":"double"}"#),
            Cmd::SetTapAction { zone: Zone::Left, gesture: Gesture::Double, action: None }
        );
        assert!(serde_json::from_str::<Cmd>(r#"{"type":"setTapAction","zone":"left","gesture":"single"}"#).is_err());
        assert_eq!(
            cmd(r#"{"type":"setDailyPrime","enabled":true,"time":{"minutes":840}}"#),
            Cmd::SetDailyPrime(DailyPrime { enabled: true, time: crate::schedule::TimeOfDay { minutes: 840 } })
        );
        assert!(serde_json::from_str::<Cmd>(r#"{"type":"setDailyPrime","enabled":true}"#).is_err());
        assert_eq!(cmd(r#"{"type":"dance"}"#), Cmd::Unsupported);
        assert_eq!(
            cmd(r#"{"type":"playSound","id":"ocean","minutes":30}"#),
            Cmd::PlaySound { id: "ocean".into(), minutes: Some(30) }
        );
        assert_eq!(cmd(r#"{"type":"playSound","id":"ocean"}"#), Cmd::PlaySound { id: "ocean".into(), minutes: None });
        assert_eq!(cmd(r#"{"type":"setVolume","volume":40}"#), Cmd::SetVolume { volume: 40 });
        assert_eq!(cmd(r#"{"type":"stopSound"}"#), Cmd::StopSound);
        assert_eq!(cmd(r#"{"type":"setEndel","enabled":true}"#), Cmd::SetEndel { enabled: true });
        assert_eq!(cmd(r#"{"type":"moveBase","head":10,"feet":0}"#), Cmd::MoveBase { head: 10.0, feet: 0.0 });
        assert!(serde_json::from_str::<Cmd>(r#"{"type":"setLevel","zone":"middle","level":1}"#).is_err());
        assert!(serde_json::from_str::<Cmd>(r#"{"zone":"left"}"#).is_err());
    }

    fn wire(cmd: &Cmd, min: i32, max: i32) -> Vec<String> {
        frank_commands(cmd, min, max)
            .unwrap()
            .iter()
            .map(|c| String::from_utf8(c.to_request().encode().unwrap()).unwrap())
            .collect()
    }

    #[test]
    fn maps_to_frank_frames_within_limits() {
        assert_eq!(wire(&Cmd::SetLevel { zone: Zone::Left, level: -20 }, -100, 100), ["11\n-20\n\n"]);
        assert_eq!(
            wire(&Cmd::SetLevel { zone: Zone::Both, level: 90 }, -100, 50),
            ["11\n50\n\n", "12\n50\n\n"]
        );
        assert_eq!(wire(&Cmd::SetLevel { zone: Zone::Right, level: -500 }, -100, 100), ["12\n-100\n\n"]);
        assert_eq!(wire(&Cmd::SetPower { zone: Zone::Right, is_on: false }, -100, 100), ["10\n0\n\n"]);
        assert_eq!(wire(&Cmd::SetPower { zone: Zone::Left, is_on: true }, -100, 100), ["9\n43200\n\n"]);
        assert_eq!(wire(&Cmd::Prime, -100, 100), ["13\nempty\n\n"]);
        assert!(frank_commands(&Cmd::Unsupported, -100, 100).is_err());
        let frames = |e| tap_commands(e).iter().map(|c| String::from_utf8(c.to_request().encode().unwrap()).unwrap()).collect::<Vec<_>>();
        assert_eq!(frames(TapEffect::SetLevel { side: Side::Right, level: -30 }), ["12\n-30\n\n"]);
        assert_eq!(frames(TapEffect::StopAlarm), ["16\nempty\n\n"]);
    }
}
