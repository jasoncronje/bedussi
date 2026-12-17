//! Schedules: the hub runs each profile's night itself, so the bed follows
//! the plan without the phone and without Eight Sleep's software.
//!
//! This is the temperature part of BedussiKit's `SimulatedHub` (and of
//! `Profile`, `NightPlan` and `Alarm` there), ported so both behave alike:
//! a three-phase night by the clock, the warm-up before an alarm, Cool fast,
//! naps and Away. Alarms vibrate, sound through the speaker, end the night
//! and warm the bed. Tap gestures run their side's action here too (`crate::taps`).
//!
//! Times are wall-clock times in the bed's time zone, which the app sets.
//! Without one nothing is scheduled. Instants are Unix milliseconds.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use frank_proto::Side;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, civil};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::clock::ClockView;
use crate::control::{MANUAL_ON_SECONDS, ProfileConflict, Zone};
use crate::files;
use crate::speaker::AlarmSound;
use crate::taps::{Gesture, SideTaps, Tap, TapAction, TapSettings};

pub mod follow_sleep;
pub mod night_start;
pub mod presets;
pub mod prime;
pub mod routines;
pub mod runtime;
pub mod watch;
mod naps;
mod wakes;
pub use presets::{BaseAutomation, BaseMove, BasePreset};
pub use prime::{Conditions, DailyPrime, Presence};
pub use routines::Routine;
pub mod bedtime_sound;
pub use bedtime_sound::BedtimeSound;
pub use watch::{Report, SideReport};

const MINUTE_MS: i64 = 60_000;
const MAX_PROFILES: usize = 8;
const MAX_ALARMS: usize = 16;
/// An alarm ends a night only when it rings within this long after bedtime.
const ALARM_WINDOW_MS: i64 = 16 * 60 * MINUTE_MS;

/// A wall-clock time, minutes after midnight. Matches BedussiKit's `TimeOfDay`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeOfDay {
    pub minutes: i32,
}

impl TimeOfDay {
    fn on(self, date: civil::Date, tz: &TimeZone) -> Option<i64> {
        let m = self.minutes.rem_euclid(1440);
        let time = date.at(i8::try_from(m / 60).ok()?, i8::try_from(m % 60).ok()?, 0, 0);
        Some(time.to_zoned(tz.clone()).ok()?.timestamp().as_millisecond())
    }
}

/// Fields the hub does not use are kept as the app sent them (`extra`), so
/// the app gets its profiles back whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NightPlan {
    pub bedtime: TimeOfDay,
    pub bedtime_level: i32,
    pub night_level: i32,
    pub dawn_level: i32,
    pub lead_minutes: i32,
    pub night_after_minutes: i32,
    pub dawn_after_minutes: i32,
    pub off_after_alarm_minutes: i32,
    pub fallback_minutes: i32,
    /// Follow sleep's old switch, from apps and files of when it was one:
    /// read and dropped, as every night now follows sleep.
    #[serde(default, rename = "followSleep", skip_serializing)]
    pub old_follow_sleep: Option<serde::de::IgnoredAny>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Bedtime,
    Night,
    Dawn,
}

impl NightPlan {
    fn phase(&self, minutes_after_bedtime: i64) -> Phase {
        let night = i64::from(self.night_after_minutes);
        if minutes_after_bedtime < night {
            Phase::Bedtime
        } else if minutes_after_bedtime < night + i64::from(self.dawn_after_minutes) {
            Phase::Night
        } else {
            Phase::Dawn
        }
    }

    fn level(&self, phase: Phase) -> i32 {
        match phase {
            Phase::Bedtime => self.bedtime_level,
            Phase::Night => self.night_level,
            Phase::Dawn => self.dawn_level,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alarm {
    pub id: String,
    pub time: TimeOfDay,
    /// 1 is Sunday, as in `Calendar`. Empty means once.
    pub weekdays: Vec<i8>,
    pub is_enabled: bool,
    #[serde(default = "yes")]
    pub vibrates: bool,
    /// 1 to 100.
    #[serde(default = "default_intensity")]
    pub vibration_intensity: i32,
    /// `double` or `rise`.
    #[serde(default = "default_pattern")]
    pub vibration_pattern: String,
    pub thermal_wake_minutes: i32,
    pub thermal_wake_level: i32,
    /// A sound from `speaker.soundscapes` played on the speaker while the
    /// alarm rings. Absent is silent.
    #[serde(default, rename = "soundID", skip_serializing_if = "Option::is_none")]
    pub sound_id: Option<String>,
    /// The sound's volume, 0 to 100, apart from the speaker's (sleep
    /// sounds) volume. Absent uses the speaker's volume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_volume: Option<i32>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn yes() -> bool {
    true
}

fn default_intensity() -> i32 {
    50
}

fn default_pattern() -> String {
    "rise".into()
}

impl Alarm {
    fn warmup_started(&self, now: i64, fire: i64) -> bool {
        self.thermal_wake_minutes > 0 && now >= fire - i64::from(self.thermal_wake_minutes) * MINUTE_MS
    }

    /// The first time this alarm rings strictly after `after`.
    fn next_fire(&self, after: i64, tz: &TimeZone) -> Option<i64> {
        if !self.is_enabled {
            return None;
        }
        let day = local_date(after, tz)?;
        for offset in 0..=7 {
            let candidate = self.time.on(day.checked_add(offset.days()).ok()?, tz)?;
            if candidate > after
                && (self.weekdays.is_empty() || self.weekdays.contains(&weekday(candidate, tz)?))
            {
                return Some(candidate);
            }
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub zone: Zone,
    pub is_paused: bool,
    pub is_away: bool,
    pub night: NightPlan,
    pub alarms: Vec<Alarm>,
    /// A nap in progress ends here (Unix ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nap_ends_at: Option<f64>,
    /// Only set when manual Off narrowed a two-sided nap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nap_zone: Option<Zone>,
    /// What the profile asks of the Base. Absent: nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<BaseAutomation>,
    /// What tap gestures do on this profile's sides while it is the
    /// unpaused profile there. Absent on a save keeps what the profile had
    /// (an app from before per-profile taps); a new profile gets the
    /// defaults. A stored profile from before gets its side's taps on load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taps: Option<SideTaps>,
    /// Bedtime routines (`routines`). Absent on a save keeps what the
    /// profile had (an app from before routines).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routines: Option<Vec<Routine>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Profile {
    /// Hash the stored profile, including alarm changes made by the scheduler.
    /// The revision only travels on the wire, never in schedule.json.
    pub(crate) fn revision(&self) -> String {
        files::sha256_hex(&serde_json::to_vec(self).expect("profile is JSON"))
    }

    fn is_running(&self) -> bool {
        !self.is_paused && !self.is_away
    }

    fn nap_end(&self) -> Option<i64> {
        #[allow(clippy::cast_possible_truncation)]
        self.nap_ends_at.map(|ms| ms as i64)
    }

    /// The first alarm that ends this night and the resulting shutoff time.
    fn night_alarm(&self, bedtime: i64, tz: &TimeZone) -> Option<(i64, i64)> {
        let fire = self.alarms.iter().filter_map(|a| a.next_fire(bedtime, tz)).min()?;
        let end = fire + i64::from(self.night.off_after_alarm_minutes) * MINUTE_MS;
        (fire < bedtime + ALARM_WINDOW_MS).then_some((fire, end))
    }

    /// Where the night running at `now` counts its phases from (bedtime, or
    /// an early start, `night_start`), and its end. A night runs from the
    /// lead-in before bedtime (or the early start) until a while after the
    /// morning's alarm, or for `fallback_minutes` when no alarm ends it.
    fn night_at(&self, now: i64, tz: &TimeZone, stored: &Stored) -> Option<(i64, i64)> {
        self.running_night(now, tz, stored).map(|(origin, end, _)| (origin, end))
    }

    /// `night_at`, with the routine that set the night. When two nights
    /// overlap the later one runs.
    fn running_night(
        &self,
        now: i64,
        tz: &TimeZone,
        stored: &Stored,
    ) -> Option<(i64, i64, &Routine)> {
        let early = night_start::early_for(&stored.night_start, self);
        let mut running = None;
        for night in self.nights_near(now, tz) {
            let bedtime = night.bedtime;
            let early = early.filter(|e| e.bedtime_ms == bedtime).map(|e| e.start_ms);
            let lead_in = bedtime - i64::from(self.night.lead_minutes) * MINUTE_MS;
            let start = early.map_or(lead_in, |e| e.min(lead_in));
            let end = stored
                .saved_end(self, bedtime)
                .or_else(|| self.night_alarm(bedtime, tz).map(|(_, end)| end))
                .unwrap_or_else(|| bedtime + i64::from(self.night.fallback_minutes) * MINUTE_MS);
            if now >= start && now < end {
                running = Some((early.unwrap_or(bedtime), end, night.routine));
            }
        }
        running
    }

    /// The phase and level the night asks for at `now`: by `follow` (the
    /// nights of `follow_sleep`, which falls back to the clock itself).
    fn target(
        &self,
        now: i64,
        tz: &TimeZone,
        stored: &Stored,
    ) -> Option<(Phase, i32)> {
        let (origin, _, routine) = self.running_night(now, tz, stored)?;
        let clock = self.night.phase((now - origin).div_euclid(MINUTE_MS));
        let phase = follow_sleep::phase(&stored.follow_sleep, self, origin, clock);
        let level = if phase == Phase::Bedtime { self.bedtime_level(Some(routine)) } else { self.night.level(phase) };
        Some((phase, level))
    }

    /// Clamps what the app sent to what the hub accepts.
    fn checked(mut self, min_level: i32, max_level: i32) -> Result<Profile, String> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() || self.name.chars().count() > 64 {
            return Err("a profile needs a name of 1 to 64 characters".into());
        }
        if self.id.is_empty() || self.id.len() > 64 {
            return Err("a profile needs an id".into());
        }
        if self.alarms.len() > MAX_ALARMS {
            return Err(format!("a profile can have at most {MAX_ALARMS} alarms"));
        }
        let n = &mut self.night;
        n.bedtime.minutes = n.bedtime.minutes.rem_euclid(1440);
        for level in [&mut n.bedtime_level, &mut n.night_level, &mut n.dawn_level] {
            *level = (*level).clamp(min_level, max_level);
        }
        n.lead_minutes = n.lead_minutes.clamp(0, 240);
        n.night_after_minutes = n.night_after_minutes.clamp(0, 1440);
        n.dawn_after_minutes = n.dawn_after_minutes.clamp(0, 1440);
        n.off_after_alarm_minutes = n.off_after_alarm_minutes.clamp(0, 240);
        n.fallback_minutes = n.fallback_minutes.clamp(30, 1440);
        for a in &mut self.alarms {
            a.time.minutes = a.time.minutes.rem_euclid(1440);
            a.weekdays.retain(|d| (1..=7).contains(d));
            a.weekdays.sort_unstable();
            a.weekdays.dedup();
            a.thermal_wake_minutes = a.thermal_wake_minutes.clamp(0, 120);
            a.thermal_wake_level = a.thermal_wake_level.clamp(min_level, max_level);
            a.vibration_intensity = a.vibration_intensity.clamp(1, 100);
            if !["double", "rise"].contains(&a.vibration_pattern.as_str()) {
                a.vibration_pattern = default_pattern();
            }
        }
        if let Some(routines) = self.routines.take() {
            if routines.len() > routines::MAX_ROUTINES {
                return Err(format!("a profile can have at most {} routines", routines::MAX_ROUTINES));
            }
            let routines: Vec<Routine> =
                routines.into_iter().map(|r| r.checked(min_level, max_level)).collect::<Result<_, _>>()?;
            self.routines = Some(routines);
        }
        Ok(self)
    }
}

fn local_date(ms: i64, tz: &TimeZone) -> Option<civil::Date> {
    Some(Timestamp::from_millisecond(ms).ok()?.to_zoned(tz.clone()).date())
}

fn weekday(ms: i64, tz: &TimeZone) -> Option<i8> {
    Some(
        Timestamp::from_millisecond(ms)
            .ok()?
            .to_zoned(tz.clone())
            .weekday()
            .to_sunday_one_offset(),
    )
}

/// Marks a refusal because of another profile; the API answers 409.
pub const OWNERS_CHANGED: &str = "Profile owners changed. Review the current profiles and try again.";
pub const CONFLICT: &str = "is already on";

/// Where two profiles would both run: at most one active (not paused)
/// profile may have a side, and Away does not free it. `None` when they don't
/// conflict.
fn shared_zone(a: &Profile, b: &Profile) -> Option<Zone> {
    if a.is_paused || b.is_paused {
        return None;
    }
    let shared: Vec<Side> = a.zone.sides().iter().copied().filter(|s| b.zone.sides().contains(s)).collect();
    match shared.as_slice() {
        [] => None,
        [Side::Left] => Some(Zone::Left),
        [Side::Right] => Some(Zone::Right),
        _ => Some(Zone::Both),
    }
}

fn conflict_message(profile: &Profile, other: &Profile) -> String {
    let place = match shared_zone(profile, other) {
        Some(Zone::Left) => "the left side",
        Some(Zone::Right) => "the right side",
        _ => "both sides",
    };
    let name = other.name.trim();
    format!("{name} {CONFLICT} {place}. Pause {name} first, or pick another side for {}.", profile.name.trim())
}

/// Marks a refusal because another profile has the name; the API answers 409.
pub const NAME_TAKEN: &str = "There's already a profile called";

/// A profile name as the hub compares them: trimmed, any case.
#[must_use]
pub fn name_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// `name`, or `name 2`, `name 3`… : the first that no name in `taken`
/// has (compared with [`name_key`]), at most 64 characters.
#[must_use]
pub fn unique_name<'a>(name: &str, taken: impl IntoIterator<Item = &'a str> + Clone) -> String {
    let name = name.trim();
    let free = |n: &str| !taken.clone().into_iter().any(|t| name_key(t) == name_key(n));
    if free(name) {
        return name.to_owned();
    }
    (2..)
        .map(|i| {
            let suffix = format!(" {i}");
            let keep = 64 - suffix.chars().count();
            format!("{}{suffix}", name.chars().take(keep).collect::<String>().trim_end())
        })
        .find(|n| free(n))
        .expect("some number is free")
}

/// Profiles sharing a name, as stored (an older hub could store them). The
/// hub keeps and runs them; the app shows them so one can be renamed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameClash {
    pub name: String,
    pub profile_ids: Vec<String>,
}

#[must_use]
pub fn name_clashes(profiles: &[Profile]) -> Vec<NameClash> {
    let mut out: Vec<NameClash> = Vec::new();
    for (i, a) in profiles.iter().enumerate() {
        let key = name_key(&a.name);
        if profiles[..i].iter().any(|b| name_key(&b.name) == key) {
            continue;
        }
        let ids: Vec<String> = profiles[i..].iter().filter(|b| name_key(&b.name) == key).map(|b| b.id.clone()).collect();
        if ids.len() > 1 {
            out.push(NameClash { name: a.name.trim().to_owned(), profile_ids: ids });
        }
    }
    out
}

/// Two active profiles on the same side, as stored. The hub runs them as it
/// finds them and never pauses one by itself; the app shows them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub profile_ids: [String; 2],
    pub zone: Zone,
}

#[must_use]
pub fn conflicts(profiles: &[Profile]) -> Vec<Conflict> {
    let mut out = Vec::new();
    for (i, a) in profiles.iter().enumerate() {
        for b in &profiles[i + 1..] {
            if let Some(zone) = shared_zone(a, b) {
                out.push(Conflict { profile_ids: [a.id.clone(), b.id.clone()], zone });
            }
        }
    }
    out
}

fn side_index(side: Side) -> usize {
    usize::from(side == Side::Right)
}

/// What the schedule wants frank to do with one side. `seconds` 0 is off;
/// otherwise the side runs that long unless told again. `level` None keeps
/// the side's current set point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effect {
    pub side: Side,
    pub level: Option<i32>,
    pub seconds: u32,
}

/// An alarm's vibration on one side, due at `at_ms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buzz {
    pub side: Side,
    pub intensity: i32,
    pub pattern: String,
    pub seconds: u32,
    pub at_ms: i64,
}

/// How long one vibration command lasts. An alarm rings longer: the hub
/// sends another before this runs out, until the alarm is stopped or
/// [`RING_MS`] passes.
pub const BUZZ_SECONDS: u32 = 180;
/// An alarm rings (vibrates and sounds) until stopped, snoozed or this
/// long after it started, so a bed nobody stops does not vibrate all day.
const RING_MS: i64 = 30 * MINUTE_MS;

/// A buzz frank missed is retried for this long after the alarm rang.
const BUZZ_RETRY_MS: i64 = 2 * MINUTE_MS;

/// The alarm id a preview rings under. Previews are not listed as ringing.
pub const PREVIEW: &str = "preview";
/// Why a preview was refused while an alarm rings.
pub const PREVIEW_BUSY: &str = "an alarm is ringing";
const PREVIEW_MIN_SECONDS: i32 = 3;
/// As long as a real alarm vibrates. The app renews a preview that should
/// play on, and stops it with `stopAlarm` for [`PREVIEW`].
const PREVIEW_MAX_SECONDS: i32 = 180;

/// What a preview rings: an alarm's vibration and sound, for a few seconds.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    #[serde(default = "yes")]
    pub vibrates: bool,
    #[serde(default = "default_intensity")]
    pub vibration_intensity: i32,
    #[serde(default = "default_pattern")]
    pub vibration_pattern: String,
    #[serde(default, rename = "soundID")]
    pub sound_id: Option<String>,
    #[serde(default)]
    pub sound_volume: Option<i32>,
    #[serde(default = "default_preview_seconds")]
    pub seconds: i32,
}

fn default_preview_seconds() -> i32 {
    10
}

/// An upcoming wake that no side of the profile will ring. A repeating
/// phone alert can skip this weekday once and resume on the next date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedAlarm {
    profile_id: String,
    alarm_id: String,
    fire_ms: i64,
    weekday: i8,
    next_week_ms: Option<i64>,
}

/// An alarm ringing or snoozed, as the API shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveAlarm {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_nap: bool,
    /// A scheduled alarm ID or the UUID of this nap wake.
    pub id: String,
    /// `left`, `right` or both, in that order.
    pub sides: Vec<&'static str>,
    /// When it started ringing (Unix ms). Null while snoozed.
    pub started_at_ms: Option<i64>,
    /// It rings until here (Unix ms). Null while snoozed.
    pub ringing_until_ms: Option<i64>,
    /// Snoozed: it rings again here (Unix ms).
    pub snoozed_until_ms: Option<i64>,
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Right => "right",
    }
}

/// What a tap asks frank to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapEffect {
    /// frank's `ALARM_CLEAR`. It has no side, so a partner's alarm that
    /// should keep ringing comes back through `take_buzzes`.
    StopAlarm,
    /// One target, with each controller's own countdown after Cool fast.
    SetBoth { level: i32, seconds: [Option<u32>; 2] },
    /// A manual level change on one side, within the limits.
    SetLevel { side: Side, level: i32 },
    /// A tap ends cooling and restores the nap or night countdown.
    SetLevelFor { side: Side, level: i32, seconds: u32 },
}

/// What rings for an alarm on one side.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ring {
    nap_owner: Option<String>,
    alarm: String,
    /// The bed vibrates. Without it only the sound rings.
    vibrates: bool,
    sound: Option<String>,
    /// 0 to 100; none plays at the speaker's volume.
    volume: Option<i32>,
}

/// An alarm ringing on one side. `buzz` says when it started and for how
/// long, whether or not the bed vibrates.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ringing {
    ring: Ring,
    buzz: Buzz,
    until: i64,
    /// When frank's last vibration command runs out; the next is sent then.
    next_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NightEnd {
    profile_id: String,
    bedtime_ms: i64,
    end_ms: i64,
}

/// What survives a restart: the profiles, the time zone, tap actions and
/// the Base's presets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    pub time_zone: Option<String>,
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub taps: TapSettings,
    /// The daily prime's setting and last result.
    #[serde(default, rename = "dailyPrime")]
    pub prime: prime::Stored,
    /// The Base's presets, shared by the bed. A schedule saved before the
    /// hub stored presets starts with the built-ins.
    #[serde(default = "presets::built_in")]
    pub presets: Vec<BasePreset>,
    /// Night start's mode and the early starts it made.
    #[serde(default)]
    pub night_start: night_start::Stored,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    night_ends: Vec<NightEnd>,
    /// The nights of profiles that follow sleep (`follow_sleep`).
    #[serde(default)]
    pub follow_sleep: Vec<follow_sleep::SleepNight>,
}

impl Stored {
    fn saved_end(&self, profile: &Profile, bedtime: i64) -> Option<i64> {
        self.night_ends.iter()
            .find(|e| e.profile_id == profile.id && e.bedtime_ms == bedtime)
            .map(|e| e.end_ms)
    }

    /// Save the end with the disabled alarm, even when the delay is zero.
    /// A later alarm must not extend a night that the first one already ended.
    fn consume_once(&mut self, pi: usize, ai: usize, fire: i64, tz: &TimeZone) {
        let p = &self.profiles[pi];
        for night in p.nights_near(fire, tz) {
            let bedtime_ms = night.bedtime;
            if bedtime_ms < fire
                && self.saved_end(p, bedtime_ms).is_none()
                && let Some((first, end_ms)) = p.night_alarm(bedtime_ms, tz)
                && first == fire
            {
                self.night_ends.push(NightEnd { profile_id: p.id.clone(), bedtime_ms, end_ms });
            }
        }
        self.profiles[pi].alarms[ai].is_enabled = false;
    }
}

impl Default for Stored {
    fn default() -> Self {
        Stored {
            time_zone: None,
            profiles: Vec::new(),
            taps: TapSettings::default(),
            prime: prime::Stored::default(),
            presets: presets::built_in(),
            night_start: night_start::Stored::default(),
            night_ends: Vec::new(),
            follow_sleep: Vec::new(),
        }
    }
}

/// What the API shows of the schedule.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub time_zone: Option<String>,
    pub profiles: Vec<Profile>,
    /// Per side, left then right: Cool fast runs until here (Unix ms).
    pub cool_fast_until_ms: [Option<i64>; 2],
    /// Whether the clock is trusted to run schedules (`crate::clock`).
    /// Absent until control mode checks it.
    pub clock: Option<ClockView>,
    /// Per side, left then right: an alarm rings (vibrates, sounds, or both)
    /// until here (Unix ms).
    pub alarm_ringing_until_ms: [Option<i64>; 2],
    /// Per side, left then right: when the next alarm rings there (Unix ms,
    /// `Scheduler::next_alarms`). Filled by `api::publish`.
    pub next_alarms_ms: [Option<i64>; 2],
    pub skipped_alarms: Vec<SkippedAlarm>,
    /// Alarms ringing or snoozed, by alarm. Previews are left out.
    pub alarms: Vec<ActiveAlarm>,
    /// What each tap gesture does, per side.
    pub taps: TapSettings,
    /// The daily prime's setting and last result.
    pub daily_prime: prime::View,
    /// The Base's presets, shared by the bed.
    pub presets: Vec<BasePreset>,
    /// Active profiles sharing a side (`conflicts`). Empty normally.
    pub profile_conflicts: Vec<Conflict>,
    /// Profiles sharing a name (`name_clashes`). Empty normally.
    pub profile_name_clashes: Vec<NameClash>,
    /// Night start's mode and the nights it started early.
    pub night_start: night_start::Stored,
    /// Tonight for each profile that follows sleep: when Night and Dawn
    /// started and why (`follow_sleep`).
    pub follow_sleep: Vec<follow_sleep::SleepNight>,
    /// Per side, left then right: the sleep detector's last verdict, null
    /// when none arrived in the last 5 minutes. Filled by `api::publish`.
    pub sleep_verdicts: [Option<follow_sleep::Verdict>; 2],
    /// Per side, left then right: the stage the side's profile runs now
    /// (`Scheduler::stages`), null when nothing runs. Filled by `api::publish`.
    pub profile_stages: [Option<RunningStage>; 2],
}

/// What a profile is running on a side now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Bedtime,
    Night,
    Dawn,
    /// An alarm's warm-up has started, or the alarm rings or is snoozed.
    Alarm,
    Nap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningStage {
    pub stage: Stage,
    pub profile_id: String,
    pub profile_name: String,
}

pub struct Scheduler {
    stored: Stored,
    tz: Option<TimeZone>,
    path: Option<PathBuf>,
    /// A manual change holds until the scheduled phase or its level changes.
    applied: HashMap<String, (Phase, i32)>,
    /// Owners at the last tick. Several edits can swap sides between ticks.
    tick_owners: [Option<String>; 2],
    wakes: wakes::Progress,
    cool_fast_until: [Option<i64>; 2],
    /// Target before the first cooling command, retained across extensions.
    before_cooling: [Option<i32>; 2],
    /// Effects frank did not take, sent again at the next tick.
    pending: [Option<Effect>; 2],
    /// Vibrations due, taken by `take_buzzes`.
    buzzes: Vec<Buzz>,
    /// A nap and a regular alarm can overlap on the same side.
    ringing: Vec<Ringing>,
    /// Snoozed alarms, ringing again at `at_ms`.
    snoozes: Vec<(Ring, Buzz)>,
    prime_rt: prime::Runtime,
    /// A Base move due, taken by `take_base_move`.
    base_move: Option<BaseMove>,
    last_ms: i64,
    clock: Option<ClockView>,
    /// Per side: the last time the bed was turned on by hand (Unix ms),
    /// for night start (`night_start`).
    manual_on: [Option<i64>; 2],
    /// Per side: the last wake signal not yet taken by presence (an alarm
    /// stopped there, or the bed turned off by hand), for sleep sessions.
    woke: [Option<i64>; 2],
    /// Sides whose alarm was stopped (not snoozed): the night ends there now,
    /// as a manual Off. Taken by `take_stop_offs`.
    stop_offs: Vec<Side>,
    /// The night's progress across a restart (`runtime`).
    book: runtime::Book,
    /// Sleep verdicts and presence, for `follow_sleep`.
    follow: follow_sleep::Inputs,
    /// Sounds at bedtime (`bedtime_sound`).
    sounds: bedtime_sound::Book,
    /// What frank is checked against, per side (`watch`).
    watcher: watch::Watcher,
}

fn time_zone(name: &str) -> Result<TimeZone, String> {
    jiff::tz::db()
        .get(name)
        .map_err(|_| format!("unknown time zone {name:?}"))
}

impl Scheduler {
    /// Loads `dir/schedule.json`. The night's progress is in another file,
    /// put back by [`Scheduler::restore_runtime`] (`runtime`).
    pub fn load(dir: &Path, now_ms: i64) -> io::Result<Scheduler> {
        let path = dir.join("schedule.json");
        let stored = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Stored::default(),
            Err(e) => return Err(e),
        };
        let mut s = Scheduler::new(stored, now_ms);
        s.path = Some(path);
        // Profiles from before per-profile taps take their side's.
        // The tap defaults from before 2026-12-12 become today's.
        s.stored.taps = s.stored.taps.upgraded();
        let taps = s.stored.taps;
        for p in &mut s.stored.profiles {
            p.taps = Some(p.taps.map_or_else(|| taps.side_taps(p.zone.sides()[0]), SideTaps::upgraded));
            p.upgrade_legacy_bedtime();
        }
        Ok(s)
    }

    fn new(stored: Stored, now_ms: i64) -> Scheduler {
        let tz = stored.time_zone.as_deref().and_then(|n| time_zone(n).ok());
        Scheduler {
            stored,
            tz,
            path: None,
            applied: HashMap::new(),
            tick_owners: [None, None],
            wakes: wakes::Progress::default(),
            cool_fast_until: [None; 2],
            before_cooling: [None; 2],
            pending: [None; 2],
            buzzes: Vec::new(),
            ringing: Vec::new(),
            snoozes: Vec::new(),
            prime_rt: prime::Runtime::default(),
            base_move: None,
            last_ms: now_ms,
            clock: None,
            manual_on: [None; 2],
            woke: [None; 2],
            stop_offs: Vec::new(),
            book: runtime::Book::default(),
            follow: follow_sleep::Inputs::default(),
            sounds: bedtime_sound::Book::default(),
            watcher: watch::Watcher::default(),
        }
    }

    #[must_use]
    pub fn view(&self) -> View {
        View {
            time_zone: self.stored.time_zone.clone(),
            profiles: self.stored.profiles.clone(),
            cool_fast_until_ms: self.cool_fast_until,
            clock: self.clock,
            alarm_ringing_until_ms: Side::BOTH.map(|side| {
                self.ringing.iter().filter(|r| r.buzz.side == side && r.ring.alarm != PREVIEW).map(|r| r.until).max()
            }),
            next_alarms_ms: [None, None],
            skipped_alarms: Vec::new(),
            alarms: self.active_alarms(),
            taps: self.stored.taps,
            daily_prime: self.prime_view(),
            presets: self.stored.presets.clone(),
            profile_conflicts: conflicts(&self.stored.profiles),
            profile_name_clashes: name_clashes(&self.stored.profiles),
            night_start: self.stored.night_start.clone(),
            follow_sleep: self.stored.follow_sleep.clone(),
            sleep_verdicts: [None, None],
            profile_stages: [None, None],
        }
    }

    fn active_alarms(&self) -> Vec<ActiveAlarm> {
        let mut out: Vec<ActiveAlarm> = Vec::new();
        let mut add = |ring: &Ring, side: Side, started: Option<i64>, until: Option<i64>, snoozed: Option<i64>| {
            if let Some(a) = out.iter_mut().find(|a| a.id == ring.alarm) {
                a.sides.push(side_name(side));
                a.sides.sort_by_key(|s| *s != "left");
                a.sides.dedup();
            } else {
                out.push(ActiveAlarm {
                    id: ring.alarm.clone(),
                    profile_id: ring.nap_owner.clone(),
                    is_nap: ring.nap_owner.is_some(),
                    sides: vec![side_name(side)],
                    started_at_ms: started,
                    ringing_until_ms: until,
                    snoozed_until_ms: snoozed,
                });
            }
        };
        for r in self.ringing.iter().filter(|r| r.ring.alarm != PREVIEW) {
            add(&r.ring, r.buzz.side, Some(r.buzz.at_ms), Some(r.until), None);
        }
        for (r, b) in &self.snoozes {
            add(r, b.side, None, None, Some(b.at_ms));
        }
        out
    }

    fn save(&self) -> Result<(), String> {
        self.write_schedule(&self.stored)
    }

    fn write_schedule(&self, stored: &Stored) -> Result<(), String> {
        let Some(path) = &self.path else { return Ok(()) };
        let bytes = serde_json::to_vec_pretty(stored).map_err(|e| e.to_string())?;
        files::write_atomic(path, &bytes).map_err(|e| format!("saving the schedule: {e}"))
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.stored
            .profiles
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case(id))
    }

    /// A missing revision can only create a new profile. A deleted profile
    /// must not reappear when another phone submits an old editor.
    pub(crate) fn matches_revision(&self, id: &str, expected: Option<&str>) -> bool {
        match self.index(id) {
            Some(i) => expected.is_some_and(|token| self.stored.profiles[i].revision() == token),
            None => expected.is_none(),
        }
    }

    /// The unpaused profile that has `side`.
    fn owner(&self, side: Side) -> Option<&Profile> {
        self.stored
            .profiles
            .iter()
            .find(|p| !p.is_paused && p.zone.sides().contains(&side))
    }

    /// Resolve intent before dispatch. Record each hardware acknowledgement
    /// separately: a rejected Off must never silence that side's alarm.
    pub fn manual_zone(&self, requested: Zone) -> Zone {
        if self.owner(Side::Left).is_some_and(|p| p.is_running() && p.zone == Zone::Both) {
            Zone::Both
        } else {
            requested
        }
    }

    /// The level a side starts at when it is switched on by hand or for a
    /// nap: the bedtime level of `profile_id`, else of the side's owner, else
    /// 0. Without it frank starts at its own default, +10. The bedtime level
    /// is that of the night running at `now`, else of the next one, so a
    /// routine's level counts on its nights.
    #[must_use]
    pub fn start_level(&self, side: Side, profile_id: Option<&str>, now: i64, limits: (i32, i32)) -> i32 {
        profile_id
            .and_then(|id| self.index(id))
            .map(|i| &self.stored.profiles[i])
            .or_else(|| self.owner(side))
            .map_or(0, |p| {
                let Some(tz) = &self.tz else { return p.night.bedtime_level };
                let routine = match p.running_night(now, tz, &self.stored) {
                    Some((_, _, r)) => Some(r),
                    None => p.next_bedtime(now, tz).and_then(|b| p.routine_for(b, tz)),
                };
                p.bedtime_level(routine)
            })
            .clamp(limits.0, limits.1)
    }

    /// Never leave frank at maximum cooling past the override deadline.
    fn on_seconds(&self, profile: Option<&Profile>, side: Side, now: i64) -> u32 {
        self.scheduled_seconds(profile, side, now).unwrap_or(MANUAL_ON_SECONDS)
    }

    fn scheduled_seconds(&self, profile: Option<&Profile>, side: Side, now: i64) -> Option<u32> {
        if let Some(end) = self.cool_fast_until[side_index(side)].filter(|&end| end > now) {
            return Some(Self::remaining_seconds(end, now));
        }
        self.night_or_nap_seconds(profile, side, now)
    }

    pub fn duration_after_cooling(&self, side: Side, now: i64) -> Option<u32> {
        self.cool_fast_until[side_index(side)]?;
        self.night_or_nap_seconds(self.owner(side), side, now)
    }

    fn night_or_nap_seconds(&self, profile: Option<&Profile>, side: Side, now: i64) -> Option<u32> {
        let p = profile?;
        let night = self.tz.as_ref().and_then(|tz| p.night_at(now, tz, &self.stored)).map(|(_, end)| end);
        let nap = p.nap_end_on(side);
        let end = night.max(nap).filter(|&e| e > now)?;
        if nap == Some(end) {
            return Some(Self::remaining_seconds(end, now));
        }
        Some(u32::try_from((end - now) / 1000).ok()?.clamp(60, 24 * 3600))
    }

    /// Round up to frank's next whole second, even in the last minute.
    fn remaining_seconds(until: i64, now: i64) -> u32 {
        u32::try_from((until - now + 999) / 1000).unwrap_or(0)
    }

    // MARK: Commands

    pub fn set_time_zone(&mut self, name: &str) -> Result<(), String> {
        let tz = time_zone(name)?;
        self.stored.time_zone = Some(name.to_owned());
        self.tz = Some(tz);
        self.applied.clear();
        self.book.invalidate();
        self.save()
    }

    /// Adds or replaces a profile. `isPaused` is the app's. Refuses a new
    /// profile, a resume or a side change that would make it active on a side
    /// another active profile has. A conflict already stored (an older hub
    /// could store one) doesn't block other edits. Refuses a new profile or
    /// a rename onto another profile's name (trimmed, any case); a name
    /// already shared by stored profiles can be saved unchanged.
    pub fn save_profile(&mut self, profile: Profile, limits: (i32, i32)) -> Result<(), String> {
        self.edit_profile(profile, None, limits)
    }

    pub fn claim_profile(
        &mut self,
        mut profile: Profile,
        conflicts: &[ProfileConflict],
        limits: (i32, i32),
    ) -> Result<(), String> {
        profile.is_paused = false;
        self.edit_profile(profile, Some(conflicts), limits)
    }

    fn edit_profile(
        &mut self,
        profile: Profile,
        confirmed: Option<&[ProfileConflict]>,
        limits: (i32, i32),
    ) -> Result<(), String> {
        let mut profile = profile.checked(limits.0, limits.1)?;
        let index = self.index(&profile.id);
        profile.taps = Some(match (profile.taps, index) {
            (Some(t), _) => t.checked(),
            (None, Some(i)) => self.stored.profiles[i].taps.unwrap_or_default(),
            (None, None) => SideTaps::default(),
        });
        let mut next = self.stored.clone();
        let mut changed = Vec::new();
        if let Some(owners) = confirmed {
            // Consume each owner once. A repeated ID cannot substitute for another owner.
            for owner in owners {
                let i = self.index(&owner.id).ok_or(OWNERS_CHANGED)?;
                let other = &mut next.profiles[i];
                if Some(i) == index || shared_zone(&profile, other).is_none() {
                    return Err(OWNERS_CHANGED.into());
                }
                other.is_paused = true;
                other.clear_nap();
                changed.push(i);
            }
            if next.profiles.iter().enumerate().any(|(i, p)| Some(i) != index && shared_zone(&profile, p).is_some()) {
                return Err(OWNERS_CHANGED.into());
            }
        } else {
            // Ordinary edits can preserve a pre-existing side conflict.
            let unchanged = index
                .map(|i| &self.stored.profiles[i])
                .is_some_and(|old| old.zone == profile.zone && old.is_paused == profile.is_paused);
            if !unchanged && let Some(other) = self.others_in_conflict(&profile).next() {
                return Err(conflict_message(&profile, other));
            }
        }
        let same_name = index.is_some_and(|i| name_key(&self.stored.profiles[i].name) == name_key(&profile.name));
        if (confirmed.is_some() || !same_name)
            && let Some(other) = self.stored.profiles.iter().find(|o| {
                !o.id.eq_ignore_ascii_case(&profile.id) && name_key(&o.name) == name_key(&profile.name)
            })
        {
            return Err(format!("{NAME_TAKEN} {}. Pick another name.", other.name.trim()));
        }
        profile.clear_nap();
        if let Some(i) = index {
            let old = &self.stored.profiles[i];
            profile.id.clone_from(&old.id);
            if profile.is_running() && old.is_running() && profile.zone == old.zone {
                profile.nap_ends_at = old.nap_ends_at;
                profile.nap_zone = old.nap_zone;
            }
            if profile.routines.is_none() {
                profile.routines.clone_from(&old.routines);
            }
            next.profiles[i] = profile;
            changed.push(i);
        } else {
            if next.profiles.len() >= MAX_PROFILES {
                return Err(format!("the bed can have at most {MAX_PROFILES} profiles"));
            }
            profile.routines.get_or_insert_default();
            next.profiles.push(profile);
        }
        self.write_schedule(&next)?;
        // Old indices stay valid until all runtime changes are complete.
        for i in changed {
            self.profile_changed(i, Some(&next.profiles[i]), confirmed.is_some());
        }
        self.stored = next;
        self.book.invalidate();
        Ok(())
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<(), String> {
        let i = self.index(id).ok_or("no such profile")?;
        let mut next = self.stored.clone();
        let p = next.profiles.remove(i);
        next.night_ends.retain(|e| e.profile_id != p.id);
        self.write_schedule(&next)?;
        self.profile_changed(i, None, false);
        self.stored = next;
        self.book.invalidate();
        Ok(())
    }

    fn profile_changed(&mut self, i: usize, new: Option<&Profile>, claim: bool) {
        let old = &self.stored.profiles[i];
        if !new.is_some_and(|p| p.is_running() && old.is_running() && p.zone == old.zone) {
            self.cancel_nap_wake(i, self.last_ms);
        }
        let old = &self.stored.profiles[i];
        self.wakes.profile_changed(old, new, &mut self.snoozes);
        if new.is_none_or(|p| p.is_paused) {
            self.applied.remove(&old.id);
            // A plain pause or deletion leaves the bed as it is. A claim
            // needs the old watch until we know which sides are vacant.
            if !claim {
                for &side in old.zone.sides() {
                    let i = side_index(side);
                    if self.tick_owners[i].as_ref() == Some(&old.id) && self.cool_fast_until[i].is_none() {
                        self.watcher.sides[i] = None;
                    }
                }
            }
        }
    }

    /// The other stored profiles that `profile` conflicts with.
    fn others_in_conflict<'a>(&'a self, profile: &'a Profile) -> impl Iterator<Item = &'a Profile> + 'a {
        self.stored
            .profiles
            .iter()
            .filter(move |o| !o.id.eq_ignore_ascii_case(&profile.id) && shared_zone(profile, o).is_some())
    }

    /// The app changed a side by hand: Cool fast ends there, and so does
    /// the check that frank still has what the schedule applied (`watch`).
    pub fn manual(&mut self, zone: Zone) {
        for &side in zone.sides() {
            self.cool_fast_until[side_index(side)] = None;
            self.before_cooling[side_index(side)] = None;
            self.pending[side_index(side)] = None;
            self.unwatch(side);
        }
    }

    fn woke_on(&mut self, side: Side, now: i64) {
        self.woke[side_index(side)] = Some(now);
    }

    /// Per side, left then right: wake signals since the last call (an
    /// alarm stopped, not snoozed, or the bed turned off by hand). Presence
    /// ends the sleep session there once the sleeper is out of bed.
    pub fn take_wakes(&mut self) -> [Option<i64>; 2] {
        std::mem::take(&mut self.woke)
    }

    /// Per side, left then right: the last manual turn-on.
    #[must_use]
    pub fn manual_on(&self) -> [Option<i64>; 2] {
        self.manual_on
    }

    /// The bed's time zone, if set.
    #[must_use]
    pub fn tz(&self) -> Option<TimeZone> {
        self.tz.clone()
    }

    pub fn cool_fast(&mut self, zone: Zone, minutes: i32, now: i64, limits: (i32, i32)) -> Vec<Effect> {
        let until = now + i64::from(minutes.clamp(1, 240)) * MINUTE_MS;
        let effects: Vec<Effect> = zone
            .sides()
            .iter()
            .map(|&side| {
                let i = side_index(side);
                if self.cool_fast_until[i].is_none() {
                    self.before_cooling[i] = self.watcher.target_before_cooling(i);
                }
                self.pending[i] = None;
                self.cool_fast_until[i] = Some(until);
                let seconds = self.on_seconds(self.owner(side), side, now);
                Effect { side, level: Some(limits.0), seconds }
            })
            .collect();
        for e in &effects {
            self.watch_effect(e, now);
        }
        effects
    }

    pub fn start_nap(&mut self, id: &str, minutes: i32, now: i64) -> Result<Vec<Effect>, String> {
        let i = self.index(id).ok_or("no such profile")?;
        if !self.stored.profiles[i].is_running() {
            return Err("the profile is paused or away".into());
        }
        let end = now + i64::from(minutes.clamp(1, 240)) * MINUTE_MS;
        #[allow(clippy::cast_precision_loss)]
        let end_ms = end as f64;
        let p = &mut self.stored.profiles[i];
        let previous_end = p.nap_ends_at.replace(end_ms);
        let previous_zone = p.nap_zone.take();
        if let Err(error) = self.save() {
            let p = &mut self.stored.profiles[i];
            p.nap_ends_at = previous_end;
            p.nap_zone = previous_zone;
            return Err(error);
        }
        self.dismiss_nap_alarm(i, now);
        let p = &self.stored.profiles[i];
        let effects: Vec<Effect> = p
            .zone
            .sides()
            .iter()
            .map(|&side| Effect { side, level: None, seconds: self.on_seconds(Some(p), side, now) })
            .collect();
        for e in &effects {
            // A new nap supersedes any failed command for the previous sleeper.
            self.pending[side_index(e.side)] = None;
            self.watch_effect(e, now);
        }
        Ok(effects)
    }

    pub fn cancel_nap(&mut self, id: &str) -> Result<(), String> {
        let i = self.index(id).ok_or("no such profile")?;
        self.cancel_nap_wake(i, self.last_ms);
        self.save()
    }

    pub fn set_tap_action(&mut self, zone: Zone, gesture: Gesture, action: Option<TapAction>) -> Result<(), String> {
        for &side in zone.sides() {
            self.stored.taps.set(side, gesture, action);
        }
        self.save()
    }

    // MARK: Base

    fn preset(&self, id: &str) -> Option<&BasePreset> {
        self.stored.presets.iter().find(|p| p.id.eq_ignore_ascii_case(id))
    }

    /// Adds a Base preset, or replaces the one with the same id.
    pub fn save_preset(&mut self, preset: BasePreset) -> Result<(), String> {
        let mut preset = preset.checked()?;
        let found = self.stored.presets.iter().position(|p| p.id.eq_ignore_ascii_case(&preset.id));
        if let Some(i) = found {
            preset.id.clone_from(&self.stored.presets[i].id);
            self.stored.presets[i] = preset;
        } else {
            if self.stored.presets.len() >= presets::MAX_PRESETS {
                return Err(format!("the bed can have at most {} presets", presets::MAX_PRESETS));
            }
            self.stored.presets.push(preset);
        }
        self.save()
    }

    /// A profile whose bedtime preset is gone no longer moves the Base.
    pub fn delete_preset(&mut self, id: &str) -> Result<(), String> {
        let i = self
            .stored
            .presets
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case(id))
            .ok_or("no such preset")?;
        self.stored.presets.remove(i);
        self.save()
    }

    /// The Base move due, if any. The schedule asks for at most one at a
    /// time; a later one replaces one not yet taken.
    pub fn take_base_move(&mut self) -> Option<BaseMove> {
        self.base_move.take()
    }

    /// At each running profile's bedtime the Base moves to its preset, if
    /// the profile asks for that. When several bedtimes pass in one tick,
    /// the last one wins, as it would a tick later.
    fn run_bedtimes(&mut self, last: i64, now: i64, tz: &TimeZone) {
        if now <= last {
            return;
        }
        let mut due: Option<(i64, BaseMove)> = None;
        for p in self.stored.profiles.iter().filter(|p| p.is_running()) {
            let Some(night) = p.nights_near(now, tz).into_iter().rev().find(|n| n.bedtime > last && n.bedtime <= now)
            else {
                continue;
            };
            let bedtime = night.bedtime;
            if self.wakes.bedtime_cancelled(p, bedtime) {
                continue;
            }
            let Some(preset_id) = night.routine.base_preset_id.as_deref() else { continue };
            // Started early: the Base moved then.
            if night_start::early_for(&self.stored.night_start, p).is_some_and(|e| e.bedtime_ms == bedtime) {
                continue;
            }
            let preset = self.preset(preset_id);
            let Some(preset) = preset else {
                eprintln!("bedussi-hub: bedtime of {:?}: its Base preset is gone", p.name);
                continue;
            };
            if due.as_ref().is_none_or(|(b, _)| bedtime >= *b) {
                let reason = presets::Reason::Bedtime { profile: p.name.clone(), preset: preset.name.clone() };
                due = Some((bedtime, BaseMove { profile_id: p.id.clone(), head: preset.head, feet: preset.feet, reason }));
            }
        }
        if let Some((_, m)) = due {
            self.base_move = Some(m);
        }
    }

    /// An alarm is over (stopped, or it rang out): the Base goes flat if
    /// its profile asks for that. A snooze is not the end.
    fn alarm_over(&mut self, alarm: &str) {
        let Some(p) = self.stored.profiles.iter().find(|p| p.alarms.iter().any(|a| a.id == alarm)) else {
            return;
        };
        if p.base.as_ref().is_some_and(|b| b.flat_after_alarm) {
            let reason = presets::Reason::AfterAlarm { profile: p.name.clone() };
            self.base_move = Some(BaseMove { profile_id: p.id.clone(), head: 0.0, feet: 0.0, reason });
        }
    }

    /// Vibrations that rang out by `now` end their alarms. One still ringing
    /// whose vibration ran out vibrates again. A rising pattern rose once
    /// already, so it carries on as `double` rather than starting low again.
    fn run_ringing(&mut self, now: i64) {
        // A failed send can sit in the queue past the alarm deadline.
        // Match the vibration's end too: a nap can ring on the same side.
        self.buzzes.retain(|buzz| {
            let expires = buzz.at_ms + i64::from(buzz.seconds) * 1000;
            self.ringing.iter().any(|r| {
                r.buzz.side == buzz.side && r.ring.vibrates && r.next_ms == expires && now < r.until
            })
        });
        let mut over: Vec<String> = Vec::new();
        for r in &mut self.ringing {
            if now < r.until && now >= r.next_ms {
                let seconds = Self::buzz_seconds(now, r.until);
                r.next_ms = now + i64::from(seconds) * 1000;
                if r.ring.vibrates {
                    let pattern = if r.buzz.pattern == "rise" { "double".to_owned() } else { r.buzz.pattern.clone() };
                    self.buzzes.push(Buzz { pattern, seconds, at_ms: now, ..r.buzz.clone() });
                }
            }
        }
        self.ringing.retain(|r| {
            if now >= r.until && !over.contains(&r.ring.alarm) {
                over.push(r.ring.alarm.clone());
            }
            now < r.until
        });
        for alarm in over {
            self.alarm_over(&alarm);
        }
    }

    // MARK: Alarms and taps

    /// Rings for the buzz's own length (a preview).
    fn ring(&mut self, ring: Ring, buzz: Buzz) {
        let until = buzz.at_ms + i64::from(buzz.seconds) * 1000;
        self.ring_until(ring, buzz, until);
    }

    /// Rings until `until`, sending vibrations again as each runs out.
    fn ring_until(&mut self, ring: Ring, buzz: Buzz, until: i64) {
        let next_ms = buzz.at_ms + i64::from(buzz.seconds) * 1000;
        // Each side can have one scheduled wake and one nap wake. Either
        // replaces a preview, and each has independent Stop and Snooze.
        self.ringing.retain(|r| {
            let different_kind = r.ring.nap_owner.is_some() != ring.nap_owner.is_some();
            r.buzz.side != buzz.side || (r.ring.alarm != PREVIEW && different_kind)
        });
        if ring.vibrates {
            self.buzzes.push(buzz.clone());
        }
        self.ringing.push(Ringing { ring, buzz, until, next_ms });
    }

    /// A buzz from `now` for at most [`BUZZ_SECONDS`], ending by `until`.
    fn buzz_seconds(now: i64, until: i64) -> u32 {
        let left = (until - now + 999).div_euclid(1000);
        u32::try_from(left.clamp(1, i64::from(BUZZ_SECONDS))).unwrap_or(BUZZ_SECONDS)
    }

    /// The alarm the speaker should sound now: of those ringing with a
    /// sound, the one that started last.
    #[must_use]
    pub fn alarm_sound(&self, now: i64) -> Option<AlarmSound> {
        self.ringing
            .iter()
            .filter(|r| now < r.until)
            .filter_map(|r| Some((r, r.ring.sound.clone()?)))
            .max_by_key(|(r, _)| r.buzz.at_ms)
            .map(|(r, sound)| AlarmSound { alarm: r.ring.alarm.clone(), sound, volume: r.ring.volume, until_ms: r.until })
    }

    fn ringing_on(&self, side: Side, now: i64) -> Option<&Ringing> {
        self.ringing.iter().rev().find(|r| r.buzz.side == side && now < r.until)
    }

    /// An alarm stopped on `side` (not snoozed): a wake signal there, and
    /// for a profile's alarm the bed on that side turns off.
    fn stopped_on(&mut self, ring: &Ring, side: Side, now: i64) {
        self.woke_on(side, now);
        if ring.nap_owner.is_none() && ring.alarm != PREVIEW && !self.stop_offs.contains(&side) {
            self.stop_offs.push(side);
        }
    }

    /// Sides to switch off because their alarm was stopped. The caller sends
    /// frank the Off and calls `turned_off` for each.
    pub fn take_stop_offs(&mut self) -> Vec<Side> {
        std::mem::take(&mut self.stop_offs)
    }

    /// frank was told to stop all vibration (the app's `stopAlarm`). Pending
    /// snoozes are cancelled too.
    pub fn alarm_stopped(&mut self, now: i64) {
        self.request_alarm_clear(now);
        self.buzzes.clear();
        let mut stopped: Vec<(Ring, Side)> = self.ringing.iter().map(|r| (r.ring.clone(), r.buzz.side)).collect();
        stopped.extend(self.snoozes.iter().map(|(r, b)| (r.clone(), b.side)));
        for (ring, side) in stopped {
            self.stopped_on(&ring, side, now);
        }
        let mut over: Vec<String> = self.ringing.drain(..).map(|r| r.ring.alarm).collect();
        over.extend(self.snoozes.drain(..).map(|(r, _)| r.alarm));
        over.sort();
        over.dedup();
        for alarm in over {
            self.alarm_over(&alarm);
        }
    }

    /// Stops `alarm` wherever it rings now, or snoozes it for `snooze`
    /// minutes. frank's stop has no side, so another alarm vibrating at the
    /// same time rings again for the rest of its time. Returns whether
    /// `alarm` was ringing.
    fn end_ringing(&mut self, alarm: &str, snooze: Option<i32>, now: i64) -> bool {
        let rings = |r: &Ringing| now < r.until && r.ring.alarm.eq_ignore_ascii_case(alarm);
        if !self.ringing.iter().any(rings) {
            return false;
        }
        self.request_alarm_clear(now);
        // AlarmClear affects both sides. Rebuild only the surviving vibrations.
        self.buzzes.clear();
        for mut r in std::mem::take(&mut self.ringing) {
            let side = r.buzz.side;
            if now >= r.until {
                continue;
            }
            if r.ring.alarm.eq_ignore_ascii_case(alarm) {
                if snooze.is_none() {
                    self.stopped_on(&r.ring, side, now);
                }
                if let Some(minutes) = snooze {
                    let at_ms = now + i64::from(minutes.clamp(1, 30)) * MINUTE_MS;
                    let buzz = Buzz { seconds: BUZZ_SECONDS, at_ms, ..r.buzz };
                    self.snoozes.push((r.ring, buzz));
                }
            } else {
                if r.ring.vibrates {
                    let seconds = Self::buzz_seconds(now, r.until);
                    self.buzzes.push(Buzz { seconds, at_ms: now, ..r.buzz.clone() });
                    r.next_ms = now + i64::from(seconds) * 1000;
                }
                self.ringing.push(r);
            }
        }
        if snooze.is_none() {
            self.alarm_over(alarm);
        }
        true
    }

    /// The app's Stop for one alarm: it stops ringing on every side it
    /// rings on, and a pending snooze of it is cancelled. Returns what frank
    /// must do: stop vibrating, only when the alarm was ringing.
    pub fn stop_alarm(&mut self, alarm: &str, now: i64) -> Option<TapEffect> {
        let ringing = self.end_ringing(alarm, None, now);
        let before = self.snoozes.len();
        let stopped: Vec<(Ring, Side)> = self
            .snoozes
            .iter()
            .filter(|(r, _)| r.alarm.eq_ignore_ascii_case(alarm))
            .map(|(r, b)| (r.clone(), b.side))
            .collect();
        for (ring, side) in stopped {
            self.stopped_on(&ring, side, now);
        }
        self.snoozes.retain(|(r, _)| !r.alarm.eq_ignore_ascii_case(alarm));
        if !ringing && self.snoozes.len() < before {
            self.alarm_over(alarm);
        }
        ringing.then_some(TapEffect::StopAlarm)
    }

    /// The app's Snooze for one alarm: it stops now and rings again (for
    /// the full ringing time) after `minutes` (1 to 30). Nothing if it is
    /// not ringing.
    pub fn snooze_alarm(&mut self, alarm: &str, minutes: i32, now: i64) -> Option<TapEffect> {
        self.end_ringing(alarm, Some(minutes), now).then_some(TapEffect::StopAlarm)
    }

    /// Rings a short preview of an alarm on `zone`'s sides: vibration and
    /// sound for `seconds` (3 to 180), then it stops by itself. It replaces
    /// a preview in progress. Refused while a real alarm rings, and when
    /// it would neither vibrate nor sound.
    pub fn preview(&mut self, zone: Zone, preview: &Preview, now: i64) -> Result<(), String> {
        if !preview.vibrates && preview.sound_id.is_none() {
            return Err("a preview needs vibration or a sound".into());
        }
        if self
            .ringing
            .iter()
            .any(|r| now < r.until && r.ring.alarm != PREVIEW)
        {
            return Err(PREVIEW_BUSY.into());
        }
        let pattern = if ["double", "rise"].contains(&preview.vibration_pattern.as_str()) {
            preview.vibration_pattern.clone()
        } else {
            default_pattern()
        };
        let seconds = u32::try_from(preview.seconds.clamp(PREVIEW_MIN_SECONDS, PREVIEW_MAX_SECONDS)).unwrap_or(10);
        for side in zone.sides() {
            let ring = Ring {
                nap_owner: None,
                alarm: PREVIEW.into(),
                vibrates: preview.vibrates,
                sound: preview.sound_id.clone(),
                volume: preview.sound_volume.map(|v| v.clamp(0, 100)),
            };
            let buzz = Buzz {
                side: *side,
                intensity: preview.vibration_intensity.clamp(1, 100),
                pattern: pattern.clone(),
                seconds,
                at_ms: now,
            };
            self.ring(ring, buzz);
        }
        Ok(())
    }

    /// Per side, left then right: when the next alarm of the profile that
    /// runs there fires (Unix ms). None without a time zone, a running
    /// profile or an alarm. A snooze pending counts as the next alarm.
    #[must_use]
    pub fn next_alarms(&self, now: i64) -> [Option<i64>; 2] {
        let Some(tz) = &self.tz else { return [None, None] };
        Side::BOTH.map(|side| {
            let next = self
                .owner(side)
                .filter(|p| p.is_running())
                .and_then(|p| self.wakes.side(side).next_alarm(p, now, tz));
            let snoozed = self.snoozes.iter().filter(|(_, b)| b.side == side).map(|(_, b)| b.at_ms).min();
            match (next, snoozed) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        })
    }

    /// Per side, left then right: the stage the side's running profile is in
    /// at `now`. An alarm's warm-up (once started, until it rings), its
    /// ringing and a pending snooze are `alarm`; a nap is `nap`; else the
    /// night's phase. None without a time zone, a trusted clock (nothing
    /// runs then, nor in shadow mode), a running profile, or a night.
    #[must_use]
    pub fn stages(&self, now: i64) -> [Option<RunningStage>; 2] {
        let Some(tz) = &self.tz else { return [None, None] };
        if !self.clock.is_some_and(|c| c.trusted) {
            return [None, None];
        }
        Side::BOTH.map(|side| {
            let p = self.owner(side).filter(|p| p.is_running())?;
            let mine = |ring: &Ring| ring.nap_owner.as_ref() == Some(&p.id) || p.alarms.iter().any(|a| a.id == ring.alarm);
            let progress = self.wakes.side(side);
            let warming = p.alarms.iter().any(|a| progress.warmed.get(&a.id).is_some_and(|&fire| fire > now));
            let ringing = self.ringing_on(side, now).is_some_and(|r| mine(&r.ring));
            let snoozed = self.snoozes.iter().any(|(r, b)| b.side == side && mine(r));
            let stage = if warming || ringing || snoozed {
                Stage::Alarm
            } else if p.nap_end_on(side).is_some_and(|e| now < e) {
                Stage::Nap
            } else {
                if progress.holds_night(p, now, tz, &self.stored) {
                    return None;
                }
                match p.target(now, tz, &self.stored)?.0 {
                    Phase::Bedtime => Stage::Bedtime,
                    Phase::Night => Stage::Night,
                    Phase::Dawn => Stage::Dawn,
                }
            };
            Some(RunningStage { stage, profile_id: p.id.clone(), profile_name: p.name.clone() })
        })
    }

    /// Runs a tap gesture's action. `target_level` is the side's set point
    /// as frank last reported it. Returns what frank should do, if anything.
    /// The side's unpaused profile decides what a gesture does; a side
    /// nobody has uses the bed's tap settings. While an alarm rings on the
    /// side, the gesture's `ringing` action decides (by default a double tap
    /// snoozes and a triple tap stops); without one, its usual action counts
    /// only if that stops or snoozes, so a tap never changes the temperature
    /// mid-alarm.
    pub fn tap(&mut self, tap: Tap, target_level: Option<i32>, now: i64, limits: (i32, i32)) -> Option<TapEffect> {
        let taps = match self.owner(tap.side) {
            Some(p) => p.taps.unwrap_or_default(),
            None => self.stored.taps.side_taps(tap.side),
        };
        let action = if self.ringing_on(tap.side, now).is_some() {
            match taps.ringing.get(tap.gesture).or(taps.get(tap.gesture))? {
                a @ (TapAction::StopAlarm | TapAction::SnoozeAlarm { .. }) => a,
                TapAction::Warmer { .. } | TapAction::Cooler { .. } => return None,
            }
        } else {
            taps.get(tap.gesture)?
        };
        match action {
            TapAction::StopAlarm | TapAction::SnoozeAlarm { .. } => {
                let alarm = self.ringing_on(tap.side, now)?.ring.alarm.clone();
                let snooze = match action {
                    TapAction::SnoozeAlarm { minutes } => Some(minutes),
                    _ => None,
                };
                match snooze {
                    Some(minutes) => eprintln!("bedussi-hub: tap snoozes alarm {alarm} for {minutes} min"),
                    None => eprintln!("bedussi-hub: tap stops alarm {alarm}"),
                }
                self.end_ringing(&alarm, snooze, now);
                Some(TapEffect::StopAlarm)
            }
            TapAction::Warmer { .. } | TapAction::Cooler { .. } => {
                let current = target_level?;
                let level = (current + action.level_change()?).clamp(limits.0, limits.1);
                if level == current {
                    return None;
                }
                if self.manual_zone(Zone::of(tap.side)) == Zone::Both {
                    let seconds = Side::BOTH.map(|side| self.duration_after_cooling(side, now));
                    self.manual(Zone::Both);
                    return Some(TapEffect::SetBoth { level, seconds });
                }
                let duration = self.duration_after_cooling(tap.side, now);
                self.manual(match tap.side {
                    Side::Left => Zone::Left,
                    Side::Right => Zone::Right,
                });
                Some(match duration {
                    Some(seconds) => TapEffect::SetLevelFor { side: tap.side, level, seconds },
                    None => TapEffect::SetLevel { side: tap.side, level },
                })
            }
        }
    }

    /// frank stopped the vibration on the tap's side itself (taps during an
    /// alarm, `taps::TapDetector::dismissals`). The alarm ringing there
    /// stops or snoozes everywhere it rings, as the gesture's `ringing`
    /// action says. frank still needs the global clear: its own dismissal
    /// leaves the other side vibrating. None when nothing rings on that side
    /// or the gesture does nothing while ringing (the hub's next vibration
    /// then starts that side again).
    pub fn dismissed(&mut self, tap: Tap, now: i64) -> Option<TapEffect> {
        self.ringing_on(tap.side, now)?;
        self.tap(tap, None, now, (0, 0))
    }

    fn run_snoozes(&mut self, now: i64) {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.snoozes)
            .into_iter()
            .partition(|(_, b)| b.at_ms <= now);
        self.snoozes = later;
        for (ring, mut buzz) in due {
            let until = buzz.at_ms + RING_MS;
            if now >= until {
                continue;
            }
            eprintln!("bedussi-hub: snoozed alarm {} rings again", ring.alarm);
            buzz.at_ms = now;
            buzz.seconds = Self::buzz_seconds(now, until);
            self.ring_until(ring, buzz, until);
        }
    }

    // MARK: Time

    /// A standalone warm-up has no later phase to switch the side off.
    /// Reuse the deadline that the controller watch saved on the first send.
    fn retry_effect(&self, mut effect: Effect, now: i64) -> Option<Effect> {
        let side = effect.side;
        if effect.seconds == 0 {
            return Some(effect);
        }
        let owner = self.owner(side);
        if let Some(seconds) = self.scheduled_seconds(owner, side, now) {
            if self.cool_fast_until[side_index(side)].is_some() || owner.is_some_and(|p| p.nap_end_on(side).is_some()) {
                effect.seconds = effect.seconds.min(seconds);
            }
            return Some(effect);
        }
        let watch = self.watcher.sides[side_index(side)].as_ref()?;
        effect.seconds = effect.seconds.min(Self::remaining_seconds(watch.until, now));
        (effect.seconds > 0).then_some(effect)
    }

    /// Resolve the final owners before retrying old commands. A manual
    /// change clears the watch, and Cool fast belongs to the physical side.
    fn transfer_sides(&mut self, now: i64) -> [bool; 2] {
        Side::BOTH.map(|side| {
            let i = side_index(side);
            let owner = self.owner(side);
            if owner.map(|p| &p.id) == self.tick_owners[i].as_ref() {
                return false;
            }
            let nap = owner.is_some_and(|p| p.nap_end_on(side).is_some());
            self.tick_owners[i] = owner.map(|p| p.id.clone());
            if !nap && self.cool_fast_until[i].is_none() {
                let watched = self.watcher.sides[i].take().is_some_and(|w| w.until > now);
                // A new owner's active schedule replaces Off later in this tick.
                // An idle owner must not inherit the previous sleeper's heat.
                self.pending[i] = watched.then_some(Effect { side, level: None, seconds: 0 });
            }
            true
        })
    }

    /// Moves the schedule to `now`. Returns what frank should do, at most
    /// one effect per side (the last one wins). Call about once a second.
    pub fn tick(&mut self, now: i64, limits: (i32, i32)) -> (Vec<Effect>, bool) {
        let last = std::mem::replace(&mut self.last_ms, now);
        if self.book.last_trusted_ms.is_none() {
            self.book.invalidate();
        }
        self.book.last_trusted_ms = Some(now);
        // After a restart, alarms due while the hub was down ring late.
        let recovery = self.book.catch_up_from.take();
        let alarms_from = recovery.map_or(last, |c| c.min(last).max(now - RING_MS));
        self.wakes.prune(now, alarms_from);
        let transferred = self.transfer_sides(now);
        let mut out = std::mem::take(&mut self.pending).map(|pending| self.retry_effect(pending?, now));
        // Replace even a failed warm-up with Off. A newer manual command
        // already removed the watch, and run_watch clears it on Off.
        for side in Side::BOTH {
            let i = side_index(side);
            if let Some(watch) = &self.watcher.sides[i]
                && watch.until > now
                && let Some(id) = &watch.standalone_profile
                && self.owner(side).is_some_and(|p| p.id == *id && p.is_away)
            {
                out[i] = Some(Effect { side, level: None, seconds: 0 });
            }
        }
        let mut consumed_alarm = false;
        let mut changed = self.prune_early_starts(now);
        // Keep ended nights until even the longest fallback has elapsed.
        let before = self.stored.night_ends.len();
        self.stored.night_ends.retain(|e| e.bedtime_ms > now - 24 * 60 * MINUTE_MS);
        changed |= before != self.stored.night_ends.len();
        let tz = self.tz.clone();
        if let Some(tz) = &tz {
            changed |= self.run_follow_sleep(now, tz);
        }
        changed |= self.run_cool_fast(now, limits, &mut out);
        if let Some(tz) = tz {
            self.run_nights(now, &tz, limits, transferred, &mut out);
            consumed_alarm = self.run_alarms(alarms_from, now, &tz, limits, &mut out);
            self.run_bedtimes(last, now, &tz);
            // A stale alarm checkpoint does not authorize a late bedtime sound.
            let sounds_from = recovery.filter(|&t| t > now - RING_MS).map_or(last, |t| t.min(last));
            self.run_bedtime_sounds(sounds_from, now, &tz);
        }
        // Nap deadlines use elapsed time, even before a time zone is set.
        consumed_alarm |= self.run_naps(now, &mut out);
        changed |= consumed_alarm;
        self.run_watch(now, limits, &mut out);
        self.run_ringing(now);
        self.run_snoozes(now);
        let effects: Vec<_> = out.into_iter().flatten().collect();
        if consumed_alarm {
            // Persist the wake before schedule.json consumes the alarm or nap timer.
            self.save_before_dispatch(now, &effects);
        }
        if changed && let Err(e) = self.save() {
            eprintln!("bedussi-hub: {e}");
        }
        (effects, changed)
    }

    /// frank did not take `effects`; the next tick sends them again unless
    /// the schedule has moved on.
    pub fn failed(&mut self, effects: &[Effect]) {
        for e in effects {
            self.pending[side_index(e.side)] = Some(*e);
        }
    }

    /// Vibrations due since the last call.
    pub fn take_buzzes(&mut self) -> Vec<Buzz> {
        std::mem::take(&mut self.buzzes)
    }

    pub fn set_clock(&mut self, clock: ClockView) {
        self.clock = Some(clock);
    }

    /// Instead of `tick` while the clock is not trusted: nothing runs, and
    /// the time that passes is not replayed later (no missed phases or
    /// alarms). frank keeps a side that is on as it is, and switches it off
    /// when the duration it was last given runs out. Alarms missed while the
    /// hub was down (`runtime`) still ring at the first trusted tick.
    pub fn hold(&mut self, now: i64) {
        self.last_ms = now;
        self.pending = [None; 2];
    }

    /// The wall clock moved `by_ms` more than real time did. Every deadline
    /// in progress moves with it, so Cool fast, naps, snoozes and vibrations
    /// keep their real length, and the next tick covers only the real time
    /// since the last one: a jump forward does not ring the alarms it skips,
    /// and a jump back rings an alarm again only if the earlier ring came
    /// from a clock that was ahead. The night's phase is then the one for
    /// the new time.
    pub fn clock_jumped(&mut self, by_ms: i64) {
        self.last_ms += by_ms;
        self.book.invalidate();
        if self.book.catch_up_from.is_some() && self.book.last_trusted_ms.is_none() {
            // Restored deadlines are already wall times from the trusted clock.
            return;
        }
        // A fast clock can have rung early. Let the corrected time ring again.
        self.wakes.clock_corrected(self.last_ms, by_ms);
        for until in self.cool_fast_until.iter_mut().flatten() {
            *until += by_ms;
        }
        for r in &mut self.ringing {
            r.until += by_ms;
            r.next_ms += by_ms;
            r.buzz.at_ms += by_ms;
        }
        for (_, b) in &mut self.snoozes {
            b.at_ms += by_ms;
        }
        for b in &mut self.buzzes {
            b.at_ms += by_ms;
        }
        self.watch_clock_jumped(by_ms);
        let mut naps = false;
        for end in self.stored.profiles.iter_mut().filter_map(|p| p.nap_ends_at.as_mut()) {
            #[allow(clippy::cast_precision_loss)]
            let by = by_ms as f64;
            *end += by;
            naps = true;
        }
        if naps && let Err(e) = self.save() {
            eprintln!("bedussi-hub: {e}");
        }
    }

    /// frank did not take `buzzes`; they are sent again while the alarm is recent.
    pub fn buzz_failed(&mut self, buzzes: Vec<Buzz>, now: i64) {
        for buzz in buzzes {
            if now - buzz.at_ms < BUZZ_RETRY_MS
                && !self.buzzes.iter().any(|queued| queued.side == buzz.side)
                && self.ringing_on(buzz.side, now).is_some_and(|r| r.ring.vibrates && r.buzz.at_ms <= buzz.at_ms)
            {
                self.buzzes.push(buzz);
            }
        }
    }

    fn run_cool_fast(&mut self, now: i64, limits: (i32, i32), out: &mut [Option<Effect>; 2]) -> bool {
        let mut changed = false;
        for side in Side::BOTH {
            let i = side_index(side);
            let Some(until) = self.cool_fast_until[i] else { continue };
            if now < until && !self.owner(side).is_some_and(|p| p.is_away) {
                continue;
            }
            self.cool_fast_until[i] = None;
            let previous = self.before_cooling[i].take();
            // Cooling replaced any alarm heat on this side. Let run_alarms
            // reapply a warm-up that still has time left, with its original end.
            self.wakes.sides[i].warmed.clear();
            changed = true;
            // Restore only this side. Invalidating the whole profile would
            // undo a manual adjustment on the other side of a shared bed.
            let owner = self.owner(side).filter(|p| p.is_running());
            let level = owner.and_then(|p| {
                if let Some(tz) = &self.tz
                    && let Some((_, level)) = p.target(now, tz, &self.stored)
                    && !self.wakes.side(side).holds_night(p, now, tz, &self.stored)
                {
                    return Some(level);
                }
                p.nap_end_on(side).filter(|&end| end > now)?;
                Some(previous.unwrap_or_else(|| self.start_level(side, Some(&p.id), now, limits)))
            });
            out[i] = Some(Effect {
                side,
                level: level.map(|l| l.clamp(limits.0, limits.1)),
                seconds: level.map_or(0, |_| self.on_seconds(owner, side, now)),
            });
        }
        changed
    }

    fn run_nights(
        &mut self,
        now: i64,
        tz: &TimeZone,
        limits: (i32, i32),
        transferred: [bool; 2],
        out: &mut [Option<Effect>; 2],
    ) {
        for p in self.stored.profiles.iter().filter(|p| !p.is_paused) {
            let wanted = if p.is_away { None } else { p.target(now, tz, &self.stored) };
            let before = self.applied.get(&p.id).copied();
            if wanted != before {
                match wanted {
                    Some(target) => self.applied.insert(p.id.clone(), target),
                    None => self.applied.remove(&p.id),
                };
            }
            for &side in p.zone.sides() {
                let i = side_index(side);
                // A new side needs the current phase even at the same level.
                // An ending night can only turn off a side it already had.
                let needs_update = if transferred[i] { wanted.is_some() } else { wanted != before };
                if !needs_update || self.cool_fast_until[i].is_some() {
                    continue;
                }
                if wanted.is_some() {
                    // Advance the phase above, but leave this side's alarm heat in
                    // place through the fire tick. Night-end Off still goes through.
                    let progress = self.wakes.side(side);
                    if progress.holds_night(p, now, tz, &self.stored) || progress.warming(p, now, tz) {
                        continue;
                    }
                }
                let effect = match wanted {
                    Some((_, l)) => Effect {
                        side,
                        level: Some(l.clamp(limits.0, limits.1)),
                        seconds: self.on_seconds(Some(p), side, now),
                    },
                    None if p.nap_end_on(side).is_none() => Effect { side, level: None, seconds: 0 },
                    None => continue,
                };
                out[side_index(side)] = Some(effect);
            }
        }
    }

    fn run_alarms(
        &mut self,
        last: i64,
        now: i64,
        tz: &TimeZone,
        limits: (i32, i32),
        out: &mut [Option<Effect>; 2],
    ) -> bool {
        let mut changed = false;
        for pi in 0..self.stored.profiles.len() {
            if !self.stored.profiles[pi].is_running() {
                continue;
            }
            for ai in 0..self.stored.profiles[pi].alarms.len() {
                let alarm = &self.stored.profiles[pi].alarms[ai];
                let Some(fire) = alarm.next_fire(last, tz) else { continue };
                if fire <= now {
                    if !self.wakes.begin(&self.stored.profiles[pi], alarm, fire) {
                        continue;
                    }
                    eprintln!("bedussi-hub: alarm {} of {:?} is due", alarm.id, self.stored.profiles[pi].name);
                    let sides: Vec<Side> = self.stored.profiles[pi]
                        .zone
                        .sides()
                        .iter()
                        .copied()
                        .filter(|&side| !self.wakes.side(side).skips(alarm, fire))
                        .collect();
                    if sides.is_empty() {
                        eprintln!("bedussi-hub: alarm {} skipped: the bed was turned off", alarm.id);
                    }
                    if !sides.is_empty() && (alarm.vibrates || alarm.sound_id.is_some()) {
                        let ring = Ring {
                            nap_owner: None,
                            alarm: alarm.id.clone(),
                            vibrates: alarm.vibrates,
                            sound: alarm.sound_id.clone(),
                            volume: alarm.sound_volume.map(|v| v.clamp(0, 100)),
                        };
                        let (intensity, pattern) = (alarm.vibration_intensity, alarm.vibration_pattern.clone());
                        // Due while the hub was down: it starts now, and
                        // rings as long as it would have.
                        let at_ms = if now - fire > MINUTE_MS { now } else { fire };
                        let seconds = Self::buzz_seconds(at_ms, fire + RING_MS);
                        for &side in &sides {
                            let buzz = Buzz { side, intensity, pattern: pattern.clone(), seconds, at_ms };
                            self.ring_until(ring.clone(), buzz, fire + RING_MS);
                        }
                    }
                    let alarm = &self.stored.profiles[pi].alarms[ai];
                    for progress in &mut self.wakes.sides {
                        progress.warmed.remove(&alarm.id);
                    }
                    if alarm.weekdays.is_empty() {
                        self.stored.consume_once(pi, ai, fire, tz);
                        changed = true;
                    }
                } else if alarm.warmup_started(now, fire) {
                    let level = alarm.thermal_wake_level.clamp(limits.0, limits.1);
                    let p = &self.stored.profiles[pi];
                    for &side in p.zone.sides() {
                        let progress = &mut self.wakes.sides[side_index(side)];
                        if progress.skips(alarm, fire) || progress.warmed.get(&alarm.id) == Some(&fire) {
                            continue;
                        }
                        progress.warmed.insert(alarm.id.clone(), fire);
                        self.cool_fast_until[side_index(side)] = None;
                        self.before_cooling[side_index(side)] = None;
                        let seconds = self.scheduled_seconds(Some(p), side, now).unwrap_or_else(|| {
                            let end = fire + i64::from(p.night.off_after_alarm_minutes) * MINUTE_MS;
                            let mut watch = watch::Watch::new(Some(level), end, now);
                            watch.standalone_profile = Some(p.id.clone());
                            self.watcher.sides[side_index(side)] = Some(watch);
                            Self::remaining_seconds(end, now)
                        });
                        out[side_index(side)] = Some(Effect { side, level: Some(level), seconds });
                    }
                }
            }
        }
        changed
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(super) const LIMITS: (i32, i32) = (-100, 100);
    const TZ: &str = "America/Los_Angeles";

    /// Unix ms of a wall-clock time in Los Angeles. 2026-12-07 is a Monday.
    pub(super) fn at(day: i8, hour: i8, minute: i8) -> i64 {
        civil::date(2026, 12, day)
            .at(hour, minute, 0, 0)
            .to_zoned(time_zone(TZ).unwrap())
            .unwrap()
            .timestamp()
            .as_millisecond()
    }

    fn profile(json: &str) -> Profile {
        serde_json::from_str(json).unwrap()
    }

    /// A profile as BedussiKit encodes it: bedtime 22:00, levels 0 / -20 / 0,
    /// lead 30, Night after 60, Dawn after 240, off 30 after the alarm,
    /// fallback 600, one weekday alarm at 07:00 with a 20-minute warm-up to 30.
    pub(crate) fn alex(zone: &str) -> Profile {
        profile(&format!(
            r#"{{"id":"A1","name":" Alex ","zone":"{zone}","isPaused":false,"isAway":false,
            "night":{{"bedtime":{{"minutes":1320}},"bedtimeLevel":0,"nightLevel":-20,"dawnLevel":0,
              "leadMinutes":30,"nightAfterMinutes":60,"dawnAfterMinutes":240,"offAfterAlarmMinutes":30,"fallbackMinutes":600}},
            "routines":[{{"id":"R1","weekdays":[1,2,3,4,5,6,7],"bedtime":{{"minutes":1320}}}}],
            "alarms":[{{"id":"W1","time":{{"minutes":420}},"weekdays":[2,3,4,5,6],"isEnabled":true,"vibrates":true,
              "vibrationIntensity":50,"vibrationPattern":"rise","thermalWakeMinutes":20,"thermalWakeLevel":30}}],
            "base":{{"movesAtBedtime":false}},"audio":{{"playsAtBedtime":false,"minutes":30}}}}"#
        ))
    }

    pub(crate) fn scheduler(now: i64) -> Scheduler {
        let mut s = Scheduler::new(Stored::default(), now);
        s.set_time_zone(TZ).unwrap();
        s
    }

    fn on(side: Side, level: i32, seconds: u32) -> Effect {
        Effect { side, level: Some(level), seconds }
    }

    fn off(side: Side) -> Effect {
        Effect { side, level: None, seconds: 0 }
    }

    /// Ticks once a minute from `from` to `to`, collecting (time, effect).
    fn run(s: &mut Scheduler, from: i64, to: i64) -> Vec<(i64, Effect)> {
        let mut seen = Vec::new();
        let mut t = from;
        while t <= to {
            for e in s.tick(t, LIMITS).0 {
                seen.push((t, e));
            }
            t += MINUTE_MS;
        }
        seen
    }

    #[test]
    fn keeps_what_the_app_sent() {
        let p = alex("left");
        let out = serde_json::to_value(&p).unwrap();
        assert_eq!(out["base"]["movesAtBedtime"], false);
        assert_eq!(out["alarms"][0]["vibrationPattern"], "rise");
        assert!(out.get("napEndsAt").is_none());
        let back: Profile = serde_json::from_value(out).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn runs_a_weeknight() {
        // Monday 21:00 to Tuesday 08:00. The alarm is Tuesday 07:00.
        let mut s = scheduler(at(7, 21, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert_eq!(s.stored.profiles[0].name, "Alex");
        let seen = run(&mut s, at(7, 21, 0), at(8, 8, 0));
        let end = at(8, 7, 30);
        let secs = |t: i64| u32::try_from((end - t) / 1000).unwrap();
        assert_eq!(
            seen,
            [
                (at(7, 21, 30), on(Side::Left, 0, secs(at(7, 21, 30)))),
                (at(7, 23, 0), on(Side::Left, -20, secs(at(7, 23, 0)))),
                (at(8, 3, 0), on(Side::Left, 0, secs(at(8, 3, 0)))),
                (at(8, 6, 40), on(Side::Left, 30, secs(at(8, 6, 40)))),
                (at(8, 7, 30), off(Side::Left)),
            ]
        );
    }

    #[test]
    fn a_night_without_an_alarm_runs_the_fallback() {
        // Friday night: the next alarm is Monday, so the night runs 10 hours.
        let mut s = scheduler(at(11, 21, 0));
        s.save_profile(alex("right"), LIMITS).unwrap();
        let seen = run(&mut s, at(11, 21, 0), at(12, 9, 0));
        assert_eq!(seen.first().unwrap().0, at(11, 21, 30));
        assert_eq!(seen.last().unwrap(), &(at(12, 8, 0), off(Side::Right)));
    }

    #[test]
    fn a_manual_change_holds_until_the_next_phase() {
        let mut s = scheduler(at(7, 22, 10));
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert_eq!(s.tick(at(7, 22, 10), LIMITS).0.len(), 1);
        // The app sets -50 by hand; nothing more until Night at 23:00.
        s.manual(Zone::Left);
        assert!(run(&mut s, at(7, 22, 11), at(7, 22, 59)).is_empty());
        assert_eq!(s.tick(at(7, 23, 0), LIMITS).0[0].level, Some(-20));
    }

    #[test]
    fn equal_levels_reset_manual_temperature_once_per_phase_and_respect_off() {
        let mut s = scheduler(at(7, 22, 10));
        let mut p = alex("both");
        p.night.night_level = 0;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(s.tick(at(7, 22, 10), LIMITS).0.len(), 2);
        s.turned_off(Zone::Right, at(7, 22, 11));
        for boundary in [at(7, 23, 0), at(8, 3, 0)] {
            s.manual(Zone::Left);
            assert!(s.tick(boundary - MINUTE_MS, LIMITS).0.is_empty());
            let seconds = ((at(8, 7, 30) - boundary) / 1000) as u32;
            assert_eq!(s.tick(boundary, LIMITS).0, [on(Side::Left, 0, seconds)]);
            assert!(s.tick(boundary + MINUTE_MS, LIMITS).0.is_empty());
        }
    }

    #[test]
    fn starting_mid_night_applies_the_phase() {
        let mut s = scheduler(at(8, 1, 0));
        s.save_profile(alex("both"), LIMITS).unwrap();
        let (effects, _) = s.tick(at(8, 1, 0), LIMITS);
        let seconds = u32::try_from((at(8, 7, 30) - at(8, 1, 0)) / 1000).unwrap();
        assert_eq!(effects, [on(Side::Left, -20, seconds), on(Side::Right, -20, seconds)]);
    }

    #[test]
    fn nothing_runs_outside_a_night_or_without_a_time_zone() {
        let mut s = scheduler(at(8, 12, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert!(run(&mut s, at(8, 12, 0), at(8, 21, 29)).is_empty());

        let mut s = Scheduler::new(Stored::default(), at(8, 1, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert!(s.tick(at(8, 1, 0), LIMITS).0.is_empty());
    }

    #[test]
    fn away_switches_the_side_off() {
        let start = at(8, 1, 0);
        for cooling in [false, true] {
            let mut s = scheduler(start);
            let mut profile = alex("left");
            s.save_profile(profile.clone(), LIMITS).unwrap();
            assert_eq!(s.tick(start, LIMITS).0.len(), 1);
            if cooling {
                s.cool_fast(Zone::Left, 10, start, LIMITS);
            }
            profile.is_away = true;
            s.save_profile(profile, LIMITS).unwrap();
            assert_eq!(s.tick(start + 1000, LIMITS).0, [off(Side::Left)]);
            assert_eq!(s.view().cool_fast_until_ms, [None; 2]);
            assert!(s.tick(at(8, 1, 10), LIMITS).0.is_empty());
            assert!(s.tick(at(8, 6, 50), LIMITS).0.is_empty(), "no warm-up while away");
        }
    }

    fn sam(zone: &str) -> Profile {
        let mut p = alex(zone);
        p.id = "B2".into();
        p.name = "Sam".into();
        p
    }

    /// The profile, with a triple tap that snoozes for 9 minutes and a
    /// double tap that stops while an alarm rings.
    fn snoozing(mut p: Profile) -> Profile {
        p.taps = Some(SideTaps {
            ringing: crate::taps::RingingTaps {
                double: Some(TapAction::StopAlarm),
                triple: Some(TapAction::SnoozeAlarm { minutes: 9 }),
                quad: None,
            },
            ..SideTaps::default()
        });
        p
    }

    fn paused(mut p: Profile) -> Profile {
        p.is_paused = true;
        p
    }

    #[test]
    fn shared_night_transfers_only_the_changed_side() {
        let now = at(7, 23, 0);
        let mut s = scheduler(now);
        s.save_profile(alex("right"), LIMITS).unwrap();
        s.tick(now, LIMITS);
        s.manual(Zone::Right);
        s.save_profile(alex("both"), LIMITS).unwrap();
        assert_eq!(s.tick(now + MINUTE_MS, LIMITS).0, [on(Side::Left, -20, 509 * 60)]);
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert!(s.tick(now + 2 * MINUTE_MS, LIMITS).0.is_empty());
        s.save_profile(alex("both"), LIMITS).unwrap();
        assert_eq!(s.tick(now + 3 * MINUTE_MS, LIMITS).0, [on(Side::Right, -20, 507 * 60)]);
        s.save_profile(alex("right"), LIMITS).unwrap();
        assert_eq!(s.tick(now + 4 * MINUTE_MS, LIMITS).0, [off(Side::Left)]);
    }

    #[test]
    fn an_idle_owner_does_not_inherit_the_previous_sleepers_temperature() {
        let now = at(7, 23, 0);
        let mut s = scheduler(now);
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(now, LIMITS);
        s.save_profile(alex("right"), LIMITS).unwrap();
        let mut partner = sam("left");
        partner.routines = Some(vec![]);
        s.save_profile(partner, LIMITS).unwrap();
        assert_eq!(s.tick(now + MINUTE_MS, LIMITS).0, [off(Side::Left), on(Side::Right, -20, 509 * 60)]);
    }

    #[test]
    fn a_failed_release_cannot_stop_the_next_sleepers_nap() {
        let now = at(7, 23, 0);
        let mut s = scheduler(now);
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(now, LIMITS);
        s.save_profile(alex("right"), LIMITS).unwrap();
        let effects = s.tick(now + MINUTE_MS, LIMITS).0;
        assert_eq!(effects[0], off(Side::Left));
        s.failed(&effects[..1]);
        let mut partner = sam("left");
        partner.routines = Some(vec![]);
        s.save_profile(partner, LIMITS).unwrap();
        s.start_nap("B2", 20, now + MINUTE_MS).unwrap();
        assert!(s.tick(now + MINUTE_MS + 1000, LIMITS).0.is_empty());
        assert!(s.watcher.sides[0].is_some());
    }

    #[test]
    fn moving_during_cool_fast_leaves_the_override_on_its_side() {
        let now = at(7, 23, 0);
        let mut s = scheduler(now);
        s.save_profile(alex("right"), LIMITS).unwrap();
        s.tick(now, LIMITS);
        s.cool_fast(Zone::Right, 20, now, LIMITS);
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert_eq!(s.tick(now + MINUTE_MS, LIMITS).0, [on(Side::Left, -20, 509 * 60)]);
        assert_eq!(s.tick(now + 20 * MINUTE_MS, LIMITS).0, [off(Side::Right)]);
    }

    #[test]
    fn a_claim_and_swap_supersede_old_retries() {
        let now = at(7, 23, 0);
        let mut s = scheduler(now);
        s.save_profile(alex("left"), LIMITS).unwrap();
        let mut partner = sam("right");
        partner.night.night_level = 15;
        s.save_profile(partner.clone(), LIMITS).unwrap();
        let first = s.tick(now, LIMITS).0;
        s.failed(&first);
        let owners = [ProfileConflict { id: partner.id.clone(), revision: partner.revision() }];
        s.claim_profile(alex("right"), &owners, LIMITS).unwrap();
        partner.zone = Zone::Left;
        s.save_profile(partner, LIMITS).unwrap();
        assert_eq!(s.tick(now + MINUTE_MS, LIMITS).0, [
            on(Side::Left, 15, 509 * 60),
            on(Side::Right, -20, 509 * 60),
        ]);
        assert!(s.tick(now + MINUTE_MS + 1000, LIMITS).0.is_empty());
    }

    #[test]
    fn a_claim_releases_the_unused_half_and_manual_control_cancels_the_retry() {
        let now = at(7, 23, 0);
        let mut s = scheduler(now);
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.tick(now, LIMITS);
        let owners = [ProfileConflict { id: "A1".into(), revision: alex("both").revision() }];
        s.claim_profile(sam("left"), &owners, LIMITS).unwrap();
        let effects = s.tick(now + MINUTE_MS, LIMITS).0;
        assert_eq!(effects, [on(Side::Left, -20, 509 * 60), off(Side::Right)]);
        s.failed(&effects);
        s.manual(Zone::Both);
        assert!(s.tick(now + MINUTE_MS + 1000, LIMITS).0.is_empty());
    }

    #[test]
    fn claim_requires_exact_owners_and_commits_both_sides_together() {
        let dir = files::test_dir("claim-both");
        let mut s = Scheduler::load(&dir, 0).unwrap();
        s.save_profile(alex("left"), LIMITS).unwrap();
        let mut away = sam("right");
        away.is_away = true;
        s.save_profile(away, LIMITS).unwrap();
        let mut target = paused(alex("both"));
        target.id = "C3".into();
        target.name = "Lee".into();
        s.save_profile(target.clone(), LIMITS).unwrap();
        target.id = "c3".into();
        let before = s.stored.clone();
        let path = dir.join("schedule.json");
        let disk = std::fs::read(&path).unwrap();
        let owner = |id: &str| ProfileConflict { id: id.into(), revision: "rev".into() };
        for ids in [
            vec![],
            vec!["A1"],
            vec!["A1", "a1"],
            vec!["A1", "unknown"],
            vec!["A1", "B2", "C3"],
            vec!["A1", "B2", "A1"],
        ] {
            let owners: Vec<_> = ids.into_iter().map(owner).collect();
            assert_eq!(s.claim_profile(target.clone(), &owners, LIMITS).unwrap_err(), OWNERS_CHANGED);
            assert_eq!(s.stored, before);
            assert_eq!(std::fs::read(&path).unwrap(), disk);
        }
        let owners = [owner("b2"), owner("a1")];
        // Both pauses were staged when the incoming name failed validation.
        let mut duplicate = target.clone();
        duplicate.name = "  aLeX ".into();
        assert!(s.claim_profile(duplicate, &owners, LIMITS).unwrap_err().starts_with(NAME_TAKEN));
        assert_eq!(s.stored, before);
        assert_eq!(std::fs::read(&path).unwrap(), disk);

        s.claim_profile(target, &owners, LIMITS).unwrap();
        assert_eq!(s.owner(Side::Left).unwrap().id, "C3");
        assert_eq!(s.owner(Side::Right).unwrap().id, "C3");
        assert!(s.stored.profiles[..2].iter().all(|p| p.is_paused));
        assert!(s.stored.profiles[1].is_away);
        assert_eq!(Scheduler::load(&dir, 0).unwrap().stored, s.stored);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn one_active_profile_per_side() {
        let mut s = scheduler(at(8, 1, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        // Two on the left: refused, naming the other profile.
        let e = s.save_profile(sam("left"), LIMITS).unwrap_err();
        assert!(e.contains(CONFLICT) && e.starts_with("Alex") && e.contains("the left side"), "{e}");
        // A both profile conflicts with any other, either way round.
        let e = s.save_profile(sam("both"), LIMITS).unwrap_err();
        assert!(e.contains("the left side"), "{e}");
        s.save_profile(sam("right"), LIMITS).unwrap();
        let e = s.save_profile(alex("both"), LIMITS).unwrap_err();
        assert!(e.starts_with("Sam") && e.contains("the right side"), "{e}");
        assert_eq!(s.stored.profiles[0].zone, Zone::Left, "a refused save changes nothing");
        // Away does not free the side.
        let mut away = sam("right");
        away.is_away = true;
        s.save_profile(away, LIMITS).unwrap();
        assert!(s.save_profile(alex("both"), LIMITS).is_err());
        // Paused profiles don't count, and saving one paused is fine.
        s.save_profile(paused(sam("right")), LIMITS).unwrap();
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.save_profile(paused(sam("left")), LIMITS).unwrap();
        // Resuming into a taken side is refused; nobody is paused for you.
        assert!(s.save_profile(sam("left"), LIMITS).is_err());
        assert!(s.stored.profiles[1].is_paused && !s.stored.profiles[0].is_paused);
        // Deleting a profile resumes nobody.
        s.delete_profile("a1").unwrap();
        assert!(s.stored.profiles[0].is_paused);
        assert!(s.view().profile_conflicts.is_empty());
    }

    #[test]
    fn keeps_conflicts_it_finds_and_reports_them() {
        let mut third = paused(alex("left"));
        third.id = "C3".into();
        let stored = Stored { profiles: vec![alex("left"), sam("both"), third], ..Stored::default() };
        let mut s = Scheduler::new(stored, at(8, 1, 0));
        assert_eq!(s.view().profile_conflicts, [Conflict { profile_ids: ["A1".into(), "B2".into()], zone: Zone::Left }]);
        // Editing a profile already in a conflict is allowed; a new one is not.
        let mut renamed = alex("left");
        renamed.name = "Alexis".into();
        s.save_profile(renamed, LIMITS).unwrap();
        assert!(s.save_profile(alex("right"), LIMITS).is_err(), "a side change is checked");
        // Resuming the paused third one would add a conflict.
        let mut third = alex("left");
        third.id = "C3".into();
        assert!(s.save_profile(third, LIMITS).is_err());
        // Pausing one clears it.
        s.save_profile(paused(sam("both")), LIMITS).unwrap();
        assert!(s.view().profile_conflicts.is_empty());
        assert_eq!(s.view().profiles.len(), 3, "nothing removed or paused by the hub");
    }

    #[test]
    fn refuses_a_second_profile_with_the_same_name() {
        let mut s = scheduler(at(8, 1, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        // A new profile under another id with the same name, any case and spacing.
        let mut twin = paused(sam("right"));
        twin.name = "  ALEX ".into();
        let e = s.save_profile(twin.clone(), LIMITS).unwrap_err();
        assert_eq!(e, "There's already a profile called Alex. Pick another name.");
        assert!(e.starts_with(NAME_TAKEN));
        assert_eq!(s.view().profiles.len(), 1, "nothing stored");
        // A rename onto it is refused too, and leaves the old name.
        s.save_profile(sam("right"), LIMITS).unwrap();
        twin.is_paused = false;
        assert!(s.save_profile(twin, LIMITS).unwrap_err().starts_with(NAME_TAKEN));
        assert_eq!(s.stored.profiles[1].name, "Sam");
        // Its own name under its own id (any case) still saves, and so does a
        // change of case of its own name.
        let mut again = alex("left");
        again.id = "a1".into();
        again.name = "alex".into();
        s.save_profile(again, LIMITS).unwrap();
        assert_eq!(s.stored.profiles[0].name, "alex");
        assert!(s.view().profile_name_clashes.is_empty());
    }

    #[test]
    fn keeps_name_clashes_it_finds_and_reports_them() {
        let mut both = paused(sam("both"));
        both.name = "alex".into();
        let stored = Stored { profiles: vec![alex("left"), both.clone()], ..Stored::default() };
        let mut s = Scheduler::new(stored, at(8, 1, 0));
        assert_eq!(
            s.view().profile_name_clashes,
            [NameClash { name: "Alex".into(), profile_ids: vec!["A1".into(), "B2".into()] }]
        );
        // Each can be saved with its name unchanged, edits and all.
        let mut edited = alex("left");
        edited.night.bedtime.minutes = 1350;
        s.save_profile(edited, LIMITS).unwrap();
        both.night.bedtime.minutes = 1290;
        s.save_profile(both, LIMITS).unwrap();
        assert_eq!(s.view().profiles.len(), 2);
        // A third one may not join them.
        let mut third = paused(alex("right"));
        third.id = "C3".into();
        assert!(s.save_profile(third, LIMITS).unwrap_err().starts_with(NAME_TAKEN));
        // Renaming one ends the clash.
        let mut renamed = paused(sam("both"));
        renamed.name = "Sam".into();
        s.save_profile(renamed, LIMITS).unwrap();
        assert!(s.view().profile_name_clashes.is_empty());
    }

    #[test]
    fn unique_names() {
        assert_eq!(unique_name("Alex", ["Sam"]), "Alex");
        assert_eq!(unique_name(" Alex ", ["alex"]), "Alex 2");
        assert_eq!(unique_name("Alex", ["Alex", "ALEX 2"]), "Alex 3");
        let long = "x".repeat(64);
        let n = unique_name(&long, [long.as_str()]);
        assert_eq!(n.chars().count(), 64);
        assert!(n.ends_with(" 2"));
    }

    #[test]
    fn conflict_rule() {
        let pair = |a: Profile, b: Profile| shared_zone(&a, &b);
        assert_eq!(pair(alex("both"), sam("right")), Some(Zone::Right));
        assert_eq!(pair(alex("right"), sam("both")), Some(Zone::Right));
        assert_eq!(pair(alex("both"), sam("both")), Some(Zone::Both));
        assert_eq!(pair(alex("left"), sam("left")), Some(Zone::Left));
        assert_eq!(pair(alex("left"), sam("right")), None);
        assert_eq!(pair(alex("both"), paused(sam("right"))), None);
        let mut away = sam("right");
        away.is_away = true;
        assert_eq!(pair(alex("right"), away), Some(Zone::Right));
    }

    #[test]
    fn cool_fast_runs_cold_then_hands_back() {
        let mut s = scheduler(at(8, 1, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(at(8, 1, 0), LIMITS);
        let effects = s.cool_fast(Zone::Left, 10, at(8, 1, 0), (-80, 100));
        assert_eq!(effects[0].level, Some(-80));
        assert_eq!(s.view().cool_fast_until_ms[0], Some(at(8, 1, 10)));
        let seen = run(&mut s, at(8, 1, 1), at(8, 1, 12));
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, at(8, 1, 10));
        assert_eq!(seen[0].1.level, Some(-20));
        assert_eq!(s.view().cool_fast_until_ms[0], None);

        // Outside a night it ends by switching off.
        let mut s = scheduler(at(8, 12, 0));
        s.cool_fast(Zone::Right, 5, at(8, 12, 0), LIMITS);
        assert_eq!(run(&mut s, at(8, 12, 1), at(8, 12, 6)), [(at(8, 12, 5), off(Side::Right))]);
    }

    #[test]
    fn cooling_ends_during_alarm_heat_without_losing_the_shutoff() {
        for standalone in [true, false] {
            let mut s = scheduler(at(8, 6, 39));
            let mut p = alex("both");
            if standalone {
                p.routines = Some(vec![]);
            }
            s.save_profile(p, LIMITS).unwrap();
            assert_eq!(s.tick(at(8, 6, 40), LIMITS).0.len(), 2);
            s.cool_fast(Zone::Left, 5, at(8, 6, 42), LIMITS);
            assert!(s.tick(at(8, 6, 46), LIMITS).0.is_empty());
            assert_eq!(s.tick(at(8, 6, 47), LIMITS).0, [on(Side::Left, 30, 43 * 60)]);
            assert!(s.tick(at(8, 7, 0), LIMITS).0.is_empty());
            assert_eq!(s.take_buzzes().len(), 2);
        }
    }

    #[test]
    fn cool_fast_restores_the_nap_target_and_countdown_without_a_zone() {
        let start = at(8, 12, 0);
        let mut s = Scheduler::new(Stored::default(), start);
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.start_nap("A1", 30, start).unwrap();
        let report = |level| Some(Report {
            priming: None,
            sides: [SideReport { is_on: Some(true), target_level: Some(level) }; 2],
        });
        s.frank_reported(report(17));
        let cooling = s.cool_fast(Zone::Left, 5, start, LIMITS);
        assert_eq!(cooling, [on(Side::Left, -100, 300)]);
        s.failed(&cooling);
        assert_eq!(s.tick(at(8, 12, 1), LIMITS).0, [on(Side::Left, -100, 240)]);
        s.frank_reported(report(-100));
        s.cool_fast(Zone::Both, 10, at(8, 12, 2), LIMITS);
        s.turned_off(Zone::Right, at(8, 12, 3));
        let effects = s.tick(at(8, 12, 12), LIMITS).0;
        assert_eq!(effects, [on(Side::Left, 17, 18 * 60)]);
        s.failed(&effects);
        assert_eq!(s.tick(at(8, 12, 13), LIMITS).0, [on(Side::Left, 17, 17 * 60)]);
        assert_eq!(s.tick(at(8, 12, 30), LIMITS).0, [off(Side::Left)]);
        assert_eq!(s.take_buzzes().len(), 1);
    }

    #[test]
    fn nap_started_during_cool_fast_keeps_both_deadlines_without_a_zone() {
        for minutes in [5, 20] {
            let start = at(8, 12, 0);
            let mut s = Scheduler::new(Stored::default(), start);
            let mut p = alex("left");
            p.night.bedtime_level = -25;
            s.save_profile(p, LIMITS).unwrap();
            s.cool_fast(Zone::Left, 10, start, LIMITS);
            let nap = s.start_nap("A1", minutes, at(8, 12, 2)).unwrap();
            assert_eq!(nap, [Effect { side: Side::Left, level: None, seconds: 480 }]);
            if minutes == 5 {
                assert!(s.tick(at(8, 12, 7), LIMITS).0.is_empty());
                assert_eq!(s.tick(at(8, 12, 10), LIMITS).0, [off(Side::Left)]);
            } else {
                assert_eq!(s.tick(at(8, 12, 10), LIMITS).0, [on(Side::Left, -25, 720)]);
                assert_eq!(s.tick(at(8, 12, 22), LIMITS).0, [off(Side::Left)]);
            }
            assert_eq!(s.take_buzzes()[0].at_ms, start + i64::from(minutes + 2) * MINUTE_MS);
            assert_eq!(s.view().cool_fast_until_ms, [None; 2]);
        }
    }

    #[test]
    fn away_cancels_cool_fast_on_the_next_tick_only_on_its_side() {
        let start = at(8, 12, 0);
        let mut s = scheduler(start);
        let mut p = alex("left");
        s.save_profile(p.clone(), LIMITS).unwrap();
        s.start_nap("A1", 30, start).unwrap();
        s.cool_fast(Zone::Both, 10, start, LIMITS);
        p.is_away = true;
        s.save_profile(p.clone(), LIMITS).unwrap();
        assert_eq!(s.tick(start + 1000, LIMITS).0, [off(Side::Left)]);
        assert_eq!(s.view().cool_fast_until_ms, [None, Some(at(8, 12, 10))]);
        p.is_away = false;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(run(&mut s, at(8, 12, 1), at(8, 12, 31)), [(at(8, 12, 10), off(Side::Right))]);
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn a_temperature_tap_restores_the_nap_duration_after_cooling() {
        let start = at(8, 12, 0);
        let mut s = scheduler(start);
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.start_nap("A1", 20, start).unwrap();
        s.cool_fast(Zone::Left, 5, start, LIMITS);
        let effect = s.tap(tap(Side::Left, Gesture::Double), Some(-80), at(8, 12, 1), LIMITS);
        assert_eq!(effect, Some(TapEffect::SetLevelFor { side: Side::Left, level: -90, seconds: 1140 }));
        assert!(s.tick(at(8, 12, 5), LIMITS).0.is_empty());
    }

    #[test]
    fn a_nap_turns_off_at_its_end() {
        let mut s = scheduler(at(8, 14, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        let effects = s.start_nap("A1", 20, at(8, 14, 0)).unwrap();
        assert_eq!(effects, [Effect { side: Side::Left, level: None, seconds: 1200 }]);
        assert_eq!(run(&mut s, at(8, 14, 1), at(8, 14, 25)), [(at(8, 14, 20), off(Side::Left))]);
        assert_eq!(s.stored.profiles[0].nap_ends_at, None);
    }

    #[test]
    fn switching_on_starts_at_the_bedtime_level() {
        let mut s = scheduler(at(8, 14, 0));
        let mut p = alex("left");
        p.night.bedtime_level = -30;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(s.start_level(Side::Left, None, 0, LIMITS), -30);
        assert_eq!(s.start_level(Side::Left, Some("A1"), 0, LIMITS), -30);
        assert_eq!(s.start_level(Side::Right, None, 0, LIMITS), 0);
        assert_eq!(s.start_level(Side::Left, None, 0, (-20, 100)), -20);
    }

    #[test]
    fn a_one_time_alarm_switches_itself_off() {
        let mut s = scheduler(at(8, 6, 0));
        let mut p = alex("left");
        p.alarms[0].weekdays.clear();
        s.save_profile(p, LIMITS).unwrap();
        let (_, changed) = s.tick(at(8, 7, 0), LIMITS);
        assert!(changed);
        assert!(!s.stored.profiles[0].alarms[0].is_enabled);
    }

    fn once_at_eight_thirty() -> Profile {
        let mut p = alex("left");
        p.alarms[0].weekdays.clear();
        p.alarms[0].time.minutes = 510;
        p.alarms[0].thermal_wake_minutes = 0;
        p
    }

    #[test]
    fn a_one_time_alarm_keeps_its_end_across_restarts_and_only_for_that_night() {
        let dir = files::test_dir("once-end");
        let mut s = Scheduler::load(&dir, at(8, 8, 28)).unwrap();
        s.set_time_zone(TZ).unwrap();
        s.save_profile(once_at_eight_thirty(), LIMITS).unwrap();
        assert_eq!(s.tick(at(8, 8, 29), LIMITS).0, [on(Side::Left, 0, 31 * 60)]);
        assert!(run(&mut s, at(8, 8, 30), at(8, 8, 40)).is_empty());

        let mut s = Scheduler::load(&dir, at(8, 8, 45)).unwrap();
        assert_eq!(s.tick(at(8, 8, 45), LIMITS).0, [on(Side::Left, 0, 15 * 60)]);
        assert_eq!(run(&mut s, at(8, 8, 46), at(8, 9, 1)), [(at(8, 9, 0), off(Side::Left))]);
        assert_eq!(s.tick(at(9, 7, 59), LIMITS).0, [on(Side::Left, 0, 60)]);
        assert_eq!(s.tick(at(9, 8, 0), LIMITS).0, [off(Side::Left)]);
    }

    #[test]
    fn a_later_fallback_cannot_restart_or_extend_a_one_time_night() {
        for delay in [0, 30] {
            let mut s = scheduler(at(8, 8, 28));
            let mut p = once_at_eight_thirty();
            p.night.fallback_minutes = 720;
            p.night.off_after_alarm_minutes = delay;
            s.save_profile(p, LIMITS).unwrap();
            s.tick(at(8, 8, 29), LIMITS);
            let end = at(8, 8, 30) + i64::from(delay) * MINUTE_MS;
            assert_eq!(run(&mut s, at(8, 8, 30), at(8, 10, 1)), [(end, off(Side::Left))]);
        }
    }

    #[test]
    fn a_second_one_time_alarm_does_not_move_the_first_shutoff() {
        let mut s = scheduler(at(8, 8, 29));
        let mut p = once_at_eight_thirty();
        let mut second = p.alarms[0].clone();
        second.id = "W2".into();
        second.time.minutes = 525;
        p.alarms.push(second);
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 8, 30), LIMITS);
        assert_eq!(s.next_alarms(at(8, 8, 31))[0], Some(at(8, 8, 45)));
        assert_eq!(run(&mut s, at(8, 8, 31), at(8, 9, 15)), [(at(8, 9, 0), off(Side::Left))]);
    }

    #[test]
    fn manual_off_during_the_one_time_delay_holds_through_dawn() {
        let mut s = scheduler(at(8, 8, 29));
        let mut p = once_at_eight_thirty();
        p.night.dawn_after_minutes = 645; // 08:45
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 8, 30), LIMITS);
        s.turned_off(Zone::Left, at(8, 8, 35));
        assert!(run(&mut s, at(8, 8, 36), at(8, 8, 59)).is_empty());
        s.tick(at(8, 9, 0), LIMITS);
        assert_eq!(s.tick(at(8, 22, 0), LIMITS).0, [on(Side::Left, 0, 10 * 3600)]);
    }

    #[test]
    fn an_alarm_buzzes_its_sides_once() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.tick(at(8, 6, 59), LIMITS);
        assert!(s.take_buzzes().is_empty());
        s.tick(at(8, 7, 0), LIMITS);
        let buzzes = s.take_buzzes();
        assert_eq!(buzzes.len(), 2);
        assert_eq!((buzzes[0].side, buzzes[1].side), (Side::Left, Side::Right));
        assert_eq!((buzzes[0].intensity, buzzes[0].pattern.as_str()), (50, "rise"));
        assert_eq!(buzzes[0].at_ms, at(8, 7, 0));
        s.tick(at(8, 7, 1), LIMITS);
        assert!(s.take_buzzes().is_empty());
        // Missed by frank: retried for two minutes, then dropped.
        s.buzz_failed(buzzes.clone(), at(8, 7, 1));
        assert_eq!(s.take_buzzes().len(), 2);
        s.buzz_failed(buzzes, at(8, 7, 2));
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn left_off_before_a_shared_alarm_skips_both_sides() {
        let now = at(17, 4, 44);
        let mut s = scheduler(now);
        let mut p = alex("both");
        p.alarms[0].time.minutes = 330;
        s.save_profile(p, LIMITS).unwrap();
        s.tick(now, LIMITS);
        s.alarm_stopped(now);
        s.turned_off(s.manual_zone(Zone::Left), now);
        assert_eq!(s.skipped_alarms(now).len(), 1);
        assert!(run(&mut s, now, at(17, 5, 30)).is_empty());
        assert!(s.take_buzzes().is_empty());
        assert!(s.ringing.is_empty());
    }

    #[test]
    fn only_running_both_profiles_link_manual_controls() {
        let now = at(8, 6, 0);
        let mut s = scheduler(now);
        assert_eq!(s.manual_zone(Zone::Left), Zone::Left);
        let mut p = alex("both");
        p.is_away = true;
        s.save_profile(p.clone(), LIMITS).unwrap();
        assert_eq!(s.manual_zone(Zone::Right), Zone::Right);
        p.is_away = false;
        p.is_paused = true;
        s.save_profile(p.clone(), LIMITS).unwrap();
        assert_eq!(s.manual_zone(Zone::Left), Zone::Left);
        p.is_paused = false;
        p.taps = Some(SideTaps { triple: Some(TapAction::Warmer { steps: 1 }), ..SideTaps::default() });
        s.save_profile(p, LIMITS).unwrap();
        s.start_nap("A1", 30, now).unwrap();
        assert_eq!(s.cool_fast(s.manual_zone(Zone::Right), 5, now, LIMITS).len(), 2);
        let effect = s.tap(tap(Side::Right, Gesture::Triple), Some(-100), now, LIMITS).unwrap();
        assert_eq!(crate::control::tap_commands(effect).len(), 4);
        assert_eq!(s.view().cool_fast_until_ms, [None; 2]);
        s.turned_off(s.manual_zone(Zone::Right), now);
        assert!(s.view().profiles[0].nap_end().is_none());
        s.turned_on(s.manual_zone(Zone::Left), now);
        assert_eq!(s.manual_on(), [Some(now); 2]);
        assert!(s.skipped_alarms(now).is_empty());
    }

    #[test]
    fn partial_off_keeps_the_unacknowledged_side_armed() {
        let mut s = scheduler(at(8, 6, 0));
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.turned_off(Zone::Left, at(8, 6, 30));
        s.tick(at(8, 7, 0), LIMITS);
        let buzzes = s.take_buzzes();
        assert_eq!(buzzes.len(), 1);
        assert_eq!(buzzes[0].side, Side::Right);
    }

    #[test]
    fn phone_alerts_skip_only_the_cancelled_occurrence_on_all_profile_sides() {
        let now = at(8, 6, 30);
        let mut s = scheduler(now);
        let mut p = alex("both");
        let mut once = p.alarms[0].clone();
        once.id = "once".into();
        once.weekdays.clear();
        p.alarms.push(once);
        s.save_profile(p.clone(), LIMITS).unwrap();
        s.turned_off(Zone::Left, now);
        assert!(s.skipped_alarms(now).is_empty());
        s.turned_off(Zone::Right, now);
        let mut added = p.alarms[0].clone();
        added.id = "new".into();
        p.alarms.push(added);
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(s.next_alarms(now), [Some(at(8, 7, 0)); 2]);
        assert_eq!(serde_json::json!(s.skipped_alarms(now)), serde_json::json!([
            {"profileId":"A1","alarmId":"W1","fireMs":at(8, 7, 0),"weekday":3,"nextWeekMs":at(15, 7, 0)},
            {"profileId":"A1","alarmId":"once","fireMs":at(8, 7, 0),"weekday":3,"nextWeekMs":null}
        ]));
        assert!(s.skipped_alarms(at(8, 7, 1)).is_empty());
        s.turned_on(Zone::Left, now);
        assert!(s.skipped_alarms(now).is_empty());
    }

    #[test]
    fn an_alarm_with_every_side_off_is_skipped_and_the_next_one_rings() {
        let mut s = scheduler(at(8, 6, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.turned_off(Zone::Left, at(8, 6, 30));
        s.tick(at(8, 7, 0), LIMITS);
        assert!(s.take_buzzes().is_empty());
        assert!(s.stored.profiles[0].alarms[0].is_enabled);
        s.tick(at(9, 7, 0), LIMITS);
        assert_eq!(s.take_buzzes().len(), 1, "a day later the alarm rings again");
    }

    #[test]
    fn turning_the_bed_back_on_brings_the_alarm_back() {
        let mut s = scheduler(at(8, 6, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.turned_off(Zone::Left, at(8, 6, 30));
        s.turned_on(Zone::Left, at(8, 6, 40));
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.take_buzzes().len(), 1);
    }

    #[test]
    fn saturday_warmup_stops_after_the_alarm_even_if_the_hub_stops() {
        // The bedtime routine runs Sunday through Thursday. The sleeper
        // adds a one-time alarm for a Saturday flight.
        let mut s = scheduler(at(12, 6, 39));
        let mut p = alex("left");
        p.routines.as_mut().unwrap()[0].weekdays = vec![1, 2, 3, 4, 5];
        p.alarms[0].weekdays.clear();
        s.save_profile(p, LIMITS).unwrap();
        let effects = s.tick(at(12, 6, 40), LIMITS).0;
        assert_eq!(effects, [on(Side::Left, 30, 50 * 60)]);

        let frank = frank_proto::fake::FakeFrank::new();
        for cmd in crate::control::effect_commands(&effects, LIMITS.0, LIMITS.1) {
            frank.state().handle(&cmd.to_request().body().unwrap());
        }
        frank.advance(20 * 60);
        assert!(s.tick(at(12, 7, 0), LIMITS).0.is_empty());
        assert_eq!(s.take_buzzes().len(), 1);
        assert!(s.stop_alarm("W1", at(12, 7, 0)).is_some());
        // No further hub commands. The controller itself holds the deadline.
        frank.advance(30 * 60 - 1);
        assert_eq!(frank.state().left.seconds_remaining, 1);
        frank.advance(1);
        assert_eq!(frank.state().left.seconds_remaining, 0);
    }

    #[test]
    fn away_stops_only_active_standalone_heat_on_the_next_tick() {
        for now in [at(8, 6, 41), at(8, 7, 30)] {
            let mut s = scheduler(at(8, 6, 39));
            let mut p = alex("both");
            p.routines = Some(vec![]);
            s.save_profile(p.clone(), LIMITS).unwrap();
            assert_eq!(s.tick(at(8, 6, 40), LIMITS).0.len(), 2);
            p.is_away = true;
            s.save_profile(p, LIMITS).unwrap();
            s.manual(Zone::Right);
            let effects = s.tick(now, LIMITS).0;
            if now < at(8, 7, 30) {
                assert_eq!(effects, [off(Side::Left)]);
            } else {
                assert!(effects.is_empty());
            }
            assert!(s.watcher.sides.iter().all(Option::is_none));
            assert!(s.tick(now + 1000, LIMITS).0.is_empty());
        }
    }

    #[test]
    fn standalone_warmup_uses_only_the_time_left_even_on_retry() {
        let fire = at(8, 7, 0);
        let mut s = scheduler(fire - MINUTE_MS);
        let mut p = alex("left");
        p.routines = Some(vec![]);
        p.night.off_after_alarm_minutes = 0;
        s.save_profile(p, LIMITS).unwrap();
        let effects = s.tick(fire - 45_000, LIMITS).0;
        assert_eq!(effects, [on(Side::Left, 30, 45)]);
        s.failed(&effects);
        let retry = s.tick(fire - 15_000, LIMITS).0;
        assert_eq!(retry, [on(Side::Left, 30, 15)]);
        s.failed(&retry);
        assert!(s.tick(fire, LIMITS).0.is_empty());
        assert_eq!(s.take_buzzes().len(), 1);
    }

    #[test]
    fn dawn_respects_alarm_heat_only_on_the_warming_side() {
        for (dawn, transition, seconds) in [(470, at(8, 6, 50), 2400), (480, at(8, 7, 0), 1800)] {
            let mut s = scheduler(at(8, 6, 38));
            let mut left = alex("left");
            left.night.dawn_after_minutes = dawn; // From 23:00 to 06:50 or 07:00.
            let mut right = sam("right");
            right.night.dawn_after_minutes = dawn;
            right.alarms[0].id = "W2".into();
            right.alarms[0].thermal_wake_minutes = 0;
            s.save_profile(left, LIMITS).unwrap();
            s.save_profile(right, LIMITS).unwrap();
            s.tick(at(8, 6, 39), LIMITS);
            let changes = run(&mut s, at(8, 6, 40), at(8, 7, 30));
            let end = at(8, 7, 30);
            assert_eq!(changes, [
                (at(8, 6, 40), on(Side::Left, 30, 3000)),
                (transition, on(Side::Right, 0, seconds)),
                (end, off(Side::Left)),
                (end, off(Side::Right)),
            ]);
        }
    }

    #[test]
    fn dawn_follows_a_cancelled_warmup_but_respects_off() {
        let mut s = scheduler(at(8, 6, 39));
        let mut p = alex("both");
        p.night.dawn_after_minutes = 470;
        s.save_profile(p.clone(), LIMITS).unwrap();
        assert_eq!(s.tick(at(8, 6, 40), LIMITS).0.len(), 2);
        s.turned_off(Zone::Left, at(8, 6, 41));
        p.alarms[0].thermal_wake_minutes = 0;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(s.tick(at(8, 6, 50), LIMITS).0, [on(Side::Right, 0, 2400)]);
    }

    #[test]
    fn a_bed_turned_off_does_not_warm_up_for_the_alarm() {
        let mut s = scheduler(at(8, 6, 0));
        let mut p = alex("left");
        p.alarms[0].thermal_wake_minutes = 20;
        p.alarms[0].thermal_wake_level = 30;
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 6, 1), LIMITS);
        s.turned_off(Zone::Left, at(8, 6, 30));
        let (effects, _) = s.tick(at(8, 6, 45), LIMITS);
        assert!(effects.is_empty(), "{effects:?}");
    }

    #[test]
    fn a_bed_turned_off_stays_off_through_the_nights_next_phase() {
        // Bedtime 22:00 at 0, Night at 23:00 at -20, Dawn at 02:00 at 0.
        let mut s = scheduler(at(7, 21, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(at(7, 22, 30), LIMITS);
        s.turned_off(Zone::Left, at(7, 22, 40));
        let (effects, _) = s.tick(at(7, 23, 5), LIMITS);
        assert!(effects.is_empty(), "Night does not turn it back on: {effects:?}");
        let (effects, _) = s.tick(at(8, 2, 5), LIMITS);
        assert!(effects.is_empty(), "nor does Dawn: {effects:?}");
        // The next night starts as usual.
        s.tick(at(8, 12, 0), LIMITS);
        let (effects, _) = s.tick(at(8, 21, 45), LIMITS);
        assert!(effects.iter().any(|e| e.level.is_some()), "{effects:?}");
    }

    #[test]
    fn a_bed_turned_off_before_the_night_starts_with_it() {
        let mut s = scheduler(at(7, 20, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(at(7, 20, 1), LIMITS);
        s.turned_off(Zone::Left, at(7, 20, 30));
        let (effects, _) = s.tick(at(7, 21, 45), LIMITS);
        assert!(effects.iter().any(|e| e.level.is_some()), "{effects:?}");
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.take_buzzes().len(), 1, "and its alarm rings");
    }

    #[test]
    fn off_cancels_only_the_selected_side_of_an_active_wake() {
        let mut s = scheduler(at(8, 6, 59));
        s.save_profile(sounding("both", "chimes"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert!(s.turned_off(Zone::Left, at(8, 7, 1)));
        s.tick(at(8, 7, 1), LIMITS);
        let buzzes = s.take_buzzes();
        assert_eq!(buzzes.len(), 1);
        assert_eq!(buzzes[0].side, Side::Right);
        assert_eq!(s.view().alarms[0].sides, ["right"]);
        assert!(s.alarm_sound(at(8, 7, 1)).is_some());
        assert!(s.turned_off(Zone::Right, at(8, 7, 2)));
        s.tick(at(8, 7, 4), LIMITS);
        assert!(s.alarm_sound(at(8, 7, 4)).is_none());
        assert!(s.take_buzzes().is_empty());
        assert!(s.view().alarms.is_empty());
    }

    #[test]
    fn off_skips_an_existing_wake_but_not_a_new_one() {
        let mut s = scheduler(at(7, 19, 59));
        let mut p = alex("left");
        p.routines = Some(vec![]);
        s.save_profile(p.clone(), LIMITS).unwrap();
        s.turned_off(Zone::Left, at(7, 20, 0));
        let mut new = p.alarms[0].clone();
        new.id = "new".into();
        new.weekdays.clear();
        p.alarms.push(new);
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(s.next_alarms(at(7, 20, 1))[0], Some(at(8, 7, 0)));
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.view().alarms[0].id, "new");
        assert_eq!(s.take_buzzes().len(), 1);
    }

    #[test]
    fn off_lasts_until_the_end_of_a_long_night() {
        let mut s = scheduler(at(7, 21, 59));
        let mut p = alex("left");
        p.alarms[0].time.minutes = 11 * 60;
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(7, 22, 0), LIMITS);
        s.turned_off(Zone::Left, at(7, 22, 1));
        assert!(s.tick(at(8, 10, 40), LIMITS).0.is_empty());
        s.tick(at(8, 11, 0), LIMITS);
        assert!(s.take_buzzes().is_empty());
        assert_eq!(s.next_alarms(at(8, 11, 1))[0], Some(at(9, 11, 0)));
    }

    #[test]
    fn manual_on_resumes_only_that_sides_remaining_warmup() {
        let mut s = scheduler(at(8, 6, 0));
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.tick(at(8, 6, 1), LIMITS);
        s.turned_off(Zone::Left, at(8, 6, 20));
        assert_eq!(s.tick(at(8, 6, 40), LIMITS).0, [on(Side::Right, 30, 3000)]);
        s.turned_on(Zone::Left, at(8, 6, 42));
        assert_eq!(s.tick(at(8, 6, 42), LIMITS).0, [on(Side::Left, 30, 2880)]);
        assert!(s.tick(at(8, 6, 43), LIMITS).0.is_empty());
    }

    #[test]
    fn a_snooze_does_not_follow_a_removed_or_inactive_owner() {
        for edit in ["away", "pause", "delete", "move", "disable", "remove"] {
            let mut s = scheduler(at(8, 6, 59));
            let mut p = alex("left");
            s.save_profile(p.clone(), LIMITS).unwrap();
            s.tick(at(8, 7, 0), LIMITS);
            s.snooze_alarm("W1", 9, at(8, 7, 1)).unwrap();
            match edit {
                "away" => p.is_away = true,
                "pause" => p.is_paused = true,
                "move" => p.zone = Zone::Right,
                "disable" => p.alarms[0].is_enabled = false,
                "remove" => p.alarms.clear(),
                _ => s.delete_profile(&p.id).unwrap(),
            }
            if edit != "delete" {
                s.save_profile(p, LIMITS).unwrap();
            }
            s.tick(at(8, 7, 10), LIMITS);
            assert!(s.take_buzzes().is_empty(), "{edit}");
            assert!(s.view().alarms.is_empty(), "{edit}");
        }
    }

    #[test]
    fn a_stop_tap_at_renewal_drops_retries_and_the_new_buzz() {
        let mut s = scheduler(at(8, 6, 59));
        with_partner(&mut s);
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        let now = at(8, 7, 3);
        s.tick(now, LIMITS);
        let failed = s.take_buzzes();
        assert_eq!(failed.len(), 2);
        s.buzz_failed(failed.clone(), now);
        assert_eq!(s.tap(tap(Side::Left, Gesture::Double), None, now, LIMITS), Some(TapEffect::StopAlarm));
        s.buzz_failed(failed, now + 1000);
        let renewed = s.take_buzzes();
        assert_eq!(renewed.len(), 1);
        assert_eq!(renewed[0].side, Side::Right);
    }

    #[test]
    fn a_failed_last_second_buzz_expires_with_the_alarm() {
        let mut s = scheduler(at(8, 6, 59));
        s.save_profile(alex("left"), LIMITS).unwrap();
        let end = at(8, 7, 30);
        s.tick(end - 1000, LIMITS);
        let failed = s.take_buzzes();
        assert_eq!(failed[0].seconds, 1);
        s.buzz_failed(failed, end - 1000);
        s.tick(end, LIMITS);
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn snooze_drops_a_failed_buzz_until_the_new_wake() {
        let mut s = scheduler(at(8, 6, 59));
        s.save_profile(alex("left"), LIMITS).unwrap();
        let now = at(8, 7, 0);
        s.tick(now, LIMITS);
        let failed = s.take_buzzes();
        assert_eq!(failed.len(), 1);
        s.buzz_failed(failed.clone(), now);
        s.snooze_alarm("W1", 9, now + 1000).unwrap();
        s.buzz_failed(failed, now + 2000);
        assert!(s.take_buzzes().is_empty());
        s.tick(at(8, 7, 9) + 1000, LIMITS);
        assert_eq!(s.take_buzzes().len(), 1);
    }

    #[test]
    fn an_off_reply_across_the_alarm_time_cancels_only_the_acknowledged_side() {
        let mut s = scheduler(at(8, 6, 59));
        s.save_profile(alex("both"), LIMITS).unwrap();
        let fire = at(8, 7, 0);
        s.tick(fire - 1000, LIMITS);
        // The scheduler waits for the reply before handling the alarm.
        s.turned_off(Zone::Left, fire + 1000);
        s.tick(fire + 1001, LIMITS);
        let buzzes = s.take_buzzes();
        assert_eq!(buzzes.len(), 1);
        assert_eq!(buzzes[0].side, Side::Right);
    }

    #[test]
    fn a_silent_alarm_does_not_buzz() {
        let mut s = scheduler(at(8, 6, 58));
        let mut p = alex("left");
        p.alarms[0].vibrates = false;
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert!(s.take_buzzes().is_empty());
    }

    fn tap(side: Side, gesture: Gesture) -> Tap {
        Tap { side, gesture }
    }

    #[test]
    fn a_double_tap_snoozes_a_ringing_alarm_a_triple_stops_and_cools_otherwise() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("left"), LIMITS).unwrap();
        let double = tap(Side::Left, Gesture::Double);
        let cooler = Some(TapEffect::SetLevel { side: Side::Left, level: -10 });
        // Before the alarm: the default double tap cools.
        assert_eq!(s.tap(double, Some(0), at(8, 6, 59), LIMITS), cooler);
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.take_buzzes().len(), 1);
        assert_eq!(s.view().alarm_ringing_until_ms, [Some(at(8, 7, 30)), None]);
        // The other side's tap does not stop it: it cools that side.
        assert_eq!(
            s.tap(tap(Side::Right, Gesture::Double), Some(0), at(8, 7, 1), LIMITS),
            Some(TapEffect::SetLevel { side: Side::Right, level: -10 })
        );
        assert_eq!(s.view().alarm_ringing_until_ms[0], Some(at(8, 7, 30)));
        // A quad tap does nothing while it rings: no stop, no temperature.
        assert_eq!(s.tap(tap(Side::Left, Gesture::Quad), Some(0), at(8, 7, 1), LIMITS), None);
        // A double tap snoozes it for 9 minutes.
        assert_eq!(s.tap(double, Some(0), at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
        assert_eq!(s.view().alarm_ringing_until_ms, [None, None]);
        assert_eq!(s.next_alarms(at(8, 7, 2))[0], Some(at(8, 7, 10)));
        assert!(s.take_stop_offs().is_empty(), "a snooze leaves the bed on");
        assert_eq!(s.tap(double, Some(0), at(8, 7, 2), LIMITS), cooler);
        // When it rings again a triple tap stops it, and turns the side off.
        s.tick(at(8, 7, 10), LIMITS);
        assert_eq!(s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 11), LIMITS), Some(TapEffect::StopAlarm));
        assert_eq!(s.take_stop_offs(), [Side::Left]);
        // After the vibration has run out there is nothing to stop.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.tap(double, Some(0), at(8, 7, 30), LIMITS), cooler);
        // A double tap set to nothing still stops a ringing alarm.
        let mut s = scheduler(at(8, 6, 58));
        let mut p = alex("left");
        p.taps = Some(SideTaps { double: None, ..SideTaps::default() });
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.tap(double, Some(0), at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
    }

    #[test]
    fn an_alarm_vibrates_until_stopped_or_the_limit() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        let first = s.take_buzzes();
        assert_eq!((first.len(), first[0].seconds), (1, BUZZ_SECONDS));
        let rise = first[0].pattern == "rise";
        // Each vibration runs out after 3 minutes; the next follows at once.
        run(&mut s, at(8, 7, 1), at(8, 7, 2));
        assert!(s.take_buzzes().is_empty());
        s.tick(at(8, 7, 3), LIMITS);
        let again = s.take_buzzes();
        assert_eq!((again.len(), again[0].at_ms, again[0].seconds), (1, at(8, 7, 3), BUZZ_SECONDS));
        if rise {
            assert_eq!(again[0].pattern, "double", "a rise rises once");
        }
        // Left alone it stops after 30 minutes: 10 vibrations in all.
        let mut n = 1 + again.len();
        for m in 4..=40 {
            s.tick(at(8, 7, m), LIMITS);
            n += s.take_buzzes().len();
        }
        assert_eq!(n, 10);
        assert_eq!(s.view().alarm_ringing_until_ms, [None, None]);
        // A triple tap stops it for good.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        assert_eq!(s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 5), LIMITS), Some(TapEffect::StopAlarm));
        run(&mut s, at(8, 7, 6), at(8, 7, 40));
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn a_tap_stop_rings_a_partners_alarm_again() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("left"), LIMITS).unwrap();
        let mut partner = alex("right");
        partner.id = "B2".into();
        partner.name = "Sam".into();
        partner.alarms[0].id = "W2".into();
        s.save_profile(partner, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.take_buzzes().len(), 2);
        let now = at(8, 7, 1);
        assert_eq!(s.tap(tap(Side::Left, Gesture::Triple), Some(0), now, LIMITS), Some(TapEffect::StopAlarm));
        let again = s.take_buzzes();
        assert_eq!(again.len(), 1);
        assert_eq!((again[0].side, again[0].seconds, again[0].at_ms), (Side::Right, 180, now));
        assert_eq!(s.view().alarm_ringing_until_ms, [None, Some(at(8, 7, 30))]);
    }

    #[test]
    fn a_both_sides_alarm_stops_on_both() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        assert_eq!(s.tap(tap(Side::Right, Gesture::Triple), None, at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
        assert!(s.take_buzzes().is_empty());
        assert_eq!(s.view().alarm_ringing_until_ms, [None, None]);
    }

    #[test]
    fn pod_dismissal_without_gesture_counters_uses_the_sensor_count() {
        use crate::state::{HubState, Mode};
        use frank_proto::{DeviceStatus, TapCounts};

        for (event, stop) in [
            ("1797427917.508116 eight-pod frank[636]: DBG:42810958 Sensor.cpp:859 handleCommand|[TTC] side 0, taps 2, time 1797427917, alarm 1", false),
            ("1797430318.801910 eight-pod frank[636]: DBG:45212251 Sensor.cpp:859 handleCommand|[TTC] side 0, taps 3, time 1797430318, alarm 1", true),
        ] {
            let mut hub = HubState::new("eight-pod".into(), Mode::Control);
            let status = |left| DeviceStatus {
                dismiss_alarm: Some(TapCounts { left, right: 0 }),
                ..DeviceStatus::default()
            };
            let start = if stop { 1797430318200 } else { 1797427917200 };
            hub.apply_status(&status(0), start);
            hub.apply_status(&status(1), start + 1000);
            assert!(hub.taps.is_empty());
            let tap = hub.dismissals.pop().unwrap().resolve_with(|_, _| Some(event.into()));
            let mut s = scheduler(at(8, 6, 58));
            s.save_profile(alex("both"), LIMITS).unwrap();
            s.tick(at(8, 7, 0), LIMITS);
            assert_eq!(s.take_buzzes().len(), 2);
            assert_eq!(s.dismissed(tap, at(8, 7, 1)), Some(TapEffect::StopAlarm));
            assert_eq!(s.view().alarm_ringing_until_ms, [None, None]);
            assert_eq!(s.take_stop_offs().len(), if stop { 2 } else { 0 });
            s.tick(at(8, 7, 10), LIMITS);
            assert_eq!(s.take_buzzes().len(), if stop { 0 } else { 2 });
        }
    }

    #[test]
    fn frank_dismissing_one_side_stops_the_alarm_on_both() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        assert_eq!(s.dismissed(tap(Side::Left, Gesture::Triple), at(8, 7, 1)), Some(TapEffect::StopAlarm));
        assert_eq!(s.view().alarm_ringing_until_ms, [None, None]);
        // Nothing rings now: a dismissal is not the double tap's cooler.
        assert_eq!(s.dismissed(tap(Side::Left, Gesture::Double), at(8, 7, 2)), None);
        // The vibration is not sent again when frank's would have run out.
        s.tick(at(8, 7, 4), LIMITS);
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn a_dismissal_snoozes_when_the_double_tap_snoozes() {
        let mut s = scheduler(at(8, 6, 58));
        let mut p = alex("left");
        p.taps = Some(SideTaps {
            ringing: crate::taps::RingingTaps { double: Some(TapAction::SnoozeAlarm { minutes: 5 }), ..Default::default() },
            ..SideTaps::default()
        });
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.dismissed(tap(Side::Left, Gesture::Double), at(8, 7, 1)), Some(TapEffect::StopAlarm));
        assert!(s.take_stop_offs().is_empty(), "a snooze leaves the bed on");
        assert_eq!(s.next_alarms(at(8, 7, 2))[0], Some(at(8, 7, 6)));
    }

    #[test]
    fn a_stopped_alarm_turns_its_sides_off_for_the_night() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert!(s.snooze_alarm("W1", 9, at(8, 7, 1)).is_some());
        assert!(s.take_stop_offs().is_empty(), "a snooze leaves the bed on");
        // Stopped while snoozed, as from the app.
        assert!(s.stop_alarm("W1", at(8, 7, 5)).is_none());
        let offs = s.take_stop_offs();
        assert_eq!(offs, [Side::Left, Side::Right]);
        for side in offs {
            s.turned_off(Zone::of(side), at(8, 7, 5));
        }
        let later = run(&mut s, at(8, 7, 6), at(8, 8, 0));
        assert!(later.iter().all(|(_, e)| e.level.is_none()), "{later:?}");
        // The next night runs as usual.
        let next = run(&mut s, at(8, 21, 25), at(8, 21, 35));
        assert!(next.iter().any(|(_, e)| e.level.is_some()), "{next:?}");
    }

    #[test]
    fn a_stop_tap_turns_the_side_off_and_a_preview_stop_does_not() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
        assert_eq!(s.take_stop_offs(), [Side::Left]);
        let preview = Preview {
            vibrates: true,
            vibration_intensity: 50,
            vibration_pattern: "double".into(),
            sound_id: None,
            sound_volume: None,
            seconds: 10,
        };
        s.preview(Zone::Right, &preview, at(8, 12, 0)).unwrap();
        s.alarm_stopped(at(8, 12, 0) + 2000);
        assert!(s.take_stop_offs().is_empty());
    }

    fn stage(s: &Scheduler, now: i64) -> Option<Stage> {
        s.stages(now)[0].as_ref().map(|r| r.stage)
    }

    #[test]
    fn stages_follow_the_night_and_the_alarm() {
        let mut s = scheduler(at(7, 21, 0));
        s.save_profile(snoozing(alex("left")), LIMITS).unwrap();
        // Nothing runs until the clock is trusted.
        assert_eq!(s.stages(at(7, 22, 10)), [None, None]);
        s.set_clock(crate::clock::ClockView {
            trusted: true,
            reason: crate::clock::Reason::Ntp,
            ntp_synced: true,
            last_jump_ms: None,
            last_jump_at_ms: None,
        });
        assert_eq!(stage(&s, at(7, 21, 0)), None, "before the lead-in");
        let bedtime = s.stages(at(7, 21, 40))[0].clone().unwrap();
        assert_eq!((bedtime.stage, bedtime.profile_id.as_str(), bedtime.profile_name.as_str()), (Stage::Bedtime, "A1", "Alex"));
        assert_eq!(stage(&s, at(7, 23, 0)), Some(Stage::Night));
        assert_eq!(stage(&s, at(8, 3, 0)), Some(Stage::Dawn));
        assert_eq!(s.stages(at(8, 3, 0))[1], None, "nobody on the right");
        // The warm-up starts at 06:40 and the alarm rings at 07:00.
        run(&mut s, at(8, 6, 30), at(8, 6, 39));
        assert_eq!(stage(&s, at(8, 6, 39)), Some(Stage::Dawn));
        run(&mut s, at(8, 6, 40), at(8, 7, 0));
        assert_eq!(stage(&s, at(8, 6, 50)), Some(Stage::Alarm));
        assert_eq!(stage(&s, at(8, 7, 1)), Some(Stage::Alarm), "ringing");
        s.snooze_alarm("W1", 9, at(8, 7, 1));
        assert_eq!(stage(&s, at(8, 7, 2)), Some(Stage::Alarm), "snoozed");
        s.alarm_stopped(0);
        assert_eq!(stage(&s, at(8, 7, 3)), Some(Stage::Dawn), "over: the night until it ends");
        assert_eq!(stage(&s, at(8, 7, 30)), None, "the night ended");
    }

    #[test]
    fn snooze_rings_again_later() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(snoozing(alex("left")), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        assert_eq!(s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
        run(&mut s, at(8, 7, 2), at(8, 7, 9));
        assert!(s.take_buzzes().is_empty());
        s.tick(at(8, 7, 10), LIMITS);
        let again = s.take_buzzes();
        assert_eq!((again.len(), again[0].at_ms, again[0].seconds), (1, at(8, 7, 10), BUZZ_SECONDS));
        // The app's stop cancels a pending snooze.
        assert_eq!(s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 11), LIMITS), Some(TapEffect::StopAlarm));
        s.alarm_stopped(0);
        run(&mut s, at(8, 7, 12), at(8, 7, 30));
        assert!(s.take_buzzes().is_empty());
    }

    /// Stopping an alarm or turning the bed off by hand is a wake signal for
    /// sleep sessions; a snooze is not.
    #[test]
    fn stops_and_power_off_are_wake_signals() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(snoozing(alex("left")), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 1), LIMITS);
        assert_eq!(s.take_wakes(), [None, None], "a snooze");
        run(&mut s, at(8, 7, 2), at(8, 7, 10));
        assert_eq!(s.tap(tap(Side::Left, Gesture::Double), Some(0), at(8, 7, 11), LIMITS), Some(TapEffect::StopAlarm));
        assert_eq!(s.take_wakes(), [Some(at(8, 7, 11)), None]);
        assert_eq!(s.take_wakes(), [None, None], "taken once");
        s.turned_off(Zone::Right, at(8, 7, 20));
        assert_eq!(s.take_wakes(), [None, Some(at(8, 7, 20))]);
    }

    /// The next alarm per side, for Home Assistant: a snooze shows as the
    /// next one; a paused profile has none.
    #[test]
    fn api_snooze_and_next_alarm() {
        let mut s = scheduler(at(8, 6, 58));
        assert_eq!(s.next_alarms(at(8, 6, 58)), [None, None]);
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert_eq!(s.next_alarms(at(8, 6, 58)), [Some(at(8, 7, 0)), None]);
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        assert!(s.snooze_alarm("W1", 9, at(8, 7, 1)).is_some());
        assert_eq!(s.next_alarms(at(8, 7, 2)), [Some(at(8, 7, 10)), None]);
        run(&mut s, at(8, 7, 2), at(8, 7, 9));
        assert!(s.take_buzzes().is_empty());
        s.tick(at(8, 7, 10), LIMITS);
        assert_eq!(s.take_buzzes().len(), 1);
        // A paused profile has no next alarm.
        let mut paused = alex("left");
        paused.is_paused = true;
        s.save_profile(paused, LIMITS).unwrap();
        s.alarm_stopped(0);
        assert_eq!(s.next_alarms(at(8, 7, 20)), [None, None]);
    }

    /// The test profile with its alarm sounding `sound`.
    fn sounding(zone: &str, sound: &str) -> Profile {
        let mut p = alex(zone);
        p.alarms[0].sound_id = Some(sound.into());
        p
    }

    fn sound_of(s: &Scheduler, now: i64) -> Option<(String, String, i64)> {
        s.alarm_sound(now).map(|a| (a.alarm, a.sound, a.until_ms))
    }

    #[test]
    fn an_alarm_sounds_until_stopped() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(sounding("both", "chimes"), LIMITS).unwrap();
        s.tick(at(8, 6, 59), LIMITS);
        assert_eq!(s.alarm_sound(at(8, 6, 59)), None);
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.take_buzzes().len(), 2);
        let sound = Some(("W1".to_owned(), "chimes".to_owned(), at(8, 7, 30)));
        assert_eq!(sound_of(&s, at(8, 7, 1)), sound);
        // The app's stop ends it.
        s.alarm_stopped(0);
        assert_eq!(s.alarm_sound(at(8, 7, 1)), None);
        // A tap does too.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(sounding("left", "ocean"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert!(s.alarm_sound(at(8, 7, 1)).is_some());
        assert_eq!(s.tap(tap(Side::Left, Gesture::Double), Some(0), at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
        assert_eq!(s.alarm_sound(at(8, 7, 1)), None);
        // Left alone, it ends with the ringing window.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(sounding("left", "ocean"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert!(s.alarm_sound(at(8, 7, 29)).is_some());
        assert_eq!(s.alarm_sound(at(8, 7, 30)), None);
        // Without a sound it only vibrates.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.alarm_sound(at(8, 7, 1)), None);
    }

    #[test]
    fn a_sound_only_alarm_rings_without_vibrating() {
        let mut s = scheduler(at(8, 6, 58));
        let mut p = sounding("left", "chimes");
        p.alarms[0].vibrates = false;
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert!(s.take_buzzes().is_empty());
        assert_eq!(s.view().alarm_ringing_until_ms, [Some(at(8, 7, 30)), None]);
        assert!(s.alarm_sound(at(8, 7, 1)).is_some());
        assert_eq!(s.tap(tap(Side::Left, Gesture::Double), Some(0), at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
        assert_eq!(s.alarm_sound(at(8, 7, 1)), None);
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn a_snoozed_alarm_is_quiet_until_it_rings_again() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(snoozing(sounding("left", "chimes")), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
        assert_eq!(s.alarm_sound(at(8, 7, 1)), None);
        run(&mut s, at(8, 7, 2), at(8, 7, 9));
        assert_eq!(s.alarm_sound(at(8, 7, 9)), None);
        s.tick(at(8, 7, 10), LIMITS);
        assert_eq!(sound_of(&s, at(8, 7, 10)), Some(("W1".to_owned(), "chimes".to_owned(), at(8, 7, 40))));
    }

    #[test]
    fn a_partners_sound_carries_on_after_a_tap_stop() {
        // Left vibrates; right only sounds. Stopping left leaves right's sound.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("left"), LIMITS).unwrap();
        let mut partner = sounding("right", "ocean");
        partner.id = "B2".into();
        partner.name = "Sam".into();
        partner.alarms[0].id = "W2".into();
        partner.alarms[0].vibrates = false;
        s.save_profile(partner, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.take_buzzes().len(), 1);
        assert_eq!(s.tap(tap(Side::Left, Gesture::Double), Some(0), at(8, 7, 1), LIMITS), Some(TapEffect::StopAlarm));
        assert!(s.take_buzzes().is_empty());
        assert_eq!(sound_of(&s, at(8, 7, 1)), Some(("W2".to_owned(), "ocean".to_owned(), at(8, 7, 30))));
    }

    #[test]
    fn an_alarm_sounds_at_its_own_volume() {
        // Without one it plays at the speaker's volume.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(sounding("left", "ocean"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.alarm_sound(at(8, 7, 1)).unwrap().volume, None);
        // Its own, clamped to 0-100.
        let mut s = scheduler(at(8, 6, 58));
        let mut p = sounding("left", "ocean");
        p.alarms[0].sound_volume = Some(140);
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.alarm_sound(at(8, 7, 1)).unwrap().volume, Some(100));
        // A preview too.
        let mut s = scheduler(at(8, 12, 0));
        let now = at(8, 12, 0);
        s.preview(Zone::Left, &preview(r#"{"soundID":"chimes","soundVolume":70}"#), now).unwrap();
        assert_eq!(s.alarm_sound(now).unwrap().volume, Some(70));
    }

    #[test]
    fn the_alarm_sound_round_trips_for_the_app() {
        let p = sounding("left", "chimes");
        let out = serde_json::to_value(&p).unwrap();
        assert_eq!(out["alarms"][0]["soundID"], "chimes");
        assert_eq!(serde_json::from_value::<Profile>(out).unwrap(), p);
        let mut p = p;
        p.alarms[0].sound_volume = Some(80);
        let out = serde_json::to_value(&p).unwrap();
        assert_eq!(out["alarms"][0]["soundVolume"], 80);
        assert_eq!(serde_json::from_value::<Profile>(out).unwrap(), p);
        // Absent stays absent (Swift omits nil).
        let out = serde_json::to_value(alex("left")).unwrap();
        assert!(out["alarms"][0].get("soundID").is_none());
        assert!(out["alarms"][0].get("soundVolume").is_none());
        assert_eq!(alex("left").alarms[0].sound_id, None);
    }

    #[test]
    fn temperature_taps_stay_within_limits_and_hold_until_the_next_phase() {
        let mut s = scheduler(at(7, 22, 10));
        let mut p = alex("left");
        p.taps = Some(SideTaps {
            triple: Some(TapAction::Warmer { steps: 2 }),
            quad: Some(TapAction::Cooler { steps: 1 }),
            ..SideTaps::default()
        });
        s.save_profile(p, LIMITS).unwrap();
        let limits = (-50, 30);
        assert_eq!(s.tick(at(7, 22, 10), limits).0.len(), 1);
        let warmer = tap(Side::Left, Gesture::Triple);
        let cooler = tap(Side::Left, Gesture::Quad);
        assert_eq!(s.tap(warmer, Some(0), at(7, 22, 11), limits), Some(TapEffect::SetLevel { side: Side::Left, level: 20 }));
        assert_eq!(s.tap(warmer, Some(20), at(7, 22, 11), limits), Some(TapEffect::SetLevel { side: Side::Left, level: 30 }));
        assert_eq!(s.tap(warmer, Some(30), at(7, 22, 11), limits), None, "already at the limit");
        assert_eq!(s.tap(cooler, Some(-45), at(7, 22, 11), limits), Some(TapEffect::SetLevel { side: Side::Left, level: -50 }));
        assert_eq!(s.tap(cooler, None, at(7, 22, 11), limits), None, "unknown set point");
        assert_eq!(s.tap(tap(Side::Right, Gesture::Quad), Some(0), at(7, 22, 11), limits), None, "unset on the right");
        // The night leaves the tapped level alone until Night at 23:00.
        assert!(run(&mut s, at(7, 22, 12), at(7, 22, 59)).is_empty());
        assert_eq!(s.tick(at(7, 23, 0), limits).0[0].level, Some(-20));
    }

    #[test]
    fn a_temperature_tap_ends_cool_fast() {
        let mut s = scheduler(at(8, 1, 0));
        s.set_tap_action(Zone::Right, Gesture::Double, Some(TapAction::Warmer { steps: 1 })).unwrap();
        s.cool_fast(Zone::Right, 10, at(8, 1, 0), LIMITS);
        assert!(s.tap(tap(Side::Right, Gesture::Double), Some(-100), at(8, 1, 1), LIMITS).is_some());
        assert_eq!(s.view().cool_fast_until_ms, [None, None]);
    }

    #[test]
    fn the_sides_unpaused_profile_decides_what_a_tap_does() {
        let mut s = scheduler(at(7, 12, 0));
        let warmer = Some(TapAction::Warmer { steps: 1 });
        let mut a = alex("left");
        a.taps = Some(SideTaps { triple: warmer, ..SideTaps::default() });
        s.save_profile(a, LIMITS).unwrap();
        // Sam shares the left side, paused, with taps of their own.
        let mut b = paused(sam("left"));
        b.taps = Some(SideTaps { double: None, triple: Some(TapAction::Cooler { steps: 3 }), quad: None, ..SideTaps::default() });
        s.save_profile(b, LIMITS).unwrap();
        s.set_tap_action(Zone::Right, Gesture::Triple, Some(TapAction::Cooler { steps: 1 })).unwrap();
        let triple = |side| tap(side, Gesture::Triple);
        assert_eq!(s.tap(triple(Side::Left), Some(0), at(7, 12, 1), LIMITS), Some(TapEffect::SetLevel { side: Side::Left, level: 10 }));
        // Nobody has the right side: the bed's settings.
        assert_eq!(s.tap(triple(Side::Right), Some(0), at(7, 12, 1), LIMITS), Some(TapEffect::SetLevel { side: Side::Right, level: -10 }));
        // Switching to Sam switches the taps.
        let mut a = s.view().profiles[0].clone();
        a.is_paused = true;
        s.save_profile(a, LIMITS).unwrap();
        let mut b = s.view().profiles[1].clone();
        b.is_paused = false;
        s.save_profile(b, LIMITS).unwrap();
        assert_eq!(s.tap(triple(Side::Left), Some(0), at(7, 12, 2), LIMITS), Some(TapEffect::SetLevel { side: Side::Left, level: -30 }));
    }

    #[test]
    fn profile_taps_default_keep_and_carry_over() {
        let mut s = scheduler(at(7, 12, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert_eq!(s.view().profiles[0].taps, Some(SideTaps::default()), "a new profile gets the defaults");
        let mut p = s.view().profiles[0].clone();
        p.taps = Some(SideTaps { quad: Some(TapAction::SnoozeAlarm { minutes: 99 }), ..SideTaps::default() });
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(s.view().profiles[0].taps.unwrap().quad, Some(TapAction::SnoozeAlarm { minutes: 30 }), "clamped");
        // An app from before per-profile taps saves without them: kept.
        let mut p = s.view().profiles[0].clone();
        p.taps = None;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(s.view().profiles[0].taps.unwrap().quad, Some(TapAction::SnoozeAlarm { minutes: 30 }));

        // A schedule.json from before: profiles take their side's taps.
        let dir = files::test_dir("profile-taps");
        let mut old = serde_json::to_value(Stored::default()).unwrap();
        let mut left = serde_json::to_value(alex("left")).unwrap();
        left.as_object_mut().unwrap().remove("taps");
        let mut right = serde_json::to_value(sam("right")).unwrap();
        right.as_object_mut().unwrap().remove("taps");
        old["profiles"] = serde_json::json!([left, right]);
        old["taps"] = serde_json::json!({"left": {"double": null, "triple": {"type": "warmer", "steps": 2}, "quad": null},
                             "right": {"double": {"type": "stopAlarm"}, "triple": null, "quad": null}});
        std::fs::write(dir.join("schedule.json"), old.to_string()).unwrap();
        let v = Scheduler::load(&dir, 0).unwrap().view();
        assert_eq!(v.profiles[0].taps.unwrap().triple, Some(TapAction::Warmer { steps: 2 }));
        assert_eq!(v.profiles[0].taps.unwrap().double, None);
        assert_eq!(v.profiles[1].taps, Some(SideTaps::default()));
    }

    #[test]
    fn tap_actions_are_stored() {
        let dir = files::test_dir("taps");
        let mut s = Scheduler::load(&dir, 0).unwrap();
        assert_eq!(s.view().taps, TapSettings::default());
        s.set_tap_action(Zone::Right, Gesture::Double, None).unwrap();
        s.set_tap_action(Zone::Left, Gesture::Quad, Some(TapAction::Cooler { steps: 3 })).unwrap();
        let back = Scheduler::load(&dir, 0).unwrap().view().taps;
        assert_eq!(back.right.double, None);
        assert_eq!(back.left.double, Some(TapAction::Cooler { steps: 1 }));
        assert_eq!(back.left.quad, Some(TapAction::Cooler { steps: 3 }));
        // A schedule.json from before taps existed loads with the defaults.
        let old: Stored = serde_json::from_str(r#"{"timeZone":null,"profiles":[]}"#).unwrap();
        assert_eq!(old.taps, TapSettings::default());
    }

    #[test]
    fn resends_what_frank_missed() {
        let mut s = scheduler(at(8, 1, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        let (effects, _) = s.tick(at(8, 1, 0), LIMITS);
        s.failed(&effects);
        assert_eq!(s.tick(at(8, 1, 1), LIMITS).0, effects);
        assert!(s.tick(at(8, 1, 2), LIMITS).0.is_empty());
    }

    #[test]
    fn checks_profiles() {
        let mut p = alex("left");
        p.name = "  ".into();
        assert!(scheduler(0).save_profile(p, LIMITS).is_err());
        let mut p = alex("left");
        p.night.night_level = -100;
        p.night.bedtime.minutes = -60;
        p.alarms[0].weekdays = vec![0, 2, 2, 9];
        let mut s = scheduler(0);
        s.save_profile(p, (-50, 50)).unwrap();
        let p = &s.stored.profiles[0];
        assert_eq!(p.night.night_level, -50);
        assert_eq!(p.night.bedtime.minutes, 1380);
        assert_eq!(p.alarms[0].weekdays, [2]);
        assert!(scheduler(0).set_time_zone("Mars/Olympus").is_err());
    }

    #[test]
    fn survives_daylight_saving() {
        // US clocks go back at 02:00 on 2026-11-01. Bedtime stays 22:00 local.
        let tz = time_zone(TZ).unwrap();
        let p = alex("left");
        let saturday = TimeOfDay { minutes: 1320 }.on(civil::date(2026, 10, 31), &tz).unwrap();
        let sunday = TimeOfDay { minutes: 1320 }.on(civil::date(2026, 11, 1), &tz).unwrap();
        assert_eq!(sunday - saturday, 25 * 60 * MINUTE_MS);
        // Sunday night ends 30 minutes after Monday's 07:00 alarm, local time.
        let (bedtime, end) = p.night_at(sunday + MINUTE_MS, &tz, &Stored::default()).unwrap();
        assert_eq!(bedtime, sunday);
        assert_eq!(end - bedtime, (9 * 60 + 30) * MINUTE_MS);
    }

    #[test]
    fn saves_and_loads() {
        let dir = files::test_dir("schedule");
        let mut s = Scheduler::load(&dir, 0).unwrap();
        s.set_time_zone(TZ).unwrap();
        s.save_profile(alex("left"), LIMITS).unwrap();
        let back = Scheduler::load(&dir, 0).unwrap();
        assert_eq!(back.view().time_zone.as_deref(), Some(TZ));
        assert_eq!(back.view().profiles, s.view().profiles);
    }

    // MARK: Base

    const SLEEP: &str = "BED00000-0000-4000-8000-000000000002";
    const RELAX: &str = "BED00000-0000-4000-8000-000000000003";

    /// `alex` with Base automation: bedtime `minutes`, its preset `preset`.
    fn with_base(zone: &str, id: &str, minutes: i32, preset: Option<&str>, flat: bool) -> Profile {
        let mut p = alex(zone);
        p.id = id.into();
        if id != "A1" {
            p.name = format!("Alex {id}");
        }
        p.alarms[0].id = format!("W-{id}");
        let routine = &mut p.routines.as_mut().unwrap()[0];
        routine.bedtime.minutes = minutes;
        routine.base_preset_id = preset.map(str::to_lowercase);
        p.base = Some(BaseAutomation {
            moves_at_bedtime: preset.is_some(),
            bedtime_preset_id: preset.map(str::to_lowercase),
            flat_after_alarm: flat,
            extra: Map::new(),
        });
        p
    }

    fn moved(s: &mut Scheduler) -> Option<(f64, f64)> {
        s.take_base_move().map(|m| (m.head, m.feet))
    }

    #[test]
    fn reads_the_apps_base_automation() {
        let p = profile(
            r#"{"id":"A1","name":"Alex","zone":"left","isPaused":false,"isAway":false,
            "night":{"bedtime":{"minutes":1320},"bedtimeLevel":0,"nightLevel":-20,"dawnLevel":0,
              "leadMinutes":30,"nightAfterMinutes":60,"dawnAfterMinutes":240,"offAfterAlarmMinutes":30,"fallbackMinutes":600},
            "alarms":[],
            "base":{"movesAtBedtime":true,"bedtimePresetID":"BED00000-0000-4000-8000-000000000002","flatAfterAlarm":true,"later":1}}"#,
        );
        let base = p.base.clone().unwrap();
        assert!(base.moves_at_bedtime && base.flat_after_alarm);
        assert_eq!(base.bedtime_preset_id.as_deref(), Some(SLEEP));
        let out = serde_json::to_value(&p).unwrap();
        assert_eq!(out["base"]["bedtimePresetID"], SLEEP);
        assert_eq!(out["base"]["later"], 1);
        // No `base` at all stays that way.
        let mut bare = serde_json::to_value(alex("left")).unwrap();
        bare.as_object_mut().unwrap().remove("base");
        let back: Profile = serde_json::from_value(bare).unwrap();
        assert!(back.base.is_none());
        assert!(serde_json::to_value(&back).unwrap().get("base").is_none());
    }

    #[test]
    fn a_schedule_from_before_presets_gets_the_built_ins() {
        let old: Stored = serde_json::from_str(r#"{"timeZone":null,"profiles":[]}"#).unwrap();
        assert_eq!(old.presets, presets::built_in());
        assert_eq!(Stored::default().presets.len(), 4);
        let none: Stored = serde_json::from_str(r#"{"timeZone":null,"profiles":[],"presets":[]}"#).unwrap();
        assert!(none.presets.is_empty());
    }

    #[test]
    fn saves_and_deletes_presets() {
        let dir = files::test_dir("presets");
        let mut s = Scheduler::load(&dir, 0).unwrap();
        let preset = |id: &str, head: f64| -> BasePreset {
            serde_json::from_value(serde_json::json!({"id": id, "name": " Tv ", "head": head, "feet": -3, "glow": 1}))
                .unwrap()
        };
        s.save_preset(preset("P1", 60.0)).unwrap();
        let p = s.view().presets[4].clone();
        assert_eq!((p.name.as_str(), p.head, p.feet, p.extra["glow"].clone()), ("Tv", 45.0, 0.0, 1.into()));
        // Same id in another case replaces it and keeps the stored id.
        s.save_preset(preset("p1", 10.0)).unwrap();
        assert_eq!(s.view().presets.len(), 5);
        assert_eq!((s.view().presets[4].id.as_str(), s.view().presets[4].head), ("P1", 10.0));
        assert!(s.save_preset(preset("", 10.0)).is_err());
        s.delete_preset(&SLEEP.to_lowercase()).unwrap();
        assert_eq!(s.delete_preset(SLEEP), Err("no such preset".into()));
        let back = Scheduler::load(&dir, 0).unwrap();
        assert_eq!(back.view().presets, s.view().presets);
        assert_eq!(back.view().presets.len(), 4);
        for i in 0..12 {
            s.save_preset(preset(&format!("X{i}"), 1.0)).unwrap();
        }
        assert!(s.save_preset(preset("X99", 1.0)).is_err());
    }

    #[test]
    fn off_during_lead_in_cancels_only_that_profiles_base_move() {
        let mut s = scheduler(at(7, 21, 29));
        s.save_profile(with_base("left", "A1", 1320, Some(SLEEP), false), LIMITS).unwrap();
        s.save_profile(with_base("right", "B2", 1330, Some(RELAX), false), LIMITS).unwrap();
        s.tick(at(7, 21, 40), LIMITS);
        s.turned_off(Zone::Left, at(7, 21, 45));
        s.tick(at(7, 22, 0), LIMITS);
        assert!(s.take_base_move().is_none());
        s.tick(at(7, 22, 10), LIMITS);
        assert_eq!(s.take_base_move().unwrap().profile_id, "B2");
    }

    #[test]
    fn the_base_moves_to_the_preset_at_bedtime() {
        let mut s = scheduler(at(7, 21, 0));
        s.save_profile(with_base("left", "A1", 1320, Some(SLEEP), false), LIMITS).unwrap();
        run(&mut s, at(7, 21, 0), at(7, 21, 59));
        assert_eq!(moved(&mut s), None);
        s.tick(at(7, 22, 0), LIMITS);
        assert_eq!(moved(&mut s), Some((8.0, 4.0)));
        run(&mut s, at(7, 22, 1), at(8, 8, 0));
        assert_eq!(moved(&mut s), None);
        // A bedtime just after midnight, seen from the day before.
        let mut s = scheduler(at(7, 23, 59));
        s.save_profile(with_base("left", "A1", 0, Some(SLEEP), false), LIMITS).unwrap();
        s.tick(at(8, 0, 0), LIMITS);
        assert_eq!(moved(&mut s), Some((8.0, 4.0)));
    }

    #[test]
    fn the_last_bedtime_wins() {
        let mut s = scheduler(at(7, 21, 0));
        s.save_profile(with_base("left", "A1", 1320, Some(SLEEP), false), LIMITS).unwrap();
        s.save_profile(with_base("right", "B2", 1350, Some(RELAX), false), LIMITS).unwrap();
        s.tick(at(7, 22, 0), LIMITS);
        assert_eq!(moved(&mut s), Some((8.0, 4.0)));
        s.tick(at(7, 22, 30), LIMITS);
        assert_eq!(moved(&mut s), Some((25.0, 20.0)));
        // Both bedtimes inside one tick: the later one.
        let mut s = scheduler(at(7, 21, 0));
        s.save_profile(with_base("right", "B2", 1350, Some(RELAX), false), LIMITS).unwrap();
        s.save_profile(with_base("left", "A1", 1320, Some(SLEEP), false), LIMITS).unwrap();
        s.tick(at(7, 23, 0), LIMITS);
        assert_eq!(moved(&mut s), Some((25.0, 20.0)));
    }

    #[test]
    fn no_bedtime_move_when_off_away_paused_or_without_a_preset() {
        for (preset, away) in [(None, false), (Some(SLEEP), true), (Some("gone"), false)] {
            let mut s = scheduler(at(7, 21, 0));
            let mut p = with_base("left", "A1", 1320, preset, false);
            p.is_away = away;
            s.save_profile(p, LIMITS).unwrap();
            s.tick(at(7, 22, 0), LIMITS);
            assert_eq!(moved(&mut s), None, "{preset:?} away {away}");
        }
        // Paused, while the partner has both sides.
        let mut s = scheduler(at(7, 21, 0));
        let mut p = with_base("left", "A1", 1320, Some(SLEEP), false);
        p.is_paused = true;
        s.save_profile(p, LIMITS).unwrap();
        s.save_profile(with_base("both", "B2", 1380, None, false), LIMITS).unwrap();
        s.tick(at(7, 22, 0), LIMITS);
        assert_eq!(moved(&mut s), None);
        // A deleted preset is gone for the profile too.
        let mut s = scheduler(at(7, 21, 0));
        s.save_profile(with_base("left", "A1", 1320, Some(SLEEP), false), LIMITS).unwrap();
        s.delete_preset(SLEEP).unwrap();
        s.tick(at(7, 22, 0), LIMITS);
        assert_eq!(moved(&mut s), None);
    }

    #[test]
    fn a_clock_jump_does_not_replay_a_bedtime() {
        let mut s = scheduler(at(7, 21, 0));
        s.save_profile(with_base("left", "A1", 1320, Some(SLEEP), false), LIMITS).unwrap();
        s.tick(at(7, 21, 0), LIMITS);
        s.clock_jumped(at(7, 23, 0) - at(7, 21, 0));
        s.tick(at(7, 23, 0), LIMITS);
        assert_eq!(moved(&mut s), None);
    }

    #[test]
    fn flat_once_the_alarm_rings_out() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(with_base("left", "A1", 1320, None, true), LIMITS).unwrap();
        run(&mut s, at(8, 6, 58), at(8, 7, 29));
        assert_eq!(moved(&mut s), None);
        s.tick(at(8, 7, 30), LIMITS);
        assert_eq!(moved(&mut s), Some((0.0, 0.0)));
        assert_eq!(s.view().alarm_ringing_until_ms, [None, None]);
        run(&mut s, at(8, 7, 31), at(8, 8, 0));
        assert_eq!(moved(&mut s), None);
        // Without flatAfterAlarm it stays.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(with_base("left", "A1", 1320, None, false), LIMITS).unwrap();
        run(&mut s, at(8, 6, 58), at(8, 7, 10));
        assert_eq!(moved(&mut s), None);
    }

    #[test]
    fn flat_once_the_alarm_is_stopped_not_snoozed() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(with_base("both", "A1", 1320, None, true), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.alarm_stopped(0);
        assert_eq!(moved(&mut s), Some((0.0, 0.0)));
        // A tap stop ends it too; a snooze does not, until the app stops it.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(snoozing(with_base("left", "A1", 1320, None, true)), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 1), LIMITS);
        run(&mut s, at(8, 7, 2), at(8, 7, 9));
        assert_eq!(moved(&mut s), None);
        s.tick(at(8, 7, 10), LIMITS);
        s.tap(tap(Side::Left, Gesture::Double), Some(0), at(8, 7, 11), LIMITS);
        assert_eq!(moved(&mut s), Some((0.0, 0.0)));
        // A snooze pending when the app stops the alarm.
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(snoozing(with_base("left", "A1", 1320, None, true)), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.tap(tap(Side::Left, Gesture::Triple), Some(0), at(8, 7, 1), LIMITS);
        assert_eq!(moved(&mut s), None);
        s.alarm_stopped(0);
        assert_eq!(moved(&mut s), Some((0.0, 0.0)));
    }

    // MARK: The app's stop, snooze and preview

    fn with_partner(s: &mut Scheduler) {
        s.save_profile(alex("left"), LIMITS).unwrap();
        let mut partner = alex("right");
        partner.id = "B2".into();
        partner.name = "Sam".into();
        partner.alarms[0].id = "W2".into();
        s.save_profile(partner, LIMITS).unwrap();
    }

    #[test]
    fn the_apps_stop_ends_one_alarm_and_rings_the_partners_again() {
        let mut s = scheduler(at(8, 6, 58));
        with_partner(&mut s);
        s.tick(at(8, 7, 0), LIMITS);
        assert_eq!(s.take_buzzes().len(), 2);
        let now = at(8, 7, 1);
        // Any case, as the app sends UUIDs.
        assert_eq!(s.stop_alarm("w1", now), Some(TapEffect::StopAlarm));
        let again = s.take_buzzes();
        assert_eq!((again.len(), again[0].side, again[0].seconds), (1, Side::Right, 180));
        assert_eq!(s.view().alarm_ringing_until_ms, [None, Some(at(8, 7, 30))]);
        let alarms = s.view().alarms;
        assert_eq!(alarms.len(), 1);
        assert_eq!((alarms[0].id.as_str(), alarms[0].sides.clone()), ("W2", vec!["right"]));
        // Stopping it again, or an alarm that is not ringing, tells frank nothing.
        assert_eq!(s.stop_alarm("W1", now), None);
        assert_eq!(s.stop_alarm("nope", now), None);
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn the_apps_snooze_shows_when_it_rings_again() {
        let mut s = scheduler(at(8, 6, 58));
        let mut p = alex("both");
        p.base = Some(BaseAutomation { flat_after_alarm: true, ..BaseAutomation::default() });
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        let alarms = s.view().alarms;
        assert_eq!(alarms.len(), 1);
        assert_eq!(alarms[0].sides, vec!["left", "right"]);
        assert_eq!((alarms[0].started_at_ms, alarms[0].ringing_until_ms), (Some(at(8, 7, 0)), Some(at(8, 7, 30))));
        assert_eq!(s.snooze_alarm("W1", 9, at(8, 7, 1)), Some(TapEffect::StopAlarm));
        assert_eq!(s.view().alarm_ringing_until_ms, [None, None]);
        let alarms = s.view().alarms;
        assert_eq!((alarms.len(), alarms[0].snoozed_until_ms, alarms[0].ringing_until_ms), (1, Some(at(8, 7, 10)), None));
        assert_eq!(alarms[0].sides, vec!["left", "right"]);
        // A snooze is not the end: the Base stays.
        assert_eq!(moved(&mut s), None);
        // Snoozing what is not ringing does nothing.
        assert_eq!(s.snooze_alarm("W1", 9, at(8, 7, 2)), None);
        s.tick(at(8, 7, 10), LIMITS);
        assert_eq!(s.take_buzzes().len(), 2);
        assert_eq!(s.view().alarms[0].ringing_until_ms, Some(at(8, 7, 40)));
    }

    #[test]
    fn the_apps_stop_cancels_a_snooze() {
        let mut s = scheduler(at(8, 6, 58));
        let mut p = alex("left");
        p.base = Some(BaseAutomation { flat_after_alarm: true, ..BaseAutomation::default() });
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        s.snooze_alarm("W1", 9, at(8, 7, 1));
        // Not ringing, so frank has nothing to stop; the snooze goes, and the alarm is over.
        assert_eq!(s.stop_alarm("W1", at(8, 7, 2)), None);
        assert!(s.view().alarms.is_empty());
        assert_eq!(moved(&mut s), Some((0.0, 0.0)));
        run(&mut s, at(8, 7, 3), at(8, 7, 30));
        assert!(s.take_buzzes().is_empty());
    }

    fn preview(json: &str) -> Preview {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn a_preview_rings_briefly_and_stops_by_itself() {
        let mut s = scheduler(at(8, 12, 0));
        let p = preview(r#"{"vibrationIntensity":80,"vibrationPattern":"double","soundID":"chimes","seconds":10}"#);
        let now = at(8, 12, 0) + 500;
        s.preview(Zone::Left, &p, now).unwrap();
        let buzzes = s.take_buzzes();
        assert_eq!(buzzes.len(), 1);
        let b = &buzzes[0];
        assert_eq!((b.side, b.intensity, b.pattern.as_str(), b.seconds, b.at_ms), (Side::Left, 80, "double", 10, now));
        assert_eq!(sound_of(&s, now), Some((PREVIEW.into(), "chimes".into(), now + 10_000)));
        // Not an alarm: the app shows no ringing screen for it.
        assert_eq!(s.view().alarm_ringing_until_ms, [None, None]);
        assert!(s.view().alarms.is_empty());
        s.tick(now + 10_000, LIMITS);
        assert_eq!(sound_of(&s, now + 10_000), None);
        assert!(s.ringing.is_empty());
    }

    #[test]
    fn a_preview_plays_until_the_app_stops_it() {
        let mut s = scheduler(at(8, 12, 0));
        let now = at(8, 12, 0);
        let p = preview(r#"{"vibrates":false,"soundID":"chimes","seconds":180}"#);
        s.preview(Zone::Left, &p, now).unwrap();
        assert_eq!(sound_of(&s, now + 60_000).map(|a| a.2), Some(now + 180_000));
        // The app's pause.
        assert_eq!(s.stop_alarm(PREVIEW, now + 60_000), Some(TapEffect::StopAlarm));
        assert_eq!(sound_of(&s, now + 60_000), None);
        // Already over: nothing to stop.
        assert_eq!(s.stop_alarm(PREVIEW, now + 61_000), None);
    }

    #[test]
    fn a_preview_is_clamped_and_needs_something_to_ring() {
        let mut s = scheduler(at(8, 12, 0));
        let now = at(8, 12, 0);
        let p = preview(r#"{"vibrationIntensity":500,"vibrationPattern":"wobble","seconds":600}"#);
        s.preview(Zone::Both, &p, now).unwrap();
        let buzzes = s.take_buzzes();
        assert_eq!(buzzes.len(), 2);
        assert_eq!((buzzes[0].intensity, buzzes[0].pattern.as_str(), buzzes[0].seconds), (100, "rise", 180));
        assert_eq!(sound_of(&s, now), None, "no sound asked for");
        // Sound only does not vibrate.
        let p = preview(r#"{"vibrates":false,"soundID":"ocean","seconds":1}"#);
        s.preview(Zone::Right, &p, now).unwrap();
        assert!(s.take_buzzes().is_empty());
        assert_eq!(sound_of(&s, now).map(|a| a.2), Some(now + 3_000));
        let nothing = preview(r#"{"vibrates":false}"#);
        assert!(s.preview(Zone::Left, &nothing, now).is_err());
    }

    #[test]
    fn a_preview_waits_for_a_ringing_alarm() {
        let mut s = scheduler(at(8, 6, 58));
        s.save_profile(alex("right"), LIMITS).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        s.take_buzzes();
        let p = preview("{}");
        assert_eq!(s.preview(Zone::Left, &p, at(8, 7, 1)), Err(PREVIEW_BUSY.into()));
        assert!(s.take_buzzes().is_empty());
        // A tap stops a preview like an alarm.
        let mut s = scheduler(at(8, 12, 0));
        s.preview(Zone::Left, &p, at(8, 12, 0)).unwrap();
        assert_eq!(s.tap(tap(Side::Left, Gesture::Double), Some(0), at(8, 12, 0) + 2000, LIMITS), Some(TapEffect::StopAlarm));
        assert_eq!(sound_of(&s, at(8, 12, 0) + 2000), None);
    }
}
