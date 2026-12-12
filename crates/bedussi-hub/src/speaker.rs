//! The Base's speaker, through PulseAudio on the hub (docs/PROTOCOLS.md §4).
//!
//! The speaker is the Base, a Bluetooth A2DP sink that PulseAudio already
//! holds. The hub generates the sound with `ffmpeg` (noise needs no files;
//! alarm tones are Ogg files built into the binary, written out next to
//! its data at start) and pipes raw PCM into `pacat`, its own PulseAudio stream named
//! "Bedussi". Volume is that stream's volume, 1:1 with the app's 0-100, as
//! Eight Sleep's player does it. Both tools ship on the Pod.
//!
//! The sleep timer is part of the ffmpeg command (`-t` plus a fade out), so
//! playback ends on time even if the hub is busy. What plays is saved, so a
//! restart picks it up again.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::api::Shared;
use crate::files;

const PULSE_SERVER: &str = "unix:/run/pulse/native";
const CLIENT_NAME: &str = "Bedussi";
const SINK_PREFIX: &str = "bluez_sink.";
const DEFAULT_VOLUME: i32 = 30;
/// Longest sleep timer, in minutes.
pub const MAX_MINUTES: i32 = 12 * 60;
const FADE_IN_S: u32 = 3;
const FADE_OUT_S: u32 = 10;
/// Where Endel's segments wait, a folder per play, next to speaker.json.
const SPOOL: &str = "endel-spool";

/// A built-in sound. `source` is an ffmpeg lavfi source and `filter` an
/// audio filter chain; each is about −20 dB mean, so one volume suits all.
/// An alarm tone has no `source` but an Ogg `file`, looped.
pub struct Sound {
    pub id: &'static str,
    pub name: &'static str,
    /// SF Symbol for the app.
    pub symbol: &'static str,
    source: &'static str,
    filter: &'static str,
    file: &'static [u8],
}

pub const SOUNDS: &[Sound] = &[
    Sound {
        id: "brown-noise",
        name: "Brown noise",
        symbol: "waveform",
        source: "anoisesrc=color=brown:amplitude=0.5",
        filter: "",
        file: &[],
    },
    Sound {
        id: "pink-noise",
        name: "Pink noise",
        symbol: "waveform",
        source: "anoisesrc=color=pink:amplitude=0.5",
        filter: "",
        file: &[],
    },
    Sound {
        id: "white-noise",
        name: "White noise",
        symbol: "waveform",
        source: "anoisesrc=color=white:amplitude=0.15",
        filter: "",
        file: &[],
    },
    Sound {
        id: "ocean",
        name: "Ocean",
        symbol: "water.waves",
        source: "anoisesrc=color=brown:amplitude=0.6",
        // Swells every 8 s.
        filter: "lowpass=f=1200,volume=0.35+0.65*pow(sin(PI*t/8)\\,2):eval=frame",
        file: &[],
    },
    Sound {
        id: CHIMES,
        name: "Chimes",
        symbol: "bell",
        // C6, E6, G6 every 4 s, each a sine with a 2.76x bell partial that
        // dies away. About −22 dB mean, peaks −6 dB.
        source: concat!(
            "aevalsrc=exprs=0.3*(",
            "gte(mod(t\\,4)\\,0)*exp(-3*mod(t\\,4))*(sin(2*PI*1046.5*t)+0.25*sin(2*PI*2888.3*t))",
            "+gte(mod(t\\,4)\\,0.35)*exp(-3*(mod(t\\,4)-0.35))*(sin(2*PI*1318.5*t)+0.25*sin(2*PI*3639.1*t))",
            "+gte(mod(t\\,4)\\,0.7)*exp(-3*(mod(t\\,4)-0.7))*(sin(2*PI*1568*t)+0.25*sin(2*PI*4327.7*t))",
            ")"
        ),
        filter: "",
        file: &[],
    },
];

/// Alarm tones from Android's Material alarm set (The Android Open Source
/// Project, Apache 2.0; sounds/alarms/NOTICE). Listed apart from the
/// soundscapes, as `speaker.alarmTones`: they wake, they don't lull. Each is
/// a recording a few seconds long, looped.
pub const ALARM_TONES: &[Sound] = &[
    tone("awaken", "Awaken", "sunrise", include_bytes!("../sounds/alarms/awaken.ogg")),
    tone("rise", "Rise", "arrow.up.right", include_bytes!("../sounds/alarms/rise.ogg")),
    tone("bounce", "Bounce", "circle.dotted", include_bytes!("../sounds/alarms/bounce.ogg")),
    tone("gallop", "Gallop", "hare", include_bytes!("../sounds/alarms/gallop.ogg")),
    tone("sway", "Sway", "wind", include_bytes!("../sounds/alarms/sway.ogg")),
    tone("platinum", "Platinum", "sparkles", include_bytes!("../sounds/alarms/platinum.ogg")),
];

const fn tone(id: &'static str, name: &'static str, symbol: &'static str, file: &'static [u8]) -> Sound {
    Sound { id, name, symbol, source: "", filter: "", file }
}

/// The sound an alarm plays when its `soundID` is not one of [`SOUNDS`] or
/// [`ALARM_TONES`], or its tone's file is missing.
pub const CHIMES: &str = "chimes";
/// An alarm's sound rises from silence to the speaker volume over this long.
const ALARM_FADE_IN_S: u32 = 30;
const PREVIEW_FADE_IN_S: u32 = 2;
const ALARM_FADE_OUT_S: u32 = 2;

#[must_use]
pub fn sound(id: &str) -> Option<&'static Sound> {
    SOUNDS.iter().chain(ALARM_TONES).find(|s| s.id == id)
}

/// Where a tone's file lives under `sounds` (the hub's `sounds` folder).
fn tone_path(sounds: &Path, sound: &Sound) -> PathBuf {
    sounds.join(format!("{}.ogg", sound.id))
}

/// Writes the alarm tones to `sounds`, each only when it is missing or
/// differs, so a new binary brings its own.
pub fn write_tones(sounds: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(sounds)?;
    for t in ALARM_TONES {
        let path = tone_path(sounds, t);
        if std::fs::read(&path).ok().as_deref() != Some(t.file) {
            files::write_atomic(&path, t.file)?;
        }
    }
    Ok(())
}

/// What the state shows about the speaker.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerState {
    /// The Base's audio sink is there. Null before the first check.
    pub connected: Option<bool>,
    /// 0 to 100.
    pub volume: i32,
    pub playing_id: Option<String>,
    /// When the sleep timer ends playback. Null plays until stopped.
    pub stops_at_ms: Option<u64>,
    pub soundscapes: Vec<SoundInfo>,
    /// Experimental: Endel's soundscapes are listed and play (`setEndel`).
    pub endel: bool,
    /// Sounds made for alarms only. `chimes`, a soundscape, suits alarms too.
    pub alarm_tones: Vec<SoundInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SoundInfo {
    pub id: String,
    pub name: String,
    pub symbol: String,
    /// A tone added from a phone, which can be renamed or deleted.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub custom: bool,
}

#[must_use]
pub fn soundscapes() -> Vec<SoundInfo> {
    infos(SOUNDS)
}

/// The soundscapes with Endel's after them.
#[must_use]
pub fn with_endel() -> Vec<SoundInfo> {
    let mut list = soundscapes();
    list.extend(crate::endel::MODES.iter().map(|m| SoundInfo {
        id: m.id.to_owned(),
        name: m.name.to_owned(),
        symbol: m.symbol.to_owned(),
        custom: false,
    }));
    list
}

#[must_use]
pub fn alarm_tones() -> Vec<SoundInfo> {
    infos(ALARM_TONES)
}

fn infos(list: &[Sound]) -> Vec<SoundInfo> {
    list.iter()
        .map(|s| SoundInfo {
            id: s.id.to_owned(),
            name: s.name.to_owned(),
            symbol: s.symbol.to_owned(),
            custom: false,
        })
        .collect()
}

/// What plays: a built-in sound, or a custom tone's file.
pub struct Track {
    pub id: String,
    pub name: String,
    /// lavfi source and filter, for a generated sound.
    lavfi: Option<(&'static str, &'static str)>,
    /// A recording, looped.
    file: Option<PathBuf>,
    /// An Endel sound bank, streamed into ffmpeg's stdin.
    endel: Option<&'static str>,
}

impl Track {
    /// `sounds` holds the alarm tones' files.
    #[must_use]
    pub fn of(sound: &Sound, sounds: &Path) -> Track {
        Track {
            id: sound.id.to_owned(),
            name: sound.name.to_owned(),
            lavfi: sound.file.is_empty().then_some((sound.source, sound.filter)),
            file: (!sound.file.is_empty()).then(|| tone_path(sounds, sound)),
            endel: None,
        }
    }

    fn endel(mode: &crate::endel::Mode) -> Track {
        Track { id: mode.id.to_owned(), name: mode.name.to_owned(), lavfi: None, file: None, endel: Some(mode.bank) }
    }

    fn custom(tone: &crate::tones::Tone, file: PathBuf) -> Track {
        Track { id: tone.id.clone(), name: tone.name.clone(), lavfi: None, file: Some(file), endel: None }
    }

    /// A recording whose file is missing cannot play.
    fn playable(&self) -> bool {
        self.file.as_ref().is_none_or(|f| f.exists())
    }
}

/// ffmpeg arguments: raw s16le stereo 44.1 kHz on stdout, faded in, and
/// for a timer, cut at `seconds` with a fade out.
#[must_use]
pub fn ffmpeg_args(track: &Track, seconds: Option<u32>) -> Vec<String> {
    stream_args(track, seconds, FADE_IN_S, FADE_OUT_S)
}

/// ffmpeg arguments for an alarm ringing `seconds` more: a slow rise from
/// silence, so it wakes rather than startles, and a short fade at the end.
/// A preview rises in a couple of seconds, so it is heard at once.
#[must_use]
pub fn alarm_args(track: &Track, seconds: u32, preview: bool) -> Vec<String> {
    let fade_in = if preview { PREVIEW_FADE_IN_S } else { ALARM_FADE_IN_S.min(seconds / 4) }.min(seconds).max(1);
    stream_args(track, Some(seconds), fade_in, ALARM_FADE_OUT_S)
}

fn stream_args(track: &Track, seconds: Option<u32>, fade_in: u32, fade_out: u32) -> Vec<String> {
    let mut chain: Vec<String> = Vec::new();
    if track.file.is_some() || track.endel.is_some() {
        // The built-in tones are 48 kHz and Endel 32 kHz; the stream is 44.1 kHz.
        chain.push("aresample=44100".to_owned());
    }
    if let Some((_, filter)) = track.lavfi
        && !filter.is_empty()
    {
        chain.push(filter.to_owned());
    }
    chain.push(format!("afade=t=in:d={fade_in}"));
    if let Some(s) = seconds {
        let d = fade_out.min(s);
        chain.push(format!("afade=t=out:st={}:d={d}", s - d));
    }
    let mut args: Vec<String> = ["-hide_banner", "-nostats", "-loglevel", "error"].map(String::from).to_vec();
    match (&track.file, track.lavfi) {
        (Some(file), _) => {
            // Loops the recording for as long as it plays.
            args.extend(["-stream_loop", "-1", "-i"].map(String::from));
            args.push(file.to_string_lossy().into_owned());
        }
        (None, Some((source, _))) => {
            args.extend(["-f", "lavfi", "-i"].map(String::from));
            args.push(format!("{source}:sample_rate=44100"));
        }
        (None, None) if track.endel.is_some() => {
            // ADTS AAC from curl.
            args.extend(["-f", "aac", "-i", "pipe:0"].map(String::from));
        }
        (None, None) => {}
    }
    args.extend(["-af".to_owned(), chain.join(",")]);
    if let Some(s) = seconds {
        args.extend(["-t".to_owned(), s.to_string()]);
    }
    args.extend(["-ac", "2", "-f", "s16le", "-"].map(String::from));
    args
}

/// PulseAudio's volume scale: 65536 is 100%.
#[must_use]
pub fn pa_volume(percent: i32) -> u32 {
    (percent.clamp(0, 100) as u32 * 65536) / 100
}

#[must_use]
pub fn pacat_args(volume: i32, stream: &str, sink: &str) -> Vec<String> {
    vec![
        "--playback".into(),
        format!("--device={sink}"),
        "--raw".into(),
        "--format=s16le".into(),
        "--rate=44100".into(),
        "--channels=2".into(),
        format!("--client-name={CLIENT_NAME}"),
        format!("--stream-name={stream}"),
        format!("--volume={}", pa_volume(volume)),
    ]
}

/// The index of the hub's own stream in `pactl list sink-inputs`.
#[must_use]
pub fn our_sink_input(listing: &str) -> Option<u32> {
    let mut current = None;
    for line in listing.lines() {
        let line = line.trim();
        if let Some(n) = line.strip_prefix("Sink Input #") {
            current = n.trim().parse().ok();
        } else if line == format!("application.name = \"{CLIENT_NAME}\"") && current.is_some() {
            return current;
        }
    }
    None
}

/// The Base's sink in `pactl list short sinks`, if connected.
#[must_use]
pub fn base_sink(listing: &str) -> Option<String> {
    listing
        .lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .find(|n| n.starts_with(SINK_PREFIX))
        .map(str::to_owned)
}

/// Capybara's record of the Base's speaker (classic Bluetooth address).
const B12_CONFIG: &str = "/persistent/B12Configuration.json";

#[derive(Deserialize)]
struct B12Config {
    #[serde(rename = "Address")]
    address: String,
}

fn current_sink() -> Option<String> {
    let out = pulse("pactl").args(["list", "short", "sinks"]).output().ok()?;
    base_sink(&String::from_utf8_lossy(&out.stdout))
}

/// Asks BlueZ to connect the Base's speaker. After a reboot nothing else
/// does until Eight Sleep's player wants to play. bluetoothctl's exit status
/// is unreliable, so callers check for the sink instead.
fn connect_base() {
    let Some(addr) = std::fs::read(B12_CONFIG)
        .ok()
        .and_then(|b| serde_json::from_slice::<B12Config>(&b).ok())
        .map(|c| c.address)
    else {
        return;
    };
    if addr.len() != 17 || !addr.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
        return;
    }
    eprintln!("bedussi-hub: connecting the speaker {addr}");
    let _ = Command::new("timeout")
        .args(["10", "bluetoothctl", "connect", &addr])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The Base's sink, connecting the speaker first if needed (up to ~15 s).
fn ensure_sink() -> Result<String, String> {
    if let Some(s) = current_sink() {
        return Ok(s);
    }
    connect_base();
    for _ in 0..10 {
        if let Some(s) = current_sink() {
            return Ok(s);
        }
        thread::sleep(Duration::from_millis(500));
    }
    Err("the Base speaker is not connected".into())
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    volume: i32,
    #[serde(default)]
    endel: bool,
    playing_id: Option<String>,
    stops_at_ms: Option<u64>,
    /// `playing_id` is a profile's bedtime sound, started by the hub.
    #[serde(default)]
    bedtime: bool,
}

/// Who starts a soundscape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    /// The app, Home Assistant or a tap.
    User,
    /// The hub, bringing back what played before a restart or an alarm.
    Resumed { bedtime: bool },
    /// The hub, at a profile's bedtime that began at `asked_ms`.
    Bedtime { asked_ms: u64 },
}

/// What became of a profile's bedtime sound ([`Speaker::bedtime`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bedtime {
    Started,
    /// The user's own sound plays (or waits to come back), or the user
    /// played or stopped something since the bedtime: left alone.
    Kept,
    /// An alarm sounds: ask again later.
    Alarm,
    /// Its time has run out.
    Over,
}

/// A bedtime sound with less than this left is not started.
const BEDTIME_MIN_S: u64 = 10;
const BEDTIME_BLOCKED: &str = "something else plays";

struct Playing {
    id: String,
    stops_at_ms: Option<u64>,
    /// An alarm's sound, not a soundscape the app started.
    alarm: bool,
    /// Plays at its own volume (an alarm's), not the speaker's.
    own_volume: bool,
    /// Endel's segments, downloaded ahead and written into ffmpeg.
    feeder: Option<crate::endel::Feed>,
    ffmpeg: Child,
    pacat: Child,
}

/// An alarm that should be sounding: `sound` until `until_ms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlarmSound {
    pub alarm: String,
    pub sound: String,
    /// 0 to 100; none plays at the speaker's volume.
    pub volume: Option<i32>,
    pub until_ms: i64,
}

impl Playing {
    fn kill(mut self) {
        let _ = self.pacat.kill();
        let _ = self.ffmpeg.kill();
        let _ = self.pacat.wait();
        let _ = self.ffmpeg.wait();
        if let Some(f) = self.feeder {
            f.stop();
        }
    }

    /// Either process has ended.
    fn ended(&mut self) -> bool {
        matches!(self.pacat.try_wait(), Ok(Some(_)) | Err(_))
            || matches!(self.ffmpeg.try_wait(), Ok(Some(st)) if !st.success())
    }
}

struct Inner {
    volume: i32,
    /// Experimental Endel soundscapes are on.
    endel: bool,
    /// The bed's time zone, for Endel's time of day. None: UTC.
    tz: Option<jiff::tz::TimeZone>,
    playing: Option<Playing>,
    /// What played before a restart: the sound and when its timer ends.
    resume: Option<(String, Option<u64>)>,
    /// The alarm last asked for (alarm id, sound id), so a repeat of the
    /// same request does nothing.
    alarm: Option<(String, String)>,
    /// The soundscape an alarm interrupted, played again when it ends.
    before_alarm: Option<(String, Option<u64>)>,
    /// The soundscape (playing, waiting in `resume` or in `before_alarm`)
    /// is a profile's bedtime sound, started by the hub. Another bedtime
    /// may replace it; the user's own sound is never replaced by one.
    bedtime: bool,
    /// When the user last played or stopped a sound (Unix ms).
    hands_ms: Option<u64>,
}

/// Why a bedtime sound asked for at `asked_ms` may not start now, if so.
fn bedtime_blocked(g: &Inner, asked_ms: u64) -> Option<Bedtime> {
    if g.alarm.is_some() || g.playing.as_ref().is_some_and(|p| p.alarm) {
        return Some(Bedtime::Alarm);
    }
    let soundscape = g.playing.is_some() || g.resume.is_some() || g.before_alarm.is_some();
    let yours = soundscape && !g.bedtime;
    // Played or stopped by hand while this one waited for the speaker.
    let since = g.hands_ms.is_some_and(|h| h >= asked_ms);
    (yours || since).then_some(Bedtime::Kept)
}

pub struct Speaker {
    path: PathBuf,
    /// The alarm tones' files.
    sounds: PathBuf,
    /// Tones added from a phone.
    pub tones: crate::tones::Tones,
    inner: Mutex<Inner>,
}

/// An alarm is about to sound: the soundscape playing, or the one waiting
/// to resume after a restart, plays again when the alarm ends. Without the
/// second, an alarm still ringing after a restart (`schedule::runtime`)
/// would be replaced by the soundscape's resume once the speaker connects.
fn park_for_alarm(g: &mut Inner) {
    if let Some(p) = g.playing.as_ref().filter(|p| !p.alarm) {
        g.before_alarm = Some((p.id.clone(), p.stops_at_ms));
    } else if let Some(waiting) = g.resume.take() {
        g.before_alarm = Some(waiting);
    }
}

fn pulse(cmd: &str) -> Command {
    let mut c = Command::new(cmd);
    c.env("PULSE_SERVER", PULSE_SERVER);
    c
}

fn lock(m: &Mutex<Inner>) -> std::sync::MutexGuard<'_, Inner> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Speaker {
    /// Loads the saved volume. Call [`Speaker::resume`] to restart what played.
    #[must_use]
    pub fn new(dir: &Path) -> Speaker {
        let path = dir.join("speaker.json");
        let saved: Saved = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Saved {
                volume: DEFAULT_VOLUME,
                ..Saved::default()
            });
        // Endel segments left from before a restart.
        let _ = std::fs::remove_dir_all(dir.join(SPOOL));
        let sounds = dir.join("sounds");
        if let Err(e) = write_tones(&sounds) {
            eprintln!("bedussi-hub: alarm tones not written to {}: {e}", sounds.display());
        }
        let tones = crate::tones::Tones::new(&sounds);
        Speaker {
            path,
            tones,
            sounds,
            inner: Mutex::new(Inner {
                volume: saved.volume.clamp(0, 100),
                endel: saved.endel,
                tz: None,
                playing: None,
                resume: saved.playing_id.map(|id| (id, saved.stops_at_ms)),
                alarm: None,
                before_alarm: None,
                bedtime: saved.bedtime,
                hands_ms: None,
            }),
        }
    }

    /// Plays again what played before a restart, if its timer has time left.
    pub fn resume(&self, now_ms: u64) {
        let (id, stops, bedtime) = {
            let mut g = lock(&self.inner);
            let Some((id, stops)) = g.resume.take() else { return };
            (id, stops, g.bedtime)
        };
        let seconds = match stops {
            None => None,
            Some(s) if s > now_ms + 5_000 => Some(u32::try_from((s - now_ms) / 1000).unwrap_or(u32::MAX)),
            Some(_) => {
                // Its time ran out while the hub was down.
                self.halt();
                return;
            }
        };
        match self.start(&id, seconds, now_ms, Why::Resumed { bedtime }) {
            Ok(()) => eprintln!("bedussi-hub: speaker resumed {id}"),
            Err(e) => eprintln!("bedussi-hub: speaker resume failed: {e}"),
        }
    }

    /// An alarm's sound is not saved here: the schedule brings back an alarm
    /// still ringing after a restart (`schedule::runtime`), and the
    /// soundscape it interrupted is saved to play after it.
    fn save(&self, g: &Inner) {
        let (playing_id, stops_at_ms) = match &g.playing {
            Some(p) if !p.alarm => (Some(p.id.clone()), p.stops_at_ms),
            _ => g.before_alarm.clone().map_or((None, None), |(id, s)| (Some(id), s)),
        };
        let saved = Saved {
            volume: g.volume,
            endel: g.endel,
            bedtime: g.bedtime && playing_id.is_some(),
            playing_id,
            stops_at_ms,
        };
        if let Ok(b) = serde_json::to_vec(&saved) {
            let _ = files::write_private(&self.path, &b);
        }
    }

    /// Plays `id` until stopped, or for `minutes` with a fade out.
    pub fn play(&self, id: &str, minutes: Option<i32>, now_ms: u64) -> Result<(), String> {
        let seconds = match minutes {
            None => None,
            Some(m) if (1..=MAX_MINUTES).contains(&m) => Some(m as u32 * 60),
            Some(_) => return Err(format!("minutes must be 1 to {MAX_MINUTES}")),
        };
        lock(&self.inner).hands_ms = Some(now_ms);
        self.start(id, seconds, now_ms, Why::User)
    }

    /// Plays a profile's bedtime sound `id` until `until_ms` (None: until
    /// stopped), unless it
    /// would cut off the user: their own sound plays or waits to come back,
    /// or they played or stopped something since `asked_ms` (when the
    /// bedtime began). An earlier bedtime's sound is replaced. While an
    /// alarm sounds nothing starts ([`Bedtime::Alarm`]).
    pub fn bedtime(&self, id: &str, until_ms: Option<u64>, asked_ms: u64, now_ms: u64) -> Result<Bedtime, String> {
        let left = until_ms.map(|u| u.saturating_sub(now_ms) / 1000);
        if left.is_some_and(|l| l < BEDTIME_MIN_S) {
            return Ok(Bedtime::Over);
        }
        if let Some(b) = bedtime_blocked(&lock(&self.inner), asked_ms) {
            return Ok(b);
        }
        let seconds = left.map(|l| u32::try_from(l).unwrap_or(u32::MAX));
        match self.start(id, seconds, now_ms, Why::Bedtime { asked_ms }) {
            Ok(()) => Ok(Bedtime::Started),
            // Something started while the speaker connected.
            Err(e) if e == BEDTIME_BLOCKED => Ok(bedtime_blocked(&lock(&self.inner), asked_ms).unwrap_or(Bedtime::Kept)),
            Err(e) => Err(e),
        }
    }

    /// A built-in sound, an Endel soundscape while those are on, or a custom tone.
    fn track(&self, id: &str) -> Option<Track> {
        if let Some(s) = sound(id) {
            return Some(Track::of(s, &self.sounds));
        }
        if let Some(m) = crate::endel::mode(id) {
            return lock(&self.inner).endel.then(|| Track::endel(m));
        }
        self.tones.get(id).map(|(t, file)| Track::custom(&t, file))
    }

    /// The alarm tones, built in then custom.
    #[must_use]
    pub fn alarm_tones(&self) -> Vec<SoundInfo> {
        let mut list = alarm_tones();
        list.extend(self.tones.list().into_iter().map(|t| SoundInfo {
            id: t.id,
            name: t.name,
            symbol: "music.note".into(),
            custom: true,
        }));
        list
    }

    fn start(&self, id: &str, seconds: Option<u32>, now_ms: u64, why: Why) -> Result<(), String> {
        let sound = self.track(id).ok_or_else(|| format!("unknown sound {id:?}"))?;
        let sink = ensure_sink()?;
        let feed = match sound.endel {
            Some(bank) => Some(self.endel_feed(bank, seconds, now_ms)?),
            None => None,
        };
        let mut g = lock(&self.inner);
        if let Why::Bedtime { asked_ms } = why
            && bedtime_blocked(&g, asked_ms).is_some()
        {
            return Err(BEDTIME_BLOCKED.into());
        }
        // Chosen over a ringing alarm: the alarm's sound is done, and what
        // it interrupted stays off.
        g.before_alarm = None;
        if !matches!(why, Why::Resumed { .. }) {
            // Chosen over what waited to come back after a restart.
            g.resume = None;
        }
        g.bedtime = matches!(why, Why::Bedtime { .. } | Why::Resumed { bedtime: true });
        let feed = feed.map(|urls| (urls, self.path.with_file_name(SPOOL).join(now_ms.to_string())));
        Self::spawn(&mut g, &sound, &sink, ffmpeg_args(&sound, seconds), seconds, false, None, feed, now_ms)?;
        self.save(&g);
        Ok(())
    }

    /// Fetches Endel's playlist for this hour: its segment URLs. Network
    /// work, done before taking the lock.
    fn endel_feed(&self, bank: &str, seconds: Option<u32>, now_ms: u64) -> Result<Vec<String>, String> {
        let tz = lock(&self.inner).tz.clone().unwrap_or(jiff::tz::TimeZone::UTC);
        let hour = crate::endel::local_hour(now_ms, &tz);
        let urls = crate::endel::fetch(bank, hour, crate::endel::minutes_for(seconds))?;
        eprintln!("bedussi-hub: Endel {bank} at hour {hour}: {} segments", urls.len());
        Ok(urls)
    }

    /// Turns the experimental Endel soundscapes on or off. Off stops one
    /// that is playing.
    pub fn set_endel(&self, enabled: bool) {
        let mut g = lock(&self.inner);
        g.endel = enabled;
        if !enabled {
            if g.playing.as_ref().is_some_and(|p| crate::endel::mode(&p.id).is_some())
                && let Some(p) = g.playing.take()
            {
                p.kill();
            }
            if g.before_alarm.as_ref().is_some_and(|(id, _)| crate::endel::mode(id).is_some()) {
                g.before_alarm = None;
            }
        }
        self.save(&g);
    }

    /// The bed's time zone (IANA name), for Endel's time of day.
    pub fn set_time_zone(&self, name: Option<&str>) {
        lock(&self.inner).tz = name.and_then(|n| jiff::tz::db().get(n).ok());
    }

    /// Replaces what plays with `args` piped into pacat. With `feed`
    /// (segment URLs and a spool folder), the segments are downloaded ahead
    /// and written into ffmpeg's stdin.
    fn spawn(
        g: &mut Inner,
        sound: &Track,
        sink: &str,
        args: Vec<String>,
        seconds: Option<u32>,
        alarm: bool,
        own_volume: Option<i32>,
        feed: Option<(Vec<String>, PathBuf)>,
        now_ms: u64,
    ) -> Result<(), String> {
        if let Some(p) = g.playing.take() {
            p.kill();
        }
        let stdin = if feed.is_some() { Stdio::piped() } else { Stdio::null() };
        let mut ffmpeg = Command::new("ffmpeg")
            .args(args)
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("ffmpeg: {e}"))?;
        let Some(pcm) = ffmpeg.stdout.take() else {
            let _ = ffmpeg.kill();
            return Err("ffmpeg: no output".into());
        };
        let pacat = pulse("pacat")
            .args(pacat_args(own_volume.unwrap_or(g.volume), &sound.name, sink))
            .stdin(pcm)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let pacat = match pacat {
            Ok(p) => p,
            Err(e) => {
                let _ = ffmpeg.kill();
                let _ = ffmpeg.wait();
                return Err(format!("pacat: {e}"));
            }
        };
        let feeder = match (feed, ffmpeg.stdin.take()) {
            (Some((urls, spool)), Some(input)) => match crate::endel::Feed::start(urls, spool, crate::endel::RETRY_S, input) {
                Ok(f) => Some(f),
                Err(e) => {
                    let mut pacat = pacat;
                    let _ = pacat.kill();
                    let _ = ffmpeg.kill();
                    let _ = pacat.wait();
                    let _ = ffmpeg.wait();
                    return Err(format!("Endel: spool: {e}"));
                }
            },
            _ => None,
        };
        g.playing = Some(Playing {
            id: sound.id.clone(),
            stops_at_ms: seconds.map(|s| now_ms + u64::from(s) * 1000),
            alarm,
            own_volume: own_volume.is_some(),
            feeder,
            ffmpeg,
            pacat,
        });
        Ok(())
    }

    /// The user's stop: also keeps a bedtime sound still waiting for the
    /// speaker from starting.
    pub fn stop(&self) {
        lock(&self.inner).hands_ms = Some(crate::now_ms());
        self.halt();
    }

    /// Stops what plays and forgets what an alarm interrupted.
    fn halt(&self) {
        let mut g = lock(&self.inner);
        if let Some(p) = g.playing.take() {
            p.kill();
        }
        g.before_alarm = None;
        g.bedtime = false;
        self.save(&g);
    }

    /// Follows the alarm that should be sounding, called with it about once
    /// a second. A new alarm starts its sound, rising from silence, and
    /// pauses a soundscape; when no alarm should sound (stopped, snoozed or
    /// rung out) the alarm's sound stops and the soundscape comes back while
    /// its sleep timer has time left. Asking again for the same alarm does
    /// nothing, so a soundscape chosen over a ringing alarm keeps playing.
    /// An unknown `sound`, or a tone whose file is missing, plays [`CHIMES`].
    pub fn alarm(&self, wanted: Option<&AlarmSound>, now_ms: u64) -> Result<(), String> {
        let key = wanted.map(|w| (w.alarm.clone(), w.sound.clone()));
        {
            let mut g = lock(&self.inner);
            if g.alarm == key {
                return Ok(());
            }
            g.alarm = key;
        }
        let Some(w) = wanted else {
            self.end_alarm(now_ms);
            return Ok(());
        };
        let left_ms = u64::try_from(w.until_ms).unwrap_or(0).saturating_sub(now_ms);
        let seconds = u32::try_from(left_ms / 1000).unwrap_or(u32::MAX);
        if seconds == 0 {
            self.end_alarm(now_ms);
            return Ok(());
        }
        let sound = self.alarm_sound(&w.sound);
        let sink = match ensure_sink() {
            Ok(s) => s,
            Err(e) => {
                // Asked again, it tries again.
                lock(&self.inner).alarm = None;
                return Err(e);
            }
        };
        let mut g = lock(&self.inner);
        if g.alarm.as_ref().is_none_or(|(a, _)| *a != w.alarm) {
            // Stopped while the speaker connected.
            return Ok(());
        }
        park_for_alarm(&mut g);
        let volume = w.volume.map_or_else(|| "the speaker's volume".to_owned(), |v| format!("volume {v}"));
        eprintln!("bedussi-hub: alarm {} sounds {} for {seconds} s at {volume}", w.alarm, sound.id);
        let result = Self::spawn(&mut g, &sound, &sink, alarm_args(&sound, seconds, w.alarm == crate::schedule::PREVIEW), Some(seconds), true, w.volume, None, now_ms);
        if result.is_err() {
            g.alarm = None;
        }
        self.save(&g);
        result
    }

    /// The sound an alarm with `id` plays: [`CHIMES`] for an unknown id, a
    /// tone whose file is missing, or an Endel stream (a wake-up should not
    /// hang on the internet).
    fn alarm_sound(&self, id: &str) -> Track {
        self.track(id)
            .filter(|t| t.playable() && t.endel.is_none())
            .unwrap_or_else(|| Track::of(sound(CHIMES).unwrap_or(&SOUNDS[0]), &self.sounds))
    }

    /// Stops an alarm's sound and plays again what it interrupted.
    fn end_alarm(&self, now_ms: u64) {
        let mut g = lock(&self.inner);
        if g.playing.as_ref().is_some_and(|p| p.alarm)
            && let Some(p) = g.playing.take()
        {
            eprintln!("bedussi-hub: alarm sound stopped");
            p.kill();
        }
        if g.playing.is_none() && g.before_alarm.is_some() {
            g.resume = g.before_alarm.take();
        }
        g.before_alarm = None;
        self.save(&g);
        drop(g);
        self.resume(now_ms);
    }

    /// Sets the volume, and the playing stream's at once.
    pub fn set_volume(&self, volume: i32) -> Result<(), String> {
        let volume = volume.clamp(0, 100);
        let mut g = lock(&self.inner);
        g.volume = volume;
        self.save(&g);
        // An alarm at its own volume keeps it.
        if g.playing.as_ref().is_none_or(|p| p.own_volume) {
            return Ok(());
        }
        drop(g);
        let out = pulse("pactl")
            .args(["list", "sink-inputs"])
            .output()
            .map_err(|e| format!("pactl: {e}"))?;
        let Some(index) = our_sink_input(&String::from_utf8_lossy(&out.stdout)) else {
            // Not connected yet; pacat starts at the new volume next time.
            return Ok(());
        };
        let st = pulse("pactl")
            .args(["set-sink-input-volume", &index.to_string(), &pa_volume(volume).to_string()])
            .status()
            .map_err(|e| format!("pactl: {e}"))?;
        if st.success() { Ok(()) } else { Err("pactl set-sink-input-volume failed".into()) }
    }

    /// Clears playback that ended (timer done, or the stream failed).
    fn reap(&self) {
        let mut g = lock(&self.inner);
        let ended = g.playing.as_mut().is_some_and(Playing::ended);
        if ended {
            if let Some(p) = g.playing.take() {
                eprintln!("bedussi-hub: speaker stopped playing {}", p.id);
                p.kill();
            }
            self.save(&g);
        }
    }

    #[must_use]
    pub fn view(&self, connected: Option<bool>) -> SpeakerState {
        let g = lock(&self.inner);
        SpeakerState {
            connected,
            volume: g.volume,
            playing_id: g.playing.as_ref().map(|p| p.id.clone()),
            stops_at_ms: g.playing.as_ref().and_then(|p| p.stops_at_ms),
            soundscapes: if g.endel { with_endel() } else { soundscapes() },
            endel: g.endel,
            alarm_tones: self.alarm_tones(),
        }
    }
}

/// Every 2 s: clears ended playback and shows the speaker in the state.
/// Every 10 s: checks the Base's sink, reconnects it at most once a minute
/// when it is gone, and once it is there resumes what played before a restart.
pub fn spawn_watch(shared: Arc<Shared>, speaker: Arc<Speaker>) {
    thread::spawn(move || {
        let mut connected = None;
        let mut n = 0u32;
        loop {
            if n.is_multiple_of(5) {
                connected = Some(current_sink().is_some());
                if connected == Some(false) && n.is_multiple_of(30) {
                    connect_base();
                    connected = Some(current_sink().is_some());
                }
                if connected == Some(true) {
                    speaker.resume(crate::now_ms());
                }
            }
            n = n.wrapping_add(1);
            speaker.reap();
            let view = speaker.view(connected);
            shared.update(|s| s.set_speaker(view));
            thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Plays alarms' sounds on their own thread, so connecting the speaker
/// (up to ~15 s) never holds up the scheduler. Send the alarm that should
/// sound, or None, when it changes; only the latest request counts. A sound
/// that cannot start is tried again every 10 s while it is still wanted.
pub fn spawn_alarm(shared: Arc<Shared>, speaker: Arc<Speaker>) -> mpsc::Sender<Option<AlarmSound>> {
    let (tx, rx) = mpsc::channel::<Option<AlarmSound>>();
    thread::spawn(move || {
        let mut wanted: Option<AlarmSound> = None;
        let mut retry = false;
        loop {
            match rx.recv_timeout(Duration::from_secs(10)) {
                Ok(w) => wanted = rx.try_iter().last().unwrap_or(w),
                Err(mpsc::RecvTimeoutError::Timeout) if retry => {}
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            let now = crate::now_ms();
            retry = match speaker.alarm(wanted.as_ref(), now) {
                Ok(()) => false,
                Err(e) => {
                    eprintln!("bedussi-hub: alarm sound failed: {e}");
                    wanted.as_ref().is_some_and(|w| u64::try_from(w.until_ms).unwrap_or(0) > now)
                }
            };
            show(&shared, &speaker);
        }
    });
    tx
}

/// A bedtime sound is tried this many times, [`BEDTIME_RETRY`] apart, while
/// the speaker does not connect or an alarm sounds.
const BEDTIME_TRIES: u32 = 10;
const BEDTIME_RETRY: Duration = Duration::from_secs(30);

/// Starts `profile`'s bedtime sound on its own thread, so connecting the
/// speaker (up to ~15 s) never holds up the scheduler. It plays until
/// `until_ms`, or until stopped when None; see [`Speaker::bedtime`] for when
/// it does not start.
pub fn spawn_bedtime(shared: Arc<Shared>, speaker: Arc<Speaker>, profile: String, sound: String, until_ms: Option<u64>) {
    thread::spawn(move || {
        let asked_ms = crate::now_ms();
        for _ in 0..BEDTIME_TRIES {
            let result = speaker.bedtime(&sound, until_ms, asked_ms, crate::now_ms());
            show(&shared, &speaker);
            match result {
                Ok(Bedtime::Started) => {
                    eprintln!("bedussi-hub: bedtime of {profile:?}: playing {sound} until {}", until_ms.map_or("stopped".into(), |u| u.to_string()));
                    return;
                }
                Ok(Bedtime::Kept) => {
                    eprintln!("bedussi-hub: bedtime of {profile:?}: {sound} not played, the speaker is in use by hand");
                    return;
                }
                Ok(Bedtime::Over) => {
                    eprintln!("bedussi-hub: bedtime of {profile:?}: {sound} not played, its time ran out");
                    return;
                }
                Ok(Bedtime::Alarm) => eprintln!("bedussi-hub: bedtime of {profile:?}: {sound} waits for the alarm's sound"),
                Err(e) if e.starts_with("unknown sound") => {
                    eprintln!("bedussi-hub: bedtime of {profile:?}: {e}");
                    return;
                }
                Err(e) => eprintln!("bedussi-hub: bedtime of {profile:?}: {sound} failed: {e}; trying again"),
            }
            thread::sleep(BEDTIME_RETRY);
        }
    });
}

/// Updates the state at once after a command, without waiting for the watcher.
pub fn show(shared: &Shared, speaker: &Speaker) {
    let connected = shared.speaker_connected();
    let view = speaker.view(connected);
    shared.update(|s| s.set_speaker(view));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timer_cuts_and_fades() {
        let a = ffmpeg_args(&Track::of(sound("brown-noise").unwrap(), Path::new("/s")), Some(1800)).join(" ");
        assert!(a.contains("-i anoisesrc=color=brown:amplitude=0.5:sample_rate=44100"), "{a}");
        assert!(a.contains("-af afade=t=in:d=3,afade=t=out:st=1790:d=10 -t 1800"), "{a}");
        assert!(a.ends_with("-ac 2 -f s16le -"), "{a}");
        let b = ffmpeg_args(&Track::of(sound("ocean").unwrap(), Path::new("/s")), None).join(" ");
        assert!(b.contains("-af lowpass=f=1200,volume="), "{b}");
        assert!(!b.contains(" -t "), "{b}");
        // A timer shorter than the fade fades over all of it.
        let c = ffmpeg_args(&Track::of(sound("white-noise").unwrap(), Path::new("/s")), Some(4)).join(" ");
        assert!(c.contains("afade=t=out:st=0:d=4"), "{c}");
    }

    #[test]
    fn an_alarm_rises_slowly_and_ends_on_time() {
        let a = alarm_args(&Track::of(sound(CHIMES).unwrap(), Path::new("/s")), 180, false).join(" ");
        assert!(a.contains("-i aevalsrc=exprs=0.3*("), "{a}");
        assert!(a.contains(":sample_rate=44100 -af afade=t=in:d=30,afade=t=out:st=178:d=2 -t 180"), "{a}");
        // A preview rises quickly, however long it may play.
        let p = alarm_args(&Track::of(sound(CHIMES).unwrap(), Path::new("/s")), 180, true).join(" ");
        assert!(p.contains("afade=t=in:d=2,afade=t=out:st=178:d=2 -t 180"), "{p}");
        assert!(soundscapes().iter().any(|s| s.id == CHIMES && s.symbol == "bell"));
    }

    #[test]
    fn an_alarm_tone_loops_its_file() {
        let a = alarm_args(&Track::of(sound("awaken").unwrap(), Path::new("/d/sounds")), 180, false).join(" ");
        assert!(a.contains("-stream_loop -1 -i /d/sounds/awaken.ogg -af aresample=44100,afade=t=in:d=30,afade=t=out:st=178:d=2 -t 180"), "{a}");
        assert!(!a.contains("lavfi"), "{a}");
        assert!(a.ends_with("-ac 2 -f s16le -"), "{a}");
        // Listed apart from the soundscapes, so sleep sounds stay as they were.
        let ids: Vec<String> = alarm_tones().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["awaken", "rise", "bounce", "gallop", "sway", "platinum"]);
        assert!(soundscapes().iter().all(|s| !ids.contains(&s.id)));
        assert!(ALARM_TONES.iter().all(|t| t.file.starts_with(b"OggS")));
    }

    #[test]
    fn tones_are_written_once_and_mended() {
        let dir = files::test_dir("speaker-tones").join("sounds");
        write_tones(&dir).unwrap();
        for t in ALARM_TONES {
            assert_eq!(std::fs::read(tone_path(&dir, t)).unwrap(), t.file, "{}", t.id);
        }
        std::fs::write(dir.join("rise.ogg"), b"broken").unwrap();
        write_tones(&dir).unwrap();
        assert_eq!(std::fs::read(dir.join("rise.ogg")).unwrap(), sound("rise").unwrap().file);
    }

    /// Every sound's ffmpeg graph parses and makes a few seconds of audio
    /// (longer than the shortest tone, so its loop is heard), when ffmpeg is
    /// installed (it is on the Pod).
    #[test]
    fn every_sound_renders() {
        let dir = files::test_dir("speaker-render").join("sounds");
        write_tones(&dir).unwrap();
        for s in SOUNDS.iter().chain(ALARM_TONES) {
            let seconds = if s.file.is_empty() { 1 } else { 12 };
            let Ok(out) = Command::new("ffmpeg").args(ffmpeg_args(&Track::of(s, &dir), Some(seconds))).stderr(Stdio::piped()).output() else {
                return;
            };
            assert!(out.status.success(), "{}: {}", s.id, String::from_utf8_lossy(&out.stderr));
            // A loop's seam may drop a few milliseconds in resampling.
            let want = 44100 * 4 * seconds as usize;
            assert!(out.stdout.len() <= want && out.stdout.len() > want - 44100 * 4 / 50, "{}: {}", s.id, out.stdout.len());
        }
    }

    #[test]
    fn a_tone_without_its_file_rings_chimes() {
        let dir = files::test_dir("speaker-missing-tone");
        let s = Speaker::new(&dir);
        std::fs::remove_file(dir.join("sounds/gallop.ogg")).unwrap();
        assert_eq!(s.alarm_sound("gallop").id, CHIMES);
        assert_eq!(s.alarm_sound("awaken").id, "awaken");
        assert_eq!(s.alarm_sound("ocean").id, "ocean");
        assert_eq!(s.alarm_sound("nope").id, CHIMES);
    }

    fn fake(id: &str, alarm: bool) -> Playing {
        let child = || Command::new("sleep").arg("30").spawn().unwrap();
        Playing { id: id.into(), stops_at_ms: None, alarm, own_volume: false, feeder: None, ffmpeg: child(), pacat: child() }
    }

    #[test]
    fn an_alarm_is_not_resumed_after_a_restart_but_what_it_interrupted_is() {
        let dir = files::test_dir("speaker-alarm");
        let s = Speaker::new(&dir);
        {
            let mut g = lock(&s.inner);
            g.playing = Some(fake(CHIMES, true));
            g.before_alarm = Some(("ocean".into(), Some(9_000_000)));
            s.save(&g);
        }
        let saved: Saved = serde_json::from_slice(&std::fs::read(dir.join("speaker.json")).unwrap()).unwrap();
        assert_eq!((saved.playing_id.as_deref(), saved.stops_at_ms), (Some("ocean"), Some(9_000_000)));
        assert_eq!(s.view(None).playing_id.as_deref(), Some(CHIMES));
        // Asking again for the same alarm leaves it alone.
        let w = AlarmSound { alarm: "W1".into(), sound: CHIMES.into(), volume: None, until_ms: i64::MAX };
        lock(&s.inner).alarm = Some(("W1".into(), CHIMES.into()));
        s.alarm(Some(&w), 0).unwrap();
        assert_eq!(s.view(None).playing_id.as_deref(), Some(CHIMES));
        // stopSound ends the alarm's sound and what it interrupted.
        s.stop();
        assert_eq!(s.view(None).playing_id, None);
        assert_eq!(Speaker::new(&dir).view(None).playing_id, None);
        let saved: Saved = serde_json::from_slice(&std::fs::read(dir.join("speaker.json")).unwrap()).unwrap();
        assert_eq!(saved.playing_id, None);
    }

    #[test]
    fn an_alarm_after_a_restart_keeps_the_soundscape_for_later() {
        let dir = files::test_dir("speaker-alarm-restart");
        let s = Speaker::new(&dir);
        lock(&s.inner).playing = Some(fake("ocean", false));
        s.save(&lock(&s.inner));
        if let Some(p) = lock(&s.inner).playing.take() {
            p.kill();
        }
        // Restarted: ocean waits for the speaker; the alarm comes first.
        let s = Speaker::new(&dir);
        let mut g = lock(&s.inner);
        assert_eq!(g.resume.as_ref().map(|r| r.0.as_str()), Some("ocean"));
        park_for_alarm(&mut g);
        assert_eq!(g.resume, None, "the watcher's resume does not replace the alarm");
        assert_eq!(g.before_alarm.as_ref().map(|r| r.0.as_str()), Some("ocean"), "it plays after the alarm");
        // A soundscape playing is the one kept.
        g.playing = Some(fake("rain", false));
        park_for_alarm(&mut g);
        assert_eq!(g.before_alarm.as_ref().map(|r| r.0.as_str()), Some("rain"));
        if let Some(p) = g.playing.take() {
            p.kill();
        }
    }

    #[test]
    fn an_alarm_that_ends_stops_its_sound_but_not_a_soundscape() {
        let dir = files::test_dir("speaker-alarm-end");
        let s = Speaker::new(&dir);
        lock(&s.inner).playing = Some(fake(CHIMES, true));
        lock(&s.inner).alarm = Some(("W1".into(), CHIMES.into()));
        s.alarm(None, 0).unwrap();
        assert_eq!(s.view(None).playing_id, None);
        // A soundscape chosen over the alarm keeps playing when it ends.
        lock(&s.inner).playing = Some(fake("ocean", false));
        lock(&s.inner).alarm = Some(("W1".into(), CHIMES.into()));
        s.alarm(None, 0).unwrap();
        assert_eq!(s.view(None).playing_id.as_deref(), Some("ocean"));
        s.stop();
    }

    /// A time after any `crate::now_ms()` of this run.
    const LATER: u64 = u64::MAX / 2;

    #[test]
    fn a_bedtime_sound_never_cuts_off_the_users_own() {
        let dir = files::test_dir("speaker-bedtime-yours");
        let s = Speaker::new(&dir);
        // Their sound plays.
        lock(&s.inner).playing = Some(fake("ocean", false));
        assert_eq!(s.bedtime("pink-noise", Some(1_800_000), 0, 0), Ok(Bedtime::Kept));
        assert_eq!(s.view(None).playing_id.as_deref(), Some("ocean"));
        s.halt();
        // It waits to come back after a restart.
        lock(&s.inner).resume = Some(("ocean".into(), None));
        assert_eq!(s.bedtime("pink-noise", Some(1_800_000), 0, 0), Ok(Bedtime::Kept));
        assert_eq!(lock(&s.inner).resume.as_ref().map(|r| r.0.as_str()), Some("ocean"));
        // A hub-started one (an earlier bedtime's) may be replaced.
        let mut g = lock(&s.inner);
        g.resume = None;
        g.playing = Some(fake("ocean", false));
        g.bedtime = true;
        assert_eq!(bedtime_blocked(&g, 0), None);
        drop(g);
        s.halt();
    }

    #[test]
    fn a_bedtime_sound_waits_for_an_alarms_sound() {
        let dir = files::test_dir("speaker-bedtime-alarm");
        let s = Speaker::new(&dir);
        lock(&s.inner).playing = Some(fake(CHIMES, true));
        lock(&s.inner).alarm = Some(("W1".into(), CHIMES.into()));
        assert_eq!(s.bedtime("ocean", Some(1_800_000), 0, 0), Ok(Bedtime::Alarm));
        assert_eq!(s.view(None).playing_id.as_deref(), Some(CHIMES));
        // The alarm is over: nothing in the way.
        s.alarm(None, 0).unwrap();
        assert_eq!(bedtime_blocked(&lock(&s.inner), 0), None);
    }

    #[test]
    fn a_bedtime_sound_stopped_or_replaced_by_hand_is_not_started_late() {
        let dir = files::test_dir("speaker-bedtime-hands");
        let s = Speaker::new(&dir);
        // Asked for at 1, still waiting for the speaker; then stopSound.
        assert_eq!(bedtime_blocked(&lock(&s.inner), 1), None);
        s.stop();
        assert_eq!(s.bedtime("ocean", Some(LATER), 1, crate::now_ms()), Ok(Bedtime::Kept));
        // A later bedtime (the partner's) is not held back by that stop.
        assert_eq!(bedtime_blocked(&lock(&s.inner), LATER), None);
        // The user's own play counts the same, even one that fails.
        let s = Speaker::new(&files::test_dir("speaker-bedtime-hands-play"));
        assert!(s.play("nope", None, 500).is_err());
        assert_eq!(bedtime_blocked(&lock(&s.inner), 400), Some(Bedtime::Kept));
        assert_eq!(bedtime_blocked(&lock(&s.inner), 600), None);
    }

    #[test]
    fn a_bedtime_sound_with_no_time_left_does_not_start() {
        let s = Speaker::new(&files::test_dir("speaker-bedtime-over"));
        assert_eq!(s.bedtime("ocean", Some(1_000_000), 0, 1_000_000), Ok(Bedtime::Over));
        assert_eq!(s.bedtime("ocean", Some(1_000_000), 0, 995_000), Ok(Bedtime::Over));
        assert_eq!(s.bedtime("ocean", Some(1_000_000), 0, 2_000_000), Ok(Bedtime::Over));
    }

    #[test]
    fn a_bedtime_sound_survives_a_restart_as_one_and_not_past_its_time() {
        let dir = files::test_dir("speaker-bedtime-restart");
        let s = Speaker::new(&dir);
        {
            let mut g = lock(&s.inner);
            g.playing = Some(Playing { stops_at_ms: Some(1_800_000), ..fake("ocean", false) });
            g.bedtime = true;
            s.save(&g);
            if let Some(p) = g.playing.take() {
                p.kill();
            }
        }
        let saved: Saved = serde_json::from_slice(&std::fs::read(dir.join("speaker.json")).unwrap()).unwrap();
        assert_eq!((saved.playing_id.as_deref(), saved.stops_at_ms, saved.bedtime), (Some("ocean"), Some(1_800_000), true));
        // Restarted mid-sound: it waits for the speaker with its own end,
        // still the hub's, so a later bedtime may replace it.
        let s = Speaker::new(&dir);
        assert_eq!(lock(&s.inner).resume, Some(("ocean".into(), Some(1_800_000))));
        assert_eq!(bedtime_blocked(&lock(&s.inner), 0), None);
        // Restarted after its time: nothing plays, and nothing waits.
        s.resume(1_800_001);
        assert_eq!(s.view(None).playing_id, None);
        assert_eq!(lock(&s.inner).resume, None);
        let saved: Saved = serde_json::from_slice(&std::fs::read(dir.join("speaker.json")).unwrap()).unwrap();
        assert_eq!((saved.playing_id, saved.bedtime), (None, false));
    }

    #[test]
    fn a_bedtime_sound_stopped_by_hand_does_not_come_back_after_a_restart() {
        let dir = files::test_dir("speaker-bedtime-stopped");
        let s = Speaker::new(&dir);
        {
            let mut g = lock(&s.inner);
            g.playing = Some(Playing { stops_at_ms: Some(LATER), ..fake("ocean", false) });
            g.bedtime = true;
            s.save(&g);
        }
        s.stop();
        let s = Speaker::new(&dir);
        assert_eq!(lock(&s.inner).resume, None);
        assert!(!lock(&s.inner).bedtime);
    }

    #[test]
    fn endel_is_off_until_turned_on_and_streams_from_stdin() {
        let dir = files::test_dir("speaker-endel");
        let s = Speaker::new(&dir);
        assert!(!s.view(None).endel);
        assert!(s.track("endel-sleep").is_none());
        assert!(s.play("endel-sleep", None, 0).unwrap_err().starts_with("unknown sound"));
        assert!(!s.view(None).soundscapes.iter().any(|x| x.id == "endel-sleep"));
        s.set_endel(true);
        let v = Speaker::new(&dir).view(None);
        assert!(v.endel);
        let ids: Vec<&str> = v.soundscapes.iter().rev().take(2).map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["endel-rain", "endel-sleep"]);
        assert_eq!(s.track("endel-rain").unwrap().endel, Some("sleep_rain"));
        let t = s.track("endel-sleep").unwrap();
        let a = ffmpeg_args(&t, Some(1800)).join(" ");
        assert!(a.contains("-f aac -i pipe:0 -af aresample=44100,afade=t=in:d=3,afade=t=out:st=1790:d=10 -t 1800"), "{a}");
        // Never an alarm's sound.
        assert_eq!(s.alarm_sound("endel-sleep").id, CHIMES);
        // Turning it off stops it playing.
        lock(&s.inner).playing = Some(fake("endel-sleep", false));
        s.set_endel(false);
        assert_eq!(s.view(None).playing_id, None);
        assert!(!Speaker::new(&dir).view(None).endel);
    }

    #[test]
    fn volume_matches_the_capture() {
        // Eight Sleep's player: app 40 -> 40% (pactl showed 26200), 60 -> 60%.
        assert_eq!(pa_volume(40), 26214);
        assert_eq!(pa_volume(100), 65536);
        assert_eq!(pa_volume(150), 65536);
        assert_eq!(pa_volume(-5), 0);
        assert!(pacat_args(40, "Brown noise", "bluez_sink.x").contains(&"--volume=26214".to_owned()));
    }

    #[test]
    fn finds_its_own_stream() {
        let listing = "Sink Input #1\n\tDriver: protocol-native.c\n\tProperties:\n\t\tapplication.name = \"Eight Player\"\n\nSink Input #7\n\tProperties:\n\t\tmedia.name = \"Ocean\"\n\t\tapplication.name = \"Bedussi\"\n";
        assert_eq!(our_sink_input(listing), Some(7));
        assert_eq!(our_sink_input("Sink Input #1\n\t\tapplication.name = \"Eight Player\"\n"), None);
    }

    #[test]
    fn sees_the_base_sink() {
        assert_eq!(
            base_sink("0\tauto_null\tmodule-null-sink.c\ts16le 2ch 44100Hz\tIDLE\n1\tbluez_sink.YY_YY_YY_YY_YY_YY.a2dp_sink\tmodule-bluez5-device.c\ts16le 2ch 44100Hz\tSUSPENDED\n").as_deref(),
            Some("bluez_sink.YY_YY_YY_YY_YY_YY.a2dp_sink")
        );
        assert_eq!(base_sink("0\tauto_null\tmodule-null-sink.c\ts16le 2ch 44100Hz\tIDLE\n"), None);
    }

    #[test]
    fn volume_survives_a_restart() {
        let dir = files::test_dir("speaker");
        let s = Speaker::new(&dir);
        assert_eq!(s.view(None).volume, DEFAULT_VOLUME);
        s.set_volume(55).unwrap();
        assert_eq!(Speaker::new(&dir).view(None).volume, 55);
        assert!(s.play("nope", None, 0).is_err());
        assert!(s.play("ocean", Some(0), 0).is_err());
        assert_eq!(s.view(None).soundscapes.len(), SOUNDS.len());
        assert_eq!(s.view(None).alarm_tones.len(), ALARM_TONES.len());
    }
}
