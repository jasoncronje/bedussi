//! Whether the hub's wall clock is right, so schedules run at the right time.
//!
//! The Pod 4 hub (checked read-only on 2026-12-09) has a PMIC RTC
//! (`mt6357-rtc`, `hctosys` 1) that sets the clock at boot, and
//! `systemd-timesyncd` (systemd 250), which creates
//! `/run/systemd/timesync/synchronized` once it has synced. `/run` is
//! tmpfs, so the file means "synced since this boot". Whether the RTC keeps
//! time while the Pod is unplugged is not known; if it loses it, the hub
//! boots at some old date until NTP answers.
//!
//! The rule, checked once a second:
//!
//! 1. Before [`BUILT_AFTER_MS`]: not trusted (`beforeBuild`). No hub runs
//!    this program before then, whatever NTP says.
//! 2. timesyncd has synced: trusted (`ntp`). Every hour the time is saved in
//!    `DIR/clock`.
//! 3. Before the time last saved in `DIR/clock`: not trusted
//!    (`beforeLastSeen`).
//! 4. Less than [`NTP_WAIT_MS`] since the Pod booted (`/proc/uptime`): not
//!    trusted (`waitingForNtp`), in case NTP is about to correct it. Counted
//!    from the boot, not from the start of this program: NTP had its chance
//!    since then, so a restart of the hub on a Pod without internet does
//!    not hold the schedules again.
//! 5. Otherwise trusted on the RTC's word (`unsynced`): the internet may be
//!    down, and the clock has passed both checks above.
//!
//! Separately, the wall clock is compared with the monotonic clock every
//! check: a difference of [`JUMP_MS`] or more is a jump (NTP stepping the
//! clock, or someone setting it), reported so the scheduler can move its
//! deadlines with it.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::files;

/// timesyncd creates this once it has synced (systemd 239 and later).
pub const SYNCED_MARKER: &str = "/run/systemd/timesync/synchronized";
/// 2026-12-01T00:00:00Z. Raise it now and then; never lower it.
pub const BUILT_AFTER_MS: i64 = 1_796_083_200_000;
/// How long after the boot an unsynced clock waits for NTP before it is used.
pub const NTP_WAIT_MS: i64 = 5 * 60_000;
/// Wall time that moves this much more or less than real time is a jump.
pub const JUMP_MS: i64 = 2_000;
/// How often an NTP-synced time is saved as the floor for the next boot.
const STAMP_EVERY_MS: i64 = 60 * 60_000;

/// What the state object shows as `clock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockView {
    /// Schedules (nights, warm-ups, alarms, naps, Cool fast endings) run.
    pub trusted: bool,
    pub reason: Reason,
    /// timesyncd has synced since boot.
    pub ntp_synced: bool,
    /// The last jump: how far the wall clock moved (ms, negative is back)
    /// and when (Unix ms, after the jump).
    pub last_jump_ms: Option<i64>,
    pub last_jump_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Ntp,
    Unsynced,
    BeforeBuild,
    BeforeLastSeen,
    WaitingForNtp,
}

/// One check's outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Check {
    pub trusted: bool,
    /// The wall clock jumped by this much since the last check.
    pub jump_ms: Option<i64>,
}

pub struct Guard {
    stamp_path: Option<PathBuf>,
    synced_path: Option<PathBuf>,
    ntp_wait_ms: i64,
    /// The last time saved in `DIR/clock` (0: none).
    last_seen_ms: i64,
    /// Monotonic ms of the first check.
    started: Option<i64>,
    /// How long the Pod had been up by then (ms; 0 when not known, which
    /// waits the full time).
    up_before_ms: i64,
    /// (monotonic, wall) of the last check.
    prev: Option<(i64, i64)>,
    view: ClockView,
}

impl Guard {
    /// The hub's guard: reads `dir/clock` and timesyncd's marker.
    pub fn load(dir: &Path) -> Guard {
        let stamp_path = dir.join("clock");
        let mut g = Guard::new(Some(stamp_path), Some(SYNCED_MARKER.into()), NTP_WAIT_MS);
        if let Some(p) = &g.stamp_path {
            g.last_seen_ms = std::fs::read_to_string(p)
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
        }
        g.up_for(uptime_ms().unwrap_or(0))
    }

    /// The Pod had been up for `ms` when this guard began, so that much of
    /// the wait for NTP is over.
    #[must_use]
    pub fn up_for(mut self, ms: i64) -> Guard {
        self.up_before_ms = ms.max(0);
        self
    }

    /// No stamp file; `synced_path` absent means never NTP-synced.
    pub fn new(stamp_path: Option<PathBuf>, synced_path: Option<PathBuf>, ntp_wait_ms: i64) -> Guard {
        Guard {
            stamp_path,
            synced_path,
            ntp_wait_ms,
            last_seen_ms: 0,
            started: None,
            up_before_ms: 0,
            prev: None,
            view: ClockView {
                trusted: false,
                reason: Reason::WaitingForNtp,
                ntp_synced: false,
                last_jump_ms: None,
                last_jump_at_ms: None,
            },
        }
    }

    #[must_use]
    pub fn view(&self) -> ClockView {
        self.view
    }

    /// Checks the clock at wall time `wall` and monotonic time `mono` (ms).
    pub fn check(&mut self, wall: i64, mono: i64) -> Check {
        let synced = self.synced_path.as_deref().is_some_and(Path::exists);
        let check = self.evaluate(wall, mono, synced);
        if self.view.reason == Reason::Ntp && wall - self.last_seen_ms >= STAMP_EVERY_MS {
            self.last_seen_ms = wall;
            if let Some(p) = &self.stamp_path
                && let Err(e) = files::write_atomic(p, wall.to_string().as_bytes())
            {
                eprintln!("bedussi-hub: saving the clock: {e}");
            }
        }
        check
    }

    fn evaluate(&mut self, wall: i64, mono: i64, synced: bool) -> Check {
        let started = *self.started.get_or_insert(mono);
        let jump_ms = self.prev.and_then(|(m, w)| {
            let by = (wall - w) - (mono - m);
            (by.abs() >= JUMP_MS).then_some(by)
        });
        self.prev = Some((mono, wall));
        if let Some(by) = jump_ms {
            eprintln!("bedussi-hub: the clock jumped {} s", by / 1000);
            self.view.last_jump_ms = Some(by);
            self.view.last_jump_at_ms = Some(wall);
        }
        let reason = if wall < BUILT_AFTER_MS {
            Reason::BeforeBuild
        } else if synced {
            Reason::Ntp
        } else if wall < self.last_seen_ms {
            Reason::BeforeLastSeen
        } else if self.up_before_ms.saturating_add(mono - started) < self.ntp_wait_ms {
            Reason::WaitingForNtp
        } else {
            Reason::Unsynced
        };
        let trusted = matches!(reason, Reason::Ntp | Reason::Unsynced);
        if trusted != self.view.trusted || reason != self.view.reason {
            eprintln!("bedussi-hub: clock {reason:?}: schedules {}", if trusted { "run" } else { "wait" });
        }
        self.view.trusted = trusted;
        self.view.reason = reason;
        self.view.ntp_synced = synced;
        Check { trusted, jump_ms }
    }
}

/// How long ago the Pod booted (ms), from `/proc/uptime`. `None` where
/// there is none (not Linux).
fn uptime_ms() -> Option<i64> {
    parse_uptime(&std::fs::read_to_string("/proc/uptime").ok()?)
}

/// `/proc/uptime` is "seconds-up seconds-idle", each with two decimals.
fn parse_uptime(s: &str) -> Option<i64> {
    let (secs, frac) = s.split_whitespace().next()?.split_once('.')?;
    let (secs, frac): (i64, i64) = (secs.parse().ok()?, frac.get(..2)?.parse().ok()?);
    (secs >= 0 && frac >= 0).then(|| secs.saturating_mul(1000).saturating_add(frac * 10))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;
    /// 2026-12-09T12:00:00Z.
    const NOW: i64 = BUILT_AFTER_MS + 8 * DAY + DAY / 2;

    fn guard() -> Guard {
        Guard::new(None, None, NTP_WAIT_MS)
    }

    #[test]
    fn floor_is_the_first_of_december() {
        let ts = jiff::Timestamp::from_millisecond(BUILT_AFTER_MS).unwrap();
        assert_eq!(ts.to_string(), "2026-12-01T00:00:00Z");
    }

    #[test]
    fn a_1970_clock_is_never_trusted() {
        let mut g = guard();
        for s in 0..600 {
            let c = g.evaluate(s * 1000, s * 1000, s > 300);
            assert!(!c.trusted);
        }
        assert_eq!(g.view().reason, Reason::BeforeBuild);
    }

    #[test]
    fn ntp_is_trusted_at_once() {
        let mut g = guard();
        assert!(g.evaluate(NOW, 0, true).trusted);
        assert_eq!(g.view().reason, Reason::Ntp);
        assert!(g.view().ntp_synced);
    }

    #[test]
    fn an_unsynced_clock_waits_for_ntp_then_is_used() {
        let mut g = guard();
        assert!(!g.evaluate(NOW, 0, false).trusted);
        assert_eq!(g.view().reason, Reason::WaitingForNtp);
        assert!(!g.evaluate(NOW + NTP_WAIT_MS - 1, NTP_WAIT_MS - 1, false).trusted);
        assert!(g.evaluate(NOW + NTP_WAIT_MS, NTP_WAIT_MS, false).trusted);
        assert_eq!(g.view().reason, Reason::Unsynced);
    }

    #[test]
    fn a_restart_long_after_the_boot_does_not_wait_again() {
        // No internet, the hub killed an hour after the boot: NTP had its
        // five minutes long ago.
        let mut g = guard().up_for(60 * 60_000);
        assert!(g.evaluate(NOW, 0, false).trusted);
        assert_eq!(g.view().reason, Reason::Unsynced);
    }

    #[test]
    fn a_restart_soon_after_the_boot_waits_out_the_rest() {
        // Killed two minutes after the boot: three minutes are left.
        let mut g = guard().up_for(2 * 60_000);
        let left = NTP_WAIT_MS - 2 * 60_000;
        assert!(!g.evaluate(NOW, 0, false).trusted);
        assert_eq!(g.view().reason, Reason::WaitingForNtp);
        assert!(!g.evaluate(NOW + left - 1, left - 1, false).trusted);
        assert!(g.evaluate(NOW + left, left, false).trusted);
        // The time since the boot does not make a clock that is behind
        // the last saved time any better.
        let mut g = guard().up_for(60 * 60_000);
        g.last_seen_ms = NOW + DAY;
        assert!(!g.evaluate(NOW, 0, false).trusted);
        assert_eq!(g.view().reason, Reason::BeforeLastSeen);
    }

    #[test]
    fn uptime_is_read_from_proc() {
        assert_eq!(parse_uptime("350735.47 234388.90\n"), Some(350_735_470));
        assert_eq!(parse_uptime("0.00 0.00\n"), Some(0));
        assert_eq!(parse_uptime(""), None);
        assert_eq!(parse_uptime("soon 1.0"), None);
        assert_eq!(parse_uptime("-1.00 1.00"), None);
        assert_eq!(parse_uptime("12 1.00"), None);
    }

    #[test]
    fn before_the_last_saved_time_waits_for_ntp() {
        let mut g = guard();
        g.last_seen_ms = NOW;
        // A week behind: the RTC lost time.
        let t = NOW - 7 * DAY;
        for s in 0..=NTP_WAIT_MS / 1000 + 5 {
            assert!(!g.evaluate(t + s * 1000, s * 1000, false).trusted);
        }
        assert_eq!(g.view().reason, Reason::BeforeLastSeen);
        // NTP steps it forward: trusted, and the step is a jump.
        let c = g.evaluate(NOW + 400_000, 306_000, true);
        assert!(c.trusted);
        assert!(c.jump_ms.unwrap() > 6 * DAY);
    }

    #[test]
    fn jumps_both_ways_are_reported_and_small_drift_is_not() {
        let mut g = guard();
        assert_eq!(g.evaluate(NOW, 0, true).jump_ms, None);
        assert_eq!(g.evaluate(NOW + 1_500, 1_000, true).jump_ms, None);
        assert_eq!(g.evaluate(NOW + 3_600_000 + 2_500, 2_000, true).jump_ms, Some(3_600_000));
        assert_eq!(g.evaluate(NOW + 2_500 + 1_000, 3_000, true).jump_ms, Some(-3_600_000));
        assert_eq!(g.view().last_jump_ms, Some(-3_600_000));
        assert_eq!(g.view().last_jump_at_ms, Some(NOW + 3_500));
    }

    #[test]
    fn ntp_time_is_saved_hourly_and_read_back() {
        let dir = files::test_dir("clock");
        let marker = dir.join("synced");
        std::fs::write(&marker, b"").unwrap();
        let mut g = Guard::new(Some(dir.join("clock")), Some(marker), NTP_WAIT_MS);
        assert!(g.check(NOW, 0).trusted);
        assert_eq!(std::fs::read_to_string(dir.join("clock")).unwrap(), NOW.to_string());
        g.check(NOW + 60_000, 60_000);
        assert_eq!(std::fs::read_to_string(dir.join("clock")).unwrap(), NOW.to_string());
        let g = Guard::load(&dir);
        assert_eq!(g.last_seen_ms, NOW);
        let json = serde_json::to_value(g.view()).unwrap();
        assert_eq!(json["reason"], "waitingForNtp");
        assert_eq!(json["trusted"], false);
    }

    // MARK: With the scheduler, driven like the hub's loop

    use crate::control::Zone;
    use crate::schedule::{Effect, Scheduler};
    use frank_proto::Side;
    use jiff::civil;

    const LIMITS: (i32, i32) = (-100, 100);
    const TZ: &str = "America/Los_Angeles";

    /// Unix ms of a wall-clock time in Los Angeles. 2026-12-08 is a Tuesday.
    fn at(day: i8, hour: i8, minute: i8) -> i64 {
        civil::date(2026, 12, day)
            .at(hour, minute, 0, 0)
            .to_zoned(jiff::tz::db().get(TZ).unwrap())
            .unwrap()
            .timestamp()
            .as_millisecond()
    }

    /// Left side: bedtime 22:00, Night -20 from 23:00, Dawn 0 from 03:00, a
    /// weekday alarm at 07:00 with a 20-minute warm-up to 30, off at 07:30.
    fn scheduler(name: &str, now: i64) -> Scheduler {
        let mut s = Scheduler::load(&files::test_dir(name), now).unwrap();
        s.set_time_zone(TZ).unwrap();
        let p = r#"{"id":"A1","name":"Alex","zone":"left","isPaused":false,"isAway":false,
            "night":{"bedtime":{"minutes":1320},"bedtimeLevel":0,"nightLevel":-20,"dawnLevel":0,
              "leadMinutes":30,"nightAfterMinutes":60,"dawnAfterMinutes":240,"offAfterAlarmMinutes":30,"fallbackMinutes":600},
            "routines":[{"id":"R1","weekdays":[1,2,3,4,5,6,7],"bedtime":{"minutes":1320}}],
            "alarms":[{"id":"W1","time":{"minutes":420},"weekdays":[2,3,4,5,6],"isEnabled":true,"vibrates":true,
              "vibrationIntensity":50,"vibrationPattern":"rise","thermalWakeMinutes":20,"thermalWakeLevel":30}]}"#;
        s.save_profile(serde_json::from_str(p).unwrap(), LIMITS).unwrap();
        s
    }

    /// The hub's loop body: check the clock, then tick or hold.
    struct Hub {
        s: Scheduler,
        g: Guard,
        mono: i64,
    }

    impl Hub {
        /// One loop step, `real_ms` of real time after the last, with the
        /// wall clock reading `wall`.
        fn step(&mut self, wall: i64, real_ms: i64) -> Vec<Effect> {
            self.mono += real_ms;
            let check = self.g.check(wall, self.mono);
            if let Some(by) = check.jump_ms {
                self.s.clock_jumped(by);
            }
            self.s.set_clock(self.g.view());
            if check.trusted {
                self.s.tick(wall, LIMITS).0
            } else {
                self.s.hold(wall);
                Vec::new()
            }
        }

        /// Steps once a second from `from` to `to` on a steady clock.
        fn run(&mut self, from: i64, to: i64) -> (Vec<(i64, Effect)>, usize) {
            let (mut seen, mut buzzes) = (Vec::new(), 0);
            let mut t = from;
            while t <= to {
                seen.extend(self.step(t, 1000).into_iter().map(|e| (t, e)));
                buzzes += self.s.take_buzzes().len();
                t += 1000;
            }
            (seen, buzzes)
        }
    }

    #[test]
    fn a_1970_boot_holds_then_takes_the_phase_without_ringing_the_gap() {
        let dir = files::test_dir("clock-boot");
        let marker = dir.join("synced");
        let mut hub = Hub {
            s: scheduler("clock-boot-s", 3_600_000),
            g: Guard::new(None, Some(marker.clone()), NTP_WAIT_MS),
            mono: 0,
        };
        // Ten minutes in 1970: nothing happens.
        let (seen, buzzes) = hub.run(3_600_000, 3_600_000 + 600_000);
        assert!(seen.is_empty() && buzzes == 0);
        let clock = hub.s.view().clock.unwrap();
        assert!(!clock.trusted);
        assert_eq!(clock.reason, Reason::BeforeBuild);

        // NTP syncs and steps the clock to Tuesday 07:05, after the alarm.
        std::fs::write(&marker, b"").unwrap();
        let effects = hub.step(at(8, 7, 5), 1000);
        assert_eq!(hub.s.take_buzzes(), [], "the 07:00 alarm in the gap does not ring");
        assert_eq!(effects.len(), 1);
        assert_eq!((effects[0].side, effects[0].level), (Side::Left, Some(0)), "Dawn applies");
        let clock = hub.s.view().clock.unwrap();
        assert!(clock.trusted && clock.ntp_synced);
        assert_eq!(clock.reason, Reason::Ntp);
        assert!(clock.last_jump_ms.unwrap() > 50 * 365 * DAY);
        // And the night ends on time.
        let (seen, _) = hub.run(at(8, 7, 5) + 1000, at(8, 7, 31));
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, at(8, 7, 30));
        assert_eq!(seen[0].1.level, None);
    }

    #[test]
    fn an_untrusted_clock_leaves_a_side_alone() {
        // An RTC that kept time, no NTP yet: five minutes of nothing, then
        // the phase, with no alarm replayed.
        let mut hub = Hub {
            s: scheduler("clock-wait", at(8, 6, 58)),
            g: Guard::new(None, None, NTP_WAIT_MS),
            mono: 0,
        };
        let (seen, buzzes) = hub.run(at(8, 6, 58), at(8, 7, 2) + 59_000);
        assert!(seen.is_empty() && buzzes == 0, "no warm-up, no alarm while waiting");
        let (seen, buzzes) = hub.run(at(8, 7, 3), at(8, 7, 3));
        assert_eq!(buzzes, 0);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].1.level, Some(0));
        assert_eq!(hub.s.view().clock.unwrap().reason, Reason::Unsynced);
    }

    #[test]
    fn a_jump_forward_skips_the_alarm_and_keeps_cool_fast_and_nap_lengths() {
        let mut hub = Hub {
            s: scheduler("clock-fwd", at(8, 6, 0)),
            g: Guard::new(None, None, 0),
            mono: 0,
        };
        hub.run(at(8, 6, 0), at(8, 6, 30));
        hub.s.cool_fast(Zone::Right, 10, at(8, 6, 30), LIMITS);
        hub.s.start_nap("A1", 60, at(8, 6, 30)).unwrap();
        // The clock was 20 minutes slow; a second later NTP steps it.
        let wall = at(8, 6, 50) + 1000;
        hub.step(wall, 1000);
        let v = hub.s.view();
        assert_eq!(v.cool_fast_until_ms[1], Some(at(8, 7, 0)));
        #[allow(clippy::cast_precision_loss)]
        let nap = at(8, 7, 50) as f64;
        assert_eq!(v.profiles[0].nap_ends_at, Some(nap));
        assert_eq!(v.clock.unwrap().last_jump_ms, Some(20 * 60_000));
        // The alarm rings once at the real 07:00, not before.
        let (_, buzzes) = hub.run(wall + 1000, at(8, 6, 59) + 59_000);
        assert_eq!(buzzes, 0);
        let (_, buzzes) = hub.run(at(8, 7, 0), at(8, 7, 2));
        assert_eq!(buzzes, 1);

        // A jump over the alarm does not ring it.
        let mut hub = Hub {
            s: scheduler("clock-over", at(8, 6, 50)),
            g: Guard::new(None, None, 0),
            mono: 0,
        };
        hub.run(at(8, 6, 50), at(8, 6, 55));
        hub.step(at(8, 7, 20), 1000);
        let (_, buzzes) = hub.run(at(8, 7, 20) + 1000, at(8, 7, 25));
        assert_eq!(buzzes + hub.s.take_buzzes().len(), 0);
    }

    #[test]
    fn a_jump_back_rings_the_alarm_at_the_real_time() {
        // The clock is an hour fast: the alarm rings at a real 06:00.
        let mut hub = Hub {
            s: scheduler("clock-back", at(8, 6, 58)),
            g: Guard::new(None, None, 0),
            mono: 0,
        };
        let (_, buzzes) = hub.run(at(8, 6, 58), at(8, 7, 1));
        assert_eq!(buzzes, 1);
        // It is stopped; it would otherwise ring on until stopped.
        hub.s.alarm_stopped(0);
        // NTP steps it back an hour; the real 07:00 rings again, once.
        hub.step(at(8, 6, 1) + 1000, 1000);
        let (_, buzzes) = hub.run(at(8, 6, 1) + 2000, at(8, 7, 2));
        assert_eq!(buzzes, 1);
        assert_eq!(hub.s.view().clock.unwrap().last_jump_ms, Some(-3_600_000));
    }
}
