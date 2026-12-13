//! The daily prime: once a day, at a set time in the bed's time zone, the
//! hub primes the water loop (frank `13`), unless someone may be using the
//! bed. Off by default (free-sleep's `primePodDaily` is too, at 14:00).
//!
//! - It fires in a 30-minute window from the set time, once per local date.
//!   The window is what makes it restart-safe: a hub that comes back inside
//!   it still primes; one that comes back later waits for tomorrow. A time
//!   that does not exist on a DST day primes at the first time after the gap;
//!   a time that happens twice primes at the first.
//! - It skips, and says why in `lastPrime`, when frank is already priming,
//!   the tank is empty, a side is on, Cool fast or a nap runs, a night runs
//!   or starts within the hour, an alarm or its warm-up is active or due
//!   within the hour, or presence says someone is in bed.
//! - frank not taking the command is retried every 5 minutes in the window.
//!
//! Not copied from free-sleep: its reboot an hour before priming.

use frank_proto::Side;
use jiff::ToSpan;
use serde::{Deserialize, Serialize};

use super::{Effect, MINUTE_MS, Scheduler, TimeOfDay, local_date, side_index};

/// After the set time, the prime may still start for this long.
pub const PRIME_WINDOW_MS: i64 = 30 * MINUTE_MS;
/// A scheduled start this soon blocks the prime.
const CLEARANCE_MS: i64 = 60 * MINUTE_MS;
/// frank not taking the prime command: try again after this long.
const RETRY_MS: i64 = 5 * MINUTE_MS;

/// The setting, as the app sends and sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyPrime {
    pub enabled: bool,
    pub time: TimeOfDay,
}

impl Default for DailyPrime {
    fn default() -> Self {
        DailyPrime { enabled: false, time: TimeOfDay { minutes: 14 * 60 } }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// frank took the prime command.
    Ran,
    /// Not primed; `reason` says why. Counts as that day's prime.
    Skipped,
    /// frank did not take the command; `reason` is its error.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrimeResult {
    pub at_ms: i64,
    /// The local date (`YYYY-MM-DD`) whose prime this was.
    pub date: String,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// What `schedule.json` keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    #[serde(flatten)]
    pub setting: DailyPrime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<PrimeResult>,
    /// The local date already dealt with (ran, skipped, gave up, or the time
    /// had passed when it was set), so a restart does not prime twice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_date: Option<String>,
}

/// What the state object shows as `dailyPrime`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    #[serde(flatten)]
    pub setting: DailyPrime,
    pub last: Option<PrimeResult>,
}

/// Whether someone is on a side, from calibrated presence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Presence {
    /// No current reading: the other guards decide.
    #[default]
    Unknown,
    Empty,
    Occupied,
}

/// What the scheduler cannot see for itself: frank's live state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Conditions {
    /// Left, right: frank says the side is on.
    pub is_on: [Option<bool>; 2],
    pub is_priming: Option<bool>,
    pub has_water: Option<bool>,
    pub presence: [Presence; 2],
}

/// In memory only.
#[derive(Debug, Default)]
pub struct Runtime {
    /// The local date of a prime sent to frank and not yet answered.
    in_flight: Option<String>,
    retry_at: Option<i64>,
}

fn side_name(side: Side) -> &'static str {
    if side == Side::Left { "left" } else { "right" }
}

impl Scheduler {
    /// The prime window running at `now`, as (local date, start).
    fn prime_window(&self, now: i64) -> Option<(String, i64)> {
        let tz = self.tz.as_ref()?;
        let today = local_date(now, tz)?;
        // Yesterday too: a window that starts before midnight runs past it.
        [Some(today), today.checked_sub(1.day()).ok()]
            .into_iter()
            .flatten()
            .find_map(|date| {
                let start = self.stored.prime.setting.time.on(date, tz)?;
                (start <= now && now < start + PRIME_WINDOW_MS).then(|| (date.to_string(), start))
            })
    }

    pub fn set_daily_prime(&mut self, setting: DailyPrime, now: i64) -> Result<(), String> {
        let mut setting = setting;
        setting.time.minutes = setting.time.minutes.rem_euclid(1440);
        let ran_today = |p: &Stored, date: &str| {
            p.last.as_ref().is_some_and(|l| l.date == date && l.outcome == Outcome::Ran)
        };
        self.stored.prime.setting = setting;
        self.prime_rt.retry_at = None;
        // Setting a time already past today waits for tomorrow; the current
        // minute primes now. A day that has not primed yet is armed again.
        let window = self.prime_window(now);
        let p = &mut self.stored.prime;
        match window {
            Some((date, start)) if start + MINUTE_MS <= now => p.done_date = Some(date),
            Some((date, _)) if !ran_today(p, &date) => p.done_date = None,
            _ => {
                if let Some(d) = p.done_date.clone()
                    && !ran_today(p, &d)
                {
                    p.done_date = None;
                }
            }
        }
        self.save()
    }

    /// Why the bed should not prime at `now`, if it should not.
    fn prime_blocker(&self, now: i64, c: &Conditions, effects: &[Effect]) -> Option<String> {
        if c.is_priming == Some(true) {
            return Some("already priming".into());
        }
        if c.has_water == Some(false) {
            return Some("the water tank is empty".into());
        }
        for side in Side::BOTH {
            let i = side_index(side);
            if c.presence[i] == Presence::Occupied {
                return Some(format!("someone is on the {} side", side_name(side)));
            }
            if self.cool_fast_until[i].is_some_and(|u| now < u) {
                return Some(format!("Cool fast is running on the {} side", side_name(side)));
            }
            if c.is_on[i] == Some(true) {
                return Some(format!("the {} side is on", side_name(side)));
            }
        }
        if !self.ringing.is_empty() || !self.snoozes.is_empty() {
            return Some("an alarm is ringing or snoozed".into());
        }
        let tz = self.tz.as_ref()?;
        let through = now + CLEARANCE_MS;
        for p in self.stored.profiles.iter().filter(|p| p.is_running()) {
            if p.nap_end().is_some_and(|e| now < e) {
                return Some(format!("{}'s nap is running", p.name));
            }
            if p.night_at(now, tz, &self.stored).is_some() {
                return Some(format!("{}'s night is running", p.name));
            }
            // A short night can start and finish inside the clearance interval.
            if p.nights_near(now, tz).iter().any(|night| {
                let start = night.bedtime - i64::from(p.night.lead_minutes) * MINUTE_MS;
                now < start && start <= through
            }) {
                return Some(format!("{}'s night starts within an hour", p.name));
            }
            for alarm in &p.alarms {
                let Some(fire) = alarm.next_fire(now, tz) else { continue };
                if p.zone.sides().iter().all(|&side| self.wakes.side(side).skips(alarm, fire)) {
                    continue;
                }
                if alarm.warmup_started(now, fire) {
                    return Some(format!("{}'s alarm is warming the bed", p.name));
                }
                if alarm.warmup_started(through, fire) {
                    return Some(format!("{}'s alarm warm-up starts within an hour", p.name));
                }
                if fire <= through && (alarm.vibrates || alarm.sound_id.is_some()) {
                    return Some(format!("{}'s alarm rings within an hour", p.name));
                }
            }
        }
        // frank still reports the previous power state before dispatch.
        // A standalone timer can also outlast the alarm that started it.
        for side in Side::BOTH {
            if effects.iter().any(|e| e.side == side && e.seconds > 0)
                || self.watcher.sides[side_index(side)].as_ref().is_some_and(|w| w.until > now)
            {
                return Some(format!("the schedule is running the {} side", side_name(side)));
            }
        }
        None
    }

    fn record_prime(&mut self, now: i64, date: String, outcome: Outcome, reason: Option<String>) {
        eprintln!("bedussi-hub: daily prime for {date}: {outcome:?} {}", reason.as_deref().unwrap_or(""));
        self.stored.prime.last = Some(PrimeResult { at_ms: now, date, outcome, reason });
    }

    /// Whether to send frank the prime command now. Call once a tick, after
    /// `tick`. A skip is recorded here; a `true` must be answered with
    /// `prime_sent`.
    pub fn prime_due(&mut self, now: i64, c: &Conditions, effects: &[Effect]) -> bool {
        if !self.stored.prime.setting.enabled || self.prime_rt.in_flight.is_some() {
            return false;
        }
        let Some((date, _)) = self.prime_window(now) else { return false };
        if self.stored.prime.done_date.as_deref() == Some(&date)
            || self.prime_rt.retry_at.is_some_and(|t| now < t)
        {
            return false;
        }
        if let Some(reason) = self.prime_blocker(now, c, effects) {
            self.record_prime(now, date.clone(), Outcome::Skipped, Some(reason));
            self.stored.prime.done_date = Some(date);
            if let Err(e) = self.save() {
                eprintln!("bedussi-hub: {e}");
            }
            return false;
        }
        self.prime_rt.in_flight = Some(date);
        true
    }

    /// frank's answer to the prime command `prime_due` asked for.
    pub fn prime_sent(&mut self, now: i64, result: Result<(), String>) {
        let Some(date) = self.prime_rt.in_flight.take() else { return };
        match result {
            Ok(()) => {
                self.record_prime(now, date.clone(), Outcome::Ran, None);
                self.stored.prime.done_date = Some(date);
                self.prime_rt.retry_at = None;
            }
            Err(e) => {
                let retry = now + RETRY_MS;
                let still_open = self.prime_window(retry).is_some_and(|(d, _)| d == date);
                self.record_prime(now, date.clone(), Outcome::Failed, Some(e));
                if still_open {
                    self.prime_rt.retry_at = Some(retry);
                } else {
                    self.stored.prime.done_date = Some(date);
                }
            }
        }
        if let Err(e) = self.save() {
            eprintln!("bedussi-hub: {e}");
        }
    }

    pub(super) fn prime_view(&self) -> View {
        View { setting: self.stored.prime.setting, last: self.stored.prime.last.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{LIMITS, at, alex, scheduler};
    use super::*;
    use crate::files;

    const DAY: i8 = 9; // Wednesday 2026-12-09

    fn daily(s: &mut Scheduler, hour: i32, minute: i32, now: i64) {
        s.set_daily_prime(DailyPrime { enabled: true, time: TimeOfDay { minutes: hour * 60 + minute } }, now)
            .unwrap();
    }

    fn idle() -> Conditions {
        Conditions { is_on: [Some(false); 2], is_priming: Some(false), has_water: Some(true), ..Conditions::default() }
    }

    /// Ticks once a minute, answering every prime with `answer`; returns the
    /// times a prime was sent.
    fn run(s: &mut Scheduler, from: i64, to: i64, c: &Conditions, answer: &Result<(), String>) -> Vec<i64> {
        let mut sent = Vec::new();
        let mut t = from;
        while t <= to {
            let (effects, _) = s.tick(t, LIMITS);
            if s.prime_due(t, c, &effects) {
                sent.push(t);
                s.prime_sent(t, answer.clone());
            }
            t += MINUTE_MS;
        }
        sent
    }

    fn last(s: &Scheduler) -> PrimeResult {
        s.view().daily_prime.last.unwrap()
    }

    #[test]
    fn off_by_default() {
        let mut s = scheduler(at(DAY, 0, 0));
        assert_eq!(s.view().daily_prime, View { setting: DailyPrime::default(), last: None });
        assert!(run(&mut s, at(DAY, 0, 0), at(10, 23, 59), &idle(), &Ok(())).is_empty());
    }

    #[test]
    fn primes_once_a_day_at_the_time() {
        let mut s = scheduler(at(DAY, 0, 0));
        daily(&mut s, 14, 0, at(DAY, 0, 0));
        let sent = run(&mut s, at(DAY, 0, 0), at(11, 23, 59), &idle(), &Ok(()));
        assert_eq!(sent, [at(9, 14, 0), at(10, 14, 0), at(11, 14, 0)]);
        assert_eq!(
            last(&s),
            PrimeResult { at_ms: at(11, 14, 0), date: "2026-12-11".into(), outcome: Outcome::Ran, reason: None }
        );
    }

    #[test]
    fn skips_when_the_bed_is_in_use() {
        let cases: [(Conditions, &str); 5] = [
            (Conditions { is_priming: Some(true), ..idle() }, "already priming"),
            (Conditions { has_water: Some(false), ..idle() }, "the water tank is empty"),
            (Conditions { is_on: [Some(false), Some(true)], ..idle() }, "the right side is on"),
            (
                Conditions { presence: [Presence::Occupied, Presence::Empty], ..idle() },
                "someone is on the left side",
            ),
            (idle(), ""),
        ];
        for (c, reason) in cases {
            let mut s = scheduler(at(DAY, 0, 0));
            daily(&mut s, 14, 0, at(DAY, 0, 0));
            let sent = run(&mut s, at(DAY, 13, 50), at(DAY, 15, 0), &c, &Ok(()));
            if reason.is_empty() {
                assert_eq!(sent, [at(DAY, 14, 0)]);
            } else {
                assert!(sent.is_empty(), "{reason}");
                assert_eq!(last(&s).outcome, Outcome::Skipped);
                assert_eq!(last(&s).reason.as_deref(), Some(reason));
            }
        }
    }

    #[test]
    fn skips_during_and_just_before_a_night() {
        // Bedtime 22:00 with a 30-minute lead: the night runs 21:30 to 07:30.
        let mut s = scheduler(at(DAY, 0, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        for (day, hour, minute, reason) in
            [(DAY, 23, 0, "Alex's night is running"), (10, 20, 45, "Alex's night starts within an hour")]
        {
            daily(&mut s, i32::from(hour), i32::from(minute), at(day, 0, 0));
            let from = at(day, hour, minute);
            assert!(run(&mut s, from, from + 40 * MINUTE_MS, &idle(), &Ok(())).is_empty());
            assert_eq!(last(&s).reason.as_deref(), Some(reason));
        }
        // 20:00 is clear of it.
        daily(&mut s, 20, 0, at(11, 0, 0));
        assert_eq!(run(&mut s, at(11, 19, 0), at(11, 21, 0), &idle(), &Ok(())), [at(11, 20, 0)]);
    }

    #[test]
    fn skips_during_cool_fast_and_naps() {
        let mut s = scheduler(at(DAY, 0, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        daily(&mut s, 14, 0, at(DAY, 0, 0));
        s.cool_fast(crate::control::Zone::Right, 30, at(DAY, 13, 50), LIMITS);
        assert!(run(&mut s, at(DAY, 13, 50), at(DAY, 14, 0), &idle(), &Ok(())).is_empty());
        assert_eq!(last(&s).reason.as_deref(), Some("Cool fast is running on the right side"));

        s.start_nap("A1", 30, at(10, 13, 45)).unwrap();
        assert!(run(&mut s, at(10, 13, 45), at(10, 14, 40), &idle(), &Ok(())).is_empty());
        assert_eq!(last(&s).reason.as_deref(), Some("Alex's nap is running"));
    }

    fn standalone() -> Scheduler {
        let mut s = scheduler(at(DAY, 5, 0));
        let mut profile = alex("right");
        profile.routines = Some(Vec::new());
        profile.alarms[0].weekdays.clear();
        s.save_profile(profile, LIMITS).unwrap();
        s
    }

    #[test]
    fn protects_standalone_warmup_and_its_timer_with_stale_power() {
        let mut s = standalone();
        let start = at(DAY, 6, 40);
        daily(&mut s, 6, 40, start);
        let (effects, _) = s.tick(start, LIMITS);
        assert_eq!(effects.len(), 1);
        assert!(effects[0].seconds > 0);
        assert!(!s.prime_due(start, &idle(), &effects));
        assert_eq!(last(&s).reason.as_deref(), Some("Alex's alarm is warming the bed"));

        let fire = at(DAY, 7, 0);
        s.tick(fire, LIMITS);
        assert!(s.prime_blocker(fire, &idle(), &[]).is_some());
        s.snooze_alarm("W1", 9, fire).unwrap();
        assert_eq!(s.prime_blocker(fire, &idle(), &[]).as_deref(), Some("an alarm is ringing or snoozed"));
        assert_eq!(s.stop_alarm("W1", fire), None);
        daily(&mut s, 7, 15, fire);
        assert!(run(&mut s, at(DAY, 7, 15), at(DAY, 7, 31), &idle(), &Ok(())).is_empty());
        assert_eq!(last(&s).reason.as_deref(), Some("the schedule is running the right side"));
        assert_eq!(s.prime_blocker(at(DAY, 7, 31), &idle(), &[]), None);
    }

    #[test]
    fn clearance_starts_an_hour_before_heat_and_respects_manual_off() {
        let mut s = standalone();
        let boundary = at(DAY, 5, 40);
        assert_eq!(s.prime_blocker(boundary - 1, &idle(), &[]), None);
        assert!(s.prime_blocker(boundary, &idle(), &[]).is_some());
        s.turned_off(crate::control::Zone::Right, boundary);
        assert_eq!(s.prime_blocker(boundary, &idle(), &[]), None);
    }

    #[test]
    fn same_tick_power_on_blocks_prime_even_without_a_watch() {
        let now = at(DAY, 14, 0);
        let mut s = scheduler(now);
        daily(&mut s, 14, 0, now);
        let mut effect = Effect { side: Side::Left, level: None, seconds: 0 };
        assert_eq!(s.prime_blocker(now, &idle(), &[effect]), None);
        effect.seconds = 60;
        assert!(!s.prime_due(now, &idle(), &[effect]));
        assert_eq!(last(&s).outcome, Outcome::Skipped);
    }

    #[test]
    fn a_short_night_entirely_inside_the_hour_blocks_prime() {
        let now = at(DAY, 21, 45);
        let mut s = scheduler(now);
        let mut p = alex("left");
        p.night.lead_minutes = 0;
        p.night.fallback_minutes = 30;
        p.alarms.clear();
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(s.prime_blocker(now, &idle(), &[]).as_deref(), Some("Alex's night starts within an hour"));
    }

    #[test]
    fn retries_while_frank_does_not_answer() {
        let mut s = scheduler(at(DAY, 0, 0));
        daily(&mut s, 14, 0, at(DAY, 0, 0));
        let sent = run(&mut s, at(DAY, 13, 0), at(DAY, 16, 0), &idle(), &Err("frank not connected".into()));
        // Every 5 minutes inside the 30-minute window, then it gives up.
        assert_eq!(sent, (0..6).map(|k| at(DAY, 14, 5 * k)).collect::<Vec<_>>());
        assert_eq!(last(&s).outcome, Outcome::Failed);
        assert_eq!(last(&s).reason.as_deref(), Some("frank not connected"));
        // A retry that works.
        let ok_at = at(10, 14, 5);
        assert_eq!(run(&mut s, at(10, 14, 0), at(10, 14, 0), &idle(), &Err("busy".into())), [at(10, 14, 0)]);
        assert_eq!(run(&mut s, at(10, 14, 1), at(10, 15, 0), &idle(), &Ok(())), [ok_at]);
        assert_eq!(last(&s).outcome, Outcome::Ran);
    }

    #[test]
    fn a_restart_primes_only_inside_the_window() {
        let dir = files::test_dir("prime");
        let mut s = Scheduler::load(&dir, at(DAY, 0, 0)).unwrap();
        s.set_time_zone("America/Los_Angeles").unwrap();
        daily(&mut s, 14, 0, at(DAY, 0, 0));
        // Down from 13:50 to 14:20: still the window, so it primes on start.
        let mut s = Scheduler::load(&dir, at(DAY, 14, 20)).unwrap();
        assert_eq!(run(&mut s, at(DAY, 14, 20), at(DAY, 14, 20), &idle(), &Ok(())), [at(DAY, 14, 20)]);
        // Restarted again the same day: already done.
        let mut s = Scheduler::load(&dir, at(DAY, 14, 25)).unwrap();
        assert!(run(&mut s, at(DAY, 14, 25), at(DAY, 23, 0), &idle(), &Ok(())).is_empty());
        // Down from 13:50 to 14:40 the next day: missed, waits for tomorrow.
        let mut s = Scheduler::load(&dir, at(10, 14, 40)).unwrap();
        assert!(run(&mut s, at(10, 14, 40), at(10, 23, 0), &idle(), &Ok(())).is_empty());
        assert_eq!(last(&s).date, "2026-12-09");
    }

    #[test]
    fn a_time_set_after_it_passed_waits_for_tomorrow() {
        let mut s = scheduler(at(DAY, 0, 0));
        daily(&mut s, 14, 0, at(DAY, 14, 10));
        assert!(run(&mut s, at(DAY, 14, 10), at(DAY, 23, 0), &idle(), &Ok(())).is_empty());
        // The current minute primes now.
        daily(&mut s, 14, 0, at(10, 14, 0) + 20_000);
        assert_eq!(run(&mut s, at(10, 14, 0) + 20_000, at(10, 14, 1), &idle(), &Ok(())), [at(10, 14, 0) + 20_000]);
        // Moving the time later the same day does not prime twice.
        daily(&mut s, 18, 0, at(10, 15, 0));
        assert!(run(&mut s, at(10, 15, 0), at(10, 23, 0), &idle(), &Ok(())).is_empty());
        // After a skip, moving it later tries again.
        let mut s = scheduler(at(DAY, 0, 0));
        daily(&mut s, 14, 0, at(DAY, 0, 0));
        let on = Conditions { is_on: [Some(true), Some(false)], ..idle() };
        assert!(run(&mut s, at(DAY, 14, 0), at(DAY, 14, 1), &on, &Ok(())).is_empty());
        daily(&mut s, 16, 0, at(DAY, 15, 0));
        assert_eq!(run(&mut s, at(DAY, 15, 0), at(DAY, 17, 0), &idle(), &Ok(())), [at(DAY, 16, 0)]);
    }

    #[test]
    fn a_window_past_midnight_belongs_to_the_day_it_started() {
        let mut s = scheduler(at(DAY, 0, 0));
        daily(&mut s, 23, 50, at(DAY, 0, 0));
        // frank is down until midnight: the third try lands on the next date.
        let down = run(&mut s, at(DAY, 23, 50), at(DAY, 23, 59), &idle(), &Err("down".into()));
        assert_eq!(down, [at(DAY, 23, 50), at(DAY, 23, 55)]);
        assert_eq!(run(&mut s, at(10, 0, 0), at(10, 1, 0), &idle(), &Ok(())), [at(10, 0, 0)]);
        assert_eq!(last(&s).date, "2026-12-09");
        assert_eq!(last(&s).outcome, Outcome::Ran);
    }

    #[test]
    fn survives_daylight_saving() {
        // 2027-03-14: 02:30 does not exist in Los Angeles; 2026-11-01: 01:30 happens twice.
        let tz = jiff::tz::db().get("America/Los_Angeles").unwrap();
        let ms = |y, mo, d, h, mi| {
            jiff::civil::date(y, mo, d).at(h, mi, 0, 0).to_zoned(tz.clone()).unwrap().timestamp().as_millisecond()
        };
        let mut s = scheduler(ms(2027, 3, 13, 0, 0));
        daily(&mut s, 2, 30, ms(2027, 3, 13, 0, 0));
        let sent = run(&mut s, ms(2027, 3, 13, 0, 0), ms(2027, 3, 15, 12, 0), &idle(), &Ok(()));
        assert_eq!(sent, [ms(2027, 3, 13, 2, 30), ms(2027, 3, 14, 3, 30), ms(2027, 3, 15, 2, 30)]);

        let mut s = scheduler(ms(2026, 10, 31, 0, 0));
        daily(&mut s, 1, 30, ms(2026, 10, 31, 0, 0));
        let sent = run(&mut s, ms(2026, 10, 31, 0, 0), ms(2026, 11, 2, 12, 0), &idle(), &Ok(()));
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[1], ms(2026, 11, 1, 1, 30));
    }

    #[test]
    fn the_setting_is_kept_and_shown() {
        let dir = files::test_dir("prime-view");
        let mut s = Scheduler::load(&dir, at(DAY, 0, 0)).unwrap();
        s.set_daily_prime(DailyPrime { enabled: true, time: TimeOfDay { minutes: 1440 + 30 } }, at(DAY, 0, 0))
            .unwrap();
        let back = Scheduler::load(&dir, at(DAY, 0, 0)).unwrap();
        assert_eq!(back.view().daily_prime.setting, DailyPrime { enabled: true, time: TimeOfDay { minutes: 30 } });
        let json = serde_json::to_value(back.view()).unwrap();
        assert_eq!(json["dailyPrime"], serde_json::json!({"enabled": true, "time": {"minutes": 30}, "last": null}));
    }
}
