//! Live presence on the hub: buckets in, in/out per side, sessions and
//! calibration (docs/PRESENCE.md, docs/SESSIONS.md).
//!
//! Every 10 s the hub hands the buckets the [`crate::store::Recorder`]
//! closed to [`Occupancy::on_buckets`]. Each is classified against its side's
//! baseline, and known readings go to the session [`Tracker`]s the bed mode
//! picks. The last day of buckets stays in memory for the daily calibration
//! ([`Occupancy::auto_calibrate`]) and the app's "Bed is empty, calibrate
//! now" ([`Occupancy::calibrate_now`]).
//!
//! What survives a restart is in `presence.json`: one baseline per side (the
//! empty-bed sweep showed no temperature bands are needed), the last
//! automatic try and rejection, and the trackers. Closed sessions go back to
//! the caller, which stores them (`history.rs`).
//!
//! The daily prime reads the latest side states from the published view.

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use presence::bucket::Bucket;
use presence::calibrate::{self, Baseline};
use presence::detect::{self, Reading, State, Why};
use presence::{Config, Side};
use serde::{Deserialize, Serialize};

use crate::control::Zone;
use crate::history::Who;
use crate::sessions::{Live, Session, Settings, Tracker};

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;
/// The state file is written at most this often (trackers move every 10 s).
const SAVE_EVERY_MS: i64 = 60_000;
/// Automatic calibration runs this often once a side has a baseline, and
/// hourly until it has one.
const AUTO_EVERY_MS: i64 = DAY_MS;

/// Which side's presence feeds which session tracker (SESSIONS.md rule 2).
/// Set by hand ([`ModeSetting`]) or, on `auto`, derived from the profiles
/// that count (`from_profiles`): a `both` profile is one sleeper across the
/// bed, otherwise the sides that have a profile. None: two sleepers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BedMode {
    #[default]
    TwoSleepers,
    LeftOnly,
    RightOnly,
    OneSleeper,
}

impl BedMode {
    /// Only profiles that sleep here tonight count: a paused profile is off
    /// and an Away profile is away. With none left, both sides are tracked.
    pub fn from_profiles<'a>(profiles: impl IntoIterator<Item = &'a crate::schedule::Profile>) -> BedMode {
        BedMode::from_zones(profiles.into_iter().filter(|p| !p.is_paused && !p.is_away).map(|p| p.zone))
    }

    pub fn from_zones(zones: impl IntoIterator<Item = Zone>) -> BedMode {
        let (mut left, mut right) = (false, false);
        for z in zones {
            match z {
                Zone::Both => return BedMode::OneSleeper,
                Zone::Left => left = true,
                Zone::Right => right = true,
            }
        }
        match (left, right) {
            (true, false) => BedMode::LeftOnly,
            (false, true) => BedMode::RightOnly,
            _ => BedMode::TwoSleepers,
        }
    }
}

impl BedMode {
    /// The trackers this mode feeds.
    pub fn whos(self) -> &'static [Who] {
        match self {
            BedMode::TwoSleepers => &[Who::Left, Who::Right],
            BedMode::LeftOnly => &[Who::Left],
            BedMode::RightOnly => &[Who::Right],
            BedMode::OneSleeper => &[Who::Bed],
        }
    }

    /// What one 10 s window gives each tracker: `pair` is each side's
    /// reading (None: unknown or missing), `seen` whether the side had one.
    /// Unknown is never fed (a gap, not an exit).
    pub fn feed(self, pair: [Option<bool>; 2], seen: [bool; 2]) -> impl Iterator<Item = (Who, bool)> {
        let (left, right, bed) = match self {
            BedMode::TwoSleepers => (pair[0], pair[1], None),
            BedMode::LeftOnly => (pair[0], None, None),
            BedMode::RightOnly => (None, pair[1], None),
            // In when either side is in; out only when both sides read out.
            BedMode::OneSleeper => {
                let bed = if pair.contains(&Some(true)) {
                    Some(true)
                } else if seen == [true, true] && pair == [Some(false), Some(false)] {
                    Some(false)
                } else {
                    None
                };
                (None, None, bed)
            }
        };
        [(Who::Left, left), (Who::Right, right), (Who::Bed, bed)].into_iter().filter_map(|(w, v)| Some((w, v?)))
    }
}

/// The bed-mode setting: one of the modes, or `auto` to follow the profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModeSetting {
    #[default]
    Auto,
    TwoSleepers,
    LeftOnly,
    RightOnly,
    OneSleeper,
}

impl ModeSetting {
    /// The mode in use, given what the profiles imply.
    pub fn resolve(self, auto: BedMode) -> BedMode {
        match self {
            ModeSetting::Auto => auto,
            ModeSetting::TwoSleepers => BedMode::TwoSleepers,
            ModeSetting::LeftOnly => BedMode::LeftOnly,
            ModeSetting::RightOnly => BedMode::RightOnly,
            ModeSetting::OneSleeper => BedMode::OneSleeper,
        }
    }
}

/// Why the last automatic baseline was turned down (the sanity guard).
/// Kept in memory only.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rejection {
    pub at_ms: i64,
    /// `out`, `cen` or `in`.
    pub channel: &'static str,
    pub moved_std: f64,
}

const CHANNELS: [&str; 3] = ["out", "cen", "in"];

fn channel_name(i: usize) -> &'static str {
    CHANNELS.get(i).copied().unwrap_or("?")
}

/// The session trackers. Only the ones the bed mode uses are fed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Trackers {
    mode: BedMode,
    left: Tracker,
    right: Tracker,
    /// One sleeper across both sides.
    bed: Tracker,
}

impl Trackers {
    fn of(&mut self, who: Who) -> &mut Tracker {
        match who {
            Who::Left => &mut self.left,
            Who::Right => &mut self.right,
            Who::Bed => &mut self.bed,
        }
    }
}

/// Sessions closed since the last hindsight rerun (`rebuild.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hindsight {
    /// The earliest in time among them, Unix ms.
    pub from_ms: i64,
}

/// What a rebuild needs from live presence, taken under the lock.
#[derive(Debug, Clone)]
pub struct Plan {
    pub cfg: Config,
    pub baselines: [Option<Baseline>; 2],
    pub settings: Settings,
    pub mode: BedMode,
    /// The in time of each of the mode's trackers' open session, if any.
    pub open: Vec<(Who, Option<i64>)>,
    /// When the session settings last changed, Unix ms.
    pub settings_changed_ms: Option<i64>,
}

/// `presence.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stored {
    baselines: [Option<Baseline>; 2],
    /// Last automatic calibration try per side, Unix ms.
    last_auto_ms: [Option<i64>; 2],
    #[serde(skip)]
    rejected: [Option<Rejection>; 2],
    trackers: Trackers,
    /// The session settings (SESSIONS.md), changeable in the app.
    settings: Settings,
    /// When they last changed, Unix ms.
    settings_changed_ms: Option<i64>,
    bed_mode: ModeSetting,
    /// Set when a session closes; the hindsight rerun takes it.
    hindsight: Option<Hindsight>,
}

/// One side in `/v1/state`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SideView {
    pub state: State,
    pub why: Why,
    /// Window start of the reading, Unix ms. Null before the first.
    pub at_ms: Option<i64>,
    pub cap_z: Option<f64>,
    pub piezo_range: Option<f64>,
    pub calibration: Option<CalibrationView>,
    /// The last automatic baseline the sanity guard turned down, since the
    /// hub started.
    pub last_rejected: Option<Rejection>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationView {
    pub taken_at_ms: i64,
    pub manual: bool,
    /// Older than 7 days. Still used; the app and HA warn.
    pub stale: bool,
    /// Mean bed temperature over the baseline window, °C.
    pub bed_c: Option<f64>,
}

/// Open sessions, by tracker. Only the bed mode's trackers show.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionsView {
    pub left: Option<Live>,
    pub right: Option<Live>,
    pub bed: Option<Live>,
}

/// `presence` in `/v1/state`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Always true until Validation passes (PRESENCE.md).
    pub uncalibrated: bool,
    pub bed_mode: BedMode,
    /// The setting: `auto` (from the profiles) or one of the modes.
    pub bed_mode_setting: ModeSetting,
    pub left: SideView,
    pub right: SideView,
    pub sessions: SessionsView,
}

impl Default for View {
    fn default() -> Self {
        let side = SideView {
            state: State::Unknown,
            why: Why::NoBaseline,
            at_ms: None,
            cap_z: None,
            piezo_range: None,
            calibration: None,
            last_rejected: None,
        };
        View {
            uncalibrated: true,
            bed_mode: BedMode::default(),
            bed_mode_setting: ModeSetting::default(),
            left: side.clone(),
            right: side,
            sessions: SessionsView::default(),
        }
    }
}

impl View {
    /// What an SSE event is worth: the state, calibration and sessions, but
    /// not the numbers that move every 10 s.
    pub fn same_shape(&self, other: &View) -> bool {
        let key = |s: &SideView| (s.state, s.why, s.calibration.clone(), s.last_rejected);
        let live = |l: &Option<Live>| l.map(|l| (l.in_at, l.exits, l.in_bed_now));
        let sessions = |v: &SessionsView| (live(&v.left), live(&v.right), live(&v.bed));
        self.bed_mode == other.bed_mode
            && self.bed_mode_setting == other.bed_mode_setting
            && key(&self.left) == key(&other.left)
            && key(&self.right) == key(&other.right)
            && sessions(&self.sessions) == sessions(&other.sessions)
    }
}

/// A session that closed, or was stored early while still open.
#[derive(Debug, Clone, PartialEq)]
pub struct Closed {
    pub who: Who,
    pub session: Session,
    /// Stored early ([`Tracker::take_early`]): still open, so it may grow.
    pub early: bool,
}

pub struct Occupancy {
    cfg: Config,
    path: PathBuf,
    stored: Stored,
    dirty: bool,
    saved_ms: i64,
    /// The last day of buckets per side, oldest first.
    recent: [VecDeque<Bucket>; 2],
    readings: [Option<Reading>; 2],
    /// A rebuild is running (`rebuild.rs`); one at a time.
    rebuilding: bool,
    /// What the last rebuild since the hub started did.
    last_rebuild: Option<crate::rebuild::Report>,
}

impl Occupancy {
    /// Loads `presence.json` from `dir`. A missing or unreadable file starts
    /// empty (no baseline: presence is unknown until calibration).
    pub fn load(dir: &Path, cfg: Config) -> Occupancy {
        let path = dir.join("presence.json");
        let mut stored: Stored = match fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                eprintln!("bedussi-hub: {}: {e}; starting without presence baselines", path.display());
                Stored::default()
            }),
            Err(_) => Stored::default(),
        };
        // Baselines from before 2026-12-10 kept the sensor's hundredths of a
        // degree; no bed is over 100 °C.
        for b in stored.baselines.iter_mut().flatten() {
            if let Some(t) = b.bed_temp.filter(|t| *t > 100.0) {
                b.bed_temp = Some(t / 100.0);
            }
        }
        Occupancy {
            cfg,
            path,
            stored,
            dirty: false,
            saved_ms: 0,
            recent: [VecDeque::new(), VecDeque::new()],
            readings: [None, None],
            rebuilding: false,
            last_rebuild: None,
        }
    }

    pub fn settings(&self) -> Settings {
        self.stored.settings
    }

    pub fn mode_setting(&self) -> ModeSetting {
        self.stored.bed_mode
    }

    /// The bed mode in use: the setting, or on `auto` what the profiles
    /// imply (`auto`).
    pub fn mode_for(&self, auto: BedMode) -> BedMode {
        self.stored.bed_mode.resolve(auto)
    }

    /// Changes the session settings and the bed-mode setting and saves them.
    /// Returns whether a setting that decides sessions (not `onChange`)
    /// changed. Open sessions carry on under the new values; a new bed mode
    /// takes hold with the next readings.
    pub fn set_settings(&mut self, settings: Settings, mode: ModeSetting, now: i64) -> Result<bool, String> {
        settings.validate()?;
        let old = self.stored.settings;
        let rules = Settings { on_change: old.on_change, ..settings } != old;
        if settings == old && mode == self.stored.bed_mode {
            return Ok(false);
        }
        self.stored.settings = settings;
        self.stored.bed_mode = mode;
        if rules {
            self.stored.settings_changed_ms = Some(now);
        }
        self.dirty = true;
        self.save(now).map_err(|e| e.to_string())?;
        Ok(rules)
    }

    /// Starts a rebuild: what it needs to know, or Err when one is running.
    /// `mode` is the bed mode in use. Pair with [`Occupancy::end_rebuild`].
    pub fn begin_rebuild(&mut self, mode: BedMode, now: i64) -> Result<Plan, String> {
        if self.rebuilding {
            return Err(crate::rebuild::BUSY.into());
        }
        self.rebuilding = true;
        let t = &self.stored.trackers;
        // Profiles can change before the next bucket applies the new mode.
        let open = mode
            .whos()
            .iter()
            .map(|&w| {
                let tracker = match w {
                    Who::Left => &t.left,
                    Who::Right => &t.right,
                    Who::Bed => &t.bed,
                };
                let live = tracker.live(now).filter(|_| t.mode.whos().contains(&w));
                (w, live.map(|l| l.in_at))
            })
            .collect();
        Ok(Plan {
            cfg: self.cfg.clone(),
            baselines: self.stored.baselines.clone(),
            settings: self.stored.settings,
            mode,
            open,
            settings_changed_ms: self.stored.settings_changed_ms,
        })
    }

    pub fn end_rebuild(&mut self, report: crate::rebuild::Report) {
        self.rebuilding = false;
        self.last_rebuild = Some(report);
    }

    /// Whether a rebuild is running, and what the last one did.
    pub fn rebuild_state(&self) -> (bool, Option<&crate::rebuild::Report>) {
        (self.rebuilding, self.last_rebuild.as_ref())
    }

    /// Takes the note that sessions closed since the last hindsight rerun.
    pub fn take_hindsight(&mut self) -> Option<Hindsight> {
        let h = self.stored.hindsight.take();
        self.dirty |= h.is_some();
        h
    }

    /// Puts a hindsight note back (the rerun could not run).
    pub fn want_hindsight(&mut self, from_ms: i64) {
        let from_ms = self.stored.hindsight.map_or(from_ms, |h| h.from_ms.min(from_ms));
        self.stored.hindsight = Some(Hindsight { from_ms });
        self.dirty = true;
    }

    /// Fills the day of buckets from the database at start. Not classified:
    /// the trackers saw them before the restart.
    pub fn seed(&mut self, buckets: Vec<Bucket>) {
        for b in buckets {
            self.remember(b);
        }
    }

    fn remember(&mut self, b: Bucket) {
        let q = &mut self.recent[b.side.index()];
        if q.back().is_some_and(|last| b.start <= last.start) {
            return;
        }
        let cut = b.start - DAY_MS;
        q.push_back(b);
        while q.front().is_some_and(|f| f.start < cut) {
            q.pop_front();
        }
    }

    pub fn baseline(&self, side: Side) -> Option<&Baseline> {
        self.stored.baselines[side.index()].as_ref()
    }

    /// Classifies buckets just closed and feeds the trackers. Returns the
    /// sessions that closed.
    pub fn on_buckets(&mut self, buckets: Vec<Bucket>, mode: BedMode) -> Vec<Closed> {
        self.set_mode(mode);
        let mut readings: Vec<Reading> = Vec::new();
        for b in buckets {
            let r = detect::classify(&b, self.baseline(b.side), &self.cfg);
            readings.push(r);
            self.remember(b);
        }
        readings.sort_by_key(|r| (r.at, r.side));
        let mut closed = Vec::new();
        let s = self.stored.settings;
        let t = &mut self.stored.trackers;
        let mut i = 0;
        while i < readings.len() {
            // Both sides' readings for one window.
            let at = readings[i].at;
            let mut pair: [Option<bool>; 2] = [None, None];
            let mut seen = [false; 2];
            while i < readings.len() && readings[i].at == at {
                let r = readings[i];
                seen[r.side.index()] = true;
                pair[r.side.index()] = r.in_bed();
                i += 1;
            }
            for (who, v) in mode.feed(pair, seen) {
                closed.extend(t.of(who).push(&s, at, v).into_iter().map(|s| (who, s)));
            }
        }
        for r in readings {
            let slot = &mut self.readings[r.side.index()];
            if slot.is_none_or(|old| old.at <= r.at) {
                *slot = Some(r);
            }
        }
        self.dirty = true;
        self.log_closed(closed)
    }

    fn set_mode(&mut self, mode: BedMode) {
        let t = &mut self.stored.trackers;
        if t.mode == mode {
            return;
        }
        eprintln!("bedussi-hub: presence: bed mode {:?} → {mode:?}", t.mode);
        // Keep a continuing side's full history. A whole-bed tracker is a distinct sleeper.
        for &who in t.mode.whos() {
            if !mode.whos().contains(&who) {
                *t.of(who) = Tracker::default();
            }
        }
        t.mode = mode;
        self.dirty = true;
    }

    /// Advances the trackers with no reading, so sessions close and data
    /// gaps show even when no buckets come.
    pub fn tick(&mut self, now: i64) -> Vec<Closed> {
        let s = self.stored.settings;
        let t = &mut self.stored.trackers;
        let mut closed: Vec<(Who, Session)> = Vec::new();
        let mut early: Vec<(Who, Session)> = Vec::new();
        for &who in t.mode.whos() {
            closed.extend(t.of(who).tick(&s, now).into_iter().map(|s| (who, s)));
            early.extend(t.of(who).take_early().into_iter().map(|s| (who, s)));
        }
        let mut out = self.log_closed(closed);
        for (who, session) in early {
            self.dirty = true;
            eprintln!(
                "bedussi-hub: presence: {} {:?} stored early, {} min in bed, {} exits",
                who.name(),
                session.kind,
                session.in_bed_ms / 60_000,
                session.exits
            );
            out.push(Closed { who, session, early: true });
        }
        out
    }

    /// A wake signal on `side` at `at` (the alarm was stopped, or the bed
    /// turned off by hand): the trackers that side feeds store their open
    /// session as soon as the sleeper is out of bed (docs/SESSIONS.md rule 9).
    /// The next [`Occupancy::tick`] acts on it.
    pub fn wake(&mut self, side: Side, at: i64) {
        let t = &mut self.stored.trackers;
        for &who in t.mode.whos() {
            if who.side().is_none_or(|w| w == side) {
                t.of(who).wake(at);
                self.dirty = true;
            }
        }
    }

    fn log_closed(&mut self, closed: Vec<(Who, Session)>) -> Vec<Closed> {
        let closed: Vec<Closed> = closed.into_iter().map(|(who, session)| Closed { who, session, early: false }).collect();
        for c in &closed {
            self.dirty = true;
            self.want_hindsight(c.session.in_at);
            eprintln!(
                "bedussi-hub: presence: {} {:?} closed, {} min in bed, {} exits",
                c.who.name(),
                c.session.kind,
                c.session.in_bed_ms / 60_000,
                c.session.exits
            );
        }
        closed
    }

    /// Whether the daily automatic calibration is due for any side.
    pub fn auto_due(&self, now: i64) -> bool {
        Side::BOTH.iter().any(|&side| {
            let every = if self.baseline(side).is_some() { AUTO_EVERY_MS } else { HOUR_MS };
            self.stored.last_auto_ms[side.index()].is_none_or(|t| now - t >= every)
        })
    }

    /// The daily calibration: the quietest empty-bed window of the last day
    /// per side, preferring windows `prefer` accepts (daytime), kept if the
    /// sanity guard lets it replace the old baseline. Returns log lines.
    pub fn auto_calibrate(&mut self, now: i64, prefer: impl Fn(i64) -> bool) -> Vec<String> {
        let mut log = Vec::new();
        for side in Side::BOTH {
            let i = side.index();
            let every = if self.baseline(side).is_some() { AUTO_EVERY_MS } else { HOUR_MS };
            if self.stored.last_auto_ms[i].is_some_and(|t| now - t < every) {
                continue;
            }
            self.stored.last_auto_ms[i] = Some(now);
            self.dirty = true;
            let buckets: Vec<Bucket> = self.recent[i].iter().cloned().collect();
            let Some(c) = calibrate::find_quiet(&buckets, &self.cfg, &prefer) else {
                log.push(format!("{}: no quiet empty-bed window in the last day", side.name()));
                continue;
            };
            match calibrate::accept(self.baseline(side), &c.baseline, &self.cfg) {
                Ok(()) => {
                    log.push(format!(
                        "{}: new baseline from {} to {} (peak piezo {:.0}{})",
                        side.name(),
                        c.start,
                        c.end,
                        c.max_piezo_range,
                        if c.preferred { ", daytime" } else { "" }
                    ));
                    self.stored.baselines[i] = Some(c.baseline);
                    self.stored.rejected[i] = None;
                }
                Err(r) => {
                    let rej = Rejection { at_ms: now, channel: channel_name(r.channel), moved_std: r.moved_std };
                    log.push(format!(
                        "{}: baseline rejected, {} moved {:.1} std (guard {})",
                        side.name(),
                        rej.channel,
                        rej.moved_std,
                        self.cfg.guard_std
                    ));
                    self.stored.rejected[i] = Some(rej);
                }
            }
        }
        log
    }

    /// "Bed is empty, calibrate now": a baseline from the last
    /// `calib_minutes` of each side's buckets, always accepted. Fails (and
    /// changes nothing) when a side has under 80 % of that window with
    /// capacitance readings.
    pub fn calibrate_now(&mut self, sides: &[Side], now: i64) -> Result<(), String> {
        let want = self.cfg.calib_buckets();
        let need = (want * 4).div_ceil(5);
        let span = i64::try_from(want).unwrap_or(i64::MAX).saturating_mul(self.cfg.window_ms());
        let from = now - span - crate::store::CLOSE_LAG_MS - self.cfg.window_ms();
        let mut new = Vec::new();
        for &side in sides {
            let win: Vec<Bucket> =
                self.recent[side.index()].iter().filter(|b| b.start >= from && b.cap_n > 0).cloned().collect();
            if win.len() < need {
                return Err(format!(
                    "not enough {} readings in the last {} minutes ({} of {} windows)",
                    side.name(),
                    self.cfg.calib_minutes,
                    win.len(),
                    need
                ));
            }
            let base = calibrate::baseline_from(&win, &self.cfg, true)
                .ok_or_else(|| format!("no {} capacitance readings", side.name()))?;
            new.push((side, base));
        }
        for (side, base) in new {
            eprintln!("bedussi-hub: presence: {} calibrated by hand", side.name());
            self.stored.baselines[side.index()] = Some(base);
            self.stored.rejected[side.index()] = None;
        }
        self.dirty = true;
        self.save(now).map_err(|e| e.to_string())
    }

    /// Writes `presence.json` if anything changed and the last write is a
    /// minute old (or `force`).
    pub fn save_if_due(&mut self, now: i64, force: bool) {
        if self.dirty
            && (force || now - self.saved_ms >= SAVE_EVERY_MS)
            && let Err(e) = self.save(now)
        {
            eprintln!("bedussi-hub: {}: {e}", self.path.display());
        }
    }

    fn save(&mut self, now: i64) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&self.stored).map_err(io::Error::other)?;
        crate::files::write_atomic(&self.path, &bytes)?;
        self.dirty = false;
        self.saved_ms = now;
        Ok(())
    }

    pub fn view(&self, now: i64) -> View {
        let side = |side: Side| {
            let i = side.index();
            let base = self.baseline(side);
            let calibration = base.map(|b| CalibrationView {
                taken_at_ms: b.taken_at,
                manual: b.manual,
                stale: calibrate::is_stale(b, now, &self.cfg),
                bed_c: b.bed_temp.map(|t| (t * 100.0).round() / 100.0),
            });
            let (state, why, at_ms, cap_z, piezo_range) = match self.readings[i] {
                Some(r) => (r.state, r.why, Some(r.at), r.cap_z, r.piezo_range),
                None if base.is_none() => (State::Unknown, Why::NoBaseline, None, None, None),
                None => (State::Unknown, Why::NoCap, None, None, None),
            };
            SideView {
                state,
                why,
                at_ms,
                cap_z: cap_z.map(|z| (z * 10.0).round() / 10.0),
                piezo_range: piezo_range.map(f64::round),
                calibration,
                last_rejected: self.stored.rejected[i],
            }
        };
        let t = &self.stored.trackers;
        let sessions = match t.mode {
            BedMode::TwoSleepers => SessionsView { left: t.left.live(now), right: t.right.live(now), bed: None },
            BedMode::LeftOnly => SessionsView { left: t.left.live(now), ..SessionsView::default() },
            BedMode::RightOnly => SessionsView { right: t.right.live(now), ..SessionsView::default() },
            BedMode::OneSleeper => SessionsView { bed: t.bed.live(now), ..SessionsView::default() },
        };
        View { uncalibrated: true, bed_mode: t.mode, bed_mode_setting: self.stored.bed_mode, left: side(Side::Left), right: side(Side::Right), sessions }
    }
}

/// Daytime (10:00 to 18:00) in the bed's time zone, where calibration
/// prefers its window. No time zone: no preference.
pub fn daytime(tz: Option<&str>) -> impl Fn(i64) -> bool {
    let tz = tz.and_then(|n| jiff::tz::db().get(n).ok());
    move |ms| {
        let Some(tz) = &tz else { return false };
        jiff::Timestamp::from_millisecond(ms).is_ok_and(|t| (10..18).contains(&t.to_zoned(tz.clone()).hour()))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::files;

    const W: i64 = 10_000;

    /// One bucket per side per 10 s from `from` to `to` (seconds): capacitance
    /// `cap` on every channel, piezo range `piezo`.
    fn run(side: Side, from: i64, to: i64, cap: f64, piezo: f64) -> Vec<Bucket> {
        (from / 10..to / 10)
            .map(|k| {
                let mut b = Bucket::new(side, k * W, false);
                for d in [-2.0, 0.0, 2.0] {
                    b.add_cap([cap + d; 3]);
                }
                for i in 0..10 {
                    b.add_piezo(if i == 0 { piezo } else { 0.0 });
                }
                b
            })
            .collect()
    }

    pub(crate) fn both(from: i64, to: i64, cap: [f64; 2], piezo: [f64; 2]) -> Vec<Bucket> {
        let mut v = run(Side::Left, from, to, cap[0], piezo[0]);
        v.extend(run(Side::Right, from, to, cap[1], piezo[1]));
        v
    }

    /// Feeds buckets the way the hub does: one batch per 10 s window.
    pub(crate) fn feed(o: &mut Occupancy, buckets: Vec<Bucket>, mode: BedMode) -> Vec<Closed> {
        let mut by_window: std::collections::BTreeMap<i64, Vec<Bucket>> = Default::default();
        for b in buckets {
            by_window.entry(b.start).or_default().push(b);
        }
        let mut closed = Vec::new();
        for (at, batch) in by_window {
            closed.extend(o.on_buckets(batch, mode));
            closed.extend(o.tick(at + W + 3_000));
        }
        closed
    }

    #[test]
    fn bed_mode_from_profiles() {
        assert_eq!(BedMode::from_zones([]), BedMode::TwoSleepers);
        assert_eq!(BedMode::from_zones([Zone::Left]), BedMode::LeftOnly);
        assert_eq!(BedMode::from_zones([Zone::Right, Zone::Right]), BedMode::RightOnly);
        assert_eq!(BedMode::from_zones([Zone::Left, Zone::Right]), BedMode::TwoSleepers);
        assert_eq!(BedMode::from_zones([Zone::Left, Zone::Both]), BedMode::OneSleeper);
    }

    #[test]
    fn away_and_paused_profiles_are_not_tracked() {
        use crate::schedule::tests::alex;
        let with = |zone: &str, paused: bool, away: bool| {
            let mut p = alex(zone);
            p.is_paused = paused;
            p.is_away = away;
            p
        };
        let mode = |ps: &[crate::schedule::Profile]| BedMode::from_profiles(ps);
        assert_eq!(mode(&[with("left", false, false), with("right", false, true)]), BedMode::LeftOnly);
        assert_eq!(mode(&[with("both", false, true), with("right", false, false)]), BedMode::RightOnly);
        assert_eq!(mode(&[with("both", true, false), with("left", false, false)]), BedMode::LeftOnly);
        // Nobody counts: track both sides, as with no profiles.
        assert_eq!(mode(&[with("left", false, true), with("right", true, false)]), BedMode::TwoSleepers);
        assert_eq!(mode(&[]), BedMode::TwoSleepers);
    }

    #[test]
    fn partner_keeps_one_night_through_away_and_return() {
        use crate::schedule::tests::alex;

        for (away, partner) in [(1, Who::Left), (0, Who::Right)] {
            let dir = files::test_dir("occupancy-away");
            let mut o = Occupancy::load(&dir, Config::default());
            let mut profiles = [alex("left"), alex("right")];
            let mode = o.mode_for(BedMode::from_profiles(&profiles));
            feed(&mut o, both(0, 600, [1000.0; 2], [500.0; 2]), mode);
            o.auto_calibrate(600_000, |_| false);

            // Both trackers have 40 minutes. Only the partner's can continue.
            let mut closed = feed(&mut o, both(600, 3000, [1100.0; 2], [50_000.0; 2]), mode);
            profiles[away].is_away = true;
            let solo = o.mode_for(BedMode::from_profiles(&profiles));
            let plan = o.begin_rebuild(solo, 3_000_000).unwrap();
            assert_eq!(plan.open, vec![(partner, Some(600_000))]);
            closed.extend(feed(&mut o, both(3000, 4200, [1100.0; 2], [50_000.0; 2]), solo));
            o.save(4_200_000).unwrap();
            let mut o = Occupancy::load(&dir, Config::default());

            profiles[away].is_away = false;
            let restored = o.mode_for(BedMode::from_profiles(&profiles));
            let mut cap = [1100.0; 2];
            let mut piezo = [50_000.0; 2];
            cap[away] = 1000.0;
            piezo[away] = 500.0;
            closed.extend(feed(&mut o, both(4200, 11400, cap, piezo), restored));
            closed.extend(feed(&mut o, both(11400, 22200, [1000.0; 2], [500.0; 2]), restored));
            let [early, final_write] = closed.as_slice() else { panic!("{closed:?}") };
            assert!(early.early && !final_write.early);
            assert_eq!((early.who, final_write.who), (partner, partner));
            assert_eq!(early.session, final_write.session);
            assert_eq!(final_write.session.kind, crate::sessions::Kind::Night);
            assert_eq!(final_write.session.stretches, vec![[600_000, 11_400_000]]);
        }
    }

    #[test]
    fn switching_between_distinct_sleepers_clears_old_trackers() {
        let dir = files::test_dir("occupancy-switch");
        let mut o = Occupancy::load(&dir, Config::default());
        feed(&mut o, both(0, 600, [1000.0; 2], [500.0; 2]), BedMode::LeftOnly);
        o.auto_calibrate(600_000, |_| false);
        for (i, mode) in [BedMode::LeftOnly, BedMode::RightOnly, BedMode::OneSleeper].into_iter().enumerate() {
            let start = 600 + i as i64 * 2400;
            feed(&mut o, both(start, start + 2400, [1100.0; 2], [50_000.0; 2]), mode);
            let tracker = o.stored.trackers.of(mode.whos()[0]);
            assert_eq!(tracker.live((start + 2400) * 1000).unwrap().in_at, start * 1000);
        }
        o.set_mode(BedMode::TwoSleepers);
        assert_eq!(o.stored.trackers, Trackers::default());
    }

    #[test]
    fn unknown_until_calibrated_then_tracks_a_nap() {
        let dir = files::test_dir("occupancy");
        let mut o = Occupancy::load(&dir, Config::default());
        // An empty, quiet hour: no baseline yet, so unknown.
        feed(&mut o, both(0, 3600, [1000.0; 2], [500.0; 2]), BedMode::TwoSleepers);
        let v = o.view(3600 * 1000);
        assert_eq!((v.left.state, v.left.why), (State::Unknown, Why::NoBaseline));
        assert!(o.auto_due(3600 * 1000));
        let log = o.auto_calibrate(3600 * 1000, |_| false);
        assert_eq!(log.len(), 2, "{log:?}");
        assert!(o.baseline(Side::Left).is_some() && o.baseline(Side::Right).is_some());
        assert!(!o.auto_due(3600 * 1000 + 1000));

        // Left: 40 minutes in bed (load and pulse); right stays empty.
        let mut closed = feed(&mut o, both(3600, 3600 + 2400, [1100.0, 1000.0], [50_000.0, 500.0]), BedMode::TwoSleepers);
        let v = o.view((3600 + 2400) * 1000);
        assert_eq!((v.left.state, v.left.why), (State::In, Why::Both));
        assert_eq!(v.right.state, State::Out);
        assert!(v.sessions.left.is_some_and(|l| l.in_bed_now));
        assert!(v.sessions.right.is_none());
        // Out for an hour: the nap closes and is logged.
        closed.extend(feed(&mut o, both(6000, 9600, [1000.0; 2], [500.0; 2]), BedMode::TwoSleepers));
        assert_eq!(closed.len(), 1, "{closed:?}");
        assert_eq!(closed[0].who, Who::Left);
        assert_eq!(closed[0].session.kind, crate::sessions::Kind::Nap);
        assert_eq!(closed[0].session.in_bed_ms, 2400 * 1000);
        assert_eq!(closed[0].session.stretches, vec![[3600 * 1000, 6000 * 1000]]);

        // Survives a restart.
        o.save_if_due(9600 * 1000, true);
        let back = Occupancy::load(&dir, Config::default());
        assert_eq!(back.baseline(Side::Left), o.baseline(Side::Left));

        // A baseline saved in the sensor's hundredths loads as °C.
        let file = dir.join("presence.json");
        let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        v["baselines"][0]["bedTemp"] = serde_json::json!(2612.0);
        fs::write(&file, v.to_string()).unwrap();
        let back = Occupancy::load(&dir, Config::default());
        assert_eq!(back.baseline(Side::Left).unwrap().bed_temp, Some(26.12));
        assert_eq!(back.view(9600 * 1000).left.calibration.unwrap().bed_c, Some(26.12));
    }

    #[test]
    fn one_sleeper_rolling_across_is_one_session() {
        let dir = files::test_dir("occupancy-one");
        let mut o = Occupancy::load(&dir, Config::default());
        feed(&mut o, both(0, 600, [1000.0; 2], [500.0; 2]), BedMode::OneSleeper);
        o.auto_calibrate(600 * 1000, |_| false);
        // Left for 30 min, then rolls to the right for 30 min, then gets up.
        let mut closed = feed(&mut o, both(600, 2400, [1100.0, 1000.0], [50_000.0, 500.0]), BedMode::OneSleeper);
        closed.extend(feed(&mut o, both(2400, 4200, [1000.0, 1100.0], [500.0, 50_000.0]), BedMode::OneSleeper));
        closed.extend(feed(&mut o, both(4200, 7200, [1000.0; 2], [500.0; 2]), BedMode::OneSleeper));
        assert_eq!(closed.len(), 1, "{closed:?}");
        assert_eq!(closed[0].who, Who::Bed);
        assert_eq!(closed[0].session.exits, 0);
        assert_eq!(closed[0].session.in_bed_ms, 3600 * 1000);
    }

    #[test]
    fn settings_and_bed_mode_are_kept_and_used() {
        let dir = files::test_dir("occupancy-settings");
        let mut o = Occupancy::load(&dir, Config::default());
        assert_eq!((o.settings(), o.mode_setting()), (Settings::default(), ModeSetting::Auto));
        assert_eq!(o.mode_for(BedMode::LeftOnly), BedMode::LeftOnly);
        // Shortest session 60 min, and one sleeper whatever the profiles say.
        let s = Settings { shortest_minutes: 60, ..Settings::default() };
        assert_eq!(o.set_settings(s, ModeSetting::OneSleeper, 5), Ok(true));
        assert_eq!(o.set_settings(s, ModeSetting::OneSleeper, 6), Ok(false), "nothing changed");
        let on_change = Settings { on_change: crate::sessions::OnChange::Rebuild, ..s };
        assert_eq!(o.set_settings(on_change, ModeSetting::OneSleeper, 7), Ok(false), "onChange alone rebuilds nothing");
        assert!(o.set_settings(Settings { night_minutes: 10, ..s }, ModeSetting::Auto, 8).is_err());
        assert_eq!(o.mode_for(BedMode::LeftOnly), BedMode::OneSleeper);
        let mode = o.mode_for(BedMode::TwoSleepers);
        feed(&mut o, both(0, 600, [1000.0; 2], [500.0; 2]), mode);
        o.auto_calibrate(600 * 1000, |_| false);
        // 40 minutes in bed: under the new shortest session, so dropped.
        let mut closed = feed(&mut o, both(600, 3000, [1100.0, 1000.0], [50_000.0, 500.0]), mode);
        closed.extend(feed(&mut o, both(3000, 6600, [1000.0; 2], [500.0; 2]), mode));
        assert!(closed.is_empty(), "{closed:?}");
        assert!(o.take_hindsight().is_none());
        let v = o.view(6600 * 1000);
        assert_eq!((v.bed_mode, v.bed_mode_setting), (BedMode::OneSleeper, ModeSetting::OneSleeper));

        // Survives a restart.
        let back = Occupancy::load(&dir, Config::default());
        assert_eq!((back.settings(), back.mode_setting()), (on_change, ModeSetting::OneSleeper));
        let plan = { back }.begin_rebuild(BedMode::OneSleeper, 6600 * 1000).unwrap();
        assert_eq!(plan.settings_changed_ms, Some(5));
        assert_eq!(plan.open, vec![(Who::Bed, None)]);
    }

    #[test]
    fn guard_rejects_a_laundry_pile_and_manual_overrides() {
        let dir = files::test_dir("occupancy-guard");
        let mut o = Occupancy::load(&dir, Config::default());
        feed(&mut o, both(0, 600, [1000.0; 2], [500.0; 2]), BedMode::TwoSleepers);
        o.auto_calibrate(600 * 1000, |_| false);
        let first = o.baseline(Side::Left).cloned().unwrap();
        // A day later: a heavy, still pile all day (no pulse).
        let day = DAY_MS / 1000;
        feed(&mut o, both(day, day + 3600, [1100.0, 1000.0], [500.0; 2]), BedMode::TwoSleepers);
        let now = (day + 3600) * 1000;
        let log = o.auto_calibrate(now, |_| false);
        assert!(log.iter().any(|l| l.starts_with("left: baseline rejected")), "{log:?}");
        assert_eq!(o.baseline(Side::Left), Some(&first));
        assert_eq!(o.view(now).left.last_rejected.map(|r| r.channel), Some("out"));
        // The owner says the bed is empty: always accepted.
        o.calibrate_now(&[Side::Left], now).unwrap();
        let b = o.baseline(Side::Left).unwrap();
        assert!(b.manual && (b.channels[0].mean - 1100.0).abs() < 1e-9);
        assert!(o.view(now).left.calibration.is_some_and(|c| c.manual && !c.stale));
        // Not enough data: refused, nothing changes.
        assert!(o.calibrate_now(&[Side::Right], now + DAY_MS).is_err());
    }

    #[test]
    fn daytime_follows_the_time_zone() {
        let f = daytime(Some("Europe/London"));
        let noon: jiff::Timestamp = "2026-12-09T12:00:00Z".parse().unwrap();
        let night: jiff::Timestamp = "2026-12-09T23:00:00Z".parse().unwrap();
        assert!(f(noon.as_millisecond()));
        assert!(!f(night.as_millisecond()));
        assert!(!daytime(None)(noon.as_millisecond()));
    }
}
