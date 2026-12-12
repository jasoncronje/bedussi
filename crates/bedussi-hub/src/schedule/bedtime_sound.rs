//! A profile's sound at bedtime: the app's `audio` (`playsAtBedtime`,
//! `soundID`, `minutes`), which the schedule keeps as the app sent it.
//!
//! When a running profile's bedtime begins, by the clock or early
//! (`night_start`), the schedule asks once for its sound, to play until
//! `minutes` after the night's start, or all night when `minutes` is 0
//! ("Never" in the app: it plays until stopped). The scheduler thread takes the request
//! ([`Scheduler::take_bedtime_sound`]), checks the profile's side is on
//! ([`zone_on`]) and hands it to the speaker, which leaves a sound the user
//! started alone (`Speaker::bedtime`).
//!
//! - Once a night: the bedtime asked for is kept per profile, across a
//!   restart (`runtime`), so an early start that is cancelled, or a sound
//!   stopped by hand, is not followed by another at the clock's bedtime.
//! - Not while an alarm rings: the request waits, and is dropped when its
//!   time runs out first.
//! - A bedtime that passed while the hub was down (a restart) plays for what
//!   is left of its time. A sound that was playing is the speaker's to bring
//!   back (`speaker.json`).
//! - Shadow mode has no scheduler thread, so nothing is taken or played.

use std::collections::HashMap;

use jiff::ToSpan;
use jiff::tz::TimeZone;

use super::{Effect, MINUTE_MS, Profile, Scheduler, local_date, night_start, side_index};
use crate::control::Zone;
use crate::speaker::MAX_MINUTES;

/// What an `audio` without `minutes` plays for.
const DEFAULT_MINUTES: i64 = 30;
/// A sound with less than this left is not started.
const MIN_LEFT_MS: i64 = 10_000;
/// A night's record is dropped this long after its bedtime.
const KEEP_MS: i64 = 24 * 60 * MINUTE_MS;

/// A bedtime sound to start now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BedtimeSound {
    /// The profile's name, for the log.
    pub profile: String,
    /// The profile's sides: one of them must be on.
    pub zone: Zone,
    pub sound: String,
    /// It plays until here (Unix ms). None plays until stopped.
    pub until_ms: Option<i64>,
}

/// What the scheduler keeps about bedtime sounds.
#[derive(Debug, Default)]
pub struct Book {
    /// Profile id → the scheduled bedtime (Unix ms) whose sound was asked for.
    pub(super) nights: HashMap<String, i64>,
    /// Asked for and not yet taken.
    pending: Option<BedtimeSound>,
}

/// The sound `p` plays at bedtime and for how long (ms), if it asks for
/// one. A length of None plays until stopped (`minutes` 0).
fn wanted(p: &Profile) -> Option<(String, Option<i64>)> {
    let audio = p.extra.get("audio")?;
    if audio.get("playsAtBedtime").and_then(serde_json::Value::as_bool) != Some(true) {
        return None;
    }
    let sound = audio.get("soundID")?.as_str().filter(|s| !s.is_empty())?;
    #[allow(clippy::cast_possible_truncation)]
    let minutes = audio.get("minutes").and_then(serde_json::Value::as_f64).map_or(DEFAULT_MINUTES, |m| m as i64);
    if minutes == 0 {
        return Some((sound.to_owned(), None));
    }
    Some((sound.to_owned(), Some(minutes.clamp(1, i64::from(MAX_MINUTES)) * MINUTE_MS)))
}

/// Whether a side of `zone` is on: this tick's `effects` switch it on, or,
/// when they leave it alone, frank reports it on (`is_on`, left then right).
#[must_use]
pub fn zone_on(zone: Zone, is_on: [Option<bool>; 2], effects: &[Effect]) -> bool {
    zone.sides().iter().any(|&side| match effects.iter().find(|e| e.side == side) {
        Some(e) => e.seconds > 0,
        None => is_on[side_index(side)] == Some(true),
    })
}

impl Scheduler {
    /// The night of `profile_id` with the scheduled `bedtime` began at
    /// `start`: asks for its sound, once for that night.
    pub(super) fn bedtime_sound_begins(&mut self, profile_id: &str, bedtime: i64, start: i64, now: i64) {
        let Some(p) = self.stored.profiles.iter().find(|p| p.id == profile_id && p.is_running()) else { return };
        let Some((sound, length)) = wanted(p) else { return };
        if self.sounds.nights.get(&p.id) == Some(&bedtime) {
            return;
        }
        let asked = BedtimeSound { profile: p.name.clone(), zone: p.zone, sound, until_ms: length.map(|l| start + l) };
        self.sounds.nights.insert(p.id.clone(), bedtime);
        if asked.until_ms.is_none_or(|u| u - now >= MIN_LEFT_MS) {
            // One speaker: a later bedtime replaces one not yet taken.
            self.sounds.pending = Some(asked);
        }
    }

    /// Asks for the sound of each running profile whose bedtime came in
    /// (`from`, `now`], the earliest first so the last one wins. A night
    /// that started early asked then.
    pub(super) fn run_bedtime_sounds(&mut self, from: i64, now: i64, tz: &TimeZone) {
        self.sounds.nights.retain(|_, bedtime| now - *bedtime < KEEP_MS);
        if now <= from {
            return;
        }
        let Some(today) = local_date(now, tz) else { return };
        let mut due: Vec<(i64, String)> = Vec::new();
        for p in self.stored.profiles.iter().filter(|p| p.is_running()) {
            let bedtime = [0, -1]
                .into_iter()
                .filter_map(|o: i64| today.checked_add(o.days()).ok())
                .filter_map(|d| p.night.bedtime.on(d, tz))
                .find(|&b| b > from && b <= now);
            let Some(bedtime) = bedtime else { continue };
            if night_start::early_for(&self.stored.night_start, p).is_some_and(|e| e.bedtime_ms == bedtime) {
                continue;
            }
            due.push((bedtime, p.id.clone()));
        }
        due.sort();
        for (bedtime, id) in due {
            self.bedtime_sound_begins(&id, bedtime, bedtime, now);
        }
    }

    /// The bedtime sound to start now, if one is due. It waits while an
    /// alarm (or an alarm's preview) rings, and is dropped once its time has
    /// run out.
    pub fn take_bedtime_sound(&mut self, now: i64) -> Option<BedtimeSound> {
        let asked = self.sounds.pending.as_ref()?;
        if asked.until_ms.is_some_and(|u| u - now < MIN_LEFT_MS) {
            self.sounds.pending = None;
            return None;
        }
        if self.ringing.iter().flatten().any(|r| now < r.until) {
            return None;
        }
        self.sounds.pending.take()
    }
}

#[cfg(test)]
mod tests {
    use frank_proto::Side;
    use serde_json::json;

    use super::super::tests::{LIMITS, alex, at, scheduler};
    use super::super::{Preview, night_start::Mode};
    use super::*;
    use crate::files;

    /// Alex (bedtime 22:00, lead-in from 21:30) playing `sound` at bedtime.
    fn sleeper(zone: &str, sound: Option<&str>, minutes: i64) -> Profile {
        let mut p = alex(zone);
        p.extra.insert("audio".into(), json!({"playsAtBedtime": true, "soundID": sound, "minutes": minutes}));
        p
    }

    fn with(p: Profile, now: i64) -> Scheduler {
        let mut s = scheduler(now);
        s.save_profile(p, LIMITS).unwrap();
        s
    }

    /// Ticks at `now` and takes what is due, as the scheduler thread does.
    /// A sound that plays until stopped ends at `i64::MAX` here.
    fn step(s: &mut Scheduler, now: i64) -> Option<(String, i64)> {
        s.tick(now, LIMITS);
        s.take_bedtime_sound(now).map(|b| (b.sound, b.until_ms.unwrap_or(i64::MAX)))
    }

    fn early(p: &Profile, kind: night_start::Kind, at_ms: i64) -> night_start::Event {
        night_start::Event {
            kind,
            profile_id: p.id.clone(),
            profile: p.name.clone(),
            bedtime_ms: at(7, 22, 0),
            at_ms,
            early_start_ms: None,
            reason: Some(night_start::Reason::InBed),
        }
    }

    #[test]
    fn the_sound_starts_at_bedtime_and_ends_after_its_minutes() {
        let mut s = with(sleeper("left", Some("ocean"), 45), at(7, 21, 0));
        // The lead-in warms the bed; the sound waits for bedtime.
        assert_eq!(step(&mut s, at(7, 21, 30)), None);
        assert_eq!(step(&mut s, at(7, 21, 59)), None);
        s.tick(at(7, 22, 0), LIMITS);
        let asked = s.take_bedtime_sound(at(7, 22, 0)).unwrap();
        assert_eq!(asked, BedtimeSound { profile: "Alex".into(), zone: Zone::Left, sound: "ocean".into(), until_ms: Some(at(7, 22, 45)) });
        // Once: not again that night, and again the next.
        assert_eq!(step(&mut s, at(7, 22, 1)), None);
        assert_eq!(step(&mut s, at(8, 21, 59)), None);
        assert_eq!(step(&mut s, at(8, 22, 0)), Some(("ocean".into(), at(8, 22, 45))));
    }

    #[test]
    fn never_plays_all_night_and_is_still_taken_hours_later() {
        let mut s = with(sleeper("left", Some("ocean"), 0), at(7, 21, 59));
        // Taken late (an alarm rang first): with no end it is never over.
        s.tick(at(7, 22, 0), LIMITS);
        let asked = s.take_bedtime_sound(at(7, 23, 30)).unwrap();
        assert_eq!(asked.until_ms, None);
    }

    #[test]
    fn minutes_default_to_thirty_and_are_clamped() {
        for (minutes, plays) in [(json!(null), Some(30)), (json!(0), None), (json!(-5), Some(1)), (json!(100_000), Some(720)), (json!(20.0), Some(20))] {
            let mut p = alex("left");
            p.extra.insert("audio".into(), json!({"playsAtBedtime": true, "soundID": "ocean", "minutes": minutes}));
            assert_eq!(wanted(&p), Some(("ocean".into(), plays.map(|m| m * MINUTE_MS))), "{minutes}");
        }
    }

    #[test]
    fn nothing_when_off_without_a_sound_paused_or_away() {
        let quiet = |p: Profile| {
            let mut s = with(p, at(7, 21, 59));
            assert_eq!(step(&mut s, at(7, 22, 0)), None);
        };
        // alex: `playsAtBedtime` false. Then: no profile `audio` at all.
        quiet(alex("left"));
        let mut p = alex("left");
        p.extra.remove("audio");
        quiet(p);
        quiet(sleeper("left", None, 30));
        let mut p = sleeper("left", Some("ocean"), 30);
        p.is_paused = true;
        quiet(p);
        let mut p = sleeper("left", Some("ocean"), 30);
        p.is_away = true;
        quiet(p);
    }

    #[test]
    fn an_early_start_carries_the_sound_and_the_clock_does_not_repeat_it() {
        let p = sleeper("left", Some("ocean"), 30);
        let mut s = with(p.clone(), at(7, 20, 0));
        // Shadow night start changes nothing: the sound waits for the clock.
        s.night_start_events(&[early(&p, night_start::Kind::Start, at(7, 20, 30))]);
        assert_eq!(step(&mut s, at(7, 20, 31)), None);
        s.set_night_start(Mode::On).unwrap();
        s.night_start_events(&[early(&p, night_start::Kind::Start, at(7, 20, 40))]);
        assert_eq!(step(&mut s, at(7, 20, 40)), Some(("ocean".into(), at(7, 21, 10))));
        assert_eq!(step(&mut s, at(7, 22, 0)), None, "the clock's bedtime does not play it again");
    }

    #[test]
    fn a_cancelled_early_start_does_not_play_twice() {
        // Stopped by hand or played out, the night's sound is done: neither
        // a second early start nor the clock's bedtime brings it back.
        let p = sleeper("left", Some("ocean"), 30);
        let mut s = with(p.clone(), at(7, 20, 0));
        s.set_night_start(Mode::On).unwrap();
        s.night_start_events(&[early(&p, night_start::Kind::Start, at(7, 20, 40))]);
        assert!(step(&mut s, at(7, 20, 40)).is_some());
        s.night_start_events(&[early(&p, night_start::Kind::Cancel, at(7, 21, 20))]);
        s.night_start_events(&[early(&p, night_start::Kind::Start, at(7, 21, 40))]);
        assert_eq!(step(&mut s, at(7, 21, 40)), None);
        s.night_start_events(&[early(&p, night_start::Kind::Cancel, at(7, 21, 50))]);
        assert_eq!(step(&mut s, at(7, 22, 0)), None);
    }

    #[test]
    fn it_waits_for_a_ringing_alarm_and_keeps_its_end() {
        let mut s = with(sleeper("left", Some("ocean"), 30), at(7, 21, 59));
        let ring: Preview = serde_json::from_str(r#"{"soundID":"chimes","seconds":60}"#).unwrap();
        // Rings on the other side: one speaker, so it still waits.
        s.preview(Zone::Right, &ring, at(7, 21, 59) + 30_000).unwrap();
        assert_eq!(step(&mut s, at(7, 22, 0)), None);
        assert_eq!(step(&mut s, at(7, 22, 0) + 29_000), None);
        assert_eq!(step(&mut s, at(7, 22, 0) + 30_000), Some(("ocean".into(), at(7, 22, 30))));
    }

    #[test]
    fn an_alarm_that_outlasts_it_drops_it() {
        let mut s = with(sleeper("left", Some("ocean"), 1), at(7, 21, 59));
        let ring: Preview = serde_json::from_str(r#"{"soundID":"chimes","seconds":120}"#).unwrap();
        s.preview(Zone::Left, &ring, at(7, 21, 59) + 30_000).unwrap();
        assert_eq!(step(&mut s, at(7, 22, 0)), None);
        assert_eq!(step(&mut s, at(7, 22, 2)), None);
        assert_eq!(s.sounds.pending, None);
    }

    #[test]
    fn the_last_bedtime_wins() {
        let mut s = with(sleeper("left", Some("ocean"), 30), at(7, 21, 0));
        let mut sam = sleeper("right", Some("pink-noise"), 30);
        sam.id = "S1".into();
        sam.name = "Sam".into();
        sam.night.bedtime.minutes = 1325;
        s.save_profile(sam, LIMITS).unwrap();
        // Both bedtimes in one tick.
        assert_eq!(step(&mut s, at(7, 22, 6)), Some(("pink-noise".into(), at(7, 22, 35))));
        assert_eq!(step(&mut s, at(7, 22, 7)), None);
    }

    /// The hub restarts at `now`: a new scheduler from the same files.
    fn restart(dir: &std::path::Path, now: i64) -> Scheduler {
        let mut s = Scheduler::load(dir, now).unwrap();
        s.restore_runtime(dir, Some("boot-1".into()), now);
        s
    }

    fn saving(name: &str, minutes: i64, now: i64) -> (Scheduler, std::path::PathBuf) {
        let dir = files::test_dir(name);
        let mut s = Scheduler::load(&dir, now).unwrap();
        s.set_time_zone("America/Los_Angeles").unwrap();
        s.save_profile(sleeper("left", Some("ocean"), minutes), LIMITS).unwrap();
        (s, dir)
    }

    #[test]
    fn a_restart_mid_sound_does_not_ask_again() {
        let (mut s, dir) = saving("bedtime-sound-restart", 30, at(7, 21, 59));
        assert!(step(&mut s, at(7, 22, 0)).is_some());
        s.save_runtime(at(7, 22, 0));
        // The speaker brings back what played; the schedule stays quiet,
        // while the sound's time lasts and after it.
        for now in [at(7, 22, 10), at(7, 22, 40)] {
            let mut s = restart(&dir, now);
            assert_eq!(step(&mut s, now), None);
            assert_eq!(step(&mut s, now + 60_000), None);
        }
    }

    #[test]
    fn a_bedtime_missed_in_a_restart_plays_what_is_left() {
        let (mut s, dir) = saving("bedtime-sound-missed", 30, at(7, 21, 57));
        assert_eq!(step(&mut s, at(7, 21, 58)), None);
        s.save_runtime(at(7, 21, 58));
        let mut s = restart(&dir, at(7, 22, 5));
        assert_eq!(step(&mut s, at(7, 22, 5)), Some(("ocean".into(), at(7, 22, 30))));
        s.save_runtime(at(7, 22, 5));
        let mut s = restart(&dir, at(7, 22, 6));
        assert_eq!(step(&mut s, at(7, 22, 6)), None);
    }

    #[test]
    fn a_restart_after_its_time_plays_nothing() {
        let (mut s, dir) = saving("bedtime-sound-over", 10, at(7, 21, 57));
        assert_eq!(step(&mut s, at(7, 21, 58)), None);
        s.save_runtime(at(7, 21, 58));
        let mut s = restart(&dir, at(7, 22, 12));
        assert_eq!(step(&mut s, at(7, 22, 12)), None);
        assert_eq!(step(&mut s, at(7, 22, 13)), None);
    }

    #[test]
    fn a_side_is_on_when_frank_says_so_or_the_tick_switches_it_on() {
        let on = Effect { side: Side::Left, level: Some(0), seconds: 3600 };
        let off = Effect { side: Side::Left, level: None, seconds: 0 };
        assert!(zone_on(Zone::Left, [Some(true), Some(false)], &[]));
        assert!(!zone_on(Zone::Left, [Some(false), Some(true)], &[]), "the partner's side does not count");
        assert!(!zone_on(Zone::Left, [None, None], &[]), "unknown is not on");
        assert!(zone_on(Zone::Left, [Some(false), None], &[on]), "bedtime switches it on in this tick");
        assert!(!zone_on(Zone::Left, [Some(true), None], &[off]), "switched off in this tick");
        assert!(zone_on(Zone::Both, [Some(false), Some(true)], &[]), "either side of a whole-bed profile");
        assert!(!zone_on(Zone::Both, [Some(false), Some(false)], &[]));
    }
}
