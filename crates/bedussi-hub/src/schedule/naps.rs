use super::{
    Buzz, Effect, Profile, RING_MS, Ring, Scheduler, default_intensity, default_pattern, side_index,
};
use crate::control::Zone;
use crate::speaker::CHIMES;
use frank_proto::Side;

impl Profile {
    fn nap_sides(&self) -> &'static [Side] {
        self.nap_zone.unwrap_or(self.zone).sides()
    }

    pub(super) fn nap_end_on(&self, side: Side) -> Option<i64> {
        self.nap_end().filter(|_| self.nap_sides().contains(&side))
    }

    pub(super) fn clear_nap(&mut self) {
        self.nap_ends_at = None;
        self.nap_zone = None;
    }
}

impl Scheduler {
    pub(super) fn cancel_nap_wake(&mut self, index: usize, now: i64) {
        let p = &mut self.stored.profiles[index];
        if p.nap_end().is_some() {
            for &side in p.nap_sides() {
                self.watcher.sides[side_index(side)] = None;
            }
            p.clear_nap();
        }
        self.dismiss_nap_alarm(index, now);
    }

    pub(super) fn dismiss_nap_alarm(&mut self, index: usize, now: i64) {
        let p = &self.stored.profiles[index];
        let alarm = self
            .ringing
            .iter()
            .map(|r| &r.ring)
            .chain(self.snoozes.iter().map(|(r, _)| r))
            .find(|r| r.nap_owner.as_ref() == Some(&p.id))
            .map(|r| r.alarm.clone());
        if let Some(id) = alarm {
            self.stop_alarm(&id, now);
        }
    }

    pub(super) fn cancel_nap_sides(&mut self, zone: Zone) {
        let mut changed = false;
        for p in &mut self.stored.profiles {
            if p.nap_end().is_none() || !p.nap_sides().iter().any(|s| zone.sides().contains(s)) {
                continue;
            }
            match p.nap_sides().iter().find(|s| !zone.sides().contains(s)) {
                Some(Side::Left) => p.nap_zone = Some(Zone::Left),
                Some(Side::Right) => p.nap_zone = Some(Zone::Right),
                None => p.clear_nap(),
            }
            changed = true;
        }
        if changed && let Err(e) = self.save() {
            eprintln!("bedussi-hub: {e}");
        }
    }

    pub(super) fn run_naps(&mut self, now: i64, out: &mut [Option<Effect>; 2]) -> bool {
        let mut changed = false;
        for i in 0..self.stored.profiles.len() {
            let p = &mut self.stored.profiles[i];
            let Some(end) = p.nap_end().filter(|&end| now >= end) else {
                continue;
            };
            let sides = p.nap_sides();
            p.clear_nap();
            changed = true;
            if !p.is_running() {
                continue;
            }
            let p = &self.stored.profiles[i];
            let night = self
                .tz
                .as_ref()
                .is_some_and(|tz| p.target(now, tz, &self.stored).is_some());
            let until = end.saturating_add(RING_MS);
            if now >= until {
                continue;
            }
            let ring = Ring {
                alarm: crate::files::uuid(),
                nap_owner: Some(p.id.clone()),
                vibrates: true,
                sound: Some(CHIMES.into()),
                volume: None,
            };
            for &side in sides {
                let index = side_index(side);
                if !night && self.cool_fast_until[index].is_none() && out[index].is_none() {
                    out[index] = Some(Effect {
                        side,
                        level: None,
                        seconds: 0,
                    });
                }
                let buzz = Buzz {
                    side,
                    intensity: default_intensity(),
                    pattern: default_pattern(),
                    seconds: Self::buzz_seconds(now, until),
                    at_ms: now,
                };
                self.ring_until(ring.clone(), buzz, until);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{LIMITS, alex, at, scheduler};
    use super::*;

    #[test]
    fn nap_and_regular_wakes_stop_independently_on_the_same_and_opposite_sides() {
        let start = at(8, 6, 40);
        let now = at(8, 7, 0);
        let mut s = scheduler(start);
        s.save_profile(alex("left"), LIMITS).unwrap();
        let mut partner = alex("right");
        partner.name = "Sam".into();
        partner.id = "B2".into();
        partner.alarms[0].id = "W2".into();
        s.save_profile(partner, LIMITS).unwrap();
        s.start_nap("A1", 20, start).unwrap();
        s.tick(now, LIMITS);
        let alarms = s.view().alarms;
        assert_eq!(alarms.len(), 3);
        let nap = alarms.iter().find(|a| a.is_nap).unwrap();
        assert_eq!(nap.sides, ["left"]);
        let regular = serde_json::to_value(alarms.iter().find(|a| a.id == "W1").unwrap()).unwrap();
        assert!(regular.get("isNap").is_none() && regular.get("profileId").is_none());
        s.snooze_alarm(&nap.id, 9, now).unwrap();
        assert_eq!(s.take_buzzes().len(), 2);
        s.stop_alarm("W2", now).unwrap();
        assert_eq!(s.take_buzzes()[0].side, Side::Left);
        s.tick(at(8, 7, 9), LIMITS);
        s.stop_alarm("W1", at(8, 7, 10)).unwrap();
        assert_eq!(s.view().alarms.len(), 1);
        assert_eq!(s.view().alarms[0].id, nap.id);
        assert_eq!(s.take_buzzes()[0].side, Side::Left);
        assert!(s.turned_off(Zone::Left, at(8, 7, 11)));
        assert!(s.view().alarms.is_empty());
    }

    #[test]
    fn inactive_moved_cancelled_and_stale_naps_do_not_wake() {
        let start = at(8, 14, 0);
        for action in ["away", "pause", "move", "cancel", "off", "stale", "delete"] {
            let mut s = scheduler(start);
            let mut p = alex("left");
            s.save_profile(p.clone(), LIMITS).unwrap();
            s.start_nap("A1", 20, start).unwrap();
            match action {
                "cancel" => s.cancel_nap("a1").unwrap(),
                "off" => {
                    s.turned_off(Zone::Left, at(8, 14, 20));
                }
                "delete" => s.delete_profile("a1").unwrap(),
                "stale" => (),
                _ => {
                    p.is_away = action == "away";
                    p.is_paused = action == "pause";
                    if action == "move" {
                        p.zone = Zone::Right;
                    }
                    s.save_profile(p.clone(), LIMITS).unwrap();
                    if !p.is_running() {
                        assert!(s.start_nap("A1", 10, start).is_err());
                    }
                    s.save_profile(alex("left"), LIMITS).unwrap();
                }
            }
            let now = if action == "stale" {
                at(8, 14, 50)
            } else {
                at(8, 14, 20)
            };
            assert!(s.tick(now, LIMITS).0.is_empty(), "{action}");
            assert!(s.take_buzzes().is_empty(), "{action}");
            assert!(s.view().alarms.is_empty(), "{action}");
            assert!(s.view().profiles.iter().all(|p| p.nap_end().is_none()));
        }
    }

    #[test]
    fn nap_without_a_time_zone_can_be_snoozed_and_cancelled_per_side() {
        let start = at(8, 14, 0);
        let mut s = Scheduler::new(super::super::Stored::default(), start);
        let mut p = alex("both");
        s.save_profile(p.clone(), LIMITS).unwrap();
        s.start_nap("A1", 20, start).unwrap();
        let now = at(8, 14, 20);
        s.tick(now, LIMITS);
        let id = &s.view().alarms[0].id;
        s.snooze_alarm(id, 9, now).unwrap();
        s.turned_off(Zone::Right, now);
        assert_eq!(s.view().alarms[0].sides, ["left"]);
        s.tick(at(8, 14, 29), LIMITS);
        assert_eq!(s.take_buzzes()[0].side, Side::Left);
        p.is_away = true;
        s.save_profile(p, LIMITS).unwrap();
        assert!(s.view().alarms.is_empty());
        assert!(s.alarm_sound(at(8, 14, 29)).is_none());
    }

    #[test]
    fn failed_nap_replacement_keeps_the_original_timer_and_side() {
        let start = at(8, 14, 0);
        let mut s = scheduler(start);
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.start_nap("A1", 20, start).unwrap();
        s.turned_off(Zone::Right, start);
        let dir = crate::files::test_dir("nap-save-failure");
        let path = dir.join("schedule.json");
        std::fs::create_dir_all(&path).unwrap();
        s.path = Some(path);
        assert!(s.start_nap("A1", 10, start).is_err());
        s.path = None;
        s.tick(at(8, 14, 10), LIMITS);
        assert!(s.view().alarms.is_empty());
        s.tick(at(8, 14, 20), LIMITS);
        assert_eq!(s.view().alarms[0].sides, ["left"]);
    }

    #[test]
    fn replacing_and_cancelling_a_nap_discard_its_previous_wake() {
        let start = at(8, 14, 0);
        let mut s = scheduler(start);
        s.save_profile(alex("both"), LIMITS).unwrap();
        s.start_nap("A1", 10, start).unwrap();
        s.start_nap("A1", 20, start).unwrap();
        s.tick(at(8, 14, 10), LIMITS);
        assert!(s.take_buzzes().is_empty());
        s.tick(at(8, 14, 20), LIMITS);
        let id = &s.view().alarms[0].id;
        s.snooze_alarm(id, 9, at(8, 14, 20)).unwrap();
        s.start_nap("A1", 15, at(8, 14, 21)).unwrap();
        s.tick(at(8, 14, 29), LIMITS);
        assert!(s.take_buzzes().is_empty());
        s.tick(at(8, 14, 36), LIMITS);
        assert_ne!(&s.view().alarms[0].id, id);
        assert_eq!(s.take_buzzes().len(), 2);
        s.cancel_nap("A1").unwrap();
        assert!(s.retry_alarm_clear(at(8, 14, 36)));
        assert!(s.view().alarms.is_empty());
    }
}
