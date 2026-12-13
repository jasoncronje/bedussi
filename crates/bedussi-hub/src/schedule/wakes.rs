//! A skip belongs to a particular alarm and scheduled instant on one side.
//! The scheduled bedtime identifies the night, even when it starts early.

use std::collections::BTreeMap;

use super::{Alarm, BUZZ_SECONDS, Buzz, MINUTE_MS, Profile, RING_MS, Ring, Scheduler, Stored, night_start, side_index};
use crate::control::Zone;
use frank_proto::Side;
use jiff::ToSpan;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Progress {
    /// The original fire time survives dismissal and snoozing. A restart
    /// restores active rings separately and never starts the original again.
    handled: Vec<Occurrence>,
    /// A controller vibration can outlast the request that cancelled it.
    clear_until_ms: Option<i64>,
    pub(super) sides: [SideProgress; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Occurrence {
    profile_id: String,
    alarm_id: String,
    fire: i64,
    once: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct SideProgress {
    off_night: Option<(String, i64)>,
    skipped: BTreeMap<String, i64>,
    pub(super) warmed: BTreeMap<String, i64>,
}

impl Profile {
    fn scheduled_night(&self, now: i64, tz: &TimeZone, stored: &Stored) -> Option<(i64, i64)> {
        let (origin, end) = self.night_at(now, tz, stored)?;
        let early = night_start::early_for(&stored.night_start, self);
        let bedtime = early.filter(|e| e.start_ms == origin).map_or(origin, |e| e.bedtime_ms);
        Some((bedtime, end))
    }
}

impl SideProgress {
    pub(super) fn warming(&self, p: &Profile, now: i64, tz: &TimeZone) -> bool {
        p.alarms.iter().any(|alarm| {
            let Some(&fire) = self.warmed.get(&alarm.id) else { return false };
            // A profile edit can reach disk before the runtime checkpoint.
            alarm.warmup_started(now, fire)
                && !self.skips(alarm, fire)
                && alarm.next_fire(fire.saturating_sub(1), tz) == Some(fire)
        })
    }

    pub(super) fn skips(&self, alarm: &Alarm, fire: i64) -> bool {
        self.skipped.get(&alarm.id) == Some(&fire)
    }

    pub(super) fn next_alarm(&self, p: &Profile, now: i64, tz: &TimeZone) -> Option<i64> {
        p.alarms
            .iter()
            .filter_map(|alarm| {
                let fire = alarm.next_fire(now, tz)?;
                if !self.skips(alarm, fire) {
                    return Some(fire);
                }
                // A skipped one-time alarm has no following occurrence.
                if alarm.weekdays.is_empty() {
                    return None;
                }
                alarm.next_fire(fire, tz)
            })
            .min()
    }

    fn holds(&self, profile: &Profile, bedtime: i64) -> bool {
        self.off_night
            .as_ref()
            .is_some_and(|(id, time)| id == &profile.id && *time == bedtime)
    }

    pub(super) fn holds_night(
        &self,
        p: &Profile,
        now: i64,
        tz: &TimeZone,
        stored: &Stored,
    ) -> bool {
        self.off_night.is_some()
            && p.scheduled_night(now, tz, stored)
                .is_some_and(|(bedtime, _)| self.holds(p, bedtime))
    }
}

impl Progress {
    pub(super) fn side(&self, side: Side) -> &SideProgress {
        &self.sides[side_index(side)]
    }

    pub(super) fn bedtime_cancelled(&self, p: &Profile, bedtime: i64) -> bool {
        p.zone.sides().iter().any(|&side| self.side(side).holds(p, bedtime))
    }

    pub(super) fn begin(&mut self, profile: &Profile, alarm: &Alarm, fire: i64) -> bool {
        let wake = Occurrence {
            profile_id: profile.id.clone(),
            alarm_id: alarm.id.clone(),
            fire,
            once: alarm.weekdays.is_empty(),
        };
        if self.handled.contains(&wake) {
            return false;
        }
        self.handled.push(wake);
        true
    }

    /// A crash can fall between recording a wake and disabling the
    /// one-time alarm in schedule.json. Finish the interrupted write.
    pub(super) fn finish_consumed(&self, stored: &mut Stored, tz: &TimeZone) -> bool {
        let mut changed = false;
        for wake in self.handled.iter().filter(|w| w.once) {
            let Some(pi) = stored.profiles.iter().position(|p| p.id == wake.profile_id) else {
                continue;
            };
            let p = &stored.profiles[pi];
            let Some(ai) = p.alarms.iter().position(|a| a.id == wake.alarm_id) else { continue };
            let alarm = &p.alarms[ai];
            if alarm.weekdays.is_empty() && alarm.next_fire(wake.fire.saturating_sub(1), tz) == Some(wake.fire) {
                stored.consume_once(pi, ai, wake.fire, tz);
                changed = true;
            }
        }
        changed
    }

    pub(super) fn clock_corrected(&mut self, last: i64, by_ms: i64) {
        if let Some(end) = &mut self.clear_until_ms {
            *end += by_ms;
        }
        self.handled.retain(|w| w.fire <= last);
    }

    pub(super) fn prune(&mut self, now: i64, alarms_from: i64) {
        self.handled.retain(|w| w.fire > now - RING_MS);
        self.clear_until_ms = self.clear_until_ms.filter(|&end| end > now);
        for side in &mut self.sides {
            if side
                .off_night
                .as_ref()
                .is_some_and(|(_, time)| *time <= now - 24 * 60 * MINUTE_MS)
            {
                side.off_night = None;
            }
            side.skipped.retain(|_, fire| *fire > now - RING_MS);
            // Night phases run first. Keep the heat until run_alarms handles
            // this tick's entire interval, even if the tick is slightly late.
            side.warmed.retain(|_, fire| *fire > alarms_from);
        }
    }

    /// Invalidate only work that the edit displaced. A one-time alarm
    /// disables itself when it rings, so an unrelated edit keeps its snooze.
    pub(super) fn profile_changed(&mut self, old: &Profile, new: Option<&Profile>, snoozes: &mut Vec<(Ring, Buzz)>) {
        // An explicit re-arm after a consumed one-time wake is a new request.
        self.handled.retain(|wake| {
            if wake.profile_id != old.id {
                return true;
            }
            new.is_some_and(|p| {
                p.alarms
                    .iter()
                    .any(|a| a.id == wake.alarm_id && (!wake.once || !a.is_enabled))
            })
        });
        for &side in old.zone.sides() {
            let current = new.filter(|p| p.is_running() && p.zone.sides().contains(&side));
            let progress = &mut self.sides[side_index(side)];
            if current.is_none() && progress.off_night.as_ref().is_some_and(|(id, _)| id == &old.id) {
                progress.off_night = None;
            }
            for alarm in &old.alarms {
                let replacement = current.and_then(|p| p.alarms.iter().find(|a| a.id == alarm.id));
                if replacement == Some(alarm) {
                    continue;
                }
                progress.warmed.remove(&alarm.id);
                if replacement.is_some_and(|a| {
                    a.is_enabled == alarm.is_enabled && a.time == alarm.time && a.weekdays == alarm.weekdays
                }) {
                    continue;
                }
                progress.skipped.remove(&alarm.id);
                snoozes.retain(|(ring, buzz)| buzz.side != side || ring.alarm != alarm.id);
            }
        }
    }
}

impl Scheduler {
    pub fn skipped_alarms(&self, now: i64) -> Vec<super::SkippedAlarm> {
        let mut skipped = Vec::new();
        let Some(tz) = self.tz.as_ref() else { return skipped };
        for profile in self.stored.profiles.iter().filter(|p| p.is_running()) {
            let sides = profile.zone.sides();
            let first = self.wakes.side(sides[0]);
            if first.skipped.is_empty() {
                continue;
            }
            for alarm in &profile.alarms {
                let Some(&fire) = first.skipped.get(&alarm.id) else { continue };
                if fire <= now || !sides.iter().all(|&side| self.wakes.side(side).skips(alarm, fire))
                    || alarm.next_fire(now, tz) != Some(fire)
                {
                    continue;
                }
                let Some(day) = super::local_date(fire, tz) else { continue };
                let next_week_ms = if alarm.weekdays.is_empty() {
                    None
                } else {
                    day.checked_add(7.days()).ok().and_then(|date| alarm.time.on(date, tz))
                };
                skipped.push(super::SkippedAlarm {
                    profile_id: profile.id.clone(),
                    alarm_id: alarm.id.clone(),
                    fire_ms: fire,
                    weekday: day.weekday().to_sunday_one_offset(),
                    next_week_ms,
                });
            }
        }
        skipped
    }

    /// A level change can follow a successful Off before the next status poll.
    pub fn has_cancelled_wake(&self, side: Side) -> bool {
        let progress = self.wakes.side(side);
        progress.off_night.is_some() || !progress.skipped.is_empty()
    }

    pub fn turned_on(&mut self, zone: Zone, now: i64) {
        for &side in zone.sides() {
            let i = side_index(side);
            self.manual_on[i] = Some(now);
            self.wakes.sides[i].off_night = None;
            self.wakes.sides[i].skipped.clear();
        }
    }

    fn off_progress(&self, side: Side, now: i64) -> SideProgress {
        let mut progress = SideProgress::default();
        let Some(tz) = self.tz.as_ref() else { return progress };
        let Some(p) = self.owner(side).filter(|p| p.is_running()) else {
            return progress;
        };
        let night = p.scheduled_night(now, tz, &self.stored);
        progress.off_night = night.map(|(bedtime, _)| (p.id.clone(), bedtime));

        // Outside a routine, keep the previous half-day rule for alarms
        // already set, but never cancel the next scheduled night.
        let cutoff = now + 12 * 60 * MINUTE_MS;
        let until = night.map_or(cutoff, |(_, end)| end.max(cutoff));
        let lead = i64::from(p.night.lead_minutes) * MINUTE_MS;
        let next_start = p
            .nights_near(now, tz)
            .into_iter()
            .filter(|n| !progress.holds(p, n.bedtime))
            .map(|n| n.bedtime - lead)
            .find(|&start| start > now);
        // Include a wake that became due since the last scheduler tick.
        let last = self.book.catch_up_from.unwrap_or(self.last_ms);
        let from = last.min(now - 1).max(now - RING_MS);
        for alarm in &p.alarms {
            if let Some(fire) = alarm.next_fire(from, tz)
                && fire <= until
                && next_start.is_none_or(|start| fire < start)
            {
                progress.skipped.insert(alarm.id.clone(), fire);
            }
        }
        progress
    }

    pub(super) fn request_alarm_clear(&mut self, now: i64) {
        self.wakes.clear_until_ms = Some(now + i64::from(BUZZ_SECONDS) * 1000);
    }

    pub fn alarm_cleared(&mut self) {
        self.wakes.clear_until_ms = None;
    }

    /// Call before the tick so it can rebuild any partner vibration after
    /// the global clear. Stop retrying when the original buzz must be over.
    pub fn retry_alarm_clear(&mut self, now: i64) -> bool {
        if self.wakes.clear_until_ms.is_none_or(|end| now >= end) {
            return false;
        }
        self.renew_surviving_vibrations(now);
        true
    }

    fn renew_surviving_vibrations(&mut self, now: i64) {
        self.buzzes.clear();
        for r in &mut self.ringing {
            if r.ring.vibrates && r.until > now {
                r.next_ms = now;
            }
        }
    }

    /// Returns whether frank needs an AlarmClear. It clears both sides,
    /// so queue fresh vibrations for anyone still ringing on the other side.
    pub fn turned_off(&mut self, zone: Zone, now: i64) -> bool {
        self.manual(zone);
        self.cancel_nap_sides(zone);
        let mut clear = false;
        for &side in zone.sides() {
            let i = side_index(side);
            self.manual_on[i] = None;
            self.wakes.sides[i] = self.off_progress(side, now);
            // Presence can queue an early bedtime between scheduler ticks.
            if let Some(p) = self.owner(side)
                && self.base_move.as_ref().is_some_and(|m| m.profile_id == p.id)
            {
                self.base_move = None;
            }
            self.woke_on(side, now);
            self.snoozes.retain(|(_, buzz)| buzz.side != side);
            self.buzzes.retain(|buzz| buzz.side != side);
            self.ringing.retain(|r| {
                if r.buzz.side != side {
                    return true;
                }
                clear |= r.ring.vibrates && r.until > now;
                false
            });
        }
        if clear {
            self.request_alarm_clear(now);
            self.renew_surviving_vibrations(now);
        }
        clear
    }
}
