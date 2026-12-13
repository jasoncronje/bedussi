//! Bedtime routines: a profile's nights, by the day of the week.
//!
//! A profile can have several routines. Each repeats on some evenings and
//! sets that night's bedtime, optional temperature, Base preset and sound.
//! Without an enabled routine, the evening has no scheduled night.
//!
//! - A routine's days are the evenings its nights begin. A bedtime before
//!   noon falls on the next morning: "Friday at 00:30" is Saturday 00:30.
//! - When two enabled routines share a day, the first in the list wins. The
//!   app keeps days apart; the hub does not refuse a clash.
//! - On a routine's night the routine decides the Base and the sound: one
//!   without a preset does not move the Base, one without audio plays
//!   nothing, whatever the profile's own `base` and `audio` say.
//!   `flatAfterAlarm` is the alarm's and still applies.

use jiff::ToSpan;
use jiff::civil;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{MINUTE_MS, Profile, TimeOfDay, local_date};
use crate::speaker::MAX_MINUTES;

pub const MAX_ROUTINES: usize = 16;
/// A bedtime before this (minutes after midnight) is the next morning's.
pub(crate) const NOON: i32 = 12 * 60;
/// What a routine's sound plays for when it does not say.
const DEFAULT_MINUTES: i32 = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Routine {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// The evenings it repeats on, 1 is Sunday as in `Calendar`. Empty
    /// never runs.
    pub weekdays: Vec<i8>,
    #[serde(default = "super::yes")]
    pub is_enabled: bool,
    pub bedtime: TimeOfDay,
    /// The night's Bedtime level. Absent keeps the profile's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bedtime_level: Option<i32>,
    /// The Base preset to move to at bedtime. Absent leaves the Base.
    #[serde(default, rename = "basePresetID", skip_serializing_if = "Option::is_none")]
    pub base_preset_id: Option<String>,
    /// The sound to play at bedtime. Absent plays nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<RoutineAudio>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutineAudio {
    #[serde(rename = "soundID")]
    pub sound_id: String,
    /// The sleep timer. 0 plays until stopped.
    #[serde(default = "default_minutes")]
    pub minutes: i32,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_minutes() -> i32 {
    DEFAULT_MINUTES
}

impl Routine {
    /// Clamps what the app sent to what the hub accepts.
    pub(super) fn checked(mut self, min_level: i32, max_level: i32) -> Result<Routine, String> {
        if self.id.is_empty() || self.id.len() > 64 {
            return Err("a routine needs an id".into());
        }
        self.name = self.name.trim().to_owned();
        if self.name.chars().count() > 64 {
            return Err("a routine's name can have at most 64 characters".into());
        }
        self.weekdays.retain(|d| (1..=7).contains(d));
        self.weekdays.sort_unstable();
        self.weekdays.dedup();
        self.bedtime.minutes = self.bedtime.minutes.rem_euclid(1440);
        self.bedtime_level = self.bedtime_level.map(|l| l.clamp(min_level, max_level));
        self.base_preset_id = self.base_preset_id.filter(|id| !id.is_empty());
        self.audio = self.audio.filter(|a| !a.sound_id.is_empty()).map(|mut a| {
            a.minutes = a.minutes.clamp(0, MAX_MINUTES);
            a
        });
        Ok(self)
    }

    /// The sound it plays and for how long (ms); None plays until stopped.
    pub(super) fn sound(&self) -> Option<(String, Option<i64>)> {
        let a = self.audio.as_ref()?;
        Some((a.sound_id.clone(), (a.minutes > 0).then(|| i64::from(a.minutes) * MINUTE_MS)))
    }
}

/// A night of a profile: its scheduled bedtime and the routine that set it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Night<'a> {
    pub bedtime: i64,
    pub routine: &'a Routine,
}

impl Profile {
    /// Only a missing list on disk predates routines. An empty list means off.
    pub(super) fn upgrade_legacy_bedtime(&mut self) {
        if self.routines.is_some() {
            return;
        }
        let base = self.base.as_ref().filter(|b| b.moves_at_bedtime);
        self.routines = Some(vec![Routine {
            // Routine IDs are scoped to a profile. Reuse its UUID so a restart
            // before the next save gives the same routine back to the app.
            id: self.id.clone(),
            name: String::new(),
            weekdays: (1..=7).collect(),
            is_enabled: true,
            bedtime: self.night.bedtime,
            bedtime_level: None,
            base_preset_id: base.and_then(|b| b.bedtime_preset_id.clone()),
            audio: self.extra.get("audio").and_then(legacy_audio),
            extra: Map::new(),
        }]);
    }

    pub(super) fn routine_list(&self) -> &[Routine] {
        self.routines.as_deref().unwrap_or_default()
    }

    /// The routine for the night beginning on the evening of `evening`.
    fn routine_on(&self, evening: civil::Date) -> Option<&Routine> {
        let day = evening.weekday().to_sunday_one_offset();
        self.routine_list().iter().find(|r| r.is_enabled && r.weekdays.contains(&day))
    }

    /// The night beginning on the evening of `evening`.
    fn night_on(&self, evening: civil::Date, tz: &TimeZone) -> Option<Night<'_>> {
        let routine = self.routine_on(evening)?;
        let time = routine.bedtime;
        let day = if time.minutes.rem_euclid(1440) < NOON { evening.checked_add(1.days()).ok()? } else { evening };
        Some(Night { bedtime: time.on(day, tz)?, routine })
    }

    /// The nights whose bedtimes fall within about a day either side of
    /// `now`, earliest first.
    pub(super) fn nights_near(&self, now: i64, tz: &TimeZone) -> Vec<Night<'_>> {
        let Some(today) = local_date(now, tz) else { return Vec::new() };
        let mut nights: Vec<Night<'_>> = (-2_i64..=1)
            .filter_map(|o| today.checked_add(o.days()).ok())
            .filter_map(|e| self.night_on(e, tz))
            .collect();
        nights.sort_by_key(|n| n.bedtime);
        nights
    }

    /// The routine of the night whose scheduled bedtime is `bedtime`.
    pub(super) fn routine_for(&self, bedtime: i64, tz: &TimeZone) -> Option<&Routine> {
        self.nights_near(bedtime, tz).into_iter().find(|n| n.bedtime == bedtime).map(|n| n.routine)
    }

    /// The first scheduled bedtime after `now`.
    pub(super) fn next_bedtime(&self, now: i64, tz: &TimeZone) -> Option<i64> {
        let today = local_date(now, tz)?;
        // Yesterday's evening can start after midnight. A weekly repeat can be seven days away.
        (-1_i64..=7)
            .filter_map(|offset| today.checked_add(offset.days()).ok())
            .filter_map(|evening| self.night_on(evening, tz))
            .map(|night| night.bedtime)
            .find(|&bedtime| bedtime > now)
    }

    /// Bedtime's level on a night `routine` sets, or the profile's.
    pub(super) fn bedtime_level(&self, routine: Option<&Routine>) -> i32 {
        routine.and_then(|r| r.bedtime_level).unwrap_or(self.night.bedtime_level)
    }

}

fn legacy_audio(audio: &Value) -> Option<RoutineAudio> {
    if !audio.get("playsAtBedtime")?.as_bool()? {
        return None;
    }
    let sound_id = audio.get("soundID")?.as_str().filter(|s| !s.is_empty())?;
    #[allow(clippy::cast_possible_truncation)]
    let minutes = audio.get("minutes").and_then(Value::as_f64).map_or(DEFAULT_MINUTES, |m| m as i32);
    let minutes = if minutes == 0 { 0 } else { minutes.clamp(1, MAX_MINUTES) };
    Some(RoutineAudio { sound_id: sound_id.into(), minutes, extra: Map::new() })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{LIMITS, alex, at, scheduler};
    use super::super::Phase;
    use super::*;

    const WEEKEND: &str = r#"{"id":"R1","name":"Weekend","weekdays":[6,7],"isEnabled":true,
        "bedtime":{"minutes":30},"bedtimeLevel":-40,"basePresetID":"BED00000-0000-4000-8000-000000000003",
        "audio":{"soundID":"rain","minutes":45}}"#;

    fn weekend(zone: &str) -> Profile {
        let mut p = alex(zone);
        p.routines = Some(vec![serde_json::from_str(WEEKEND).unwrap()]);
        p
    }

    fn tz() -> TimeZone {
        jiff::tz::db().get("America/Los_Angeles").unwrap()
    }

    #[test]
    fn a_routine_sets_its_evenings_bedtime() {
        let p = weekend("left");
        let tz = tz();
        // 2026-12-11 is a Friday: its night begins Saturday 00:30.
        assert_eq!(p.next_bedtime(at(11, 12, 0), &tz), Some(at(12, 0, 30)));
        assert_eq!(p.next_bedtime(at(10, 12, 0), &tz), Some(at(12, 0, 30)));
        // Skip to the next Friday evening.
        assert_eq!(p.next_bedtime(at(13, 1, 0), &tz), Some(at(19, 0, 30)));
        assert_eq!(p.routine_for(at(12, 0, 30), &tz).map(|r| r.id.as_str()), Some("R1"));
        assert!(p.routine_for(at(10, 22, 0), &tz).is_none());
    }

    #[test]
    fn a_disabled_routine_and_an_empty_one_do_nothing() {
        let mut p = weekend("left");
        p.routines.as_mut().unwrap()[0].is_enabled = false;
        assert_eq!(p.next_bedtime(at(11, 12, 0), &tz()), None);
        let mut p = weekend("left");
        p.routines.as_mut().unwrap()[0].weekdays.clear();
        assert_eq!(p.next_bedtime(at(11, 12, 0), &tz()), None);
    }

    #[test]
    fn the_first_routine_wins_a_shared_day() {
        let mut p = weekend("left");
        let mut late: Routine = serde_json::from_str(WEEKEND).unwrap();
        late.id = "R2".into();
        late.bedtime.minutes = 23 * 60;
        late.weekdays = vec![6];
        p.routines.as_mut().unwrap().push(late);
        assert_eq!(p.next_bedtime(at(11, 12, 0), &tz()), Some(at(12, 0, 30)));
    }

    #[test]
    fn a_routines_level_runs_its_bedtime_only() {
        let mut s = scheduler(at(11, 12, 0));
        s.save_profile(weekend("left"), LIMITS).unwrap();
        let p = s.stored.profiles[0].clone();
        let tz = tz();
        // Saturday 00:40: Bedtime at the routine's -40.
        assert_eq!(p.target(at(12, 0, 40), &tz, &s.stored), Some((Phase::Bedtime, -40)));
        // Night keeps the profile's level.
        assert_eq!(p.target(at(12, 2, 0), &tz, &s.stored), Some((Phase::Night, -20)));
        assert_eq!(p.target(at(10, 22, 10), &tz, &s.stored), None);
    }

    #[test]
    fn a_saved_routine_is_clamped() {
        let mut s = scheduler(at(11, 12, 0));
        let mut p = weekend("left");
        let r = &mut p.routines.as_mut().unwrap()[0];
        r.bedtime_level = Some(-500);
        r.weekdays = vec![9, 7, 6, 6];
        r.audio.as_mut().unwrap().minutes = 100_000;
        s.save_profile(p, LIMITS).unwrap();
        let r = &s.stored.profiles[0].routine_list()[0];
        assert_eq!(r.bedtime_level, Some(-100));
        assert_eq!(r.weekdays, vec![6, 7]);
        assert_eq!(r.audio.as_ref().unwrap().minutes, MAX_MINUTES);
    }

    #[test]
    fn saving_without_routines_keeps_them() {
        let mut s = scheduler(at(11, 12, 0));
        s.save_profile(weekend("left"), LIMITS).unwrap();
        let mut old_app = alex("left");
        old_app.routines = None;
        s.save_profile(old_app, LIMITS).unwrap();
        assert_eq!(s.stored.profiles[0].routine_list().len(), 1);
        let mut cleared = alex("left");
        cleared.routines = Some(Vec::new());
        s.save_profile(cleared, LIMITS).unwrap();
        assert!(s.stored.profiles[0].routine_list().is_empty());
        assert_eq!(s.stored.profiles[0].next_bedtime(at(11, 12, 0), &tz()), None);
    }

    #[test]
    fn load_upgrades_only_missing_routines_and_keeps_the_night_across_restarts() {
        use super::super::{BaseAutomation, Scheduler};
        let dir = crate::files::test_dir("legacy-bedtime");
        let start = at(11, 21, 0);
        let mut old = scheduler(start);
        let mut p = alex("left");
        p.routines = None;
        p.night.bedtime.minutes = 22 * 60 + 15;
        p.night.bedtime_level = -35;
        p.base = Some(BaseAutomation {
            moves_at_bedtime: true,
            bedtime_preset_id: Some("BED00000-0000-4000-8000-000000000003".into()),
            ..Default::default()
        });
        p.extra.insert("audio".into(), serde_json::json!({"playsAtBedtime":true,"soundID":"rain","minutes":0}));
        let mut empty = alex("right");
        empty.id = "A2".into();
        empty.name = "Sam".into();
        empty.routines = Some(vec![]);
        old.stored.profiles = vec![p.clone(), empty];
        std::fs::write(dir.join("schedule.json"), serde_json::to_vec(&old.stored).unwrap()).unwrap();

        let mut s = Scheduler::load(&dir, start).unwrap();
        let routine = s.stored.profiles[0].routine_list()[0].clone();
        assert_eq!(routine.weekdays, (1..=7).collect::<Vec<_>>());
        assert_eq!(routine.bedtime, p.night.bedtime);
        assert_eq!(routine.bedtime_level, None);
        assert_eq!(s.tick(at(11, 21, 45), LIMITS).0[0].level, Some(-35));
        s.tick(at(11, 22, 15), LIMITS);
        assert!(s.take_base_move().is_some());
        let sound = s.take_bedtime_sound(at(11, 22, 15)).unwrap();
        assert_eq!(sound.sound, "rain");
        assert_eq!(sound.until_ms, None);

        let mut restarted = Scheduler::load(&dir, start).unwrap();
        assert_eq!(restarted.stored.profiles[0].routine_list(), std::slice::from_ref(&routine));
        p.name = "Renamed".into();
        restarted.save_profile(p, LIMITS).unwrap();
        let saved = Scheduler::load(&dir, start).unwrap();
        assert_eq!(saved.stored.profiles[0].routine_list(), &[routine]);
        assert_eq!(saved.stored.profiles[1].routines, Some(vec![]));
        assert_eq!(saved.stored.profiles[1].next_bedtime(start, &tz()), None);
    }

    #[test]
    fn a_routine_moves_the_base_and_plays_its_sound() {
        let mut s = scheduler(at(11, 23, 0));
        let mut p = weekend("left");
        // The profile's own bedtime move is not used on a routine's night.
        p.base = Some(super::super::BaseAutomation {
            moves_at_bedtime: true,
            bedtime_preset_id: Some("BED00000-0000-4000-8000-000000000004".into()),
            ..Default::default()
        });
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(11, 23, 0), LIMITS);
        assert!(s.take_base_move().is_none());
        s.tick(at(12, 0, 31), LIMITS);
        let m = s.take_base_move().expect("the Base moves at the routine's bedtime");
        assert_eq!((m.head, m.feet), (25.0, 20.0));
        let sound = s.take_bedtime_sound(at(12, 0, 31)).expect("the routine's sound plays");
        assert_eq!(sound.sound, "rain");
        assert_eq!(sound.until_ms, Some(at(12, 1, 15)));
    }

    #[test]
    fn a_routine_without_elevation_or_audio_leaves_them() {
        let mut s = scheduler(at(11, 23, 0));
        let mut p = weekend("left");
        let r = &mut p.routines.as_mut().unwrap()[0];
        r.base_preset_id = None;
        r.audio = None;
        p.base = Some(super::super::BaseAutomation {
            moves_at_bedtime: true,
            bedtime_preset_id: Some("BED00000-0000-4000-8000-000000000004".into()),
            ..Default::default()
        });
        p.extra.insert("audio".into(), serde_json::json!({"playsAtBedtime": true, "soundID": "waves", "minutes": 30}));
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(11, 23, 0), LIMITS);
        s.tick(at(12, 0, 31), LIMITS);
        assert!(s.take_base_move().is_none());
        assert!(s.take_bedtime_sound(at(12, 0, 31)).is_none());
        // Thursday has no schedule, even with legacy automation enabled.
        let mut s = scheduler(at(10, 21, 0));
        let mut p = weekend("left");
        p.base = Some(super::super::BaseAutomation {
            moves_at_bedtime: true,
            bedtime_preset_id: Some("BED00000-0000-4000-8000-000000000004".into()),
            ..Default::default()
        });
        s.save_profile(p, LIMITS).unwrap();
        s.tick(at(10, 21, 0), LIMITS);
        s.tick(at(10, 22, 1), LIMITS);
        assert!(s.take_base_move().is_none());
    }
}
