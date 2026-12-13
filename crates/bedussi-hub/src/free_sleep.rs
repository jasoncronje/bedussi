//! Importing a free-sleep hub's settings, for `tools/hub/migrate.sh`
//! (docs/migrating-from-free-sleep.md).
//!
//! free-sleep keeps them in two LowDB files under
//! `/persistent/free-sleep-data/lowdb/`: `settingsDB.json` and
//! `schedulesDB.json` (free-sleep `server/src/db/settingsSchema.ts`,
//! `schedulesSchema.ts`, read at commit `e517213`). This turns them into one
//! profile per side, the time zone, the daily prime and the tap gestures,
//! and says what didn't fit (`Plan::notes`): the °C/°F choice (a per-phone
//! setting in the app) and the daily reboot (Bedussi has none).
//!
//! Temperatures convert exactly: free-sleep and Bedussi both use frank's
//! level, °F = 82.5 + level / 100 × 27.5 (free-sleep
//! `routes/deviceStatus/updateDeviceStatus.ts`, BedussiKit `Temperature`).
//! Schedules don't: free-sleep has any number of set points per weekday,
//! Bedussi one three-phase night per profile.
//!
//! `bedussi-hub import-free-sleep SETTINGS SCHEDULES` prints the plan;
//! `--write` saves it to `DIR/schedule.json`. Only with the hub stopped,
//! since a running hub keeps its own copy and would write over it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::control::Zone;
use crate::files::uuid;
use crate::schedule::routines::NOON;
use crate::schedule::{DailyPrime, Profile, Scheduler, TimeOfDay};
use crate::taps::{Gesture, Tap, TapAction, TapSettings};
use frank_proto::Side;

/// Bedussi's own level range. The hub's limits clamp further.
const LIMITS: (i32, i32) = (-100, 100);
const DAYS: [&str; 7] = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

// MARK: free-sleep's files

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub time_zone: Option<String>,
    #[serde(default)]
    pub left: Option<SideSettings>,
    #[serde(default)]
    pub right: Option<SideSettings>,
    #[serde(default)]
    pub prime_pod_daily: Option<Prime>,
    /// `celsius` or `fahrenheit`: how free-sleep's web app showed
    /// temperatures.
    #[serde(default)]
    pub temperature_format: Option<String>,
    /// Reboot the hub an hour before the daily prime (free-sleep
    /// `jobs/primeScheduler.ts`). Only runs while the daily prime is on.
    #[serde(default)]
    pub reboot_daily: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideSettings {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub away_mode: bool,
    /// `doubleTap`, `tripleTap`, `quadTap` → free-sleep's `TapConfig`. Kept
    /// as JSON so one odd entry doesn't stop the whole import.
    #[serde(default)]
    pub taps: Option<BTreeMap<String, Value>>,
}

#[derive(Debug, Deserialize)]
pub struct Prime {
    pub enabled: bool,
    pub time: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct Schedules {
    #[serde(default)]
    pub left: BTreeMap<String, Day>,
    #[serde(default)]
    pub right: BTreeMap<String, Day>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Day {
    #[serde(default)]
    pub temperatures: BTreeMap<String, f64>,
    #[serde(default)]
    pub alarm: Option<Alarm>,
    #[serde(default)]
    pub power: Option<Power>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alarm {
    pub time: String,
    pub enabled: bool,
    #[serde(default = "fifty")]
    pub vibration_intensity: i32,
    #[serde(default)]
    pub vibration_pattern: String,
    #[serde(default)]
    pub duration: Option<i32>,
    #[serde(default)]
    pub alarm_temperature: Option<f64>,
}

fn fifty() -> i32 {
    50
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Power {
    pub on: String,
    pub off: String,
    pub on_temperature: f64,
    pub enabled: bool,
}

// MARK: The plan

/// What an import would do.
#[derive(Debug, Default)]
pub struct Plan {
    pub time_zone: Option<String>,
    pub daily_prime: Option<DailyPrime>,
    pub profiles: Vec<Profile>,
    /// Tap actions per side. None when free-sleep had none, so the hub keeps
    /// its defaults.
    pub taps: Option<TapSettings>,
    /// What didn't carry over, in plain words.
    pub notes: Vec<String>,
}

/// frank's level for a free-sleep temperature in °F.
#[must_use]
pub fn level(fahrenheit: f64) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let l = ((fahrenheit - 82.5) / 27.5 * 100.0).round() as i32;
    l.clamp(LIMITS.0, LIMITS.1)
}

fn fahrenheit(level: i32) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let f = (82.5 + f64::from(level) / 100.0 * 27.5).round() as i32;
    f
}

/// `HH:mm` to minutes after midnight.
fn minutes(hhmm: &str) -> Option<i32> {
    let (h, m) = hhmm.trim().split_once(':')?;
    let (h, m): (i32, i32) = (h.parse().ok()?, m.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

fn hhmm(minutes: i32) -> String {
    let m = minutes.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// Minutes from `from` to `to`, going forward past midnight.
fn after(from: i32, to: i32) -> i32 {
    (to - from).rem_euclid(1440)
}

fn day_name(i: usize) -> String {
    let d = DAYS[i];
    d[..1].to_uppercase() + &d[1..]
}

fn list(names: &[String]) -> String {
    names.join(", ")
}

/// A day's night, as far as it matters for a profile: the power schedule
/// and its set points (°F × 10, to compare). None when the bed stays off.
fn night_key(day: &Day) -> Option<(Power, Vec<(String, i64)>)> {
    let power = day.power.clone().filter(|p| p.enabled)?;
    #[allow(clippy::cast_possible_truncation)]
    let points = day.temperatures.iter().map(|(t, f)| (t.clone(), (*f * 10.0).round() as i64)).collect();
    Some((power, points))
}

/// Builds the plan. `new_id` makes each new profile, routine and alarm id.
pub fn plan(settings: &Settings, schedules: &Schedules, new_id: &mut dyn FnMut() -> String) -> Plan {
    let mut p = Plan {
        time_zone: settings.time_zone.clone().filter(|z| !z.trim().is_empty()),
        ..Plan::default()
    };
    if p.time_zone.is_none() {
        p.notes.push("free-sleep had no time zone. Nothing runs on a schedule until the app sets one.".into());
    }
    if let Some(prime) = &settings.prime_pod_daily {
        match minutes(&prime.time) {
            Some(m) => p.daily_prime = Some(DailyPrime { enabled: prime.enabled, time: TimeOfDay { minutes: m } }),
            None => p.notes.push(format!("Daily prime: unreadable time {:?}, left off.", prime.time)),
        }
    }
    for (zone, side, week) in [
        ("left", settings.left.as_ref(), &schedules.left),
        ("right", settings.right.as_ref(), &schedules.right),
    ] {
        let (mut profile, notes) = side_profile(zone, side, week, new_id);
        p.notes.extend(notes);
        // Both sides may carry the same name; the hub wants one name per profile.
        let unique = crate::schedule::unique_name(&profile.name, p.profiles.iter().map(|o| o.name.as_str()));
        if unique != profile.name {
            p.notes.push(format!("Both sides were called {}: the {zone} side's profile is {unique}.", profile.name));
            profile.name = unique;
        }
        p.profiles.push(profile);
    }
    let (taps, notes) = taps(settings);
    p.taps = taps;
    // Each side's profile gets that side's taps; the bed keeps them too,
    // for when nobody's profile has the side.
    for pr in &mut p.profiles {
        pr.taps = Some(taps.unwrap_or_default().side_taps(pr.zone.sides()[0]));
    }
    p.notes.extend(notes);
    match settings.temperature_format.as_deref() {
        Some("celsius") => p.notes.push(
            "free-sleep showed °C. Bedussi's unit is set on each phone: choose Celsius in the app's Settings.".into(),
        ),
        Some("fahrenheit") => p.notes.push(
            "free-sleep showed °F. Bedussi's unit is set on each phone: choose Fahrenheit in the app's Settings.".into(),
        ),
        _ => {}
    }
    if settings.reboot_daily && settings.prime_pod_daily.as_ref().is_some_and(|d| d.enabled) {
        let at = settings.prime_pod_daily.as_ref().and_then(|d| minutes(&d.time)).map(|m| hhmm(m - 60));
        p.notes.push(format!(
            "free-sleep rebooted the hub every day{}. Bedussi doesn't reboot it.",
            at.map(|t| format!(" at {t}")).unwrap_or_default()
        ));
    }
    p
}

/// °F per Bedussi tap step: `taps::LEVELS_PER_STEP` (ten levels) × 27.5 / 100.
const STEP_F: f64 = 2.75;

/// free-sleep's tap settings as Bedussi's. A side with no `taps` keeps
/// Bedussi's defaults.
fn taps(settings: &Settings) -> (Option<TapSettings>, Vec<String>) {
    let mut notes = Vec::new();
    let mut out = TapSettings::default();
    let mut any = false;
    for (side, zone, s) in [(Side::Left, "Left", settings.left.as_ref()), (Side::Right, "Right", settings.right.as_ref())] {
        let Some(map) = s.and_then(|s| s.taps.as_ref()).filter(|m| !m.is_empty()) else { continue };
        any = true;
        let name = s.and_then(|s| s.name.as_deref()).map(str::trim).filter(|n| !n.is_empty()).unwrap_or(zone);
        for (key, gesture, label) in
            [("doubleTap", Gesture::Double, "Double"), ("tripleTap", Gesture::Triple, "Triple"), ("quadTap", Gesture::Quad, "Quad")]
        {
            let action = match map.get(key) {
                None => None,
                Some(v) => tap_action(v).unwrap_or_else(|why| {
                    notes.push(format!("{name}: {label} tap: {why}; left with no action."));
                    None
                }),
            };
            if let Some(v) = map.get(key) {
                tap_notes(name, label, v, action, &mut notes);
            }
            out.set(side, gesture, action);
        }
    }
    (any.then_some(out), notes)
}

/// One free-sleep `TapConfig`. `Ok(None)` is a change of 0 °F.
fn tap_action(v: &Value) -> Result<Option<TapAction>, String> {
    let s = |k: &str| v.get(k).and_then(Value::as_str);
    match s("type") {
        Some("temperature") => {
            let amount = v.get("amount").and_then(Value::as_f64).ok_or("no amount")?;
            if amount <= 0.0 {
                return Ok(None);
            }
            #[allow(clippy::cast_possible_truncation)]
            let steps = ((amount / STEP_F).round() as i32).clamp(1, 10);
            match s("change") {
                Some("increment") => Ok(Some(TapAction::Warmer { steps })),
                Some("decrement") => Ok(Some(TapAction::Cooler { steps })),
                other => Err(format!("unknown change {other:?}")),
            }
        }
        Some("alarm") => match s("behavior") {
            Some("dismiss") => Ok(Some(TapAction::StopAlarm)),
            Some("snooze") => {
                let secs = v.get("snoozeDuration").and_then(Value::as_f64).unwrap_or(60.0);
                #[allow(clippy::cast_possible_truncation)]
                let minutes = ((secs / 60.0).round() as i32).clamp(1, 30);
                Ok(Some(TapAction::SnoozeAlarm { minutes }))
            }
            other => Err(format!("unknown alarm behavior {other:?}")),
        },
        other => Err(format!("unknown type {other:?}")),
    }
}

/// What changes for a tap that did carry over.
fn tap_notes(name: &str, label: &str, v: &Value, action: Option<TapAction>, notes: &mut Vec<String>) {
    match action {
        Some(TapAction::Warmer { steps } | TapAction::Cooler { steps }) => {
            let amount = v.get("amount").and_then(Value::as_f64).unwrap_or_default();
            let now = f64::from(steps) * STEP_F;
            if (now - amount).abs() > 0.05 {
                notes.push(format!(
                    "{name}: {label} tap changed {amount} °F in free-sleep; Bedussi steps by {STEP_F} °F, so it now changes {now} °F ({steps} step{}).",
                    if steps == 1 { "" } else { "s" }
                ));
            }
        }
        Some(TapAction::StopAlarm | TapAction::SnoozeAlarm { .. }) => {
            notes.push(format!(
                "{name}: {label} tap {} the alarm. free-sleep (at e517213) never acted on alarm taps; Bedussi does.",
                if matches!(action, Some(TapAction::StopAlarm)) { "stops" } else { "snoozes" }
            ));
            if v.get("inactiveAlarmBehavior").and_then(Value::as_str) == Some("power") {
                notes.push(format!(
                    "{name}: {label} tap with no alarm ringing does nothing in Bedussi (free-sleep's \"power\" setting isn't carried over)."
                ));
            }
        }
        None => {}
    }
}

fn side_profile(
    zone: &str,
    side: Option<&SideSettings>,
    week: &BTreeMap<String, Day>,
    new_id: &mut dyn FnMut() -> String,
) -> (Profile, Vec<String>) {
    let default_name = if zone == "left" { "Left" } else { "Right" };
    let name = side
        .and_then(|s| s.name.as_deref())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(default_name)
        .to_owned();
    let mut notes = Vec::new();
    let days: Vec<Option<&Day>> = DAYS.iter().map(|d| week.get(*d)).collect();
    let nights: Vec<_> = days.iter().map(|d| d.and_then(night_key)).collect();

    // The night used most often, the earliest in the week on a tie.
    let mut best: Option<(usize, usize)> = None; // (day, count)
    for (i, n) in nights.iter().enumerate() {
        let Some(n) = n else { continue };
        let count = nights.iter().flatten().filter(|o| *o == n).count();
        if best.is_none_or(|(_, c)| count > c) {
            best = Some((i, count));
        }
    }

    let mut night = json!({
        "bedtime": {"minutes": 22 * 60}, "bedtimeLevel": 0, "nightLevel": -20, "dawnLevel": 0,
        "leadMinutes": 30, "nightAfterMinutes": 60, "dawnAfterMinutes": 240,
        "offAfterAlarmMinutes": 30, "fallbackMinutes": 600,
    });
    let mut is_paused = false;
    if let Some((i, _)) = best {
        let day = days[i].expect("a night comes from a day");
        let chosen = nights[i].clone().expect("best is a night");
        night = night_plan(&name, day, &mut notes);
        let other: Vec<String> = (0..7)
            .filter(|&j| nights[j].as_ref().is_some_and(|n| *n != chosen))
            .map(day_name)
            .collect();
        if !other.is_empty() {
            notes.push(format!(
                "{name}: All nights use the phase timing, later temperatures and shutoff delays from {}. \
                 These days had different schedules: {}.",
                day_name(i),
                list(&other)
            ));
        }
    } else {
        is_paused = true;
        notes.push(format!(
            "{name}: free-sleep never turned this side on by schedule. The profile is paused and has no bedtime routines."
        ));
    }

    // free-sleep names the calendar day of power-on. Bedussi names the evening.
    let mut groups: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
    let mut taken = [false; 7];
    for (i, night) in nights.iter().enumerate() {
        let Some((power, _)) = night else { continue };
        let on = minutes(&power.on).unwrap_or(22 * 60);
        let evening = if on < NOON { (i + 6) % 7 } else { i };
        if taken[evening] {
            notes.push(format!(
                "{name}: {} evening already has a bedtime. Skipped {} at {}.",
                day_name(evening), day_name(i), power.on
            ));
            continue;
        }
        taken[evening] = true;
        groups.entry((on, level(power.on_temperature))).or_default().push(evening + 1);
    }
    let routines: Vec<Value> = groups
        .into_iter()
        .map(|((on, start), mut days)| {
            days.sort_unstable();
            let mut routine = json!({"id": new_id(), "weekdays": days, "bedtime": {"minutes": on}});
            if night["bedtimeLevel"] != start {
                routine["bedtimeLevel"] = json!(start);
            }
            routine
        })
        .collect();
    let alarms = alarms(&name, &days, new_id, &mut notes);
    let profile = json!({
        "id": new_id(),
        "name": name,
        "zone": zone,
        "isPaused": is_paused,
        "isAway": side.is_some_and(|s| s.away_mode),
        "night": night,
        "routines": routines,
        "alarms": alarms,
        "base": {"movesAtBedtime": false, "flatAfterAlarm": false},
        "audio": {"playsAtBedtime": false, "minutes": 30},
    });
    let profile = serde_json::from_value(profile).expect("the profile JSON matches Profile");
    (profile, notes)
}

/// One day's power schedule and set points as a three-phase night.
fn night_plan(name: &str, day: &Day, notes: &mut Vec<String>) -> Value {
    let power = day.power.as_ref().expect("a night has power");
    let on = minutes(&power.on).unwrap_or(22 * 60);
    let off = minutes(&power.off).map_or(600, |m| after(on, m));
    let off = if off == 0 { 1440 } else { off };
    let bedtime_level = level(power.on_temperature);
    // Set points from bedtime until the bed turns off, in order.
    let mut points: Vec<(i32, i32)> = day
        .temperatures
        .iter()
        .filter_map(|(t, f)| Some((after(on, minutes(t)?), level(*f))))
        .filter(|&(o, _)| o > 0 && o < off)
        .collect();
    points.sort_unstable();
    let (night_after, night_level, dawn_after, dawn_level) = match points.as_slice() {
        [] => (60, bedtime_level, 240, bedtime_level),
        [(o, l)] => (*o, *l, 240, *l),
        [(o1, l1), .., (o2, l2)] => (*o1, *l1, o2 - o1, *l2),
    };
    if points.len() > 2 {
        let dropped: Vec<String> = points[1..points.len() - 1]
            .iter()
            .map(|(o, l)| format!("{} ({} °F)", hhmm(on + o), fahrenheit(*l)))
            .collect();
        notes.push(format!(
            "{name}: Bedussi's night has three phases. Kept the first and last set points; dropped {}.",
            list(&dropped)
        ));
    }
    // free-sleep turns the bed off at `off`. Bedussi ends the night a while
    // after an alarm, else after `fallbackMinutes`.
    let off_after_alarm = day
        .alarm
        .as_ref()
        .filter(|a| a.enabled)
        .and_then(|a| minutes(&a.time))
        .map_or(30, |a| (off - after(on, a)).clamp(0, 240));
    json!({
        "bedtime": {"minutes": on},
        "bedtimeLevel": bedtime_level,
        "nightLevel": night_level,
        "dawnLevel": dawn_level,
        // free-sleep turns the bed on at `on`, with no lead-in.
        "leadMinutes": 0,
        "nightAfterMinutes": night_after.clamp(0, 1440),
        "dawnAfterMinutes": dawn_after.clamp(0, 1440),
        "offAfterAlarmMinutes": off_after_alarm,
        "fallbackMinutes": off.clamp(30, 1440),
    })
}

/// What makes two free-sleep alarms the same: time, intensity, pattern and
/// wake level.
type AlarmKey = (i32, i32, String, Option<i32>);

/// free-sleep's one alarm per weekday, as Bedussi alarms: the same alarm on
/// several days becomes one alarm with those weekdays.
fn alarms(name: &str, days: &[Option<&Day>], new_id: &mut dyn FnMut() -> String, notes: &mut Vec<String>) -> Vec<Value> {
    // (time, intensity, pattern, wake level) → weekdays (1 is Sunday).
    let mut groups: Vec<(AlarmKey, Vec<i32>)> = Vec::new();
    let mut durations: Vec<i32> = Vec::new();
    for (i, day) in days.iter().enumerate() {
        let Some(a) = day.and_then(|d| d.alarm.as_ref()).filter(|a| a.enabled) else { continue };
        let Some(time) = minutes(&a.time) else {
            notes.push(format!("{name}: {}'s alarm has an unreadable time {:?}; skipped.", day_name(i), a.time));
            continue;
        };
        let pattern = if a.vibration_pattern == "double" { "double" } else { "rise" }.to_owned();
        let key = (time, a.vibration_intensity.clamp(1, 100), pattern, a.alarm_temperature.map(level));
        let weekday = i32::try_from(i).unwrap_or(0) + 1;
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, w)) => w.push(weekday),
            None => groups.push((key, vec![weekday])),
        }
        durations.extend(a.duration);
    }
    durations.sort_unstable();
    durations.dedup();
    if !durations.is_empty() {
        let secs: Vec<String> = durations.iter().map(|d| format!("{d} s")).collect();
        notes.push(format!(
            "{name}: free-sleep's alarms rang for {}. Bedussi's ring for up to 3 minutes, or until stopped or snoozed.",
            list(&secs)
        ));
    }
    groups
        .into_iter()
        .map(|((time, intensity, pattern, wake), weekdays)| {
            json!({
                "id": new_id(),
                "time": {"minutes": time},
                "weekdays": weekdays,
                "isEnabled": true,
                "vibrates": true,
                "vibrationIntensity": intensity,
                "vibrationPattern": pattern,
                // free-sleep sets the alarm temperature at the alarm; Bedussi
                // warms towards it over the minutes before.
                "thermalWakeMinutes": if wake.is_some() { 20 } else { 0 },
                "thermalWakeLevel": wake.unwrap_or(0),
            })
        })
        .collect()
}

// MARK: Showing and saving

fn weekdays(days: &[i8]) -> String {
    if days.len() == 7 {
        return "every day".into();
    }
    let names: Vec<String> = days
        .iter()
        .filter_map(|&d| usize::try_from(d - 1).ok().filter(|&i| i < 7))
        .map(|i| day_name(i)[..3].to_owned())
        .collect();
    list(&names)
}

fn signed(level: i32) -> String {
    format!("{level:+} ({} °F)", fahrenheit(level))
}

fn tap_words(a: Option<TapAction>) -> String {
    match a {
        None => "nothing".into(),
        Some(TapAction::Warmer { steps }) => format!("warmer {steps}"),
        Some(TapAction::Cooler { steps }) => format!("cooler {steps}"),
        Some(TapAction::StopAlarm) => "stops the alarm".into(),
        Some(TapAction::SnoozeAlarm { minutes }) => format!("snoozes {minutes} min"),
    }
}

/// The plan in plain words, for the migrate script to show before it writes.
#[must_use]
pub fn describe(p: &Plan) -> String {
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    line(format!("Time zone: {}", p.time_zone.as_deref().unwrap_or("none")));
    match &p.daily_prime {
        Some(d) if d.enabled => line(format!("Daily prime: on, at {}", hhmm(d.time.minutes))),
        _ => line("Daily prime: off".into()),
    }
    for pr in &p.profiles {
        let n = &pr.night;
        let side = serde_json::to_value(pr.zone).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
        let state = match (pr.is_paused, pr.is_away) {
            (true, _) => " (paused)",
            (false, true) => " (away)",
            _ => "",
        };
        line(format!("Profile \"{}\", {side} side{state}:", pr.name));
        for routine in pr.routines.iter().flatten() {
            let on = routine.bedtime.minutes;
            line(format!(
                "  Evening schedule ({}): {} bedtime at {}",
                weekdays(&routine.weekdays),
                hhmm(on),
                signed(routine.bedtime_level.unwrap_or(n.bedtime_level))
            ));
            line(format!("  {} night at {}", hhmm(on + n.night_after_minutes), signed(n.night_level)));
            line(format!(
                "  {} dawn at {}",
                hhmm(on + n.night_after_minutes + n.dawn_after_minutes),
                signed(n.dawn_level)
            ));
            line(format!(
                "  off at {}, or {} min after an alarm",
                hhmm(on + n.fallback_minutes),
                n.off_after_alarm_minutes
            ));
        }
        for a in &pr.alarms {
            let wake = if a.thermal_wake_minutes > 0 {
                format!(", warms to {} over {} min", signed(a.thermal_wake_level), a.thermal_wake_minutes)
            } else {
                String::new()
            };
            line(format!(
                "  alarm {} {}, {} vibration at {}{wake}",
                hhmm(a.time.minutes),
                weekdays(&a.weekdays),
                a.vibration_pattern,
                a.vibration_intensity
            ));
        }
    }
    match &p.taps {
        None => line("Taps: Bedussi's defaults (free-sleep had none)".into()),
        Some(t) => {
            for (side, label) in [(Side::Left, "left"), (Side::Right, "right")] {
                let each: Vec<String> = [(Gesture::Double, "double"), (Gesture::Triple, "triple"), (Gesture::Quad, "quad")]
                    .iter()
                    .map(|&(g, n)| format!("{n} {}", tap_words(t.get(Tap { side, gesture: g }))))
                    .collect();
                line(format!("Taps, {label} side: {}", list(&each)));
            }
        }
    }
    if !p.notes.is_empty() {
        line("Not carried over exactly:".into());
        for n in &p.notes {
            line(format!("  - {n}"));
        }
    }
    out
}

/// Saves the plan into `sched`. Refuses when the hub already has profiles,
/// so an import never mixes with or replaces what the app set up.
pub fn apply(p: &Plan, sched: &mut Scheduler, now_ms: i64) -> Result<(), String> {
    if !sched.view().profiles.is_empty() {
        return Err("this hub already has profiles; the import only fills an empty hub".into());
    }
    if let Some(tz) = &p.time_zone {
        sched.set_time_zone(tz)?;
    }
    for pr in &p.profiles {
        sched.save_profile(pr.clone(), LIMITS)?;
    }
    if let Some(d) = p.daily_prime {
        sched.set_daily_prime(d, now_ms)?;
    }
    if let Some(t) = p.taps {
        for (zone, side) in [(Zone::Left, Side::Left), (Zone::Right, Side::Right)] {
            for gesture in Gesture::ALL {
                sched.set_tap_action(zone, gesture, t.get(Tap { side, gesture }))?;
            }
        }
    }
    Ok(())
}

const USAGE: &str = "usage: bedussi-hub import-free-sleep [--dir DIR] [--write] SETTINGS SCHEDULES
  Shows how free-sleep's settingsDB.json and schedulesDB.json would become
  Bedussi profiles. --write saves them to DIR/schedule.json (default
  /persistent/bedussi): only with bedussi-hub stopped, and only on a hub
  with no profiles yet.";

/// `bedussi-hub import-free-sleep`. Exit 0 done, 1 error, 2 usage, 3 the
/// hub already has profiles.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let mut dir = PathBuf::from("/persistent/bedussi");
    let mut write = false;
    let mut files = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dir" => match it.next() {
                Some(d) => dir = d.into(),
                None => return usage("--dir needs a value"),
            },
            "--write" => write = true,
            "-h" | "--help" => return usage(""),
            f if f.starts_with('-') => return usage(&format!("unknown argument {f}")),
            f => files.push(f.to_owned()),
        }
    }
    let [settings, schedules] = files.as_slice() else {
        return usage("needs SETTINGS and SCHEDULES");
    };
    let read = |path: &str| std::fs::read(path).map_err(|e| format!("{path}: {e}"));
    let parsed = read(settings)
        .and_then(|b| serde_json::from_slice::<Settings>(&b).map_err(|e| format!("{settings}: {e}")))
        .and_then(|s| {
            read(schedules)
                .and_then(|b| serde_json::from_slice::<Schedules>(&b).map_err(|e| format!("{schedules}: {e}")))
                .map(|w| (s, w))
        });
    let (s, w) = match parsed {
        Ok(v) => v,
        Err(e) => {
            eprintln!("bedussi-hub: {e}");
            return 1;
        }
    };
    let plan = plan(&s, &w, &mut uuid);
    print!("{}", describe(&plan));
    if !write {
        return 0;
    }
    let now = crate::now_ms_i64();
    let result = Scheduler::load(&dir, now)
        .map_err(|e| format!("loading {}: {e}", dir.join("schedule.json").display()))
        .and_then(|mut sched| {
            if !sched.view().profiles.is_empty() {
                return Err(String::new());
            }
            apply(&plan, &mut sched, now)
        });
    match result {
        Ok(()) => {
            println!("Saved to {}.", dir.join("schedule.json").display());
            0
        }
        Err(e) if e.is_empty() => {
            eprintln!("bedussi-hub: this hub already has profiles; nothing imported");
            3
        }
        Err(e) => {
            eprintln!("bedussi-hub: {e}");
            1
        }
    }
}

fn usage(e: &str) -> i32 {
    if !e.is_empty() {
        eprintln!("bedussi-hub: {e}");
    }
    eprintln!("{USAGE}");
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    /// free-sleep's defaults (server/src/db/schedules.ts and settings.ts at
    /// e517213), with names and a weekday alarm filled in.
    fn files() -> (Settings, Schedules) {
        let settings = serde_json::from_value(json!({
            "id": "x", "timeZone": "America/New_York", "temperatureFormat": "fahrenheit", "rebootDaily": true,
            "left": {"name": "Alex", "awayMode": false, "scheduleOverrides": {}, "taps": default_taps()},
            "right": {"name": "Sam", "awayMode": true, "scheduleOverrides": {}, "taps": default_taps()},
            "primePodDaily": {"enabled": true, "time": "14:00"},
        }))
        .unwrap();
        let day = |alarm_on: bool| {
            json!({
                "temperatures": {"23:00": 78, "02:00": 74, "05:00": 80},
                "alarm": {"time": "07:00", "enabled": alarm_on, "vibrationIntensity": 70,
                          "vibrationPattern": "double", "duration": 10, "alarmTemperature": 82},
                "power": {"on": "22:00", "off": "07:30", "onTemperature": 82, "enabled": true},
            })
        };
        let mut left = serde_json::Map::new();
        for (i, d) in DAYS.iter().enumerate() {
            left.insert((*d).to_owned(), day((1..=5).contains(&i)));
        }
        let mut right = left.clone();
        for d in DAYS {
            right[d]["power"]["enabled"] = json!(false);
            right[d]["alarm"]["enabled"] = json!(false);
        }
        let schedules = serde_json::from_value(json!({"left": left, "right": right})).unwrap();
        (settings, schedules)
    }

    /// free-sleep's default taps (`settings.ts` at e517213).
    fn default_taps() -> Value {
        json!({
            "doubleTap": {"type": "temperature", "change": "decrement", "amount": 1},
            "tripleTap": {"type": "temperature", "change": "increment", "amount": 1},
            "quadTap": {"type": "alarm", "behavior": "dismiss", "snoozeDuration": 60, "inactiveAlarmBehavior": "power"},
        })
    }

    fn counter() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("ID{n}")
        }
    }

    #[test]
    fn converts_temperatures_like_free_sleep() {
        assert_eq!(level(82.5), 0);
        assert_eq!(level(55.0), -100);
        assert_eq!(level(110.0), 100);
        assert_eq!(level(74.0), -31);
        assert_eq!(level(40.0), -100);
        assert_eq!(fahrenheit(level(78.0)), 78);
    }

    #[test]
    fn builds_a_night_from_the_power_schedule_and_set_points() {
        let (s, w) = files();
        let p = plan(&s, &w, &mut counter());
        let alex = &p.profiles[0];
        assert_eq!((alex.name.as_str(), alex.is_paused, alex.is_away), ("Alex", false, false));
        let n = &alex.night;
        assert_eq!(n.bedtime.minutes, 22 * 60);
        assert_eq!(n.lead_minutes, 0);
        assert_eq!(n.bedtime_level, level(82.0));
        // 23:00 at 78 °F, then 05:00 at 80 °F; 02:00 is dropped.
        assert_eq!((n.night_after_minutes, n.night_level), (60, level(78.0)));
        assert_eq!((n.dawn_after_minutes, n.dawn_level), (360, level(80.0)));
        // Off at 07:30: 30 minutes after the 07:00 alarm, 570 minutes after bedtime.
        assert_eq!((n.off_after_alarm_minutes, n.fallback_minutes), (30, 570));
        assert!(p.notes.iter().any(|n| n.contains("dropped 02:00 (74 °F)")));
    }

    #[test]
    fn groups_alarms_by_weekday() {
        let (s, w) = files();
        let p = plan(&s, &w, &mut counter());
        let a = &p.profiles[0].alarms;
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].weekdays, [2, 3, 4, 5, 6]);
        assert_eq!((a[0].time.minutes, a[0].vibration_intensity), (420, 70));
        assert_eq!(a[0].vibration_pattern, "double");
        assert_eq!((a[0].thermal_wake_level, a[0].thermal_wake_minutes), (level(82.0), 20));
        assert!(p.notes.iter().any(|n| n.contains("rang for 10 s")));
    }

    #[test]
    fn pauses_a_side_free_sleep_never_turned_on() {
        let (s, w) = files();
        let p = plan(&s, &w, &mut counter());
        let sam = &p.profiles[1];
        assert!(sam.is_paused && sam.is_away && sam.alarms.is_empty());
        assert_eq!(sam.routines, Some(vec![]));
        assert_eq!(sam.zone, crate::control::Zone::Right);
    }

    #[test]
    fn notes_days_that_differ() {
        let (s, mut w) = files();
        let mut sat = w.left["saturday"].clone();
        sat.power.as_mut().unwrap().on = "23:30".into();
        sat.power.as_mut().unwrap().on_temperature = 75.0;
        w.left.insert("saturday".into(), sat);
        let mut sun = w.left["sunday"].clone();
        sun.power.as_mut().unwrap().enabled = false;
        w.left.insert("sunday".into(), sun);
        let p = plan(&s, &w, &mut counter());
        assert_eq!(p.profiles[0].night.bedtime.minutes, 22 * 60);
        let routines = p.profiles[0].routines.as_ref().unwrap();
        assert_eq!(routines[0].weekdays, [2, 3, 4, 5, 6]);
        assert_eq!(routines[1].weekdays, [7]);
        assert_eq!(routines[1].bedtime.minutes, 23 * 60 + 30);
        assert_eq!(routines[1].bedtime_level, Some(level(75.0)));
        assert!(p.notes.iter().any(|n| n.contains("from Monday. These days had different schedules: Saturday")));
        assert!(describe(&p).contains("Evening schedule (Sat): 23:30"));
    }

    #[test]
    fn after_midnight_power_on_uses_the_previous_evening() {
        let (s, mut w) = files();
        w.left.retain(|k, _| k == "sunday");
        w.left.get_mut("sunday").unwrap().power.as_mut().unwrap().on = "00:30".into();
        let p = plan(&s, &w, &mut counter());
        let routine = &p.profiles[0].routines.as_ref().unwrap()[0];
        assert_eq!(routine.weekdays, [7]);
        assert_eq!(routine.bedtime.minutes, 30);
    }

    #[test]
    fn the_first_imported_night_runs_its_phases_and_skips_disabled_nights() {
        let (s, mut w) = files();
        for (day, schedule) in &mut w.left {
            schedule.power.as_mut().unwrap().enabled = day == "monday";
            schedule.alarm.as_mut().unwrap().enabled = false;
        }
        let at = |day, hour, minute| {
            jiff::civil::date(2026, 12, day)
                .at(hour, minute, 0, 0)
                .in_tz("America/New_York")
                .unwrap()
                .timestamp()
                .as_millisecond()
        };
        let dir = crate::files::test_dir("imported-first-night");
        let start = at(7, 21, 59);
        let mut sched = Scheduler::load(&dir, start).unwrap();
        apply(&plan(&s, &w, &mut uuid), &mut sched, start).unwrap();
        let mut sched = Scheduler::load(&dir, start).unwrap();
        assert!(sched.tick(start, LIMITS).0.is_empty());
        for (time, temperature) in [(at(7, 22, 0), 82.0), (at(7, 23, 0), 78.0), (at(8, 5, 0), 80.0)] {
            let effects = sched.tick(time, LIMITS).0;
            assert_eq!(effects.len(), 1);
            assert_eq!(effects[0].side, Side::Left);
            assert_eq!(effects[0].level, Some(level(temperature)));
            assert_eq!(i64::from(effects[0].seconds) * 1000, at(8, 7, 30) - time);
        }
        assert_eq!(sched.tick(at(8, 7, 30), LIMITS).0[0].seconds, 0);
        assert!(sched.tick(at(8, 22, 0), LIMITS).0.is_empty());
    }

    #[test]
    fn reads_missing_and_odd_fields() {
        let s: Settings = serde_json::from_value(json!({"timeZone": null})).unwrap();
        let w: Schedules = serde_json::from_value(json!({})).unwrap();
        let p = plan(&s, &w, &mut counter());
        assert_eq!(p.profiles.len(), 2);
        assert!(p.profiles.iter().all(|p| p.is_paused));
        assert_eq!(p.profiles[0].name, "Left");
        assert!(p.time_zone.is_none() && p.daily_prime.is_none());
    }

    #[test]
    fn gives_two_sides_with_one_name_two_names() {
        let (mut s, w) = files();
        s.right.as_mut().unwrap().name = Some(" alex ".into());
        let p = plan(&s, &w, &mut counter());
        assert_eq!(p.profiles[0].name, "Alex");
        assert_eq!(p.profiles[1].name, "alex 2");
        assert!(p.notes.iter().any(|n| n.contains("alex 2")), "{:?}", p.notes);
        // It saves: the hub refuses two profiles with one name.
        let mut sched = crate::schedule::tests::scheduler(0);
        apply(&p, &mut sched, 0).unwrap();
        assert_eq!(sched.view().profiles.len(), 2);
    }

    #[test]
    fn profiles_have_every_field_the_app_decodes() {
        let (s, w) = files();
        let p = plan(&s, &w, &mut counter());
        let v = serde_json::to_value(&p.profiles[0]).unwrap();
        for key in ["id", "name", "zone", "isPaused", "isAway", "night", "alarms", "base", "audio"] {
            assert!(v.get(key).is_some(), "missing {key}");
        }
        assert!(v["audio"].get("minutes").is_some());
        assert!(uuid().len() == 36 && uuid().chars().nth(14) == Some('4'));
    }

    #[test]
    fn carries_over_free_sleeps_default_taps() {
        let (s, w) = files();
        let p = plan(&s, &w, &mut counter());
        let t = p.taps.expect("taps");
        let get = |side, gesture| t.get(Tap { side, gesture });
        for side in [Side::Left, Side::Right] {
            assert_eq!(get(side, Gesture::Double), Some(TapAction::Cooler { steps: 1 }));
            assert_eq!(get(side, Gesture::Triple), Some(TapAction::Warmer { steps: 1 }));
            assert_eq!(get(side, Gesture::Quad), Some(TapAction::StopAlarm));
        }
        assert!(p.notes.iter().any(|n| n == "Alex: Double tap changed 1 °F in free-sleep; Bedussi steps by 2.75 °F, so it now changes 2.75 °F (1 step)."));
        assert!(p.notes.iter().any(|n| n.starts_with("Sam: Quad tap stops the alarm. free-sleep (at e517213) never acted")));
        assert!(p.notes.iter().any(|n| n.contains("Quad tap with no alarm ringing does nothing")));
        let text = describe(&p);
        assert!(text.contains("Taps, left side: double cooler 1, triple warmer 1, quad stops the alarm"), "{text}");
    }

    #[test]
    fn maps_each_kind_of_tap() {
        let t = |v: Value| tap_action(&v);
        assert_eq!(t(json!({"type": "temperature", "change": "increment", "amount": 5.5})), Ok(Some(TapAction::Warmer { steps: 2 })));
        assert_eq!(t(json!({"type": "temperature", "change": "decrement", "amount": 10})), Ok(Some(TapAction::Cooler { steps: 4 })));
        assert_eq!(t(json!({"type": "temperature", "change": "increment", "amount": 0})), Ok(None));
        assert_eq!(
            t(json!({"type": "alarm", "behavior": "snooze", "snoozeDuration": 540, "inactiveAlarmBehavior": "none"})),
            Ok(Some(TapAction::SnoozeAlarm { minutes: 9 }))
        );
        assert!(t(json!({"type": "lights"})).is_err());
        assert!(t(json!({"type": "temperature", "change": "sideways", "amount": 1})).is_err());
    }

    #[test]
    fn an_odd_tap_leaves_that_gesture_empty_and_says_so() {
        let s: Settings = serde_json::from_value(json!({
            "left": {"name": "Alex", "taps": {"doubleTap": {"type": "lights"},
                "tripleTap": {"type": "alarm", "behavior": "snooze", "snoozeDuration": 300, "inactiveAlarmBehavior": "none"}}},
        }))
        .unwrap();
        let p = plan(&s, &Schedules::default(), &mut counter());
        let t = p.taps.unwrap();
        assert_eq!(t.get(Tap { side: Side::Left, gesture: Gesture::Double }), None);
        assert_eq!(t.get(Tap { side: Side::Left, gesture: Gesture::Triple }), Some(TapAction::SnoozeAlarm { minutes: 5 }));
        // A gesture free-sleep didn't list, and the side it had no taps for, are empty or default.
        assert_eq!(t.get(Tap { side: Side::Left, gesture: Gesture::Quad }), None);
        assert_eq!(t.right, crate::taps::SideTaps::default());
        assert!(p.notes.iter().any(|n| n.contains("Alex: Double tap: unknown type Some(\"lights\")")));
        assert!(!p.notes.iter().any(|n| n.contains("does nothing in Bedussi")));
    }

    #[test]
    fn no_taps_keeps_the_hub_defaults() {
        let p = plan(&Settings::default(), &Schedules::default(), &mut counter());
        assert!(p.taps.is_none());
        assert!(describe(&p).contains("Taps: Bedussi's defaults (free-sleep had none)"));
    }

    #[test]
    fn says_what_happens_to_the_unit_and_the_daily_reboot() {
        let (mut s, w) = files();
        let p = plan(&s, &w, &mut counter());
        assert!(p.notes.iter().any(|n| n.starts_with("free-sleep showed °F.") && n.contains("choose Fahrenheit")));
        assert!(p.notes.iter().any(|n| n == "free-sleep rebooted the hub every day at 13:00. Bedussi doesn't reboot it."));
        s.temperature_format = Some("celsius".into());
        s.prime_pod_daily.as_mut().unwrap().enabled = false;
        let p = plan(&s, &w, &mut counter());
        assert!(p.notes.iter().any(|n| n.contains("choose Celsius")));
        // free-sleep only reboots while the daily prime is on.
        assert!(!p.notes.iter().any(|n| n.contains("rebooted")));
    }

    #[test]
    fn saves_into_an_empty_hub_only() {
        let dir = std::env::temp_dir().join(format!("bedussi-fs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (s, w) = files();
        let p = plan(&s, &w, &mut uuid);
        let mut sched = Scheduler::load(&dir, 0).unwrap();
        apply(&p, &mut sched, 0).unwrap();
        let again = Scheduler::load(&dir, 0).unwrap().view();
        assert_eq!(again.time_zone.as_deref(), Some("America/New_York"));
        assert_eq!(again.profiles.len(), 2);
        assert!(again.daily_prime.setting.enabled);
        assert_eq!(again.taps, p.taps.unwrap());
        assert_eq!(again.profiles[0].taps, Some(p.taps.unwrap().left));
        let mut sched = Scheduler::load(&dir, 0).unwrap();
        assert!(apply(&p, &mut sched, 0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        print!("{}", describe(&p));
    }
}
