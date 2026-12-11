//! Follow sleep (`docs/AUTOPILOT.md`, "First step: phases follow sleep, not
//! the clock"): for a profile whose night has `followSleep` on, Night starts
//! when the sleeper falls asleep and Dawn a set time after that. Levels are
//! the profile's own; only when the phases start changes. Off (the default)
//! leaves the clock's night exactly as it was.
//!
//! Sleep is not detected on the hub. A helper on the home network (the data
//! logger, `logger/sleepdetect.py`) posts a verdict per side, asleep or
//! awake, about every 30 s (`POST /v1/sleep/verdicts`). The hub only takes
//! advice:
//!
//! - A verdict older than [`VERDICT_MAX_AGE_MS`] is silence.
//! - "Asleep" counts only while the hub's own presence has the profile in
//!   bed.
//! - Phases only move forward: Bedtime, Night, Dawn.
//!
//! Night starts at the first of these that applies:
//!
//! 1. A fresh "asleep" while in bed ([`Source::Sleep`]).
//! 2. Silence, and in bed for [`IN_BED_FALLBACK_MS`] ([`Source::InBed`]).
//!    A fresh "awake" is not silence: Bedtime holds for as long as it takes.
//! 3. Silence and presence unknown: the clock, as without follow sleep
//!    ([`Source::Clock`]).
//!
//! Dawn starts the profile's "dawn after" minutes after the sleep onset
//! (after Night's start for the other two sources; at the clock's own time
//! for the clock). A wake of [`WAKE_PAUSE_MS`] or more (a fresh "awake", or
//! out of bed) holds Dawn back by its length, by at most [`PAUSE_CAP_MS`] a
//! night. Waking never changes the level at that moment.
//!
//! Alarms, naps, Away and Cool fast are untouched: an alarm's warm-up still
//! runs by the clock and overrides the phase.

use std::collections::HashMap;

use frank_proto::Side;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

use super::night_start::{self, Seen};
use super::{MINUTE_MS, Phase, Profile, Scheduler, side_index};

/// A verdict older than this counts as silence.
pub const VERDICT_MAX_AGE_MS: i64 = 5 * MINUTE_MS;
/// In bed this long with no verdict starts Night.
pub const IN_BED_FALLBACK_MS: i64 = 45 * MINUTE_MS;
/// A wake this long or longer holds Dawn back.
pub const WAKE_PAUSE_MS: i64 = 10 * MINUTE_MS;
/// Wakes hold Dawn back by at most this much a night.
pub const PAUSE_CAP_MS: i64 = 60 * MINUTE_MS;
/// How far before its arrival a verdict's sleep onset may lie: a detector
/// needs a still stretch (10 to 20 minutes) before it can say "asleep".
pub const ONSET_BACK_MS: i64 = 30 * MINUTE_MS;
/// A night's record is dropped this long after its start.
const KEEP_MS: i64 = 24 * 60 * MINUTE_MS;
/// Records this close together are the same night (an early start moves a
/// night's origin by up to 3 hours).
const SAME_NIGHT_MS: i64 = 12 * 60 * MINUTE_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SleepState {
    Asleep,
    Awake,
}

/// The last verdict for a side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    pub state: SleepState,
    /// When the current sleep began, by the detector (Unix ms).
    pub since_ms: Option<i64>,
    /// The time it applies to, never after its arrival (Unix ms).
    pub at_ms: i64,
}

/// What started a night's Night phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Sleep was detected.
    Sleep,
    /// No verdict; 45 minutes in bed.
    InBed,
    /// No verdict and no presence; the clock.
    Clock,
}

/// One profile's night under follow sleep. In `schedule.json` and the
/// state's `schedule.followSleep`, so a restart keeps the night and the
/// app can say what happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SleepNight {
    pub profile_id: String,
    /// Where the clock counts this night from: its bedtime, or an early
    /// start (Unix ms).
    pub origin_ms: i64,
    /// When Night started.
    pub night_ms: Option<i64>,
    /// What Dawn counts from: the sleep onset, or Night's start.
    pub onset_ms: Option<i64>,
    pub source: Option<Source>,
    /// How long finished wakes hold Dawn back.
    pub paused_ms: i64,
    /// A wake in progress began here.
    pub awake_since_ms: Option<i64>,
    /// When Dawn started.
    pub dawn_ms: Option<i64>,
}

impl SleepNight {
    fn new(profile_id: String, origin_ms: i64) -> SleepNight {
        SleepNight {
            profile_id,
            origin_ms,
            night_ms: None,
            onset_ms: None,
            source: None,
            paused_ms: 0,
            awake_since_ms: None,
            dawn_ms: None,
        }
    }

    /// Moves the night on. `verdict` is the fresh one, if any; `seen` the
    /// hub's presence for the profile and since when; `clock_night_ms` when
    /// the clock alone would start Night. Returns whether anything changed.
    fn step(&mut self, now: i64, verdict: Option<Verdict>, seen: Option<(Seen, i64)>, clock_night_ms: i64, dawn_after_ms: i64, name: &str) -> bool {
        let in_bed = matches!(seen, Some((Seen::In, _)));
        let out = matches!(seen, Some((Seen::Out, _)));
        let asleep = verdict.filter(|v| v.state == SleepState::Asleep && in_bed);
        let awake = verdict.is_some_and(|v| v.state == SleepState::Awake);
        if self.night_ms.is_none() {
            let start = if let Some(v) = asleep {
                let onset = v.since_ms.filter(|&s| s <= now).map_or(now, |s| s.max(now - ONSET_BACK_MS));
                Some((Source::Sleep, onset))
            } else if awake {
                None
            } else {
                match seen {
                    Some((Seen::In, since)) if now - since >= IN_BED_FALLBACK_MS => Some((Source::InBed, now)),
                    Some((Seen::In | Seen::Out, _)) => None,
                    Some((Seen::Unknown, _)) | None => (now >= clock_night_ms).then_some((Source::Clock, clock_night_ms)),
                }
            };
            let Some((source, onset)) = start else { return false };
            self.night_ms = Some(now);
            self.onset_ms = Some(onset);
            self.source = Some(source);
            let why = match source {
                Source::Sleep => "sleep detected",
                Source::InBed => "45 minutes in bed, no verdict",
                Source::Clock => "no verdict and no presence, by the clock",
            };
            eprintln!("bedussi-hub: follow sleep: {name:?}: Night starts ({why})");
            return true;
        }
        if self.dawn_ms.is_some() {
            return false;
        }
        let mut changed = false;
        if awake || out {
            if self.awake_since_ms.is_none() {
                self.awake_since_ms = Some(now);
                changed = true;
            }
        } else if let Some(since) = self.awake_since_ms.take() {
            // Asleep again, or silence: the wake is over.
            if now - since >= WAKE_PAUSE_MS {
                self.paused_ms = (self.paused_ms + now - since).min(PAUSE_CAP_MS);
            }
            changed = true;
        }
        let open = self.awake_since_ms.map_or(0, |s| now - s);
        let paused = (self.paused_ms + if open >= WAKE_PAUSE_MS { open } else { 0 }).min(PAUSE_CAP_MS);
        if now >= self.onset_ms.unwrap_or(now) + dawn_after_ms + paused {
            self.dawn_ms = Some(now);
            eprintln!("bedussi-hub: follow sleep: {name:?}: Dawn starts (held back {} min by wakes)", paused / MINUTE_MS);
            changed = true;
        }
        changed
    }
}

/// The phase follow sleep has `p` in for the night counted from `origin`;
/// `None` when the profile does not follow sleep (the clock decides).
#[must_use]
pub fn phase(nights: &[SleepNight], p: &Profile, origin: i64) -> Option<Phase> {
    if !p.night.follow_sleep {
        return None;
    }
    let night = nights.iter().find(|n| n.profile_id == p.id && (n.origin_ms - origin).abs() < SAME_NIGHT_MS);
    Some(match night {
        Some(n) if n.dawn_ms.is_some() => Phase::Dawn,
        Some(n) if n.night_ms.is_some() => Phase::Night,
        _ => Phase::Bedtime,
    })
}

/// What the scheduler keeps in memory for follow sleep: gone at a restart,
/// which then reads as silence and a fresh time in bed.
#[derive(Debug, Default)]
pub struct Inputs {
    verdicts: [Option<Verdict>; 2],
    /// Profile id → what presence says and since when.
    seen: HashMap<String, (Seen, i64)>,
}

impl Scheduler {
    /// A detector's verdict for `side`, applying to `at_ms`. Kept whether or
    /// not any profile follows sleep; a change of state is logged. Returns
    /// whether the state changed.
    pub fn sleep_verdict(&mut self, side: Side, state: SleepState, since_ms: Option<i64>, at_ms: i64, now: i64) -> bool {
        let slot = &mut self.follow.verdicts[side_index(side)];
        let was = slot.filter(|v| now - v.at_ms <= VERDICT_MAX_AGE_MS).map(|v| v.state);
        *slot = Some(Verdict { state, since_ms, at_ms: at_ms.min(now) });
        if was != Some(state) {
            eprintln!("bedussi-hub: follow sleep: {side:?}: verdict {state:?}");
        }
        was != Some(state)
    }

    /// The fresh verdicts, left then right, for the state.
    #[must_use]
    pub fn sleep_verdicts(&self, now: i64) -> [Option<Verdict>; 2] {
        self.follow.verdicts.map(|v| v.filter(|v| now - v.at_ms <= VERDICT_MAX_AGE_MS))
    }

    /// What presence says for each profile's zone, from the presence
    /// thread every 10 s.
    pub fn sleep_seen(&mut self, seen: &[(String, Seen)], now: i64) {
        self.follow.seen.retain(|id, _| seen.iter().any(|(i, _)| i == id));
        for (id, s) in seen {
            match self.follow.seen.get(id) {
                Some((was, _)) if was == s => {}
                _ => {
                    self.follow.seen.insert(id.clone(), (*s, now));
                }
            }
        }
    }

    /// Moves every following profile's night on. Returns whether anything
    /// to store changed.
    pub(super) fn run_follow_sleep(&mut self, now: i64, tz: &TimeZone) -> bool {
        let before = self.stored.follow_sleep.len();
        self.stored.follow_sleep.retain(|n| now - n.origin_ms < KEEP_MS);
        let mut changed = self.stored.follow_sleep.len() != before;
        let verdicts = self.sleep_verdicts(now);
        for p in self.stored.profiles.iter().filter(|p| p.night.follow_sleep && p.is_running()) {
            let early = night_start::early_for(&self.stored.night_start, p);
            let Some((origin, _)) = p.night_at(now, tz, early) else { continue };
            // One sleeper may lie on either of the profile's sides.
            let mine = p.zone.sides().iter().filter_map(|&s| verdicts[side_index(s)]);
            let verdict = mine.clone().find(|v| v.state == SleepState::Asleep).or_else(|| mine.clone().next());
            let seen = self.follow.seen.get(&p.id).copied();
            let nights = &mut self.stored.follow_sleep;
            let i = match nights.iter().position(|n| n.profile_id == p.id) {
                Some(i) if (nights[i].origin_ms - origin).abs() < SAME_NIGHT_MS => {
                    changed |= nights[i].origin_ms != origin;
                    nights[i].origin_ms = origin;
                    i
                }
                Some(i) => {
                    nights[i] = SleepNight::new(p.id.clone(), origin);
                    changed = true;
                    i
                }
                None => {
                    nights.push(SleepNight::new(p.id.clone(), origin));
                    changed = true;
                    nights.len() - 1
                }
            };
            let clock_night = origin + i64::from(p.night.night_after_minutes) * MINUTE_MS;
            let dawn_after = i64::from(p.night.dawn_after_minutes) * MINUTE_MS;
            changed |= nights[i].step(now, verdict, seen, clock_night, dawn_after, &p.name);
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{alex, at, scheduler};
    use super::*;
    use crate::schedule::Effect;

    const LIMITS: (i32, i32) = (-100, 100);

    /// Alex (left, bedtime 22:00 with a 30-minute lead-in, levels 0 / -20 /
    /// 0, Night after 60 min, Dawn 240 min later) following sleep. Monday 21:00.
    fn following() -> (Scheduler, i64) {
        let start = at(1, 21, 0);
        let mut s = scheduler(start);
        let mut p = alex("left");
        p.night.follow_sleep = true;
        s.save_profile(p, LIMITS).unwrap();
        (s, start)
    }

    fn seen(s: &mut Scheduler, what: Seen, now: i64) {
        s.sleep_seen(&[("A1".to_owned(), what)], now);
    }

    /// Ticks every 30 s from `from` to `to`, repeating `verdict` (as the
    /// detector does) when given. Returns the levels sent.
    fn run(s: &mut Scheduler, from: i64, to: i64, verdict: Option<SleepState>) -> Vec<(i64, Option<i32>)> {
        let mut out = Vec::new();
        let mut t = from;
        while t <= to {
            if let Some(v) = verdict {
                s.sleep_verdict(Side::Left, v, None, t, t);
            }
            for Effect { level, .. } in s.tick(t, LIMITS).0 {
                out.push((t, level));
            }
            t += 30_000;
        }
        out
    }

    fn night(s: &Scheduler) -> SleepNight {
        s.view().follow_sleep[0].clone()
    }

    #[test]
    fn off_runs_by_the_clock() {
        let start = at(1, 21, 0);
        let mut s = scheduler(start);
        s.save_profile(alex("left"), LIMITS).unwrap();
        seen(&mut s, Seen::In, start);
        let sent = run(&mut s, start, at(1, 23, 0), Some(SleepState::Awake));
        assert!(sent.contains(&(at(1, 23, 0), Some(-20))), "{sent:?}");
        assert!(s.view().follow_sleep.is_empty());
    }

    #[test]
    fn night_starts_at_sleep_and_dawn_after_the_onset() {
        let (mut s, start) = following();
        seen(&mut s, Seen::In, at(1, 22, 10));
        // Awake past the clock's Night (23:00): Bedtime holds.
        let sent = run(&mut s, start, at(1, 23, 40), Some(SleepState::Awake));
        assert!(sent.iter().all(|&(_, l)| l == Some(0)), "{sent:?}");
        // Asleep at 23:41, by a detector that needed 15 still minutes.
        let t = at(1, 23, 41);
        s.sleep_verdict(Side::Left, SleepState::Asleep, Some(t - 15 * MINUTE_MS), t, t);
        assert_eq!(s.tick(t, LIMITS).0.first().and_then(|e| e.level), Some(-20));
        let n = night(&s);
        assert_eq!((n.night_ms, n.onset_ms, n.source), (Some(t), Some(t - 15 * MINUTE_MS), Some(Source::Sleep)));
        // Dawn 240 minutes after the onset.
        let sent = run(&mut s, t + 30_000, at(2, 4, 0), Some(SleepState::Asleep));
        assert_eq!(sent, vec![(at(2, 3, 26), Some(0))]);
    }

    #[test]
    fn asleep_counts_only_in_bed_and_only_fresh() {
        let (mut s, start) = following();
        seen(&mut s, Seen::Out, start);
        run(&mut s, start, at(1, 23, 0), Some(SleepState::Asleep));
        assert_eq!(night(&s).night_ms, None);
        // In bed now, but the last verdict is 6 minutes old: silence.
        seen(&mut s, Seen::In, at(1, 23, 0));
        s.tick(at(1, 23, 6), LIMITS);
        assert_eq!(night(&s).night_ms, None);
    }

    #[test]
    fn silence_starts_night_after_45_minutes_in_bed() {
        let (mut s, start) = following();
        seen(&mut s, Seen::Out, start);
        run(&mut s, start, at(1, 23, 0), None);
        seen(&mut s, Seen::In, at(1, 23, 0));
        let sent = run(&mut s, at(1, 23, 0), at(2, 0, 0), None);
        assert_eq!(sent, vec![(at(1, 23, 45), Some(-20))]);
        assert_eq!(night(&s).source, Some(Source::InBed));
    }

    #[test]
    fn silence_without_presence_runs_the_clock() {
        let (mut s, start) = following();
        seen(&mut s, Seen::Unknown, start);
        let sent = run(&mut s, start, at(2, 3, 0), None);
        // Night at 23:00 and Dawn at 03:00, the clock's own times.
        assert_eq!(sent[1..], [(at(1, 23, 0), Some(-20)), (at(2, 3, 0), Some(0))], "{sent:?}");
        assert_eq!(night(&s).source, Some(Source::Clock));
    }

    #[test]
    fn a_long_wake_holds_dawn_back_and_a_short_one_does_not() {
        let (mut s, start) = following();
        seen(&mut s, Seen::In, start);
        let t = at(1, 23, 0);
        run(&mut s, start, t, Some(SleepState::Asleep));
        let onset = night(&s).onset_ms.unwrap();
        // 5 minutes awake: ignored. 20 minutes out of bed: Dawn 20 minutes later.
        run(&mut s, t, t + 5 * MINUTE_MS - 30_000, Some(SleepState::Awake));
        let t = at(2, 0, 0);
        assert!(run(&mut s, at(1, 23, 5), t, Some(SleepState::Asleep)).is_empty());
        assert_eq!(night(&s).paused_ms, 0);
        seen(&mut s, Seen::Out, t);
        assert!(run(&mut s, t, t + 20 * MINUTE_MS - 30_000, None).is_empty(), "a wake changes no level");
        seen(&mut s, Seen::In, t + 20 * MINUTE_MS);
        let sent = run(&mut s, t + 20 * MINUTE_MS, at(2, 6, 0), Some(SleepState::Asleep));
        assert_eq!(night(&s).paused_ms, 20 * MINUTE_MS);
        assert_eq!(sent, vec![(onset + 260 * MINUTE_MS, Some(0))]);
    }

    #[test]
    fn wakes_hold_dawn_back_by_an_hour_at_most() {
        let (mut s, start) = following();
        seen(&mut s, Seen::In, start);
        run(&mut s, start, at(1, 23, 0), Some(SleepState::Asleep));
        let onset = night(&s).onset_ms.unwrap();
        let sent = run(&mut s, at(1, 23, 0) + 30_000, at(2, 6, 0), Some(SleepState::Awake));
        assert_eq!(sent, vec![(onset + 300 * MINUTE_MS, Some(0))]);
    }

    #[test]
    fn the_night_survives_a_restart_and_never_goes_back() {
        let (mut s, start) = following();
        seen(&mut s, Seen::In, start);
        run(&mut s, start, at(1, 23, 0), Some(SleepState::Asleep));
        // A restart: the stored plan, no verdicts, presence not yet known.
        let stored = serde_json::to_string(&s.stored).unwrap();
        let mut s = Scheduler::new(serde_json::from_str(&stored).unwrap(), at(1, 23, 1));
        let sent = run(&mut s, at(1, 23, 1), at(1, 23, 30), Some(SleepState::Awake));
        assert_eq!(sent, vec![(at(1, 23, 1), Some(-20))], "Night is applied again, never Bedtime");
    }

    #[test]
    fn a_verdict_is_shown_while_fresh() {
        let (mut s, start) = following();
        assert!(s.sleep_verdict(Side::Right, SleepState::Awake, None, start, start));
        assert!(!s.sleep_verdict(Side::Right, SleepState::Awake, None, start + 30_000, start + 30_000));
        assert_eq!(s.sleep_verdicts(start + 60_000)[1].map(|v| v.state), Some(SleepState::Awake));
        assert_eq!(s.sleep_verdicts(start + 6 * MINUTE_MS), [None, None]);
    }
}
