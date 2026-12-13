//! Night start (`docs/NIGHT-START.md`): notices when a sleeper goes to bed
//! for the night before the scheduled bedtime. In `shadow` mode (the
//! default) it only logs when the night would have started; in `on` mode
//! the night starts then: Bedtime's level now, the Base to its bedtime
//! preset, and Night and Dawn counted from the real start.
//!
//! Within 3 hours before a running profile's bedtime, the night would start:
//! - at once, when the bed was turned on by hand on the profile's side in
//!   that window and the side is in bed (`TurnedOn`);
//! - after 10 minutes in bed otherwise (`InBed`).
//!
//! Out of bed for more than 30 minutes before bedtime cancels it. When
//! presence is unknown nothing starts or cancels: the clock runs the night.
//! At bedtime each watched night is summed up in one `Night` event.
//! The watch is kept in memory only; a restart starts it again. An early
//! start the schedule acted on is stored, so a restart keeps the night.

use std::collections::HashMap;

use jiff::tz::TimeZone;
use presence::detect::State;
use serde::{Deserialize, Serialize};

use super::presets::{self, BaseMove};
use super::{MINUTE_MS, Profile, Scheduler, side_index};
use crate::control::Zone;
use crate::occupancy;

/// How long before bedtime an early start may happen.
pub const WINDOW_MS: i64 = 180 * MINUTE_MS;
/// In bed this long, without a manual turn-on, starts the night.
pub const IN_BED_MS: i64 = 10 * MINUTE_MS;
/// Out of bed longer than this before bedtime cancels an early start.
pub const BACK_OUT_MS: i64 = 30 * MINUTE_MS;

/// Whether a start acts on the bed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Log only.
    #[default]
    Shadow,
    /// The night starts early.
    On,
}

/// A night the schedule started early (`on` mode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EarlyStart {
    pub profile_id: String,
    /// The scheduled bedtime it replaced (Unix ms).
    pub bedtime_ms: i64,
    /// When the night started (Unix ms).
    pub start_ms: i64,
    pub reason: Reason,
}

/// What `schedule.json` keeps, and the API shows as `nightStart`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Stored {
    pub mode: Mode,
    pub early_starts: Vec<EarlyStart>,
}

/// `p`'s early start, if its night was started early.
#[must_use]
pub fn early_for<'a>(stored: &'a Stored, p: &Profile) -> Option<&'a EarlyStart> {
    stored.early_starts.iter().find(|e| e.profile_id == p.id)
}

/// Early starts are dropped this long after their bedtime: the night is
/// over by then (an alarm ends it within 16 h, the fallback within 24 h).
const KEEP_MS: i64 = 24 * 60 * MINUTE_MS;

impl Scheduler {
    pub(super) fn early(&self, p: &Profile) -> Option<&EarlyStart> {
        early_for(&self.stored.night_start, p)
    }

    /// Switches night start between shadow and on. Back to shadow ends any
    /// early start as a cancel does: the side stays as it is until the
    /// clock's night.
    pub fn set_night_start(&mut self, mode: Mode) -> Result<(), String> {
        self.stored.night_start.mode = mode;
        if mode == Mode::Shadow {
            for e in std::mem::take(&mut self.stored.night_start.early_starts) {
                self.applied.remove(&e.profile_id);
            }
        }
        self.save()
    }

    /// Acts on the watcher's events in `on` mode. A start begins the night
    /// now (the next tick applies Bedtime's level) and moves the Base; a
    /// cancel hands the night back to the clock and leaves the side as it
    /// is. A second start for a night already started (the watch restarts
    /// with the hub) keeps the first. Returns whether anything changed.
    pub fn night_start_events(&mut self, events: &[Event]) -> bool {
        if self.stored.night_start.mode != Mode::On {
            return false;
        }
        let mut changed = false;
        for e in events {
            let early = &mut self.stored.night_start.early_starts;
            match e.kind {
                Kind::Start => {
                    if early.iter().any(|x| x.profile_id == e.profile_id && x.bedtime_ms == e.bedtime_ms) {
                        continue;
                    }
                    early.retain(|x| x.profile_id != e.profile_id);
                    early.push(EarlyStart {
                        profile_id: e.profile_id.clone(),
                        bedtime_ms: e.bedtime_ms,
                        start_ms: e.at_ms,
                        reason: e.reason.unwrap_or(Reason::InBed),
                    });
                    self.base_at_early_start(&e.profile_id, e.bedtime_ms);
                    self.bedtime_sound_begins(&e.profile_id, e.bedtime_ms, e.at_ms, e.at_ms);
                    changed = true;
                }
                Kind::Cancel => {
                    let before = early.len();
                    early.retain(|x| x.profile_id != e.profile_id);
                    if early.len() != before {
                        // Forget the level the night applied, so the clock
                        // doesn't switch the side off: it holds until the
                        // clock's night.
                        self.applied.remove(&e.profile_id);
                        changed = true;
                    }
                }
                Kind::Night => {}
            }
        }
        if changed && let Err(e) = self.save() {
            eprintln!("bedussi-hub: {e}");
        }
        changed
    }

    /// The Base moves to the profile's bedtime preset, as it would at
    /// bedtime.
    fn base_at_early_start(&mut self, profile_id: &str, bedtime: i64) {
        let Some(p) = self.stored.profiles.iter().find(|p| p.id == profile_id) else { return };
        if self.wakes.bedtime_cancelled(p, bedtime) {
            return;
        }
        let Some(tz) = &self.tz else { return };
        let Some(preset_id) = p.routine_for(bedtime, tz).and_then(|r| r.base_preset_id.as_deref()) else { return };
        let Some(preset) = self.preset(preset_id) else {
            eprintln!("bedussi-hub: early start of {:?}: its Base preset is gone", p.name);
            return;
        };
        let reason = presets::Reason::Bedtime { profile: p.name.clone(), preset: preset.name.clone() };
        self.base_move = Some(BaseMove { profile_id: p.id.clone(), head: preset.head, feet: preset.feet, reason });
    }

    /// Drops early starts of nights long over. Returns whether any went.
    pub(super) fn prune_early_starts(&mut self, now: i64) -> bool {
        let early = &mut self.stored.night_start.early_starts;
        let before = early.len();
        early.retain(|e| now - e.bedtime_ms < KEEP_MS);
        early.len() != before
    }
}

/// What presence says for a profile's zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    In,
    Out,
    Unknown,
}

/// Presence for `zone`, from the hub's live presence: the open session's
/// in-bed state (debounced), else out, unless the side has no reading. A
/// `both` zone is one sleeper across the bed.
#[must_use]
pub fn seen(view: &occupancy::View, zone: Zone) -> Seen {
    let (live, unknown) = match zone {
        Zone::Left => (view.sessions.left, view.left.state == State::Unknown),
        Zone::Right => (view.sessions.right, view.right.state == State::Unknown),
        Zone::Both => (
            view.sessions.bed,
            view.left.state == State::Unknown && view.right.state == State::Unknown,
        ),
    };
    match live {
        Some(l) if l.in_bed_now => Seen::In,
        _ if unknown => Seen::Unknown,
        _ => Seen::Out,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    TurnedOn,
    InBed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// The night would start now.
    Start,
    /// Out of bed too long before bedtime: back to waiting.
    Cancel,
    /// Bedtime came: how this night would have started.
    Night,
}

/// One line of `night-start.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub kind: Kind,
    pub profile_id: String,
    pub profile: String,
    pub bedtime_ms: i64,
    pub at_ms: i64,
    /// `Night`: when the night would have started early, null for the
    /// clock. Otherwise absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub early_start_ms: Option<Option<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
}

impl Event {
    /// A line for the hub's log.
    #[must_use]
    pub fn describe(&self, tz: &TimeZone) -> String {
        let hm = |ms: i64| {
            jiff::Timestamp::from_millisecond(ms)
                .map(|t| t.to_zoned(tz.clone()).strftime("%H:%M").to_string())
                .unwrap_or_default()
        };
        let why = match self.reason {
            Some(Reason::TurnedOn) => ", turned on and in bed",
            Some(Reason::InBed) => ", in bed 10 min",
            None => "",
        };
        let name = self.profile.trim();
        match self.kind {
            Kind::Start => format!("{name}: night starts at {} (bedtime {}){why}", hm(self.at_ms), hm(self.bedtime_ms)),
            Kind::Cancel => format!("{name}: early start cancelled at {}, out of bed", hm(self.at_ms)),
            Kind::Night => match self.early_start_ms.flatten() {
                Some(s) => format!("{name}: bedtime {}; night started at {}{why}", hm(self.bedtime_ms), hm(s)),
                None => format!("{name}: bedtime {}; night by the clock", hm(self.bedtime_ms)),
            },
        }
    }
}

#[derive(Debug, Clone)]
struct Track {
    bedtime: i64,
    in_since: Option<i64>,
    out_since: Option<i64>,
    started: Option<(i64, Reason)>,
}

#[derive(Debug, Default)]
pub struct Watcher {
    tracks: HashMap<String, Track>,
}

/// The first bedtime of `p` after `now`.
fn next_bedtime(p: &Profile, now: i64, tz: &TimeZone) -> Option<i64> {
    p.next_bedtime(now, tz)
}

impl Watcher {
    /// Moves the watch to `now`. `seen` gives presence for a zone;
    /// `manual_on` is the last manual turn-on per side (left, right).
    pub fn step(
        &mut self,
        now: i64,
        tz: &TimeZone,
        profiles: &[Profile],
        seen: impl Fn(Zone) -> Seen,
        manual_on: [Option<i64>; 2],
    ) -> Vec<Event> {
        let mut out = Vec::new();
        let event = |p: &Profile, kind, bedtime_ms, at_ms, reason| Event {
            kind,
            profile_id: p.id.clone(),
            profile: p.name.clone(),
            bedtime_ms,
            at_ms,
            early_start_ms: None,
            reason,
        };
        let watched: Vec<&Profile> = profiles
            .iter()
            .filter(|p| p.is_running() && p.nap_ends_at.is_none())
            .collect();
        // Nights whose bedtime has come, and profiles no longer watched.
        let mut done = Vec::new();
        for (id, t) in &self.tracks {
            match watched.iter().find(|p| &p.id == id) {
                Some(p) if t.bedtime <= now => {
                    let mut e = event(p, Kind::Night, t.bedtime, now, t.started.map(|s| s.1));
                    e.early_start_ms = Some(t.started.map(|s| s.0));
                    out.push(e);
                    done.push(id.clone());
                }
                Some(p) if next_bedtime(p, now, tz) == Some(t.bedtime) => {}
                _ => done.push(id.clone()),
            }
        }
        for id in done {
            self.tracks.remove(&id);
        }
        for p in watched {
            let Some(bedtime) = next_bedtime(p, now, tz) else { continue };
            if now < bedtime - WINDOW_MS {
                continue;
            }
            let t = self.tracks.entry(p.id.clone()).or_insert(Track {
                bedtime,
                in_since: None,
                out_since: None,
                started: None,
            });
            match seen(p.zone) {
                Seen::In => {
                    t.in_since.get_or_insert(now);
                    t.out_since = None;
                }
                Seen::Out => {
                    t.out_since.get_or_insert(now);
                    t.in_since = None;
                }
                Seen::Unknown => {
                    t.in_since = None;
                    t.out_since = None;
                }
            }
            match t.started {
                None => {
                    let turned_on = p
                        .zone
                        .sides()
                        .iter()
                        .filter_map(|&s| manual_on[side_index(s)])
                        .any(|m| m >= bedtime - WINDOW_MS && m <= now);
                    let reason = match t.in_since {
                        Some(_) if turned_on => Some(Reason::TurnedOn),
                        Some(since) if now - since >= IN_BED_MS => Some(Reason::InBed),
                        _ => None,
                    };
                    if let Some(r) = reason {
                        t.started = Some((now, r));
                        out.push(event(p, Kind::Start, bedtime, now, Some(r)));
                    }
                }
                Some(_) => {
                    if t.out_since.is_some_and(|o| now - o > BACK_OUT_MS) {
                        t.started = None;
                        out.push(event(p, Kind::Cancel, bedtime, now, None));
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{alex, at};
    use super::*;

    fn tz() -> TimeZone {
        jiff::tz::db().get("America/Los_Angeles").unwrap()
    }

    /// Steps every 10 s from `from` to `to` with presence from `seen_at`.
    fn run(
        w: &mut Watcher,
        p: &Profile,
        from: i64,
        to: i64,
        seen_at: impl Fn(i64) -> Seen,
        manual_on: Option<i64>,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut t = from;
        while t <= to {
            let m = manual_on.filter(|&m| m <= t);
            events.extend(w.step(t, &tz(), std::slice::from_ref(p), |_| seen_at(t), [m, None]));
            t += 10_000;
        }
        events
    }

    fn kinds(events: &[Event]) -> Vec<(Kind, i64)> {
        events.iter().map(|e| (e.kind, e.at_ms)).collect()
    }

    // Alex's bedtime is 22:00 on the left. 2026-12-07 is a Monday.

    #[test]
    fn turned_on_then_in_bed_starts_at_once() {
        let p = alex("left");
        let mut w = Watcher::default();
        let in_bed = at(7, 21, 0);
        let events = run(&mut w, &p, at(7, 20, 30), at(7, 22, 0), |t| if t >= in_bed { Seen::In } else { Seen::Out }, Some(at(7, 20, 45)));
        assert_eq!(kinds(&events), [(Kind::Start, in_bed), (Kind::Night, at(7, 22, 0))]);
        assert_eq!(events[0].reason, Some(Reason::TurnedOn));
        assert_eq!(events[1].early_start_ms, Some(Some(in_bed)));
    }

    #[test]
    fn in_bed_alone_starts_after_ten_minutes() {
        let p = alex("left");
        let mut w = Watcher::default();
        let in_bed = at(7, 21, 0);
        let events = run(&mut w, &p, at(7, 20, 30), at(7, 21, 30), |t| if t >= in_bed { Seen::In } else { Seen::Out }, None);
        assert_eq!(kinds(&events), [(Kind::Start, at(7, 21, 10))]);
        assert_eq!(events[0].reason, Some(Reason::InBed));
    }

    #[test]
    fn nothing_before_the_window_or_after_a_turn_on_outside_it() {
        let p = alex("left");
        let mut w = Watcher::default();
        // In bed from 18:00, turned on at 18:30: the window opens at 19:00.
        let events = run(&mut w, &p, at(7, 18, 0), at(7, 19, 5), |_| Seen::In, Some(at(7, 18, 30)));
        assert!(events.is_empty(), "{events:?}");
        // Then 10 minutes into the window it starts as in bed.
        let events = run(&mut w, &p, at(7, 19, 5) + 10_000, at(7, 19, 15), |_| Seen::In, Some(at(7, 18, 30)));
        assert_eq!(kinds(&events), [(Kind::Start, at(7, 19, 10))]);
        assert_eq!(events[0].reason, Some(Reason::InBed));
    }

    #[test]
    fn turned_on_but_not_in_bed_waits() {
        let p = alex("left");
        let mut w = Watcher::default();
        let events = run(&mut w, &p, at(7, 20, 0), at(7, 21, 0), |_| Seen::Out, Some(at(7, 20, 0)));
        assert!(events.is_empty(), "{events:?}");
    }

    #[test]
    fn a_short_trip_out_changes_nothing_a_long_one_cancels() {
        let p = alex("left");
        let mut w = Watcher::default();
        let seen = |t: i64| {
            if (at(7, 20, 30)..at(7, 20, 50)).contains(&t) || t >= at(7, 21, 0) && t < at(7, 21, 40) {
                Seen::Out
            } else {
                Seen::In
            }
        };
        let events = run(&mut w, &p, at(7, 20, 0), at(7, 22, 0), seen, Some(at(7, 19, 55)));
        assert_eq!(
            kinds(&events),
            [
                (Kind::Start, at(7, 20, 0)),
                (Kind::Cancel, at(7, 21, 30) + 10_000),
                (Kind::Start, at(7, 21, 40)),
                (Kind::Night, at(7, 22, 0)),
            ]
        );
    }

    #[test]
    fn unknown_presence_leaves_it_to_the_clock() {
        let p = alex("left");
        let mut w = Watcher::default();
        let events = run(&mut w, &p, at(7, 20, 0), at(7, 22, 0), |_| Seen::Unknown, Some(at(7, 20, 0)));
        assert_eq!(kinds(&events), [(Kind::Night, at(7, 22, 0))]);
        assert_eq!(events[0].early_start_ms, Some(None));
    }

    #[test]
    fn paused_and_napping_profiles_are_not_watched() {
        let mut p = alex("left");
        p.is_paused = true;
        let mut w = Watcher::default();
        assert!(run(&mut w, &p, at(7, 21, 0), at(7, 22, 0), |_| Seen::In, Some(at(7, 21, 0))).is_empty());
        let mut p = alex("left");
        p.nap_ends_at = Some(1e15);
        assert!(run(&mut w, &p, at(7, 21, 0), at(7, 22, 0), |_| Seen::In, None).is_empty());
    }

    // `on` mode: the schedule acts on the events.

    use super::super::Effect;
    use super::super::tests::{LIMITS, scheduler};
    use frank_proto::Side;

    fn start(p: &Profile, at_ms: i64) -> Event {
        Event {
            kind: Kind::Start,
            profile_id: p.id.clone(),
            profile: p.name.clone(),
            bedtime_ms: at(7, 22, 0),
            at_ms,
            early_start_ms: None,
            reason: Some(Reason::TurnedOn),
        }
    }

    fn cancel(p: &Profile, at_ms: i64) -> Event {
        Event { kind: Kind::Cancel, reason: None, ..start(p, at_ms) }
    }

    /// Ticks every minute from `from` to `to`, handing `events` (time,
    /// event) to the schedule as the presence thread would. Returns (time,
    /// level) of every effect on the left.
    fn levels(s: &mut Scheduler, from: i64, to: i64, events: &[(i64, Event)]) -> Vec<(i64, Option<i32>)> {
        let mut out = Vec::new();
        let mut t = from;
        while t <= to {
            let due: Vec<Event> = events.iter().filter(|(at, _)| *at == t).map(|(_, e)| e.clone()).collect();
            s.night_start_events(&due);
            for Effect { side, level, .. } in s.tick(t, LIMITS).0 {
                if side == Side::Left {
                    out.push((t, level));
                }
            }
            t += MINUTE_MS;
        }
        out
    }

    fn on_scheduler(now: i64) -> (Scheduler, Profile) {
        let mut s = scheduler(now);
        let p = alex("left");
        s.save_profile(p.clone(), LIMITS).unwrap();
        s.set_night_start(Mode::On).unwrap();
        (s, p)
    }

    #[test]
    fn manual_off_cancels_a_queued_early_move_and_the_clock_bedtime() {
        let (mut s, mut p) = on_scheduler(at(7, 20, 0));
        p.routines.as_mut().unwrap()[0].base_preset_id = Some(s.view().presets[1].id.clone());
        s.save_profile(p.clone(), LIMITS).unwrap();
        s.night_start_events(&[start(&p, at(7, 21, 0))]);
        assert!(s.base_move.is_some());
        s.turned_off(Zone::Left, at(7, 21, 0) + 100);
        assert!(s.take_base_move().is_none());
        assert!(s.tick(at(7, 21, 1), LIMITS).0.is_empty());
        assert!(s.tick(at(7, 22, 0), LIMITS).0.is_empty());
        assert!(s.take_base_move().is_none());
    }

    #[test]
    fn on_mode_starts_the_night_early_and_counts_phases_from_it() {
        let (mut s, p) = on_scheduler(at(7, 20, 0));
        let got = levels(&mut s, at(7, 20, 0), at(8, 2, 30), &[(at(7, 21, 0), start(&p, at(7, 21, 0)))]);
        // Bedtime at 21:00 instead of the 21:30 lead-in, Night 60 min after
        // the start (not after 22:00), Dawn 240 min after that.
        assert_eq!(got, [(at(7, 21, 0), Some(0)), (at(7, 22, 0), Some(-20)), (at(8, 2, 0), Some(0))]);
        assert_eq!(s.view().night_start.early_starts[0].start_ms, at(7, 21, 0));
    }

    #[test]
    fn shadow_mode_changes_nothing() {
        let mut s = scheduler(at(7, 20, 0));
        let p = alex("left");
        s.save_profile(p.clone(), LIMITS).unwrap();
        let got = levels(&mut s, at(7, 20, 0), at(7, 23, 0), &[(at(7, 21, 0), start(&p, at(7, 21, 0)))]);
        assert_eq!(got, [(at(7, 21, 30), Some(0)), (at(7, 23, 0), Some(-20))]);
        assert!(s.view().night_start.early_starts.is_empty());
    }

    #[test]
    fn a_cancel_leaves_the_side_as_it_is_until_the_clock() {
        let (mut s, p) = on_scheduler(at(7, 19, 30));
        let events = [(at(7, 20, 0), start(&p, at(7, 20, 0))), (at(7, 20, 45), cancel(&p, at(7, 20, 45)))];
        let got = levels(&mut s, at(7, 19, 30), at(7, 21, 30), &events);
        // On at 20:00; no switch-off at the cancel; the clock's lead-in at
        // 21:30 applies Bedtime again.
        assert_eq!(got, [(at(7, 20, 0), Some(0)), (at(7, 21, 30), Some(0))]);
    }

    #[test]
    fn a_second_start_keeps_the_first_and_a_restart_keeps_it() {
        let (mut s, p) = on_scheduler(at(7, 20, 0));
        assert!(s.night_start_events(&[start(&p, at(7, 20, 30))]));
        assert!(!s.night_start_events(&[start(&p, at(7, 20, 50))]));
        // What schedule.json holds brings the early start back.
        let stored: super::super::Stored = serde_json::from_slice(&serde_json::to_vec(&s.stored).unwrap()).unwrap();
        let mut again = Scheduler::new(stored, at(7, 21, 0));
        again.set_time_zone("America/Los_Angeles").unwrap();
        let got = levels(&mut again, at(7, 21, 0), at(7, 21, 30), &[]);
        // Night 60 min after 20:30.
        assert_eq!(got, [(at(7, 21, 0), Some(0)), (at(7, 21, 30), Some(-20))]);
    }

    #[test]
    fn back_to_shadow_hands_the_night_to_the_clock() {
        let (mut s, p) = on_scheduler(at(7, 20, 0));
        let mut got = levels(&mut s, at(7, 20, 0), at(7, 20, 10), &[(at(7, 20, 0), start(&p, at(7, 20, 0)))]);
        s.set_night_start(Mode::Shadow).unwrap();
        got.extend(levels(&mut s, at(7, 20, 11), at(7, 21, 30), &[]));
        assert_eq!(got, [(at(7, 20, 0), Some(0)), (at(7, 21, 30), Some(0))]);
    }

    #[test]
    fn old_early_starts_are_dropped() {
        let (mut s, p) = on_scheduler(at(7, 20, 0));
        s.night_start_events(&[start(&p, at(7, 21, 0))]);
        s.tick(at(8, 21, 59), LIMITS);
        assert_eq!(s.view().night_start.early_starts.len(), 1);
        s.tick(at(8, 22, 0), LIMITS);
        assert!(s.view().night_start.early_starts.is_empty());
    }

    #[test]
    fn the_other_sides_turn_on_does_not_count() {
        let p = alex("right");
        let mut w = Watcher::default();
        // `run` puts the turn-on on the left.
        let events = run(&mut w, &p, at(7, 21, 0), at(7, 21, 5), |_| Seen::In, Some(at(7, 21, 0)));
        assert!(events.is_empty(), "{events:?}");
    }
}
