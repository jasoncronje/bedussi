//! Checks that frank still has what the schedule applied
//! (`docs/notes/crash-recovery.md`).
//!
//! frank can lose a side's level and on-state without the hub sending
//! anything: after a Pod reboot it comes back with both sides off, and its
//! service can restart within one boot. The scheduler only sends on a
//! change of phase, so the side would stay wrong until the next phase.
//!
//! Per side, the scheduler remembers the last thing the schedule had frank
//! do: on, at which level, until when. Each tick it compares that with what
//! frank reports (`DEVICE_STATUS`, polled every second) and sends it again
//! when they differ.
//!
//! - **Control mode only.** The report is given only in control mode with
//!   frank connected ([`crate::api::Shared::frank_report`]); without one
//!   nothing is compared, and the scheduler thread does not run in shadow
//!   mode at all.
//! - **A manual change holds.** A level or power change from the app, Home
//!   Assistant or a tap ends the check on that side until the schedule next
//!   applies something there. So does pausing or deleting the profile.
//!   A side the schedule switched off, or never switched on, is not
//!   checked: the hub never switches a side off or on because of a report.
//! - **Priming.** Nothing is compared while frank reports priming; the
//!   wait starts again afterwards.
//! - **Duration.** What is sent again runs to the same end as the first
//!   time (the night's, nap's or Cool fast's end), not for the original
//!   length again. A minute before that end the check stops: frank switches
//!   the side off by itself then.
//! - **No tight loop.** A difference must last [`PERSIST_MS`], starting
//!   [`SETTLE_MS`] after anything was sent. Then it is sent again at most
//!   [`MAX_RESENDS`] times, waiting [`WAIT_MS`] after each; if frank still
//!   reports something else the hub says so once and stops until the
//!   schedule next changes that side. The count starts again after frank
//!   has agreed for [`RESET_MS`]. Every resend is logged.
//!
//! The level compared is frank's target (`tgHeatLevel`), not the current
//! one, which lags and is `null` for a while after a boot. Anything frank
//! does not report (unknown) is not a difference.

use frank_proto::Side;

use super::{Effect, MINUTE_MS, Scheduler, side_index};

/// After a send, frank's status is not compared for this long.
const SETTLE_MS: i64 = 15_000;
/// A difference must last this long before anything is sent again.
const PERSIST_MS: i64 = 20_000;
/// How many times one applied level is sent again.
const MAX_RESENDS: u8 = 3;
/// After the first, second and third resend, the wait before frank's
/// status is compared again.
const WAIT_MS: [i64; MAX_RESENDS as usize] = [30_000, 2 * MINUTE_MS, 10 * MINUTE_MS];
/// frank agreeing this long starts the resend count again.
const RESET_MS: i64 = 10 * MINUTE_MS;
/// The check stops this long before the side's end.
const END_MARGIN_MS: i64 = MINUTE_MS;
/// An effect with the same level and an end this close to the watched one
/// is the same one sent again (a retry), not a new one.
const SAME_END_MS: i64 = 2 * MINUTE_MS;

/// One side as frank last reported it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SideReport {
    /// `heatTime` above 0.
    pub is_on: Option<bool>,
    /// `tgHeatLevel`.
    pub target_level: Option<i32>,
}

/// frank's last status, while it is connected in control mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Report {
    pub priming: Option<bool>,
    /// Left, right.
    pub sides: [SideReport; 2],
}

/// What the schedule last had frank do with a side that it left on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Watch {
    /// The alarm can finish before its standalone heating timer does.
    pub(super) standalone_profile: Option<String>,
    /// None: on at whatever level the side has (a nap).
    pub(super) level: Option<i32>,
    /// frank was told to run the side until here (Unix ms).
    pub(super) until: i64,
    /// frank's status is compared from here on.
    next_ms: i64,
    differs_since: Option<i64>,
    agrees_since: Option<i64>,
    resends: u8,
    gave_up: bool,
}

impl Watch {
    pub(super) fn new(level: Option<i32>, until: i64, now: i64) -> Watch {
        Watch {
            standalone_profile: None,
            level,
            until,
            next_ms: now + SETTLE_MS,
            differs_since: None,
            agrees_since: None,
            resends: 0,
            gave_up: false,
        }
    }
}

#[derive(Debug, Default)]
pub struct Watcher {
    report: Option<Report>,
    pub(super) sides: [Option<Watch>; 2],
}

impl Watcher {
    pub(super) fn target_before_cooling(&self, index: usize) -> Option<i32> {
        self.report
            .map(|report| report.sides[index])
            .filter(|side| side.is_on == Some(true))
            .and_then(|side| side.target_level)
            .or_else(|| self.sides[index].as_ref()?.level)
    }
}

impl Scheduler {
    /// frank's status for the next tick. `None`: not in control mode, or
    /// frank is not connected; nothing is compared then.
    pub fn frank_reported(&mut self, report: Option<Report>) {
        self.watcher.report = report;
    }

    /// The schedule had frank do `e`: that is what its side is checked
    /// against from now on. An off ends the check.
    pub(super) fn watch_effect(&mut self, e: &Effect, now: i64) {
        let scheduled = self.scheduled_seconds(self.owner(e.side), e.side, now).is_some();
        let slot = &mut self.watcher.sides[side_index(e.side)];
        if e.seconds == 0 {
            *slot = None;
            return;
        }
        let until = now + i64::from(e.seconds) * 1000;
        // A nap keeps the level the side has.
        let level = e.level.or_else(|| slot.as_ref().and_then(|w| w.level));
        if let Some(w) = slot
            && w.level == level
            && (w.standalone_profile.is_none() || !scheduled)
            && (w.until - until).abs() <= SAME_END_MS
        {
            return;
        }
        *slot = Some(Watch::new(level, until, now));
    }

    /// Ends the check on `side`: a manual change holds.
    pub(super) fn unwatch(&mut self, side: Side) {
        self.watcher.sides[side_index(side)] = None;
    }

    pub(super) fn watch_clock_jumped(&mut self, by_ms: i64) {
        for w in self.watcher.sides.iter_mut().flatten() {
            w.until += by_ms;
            w.next_ms += by_ms;
            for t in [&mut w.differs_since, &mut w.agrees_since].into_iter().flatten() {
                *t += by_ms;
            }
        }
    }

    /// Last in a tick. Sides the tick sent something to are watched from
    /// now; the others are compared with frank's report, and what frank
    /// lost is put in `out` to be sent again (module docs).
    pub(super) fn run_watch(&mut self, now: i64, limits: (i32, i32), out: &mut [Option<Effect>; 2]) {
        let priming = self.watcher.report.is_some_and(|r| r.priming == Some(true));
        for side in Side::BOTH {
            let i = side_index(side);
            if let Some(e) = out[i] {
                self.watch_effect(&e, now);
                continue;
            }
            let Some(w) = &mut self.watcher.sides[i] else { continue };
            if w.until - now < END_MARGIN_MS {
                // Stop comparing, but keep ownership until Away can no longer cancel heat.
                if w.standalone_profile.is_none() || w.until <= now {
                    self.watcher.sides[i] = None;
                }
                continue;
            }
            let Some(report) = self.watcher.report.filter(|_| !priming) else {
                w.differs_since = None;
                w.agrees_since = None;
                continue;
            };
            if now < w.next_ms {
                continue;
            }
            let seen = report.sides[i];
            let Some(is_on) = seen.is_on else { continue };
            let wanted = w.level.map(|l| l.clamp(limits.0, limits.1));
            let level_differs = matches!((wanted, seen.target_level), (Some(l), Some(t)) if l != t);
            if is_on && !level_differs {
                w.differs_since = None;
                let since = *w.agrees_since.get_or_insert(now);
                if w.resends > 0 && now - since >= RESET_MS {
                    w.resends = 0;
                    w.gave_up = false;
                }
                continue;
            }
            w.agrees_since = None;
            let since = *w.differs_since.get_or_insert(now);
            if w.gave_up || now - since < PERSIST_MS {
                continue;
            }
            let what = if is_on {
                format!("level {:?}", seen.target_level.unwrap_or_default())
            } else {
                "off".to_owned()
            };
            let want = wanted.map_or("on".to_owned(), |l| format!("on at level {l}"));
            if w.resends >= MAX_RESENDS {
                w.gave_up = true;
                eprintln!(
                    "bedussi-hub: frank still reports the {side} side {what} after {MAX_RESENDS} resends \
                     (the schedule applied {want}); leaving it until the schedule next changes that side"
                );
                continue;
            }
            w.next_ms = now + WAIT_MS[usize::from(w.resends)];
            w.resends += 1;
            w.differs_since = None;
            let seconds = u32::try_from((w.until - now) / 1000).unwrap_or(60).max(60);
            eprintln!(
                "bedussi-hub: frank reports the {side} side {what}, the schedule applied {want}; \
                 sending it again for {seconds} s (resend {} of {MAX_RESENDS})",
                w.resends
            );
            out[i] = Some(Effect { side, level: wanted, seconds });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{LIMITS, alex, at, scheduler};
    use super::*;
    use crate::control::Zone;
    use crate::taps::{Gesture, Tap};

    const SECOND: i64 = 1000;

    fn report(left_on: bool, left_level: i32) -> Option<Report> {
        let side = |on, level| SideReport { is_on: Some(on), target_level: Some(level) };
        Some(Report { priming: Some(false), sides: [side(left_on, left_level), side(false, 27)] })
    }

    /// Alex on the left, in the Night phase (-20) since 23:00, at 01:00 with
    /// frank reporting just that.
    fn mid_night() -> Scheduler {
        let mut s = scheduler(at(8, 0, 59));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.frank_reported(report(true, -20));
        let effects = s.tick(at(8, 1, 0), LIMITS).0;
        assert_eq!(effects.len(), 1, "Night at -20 applied");
        s
    }

    /// Ticks once a second for `seconds` from `from` (exclusive), with
    /// frank reporting `seen` throughout. Returns (seconds after `from`, effect).
    fn watch(s: &mut Scheduler, from: i64, seconds: i64, seen: Option<Report>) -> Vec<(i64, Effect)> {
        s.frank_reported(seen);
        let mut out = Vec::new();
        for t in 1..=seconds {
            for e in s.tick(from + t * SECOND, LIMITS).0 {
                out.push((t, e));
            }
        }
        out
    }

    #[test]
    fn nothing_is_sent_while_frank_agrees() {
        let mut s = mid_night();
        assert_eq!(watch(&mut s, at(8, 1, 0), 3600, report(true, -20)), []);
    }

    #[test]
    fn a_side_frank_switched_off_is_switched_on_again() {
        let mut s = mid_night();
        // frank restarts at 01:10 and comes back with the side off, at 27.
        watch(&mut s, at(8, 1, 0), 600, report(true, -20));
        let sent = watch(&mut s, at(8, 1, 10), 60, report(false, 27));
        assert_eq!(sent.len(), 1, "{sent:?}");
        let (after, e) = sent[0];
        assert_eq!(after * SECOND, PERSIST_MS + SECOND, "only once the difference has lasted");
        // To the night's end (07:30, half an hour after the alarm), not for
        // the length the phase was first sent with.
        let left = (at(8, 7, 30) - at(8, 1, 10) - after * SECOND) / 1000;
        assert_eq!(e, Effect { side: Side::Left, level: Some(-20), seconds: u32::try_from(left).unwrap() });
        // frank takes it: nothing more.
        assert_eq!(watch(&mut s, at(8, 1, 11), 3600, report(true, -20)), []);
    }

    #[test]
    fn a_level_frank_lost_is_sent_again() {
        let mut s = mid_night();
        let sent = watch(&mut s, at(8, 1, 0), 60, report(true, 27));
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].1.level, Some(-20));
        assert!(sent[0].0 * SECOND >= SETTLE_MS + PERSIST_MS, "not before frank's status had time to follow");
    }

    #[test]
    fn a_short_difference_is_not_resent() {
        let mut s = mid_night();
        watch(&mut s, at(8, 1, 0), 60, report(true, -20));
        // Off for 10 s (a status read mid-change), then right again.
        assert_eq!(watch(&mut s, at(8, 1, 1), 10, report(false, -20)), []);
        assert_eq!(watch(&mut s, at(8, 1, 1) + 10 * SECOND, 600, report(true, -20)), []);
    }

    #[test]
    fn resends_are_bounded_and_spaced_out() {
        let mut s = mid_night();
        // frank never takes it, from 01:00 to just before Dawn at 03:00.
        let sent = watch(&mut s, at(8, 1, 0), 2 * 3600 - 1, report(false, 27));
        let times: Vec<i64> = sent.iter().map(|(t, _)| t * SECOND).collect();
        let first = SETTLE_MS + PERSIST_MS;
        let second = first + WAIT_MS[0] + PERSIST_MS;
        let third = second + WAIT_MS[1] + PERSIST_MS;
        assert_eq!(times, [first, second, third], "three resends, each later than the last, then none");
        assert!(sent.iter().all(|(_, e)| e.level == Some(-20) && e.seconds > 0));
        // Dawn is a new level, so a new check: applied, then three resends
        // at most again.
        let sent = watch(&mut s, at(8, 3, 0) - SECOND, 3600, report(false, 27));
        let times: Vec<i64> = sent.iter().map(|(t, _)| (t - 1) * SECOND).collect();
        assert_eq!(times, [0, first, second, third]);
        assert!(sent.iter().all(|(_, e)| e.level == Some(0)));
    }

    #[test]
    fn the_count_starts_again_once_frank_has_agreed_a_while() {
        let mut s = mid_night();
        let mut from = at(8, 1, 0);
        let mut resends = 0;
        // frank drops the side every 15 minutes and takes each resend.
        for _ in 0..6 {
            let sent = watch(&mut s, from, 60, report(false, 27));
            resends += sent.len();
            from += 60 * SECOND;
            assert_eq!(watch(&mut s, from, 14 * 60, report(true, -20)), []);
            from += 14 * 60 * SECOND;
        }
        assert_eq!(resends, 6, "each drop is put right");
    }

    #[test]
    fn a_manual_change_holds() {
        // A level set by hand.
        let mut s = mid_night();
        s.manual(Zone::Left);
        assert_eq!(watch(&mut s, at(8, 1, 0), 3600, report(true, -50)), []);
        // Switched off by hand.
        let mut s = mid_night();
        s.manual(Zone::Left);
        assert_eq!(watch(&mut s, at(8, 1, 0), 3600, report(false, -20)), []);
        // A temperature tap.
        let mut s = mid_night();
        let tap = Tap { side: Side::Left, gesture: Gesture::Double };
        let mut p = alex("left");
        p.taps = Some(crate::taps::SideTaps {
            double: Some(crate::taps::TapAction::Warmer { steps: 1 }),
            ..crate::taps::SideTaps::default()
        });
        s.save_profile(p, LIMITS).unwrap();
        assert!(s.tap(tap, Some(-20), at(8, 1, 0), LIMITS).is_some());
        assert_eq!(watch(&mut s, at(8, 1, 0), 3600, report(true, -10)), []);
        // The next phase is applied as before, and checked again.
        let sent = watch(&mut s, at(8, 2, 0), 3600 + 60, report(true, -10));
        let sent: Vec<_> = sent.iter().map(|(t, e)| (*t, e.level)).collect();
        assert_eq!(sent, [(3600, Some(0)), (3635, Some(0))], "Dawn, then Dawn again since frank still reports -10");
    }

    #[test]
    fn nothing_is_compared_without_a_report() {
        // Shadow mode, or frank not connected: no report.
        let mut s = mid_night();
        assert_eq!(watch(&mut s, at(8, 1, 0), 600, None), []);
        // frank reconnects with the side off: the wait starts then.
        let sent = watch(&mut s, at(8, 1, 10), 60, report(false, 27));
        assert_eq!(sent.iter().map(|(t, _)| t * SECOND).collect::<Vec<_>>(), [PERSIST_MS + SECOND]);
        // What frank does not report is not a difference.
        let mut s = mid_night();
        let unknown = Report { priming: None, sides: [SideReport::default(); 2] };
        assert_eq!(watch(&mut s, at(8, 1, 0), 600, Some(unknown)), []);
        let no_level = Report { priming: None, sides: [SideReport { is_on: Some(true), target_level: None }; 2] };
        assert_eq!(watch(&mut s, at(8, 1, 10), 600, Some(no_level)), []);
    }

    #[test]
    fn nothing_is_resent_while_priming() {
        let mut s = mid_night();
        let mut priming = report(false, 27).unwrap();
        priming.priming = Some(true);
        assert_eq!(watch(&mut s, at(8, 1, 0), 600, Some(priming)), []);
        // Priming ends with the side still off: sent again after the usual wait.
        let sent = watch(&mut s, at(8, 1, 10), 60, report(false, 27));
        assert_eq!(sent.iter().map(|(t, _)| t * SECOND).collect::<Vec<_>>(), [PERSIST_MS + SECOND]);
    }

    #[test]
    fn a_side_the_schedule_left_off_is_never_switched_on() {
        // Outside a night.
        let mut s = scheduler(at(8, 12, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        assert_eq!(watch(&mut s, at(8, 12, 0), 600, report(false, 27)), []);
        // Switched on by hand outside a night, then lost by frank.
        s.turned_on(Zone::Left, at(8, 12, 10));
        s.manual(Zone::Left);
        assert_eq!(watch(&mut s, at(8, 12, 10), 600, report(false, 27)), []);
        // Away: the schedule switched the side off, and it stays off even
        // if frank reports it on.
        let mut s = mid_night();
        let mut p = alex("left");
        p.is_away = true;
        s.save_profile(p, LIMITS).unwrap();
        let sent = watch(&mut s, at(8, 1, 0), 600, report(true, -20));
        assert_eq!(sent.iter().map(|(_, e)| e.seconds).collect::<Vec<_>>(), [0], "off once, never again");
        // The right side has no profile: never touched.
        let mut s = mid_night();
        let sent = watch(&mut s, at(8, 1, 0), 3600, report(true, -20));
        assert!(sent.iter().all(|(_, e)| e.side == Side::Left), "{sent:?}");
    }

    #[test]
    fn pausing_or_deleting_the_profile_ends_the_check() {
        let mut s = mid_night();
        let mut p = alex("left");
        p.is_paused = true;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(watch(&mut s, at(8, 1, 0), 600, report(false, 27)), []);
        let mut s = mid_night();
        s.delete_profile("A1").unwrap();
        assert_eq!(watch(&mut s, at(8, 1, 0), 600, report(false, 27)), []);
    }

    #[test]
    fn the_check_ends_with_the_night() {
        let mut s = mid_night();
        // The alarm rings at 07:00 and the night ends at 07:30, when the
        // schedule switches the side off. frank reports it off from 07:29.
        let sent = watch(&mut s, at(8, 1, 0), 6 * 3600 + 28 * 60, report(true, -20));
        assert!(sent.iter().all(|(_, e)| e.seconds > 0));
        let from = at(8, 7, 28);
        let sent = watch(&mut s, from, 30 * 60, report(false, 27));
        assert!(sent.iter().all(|(_, e)| e.seconds == 0), "only the night's own off: {sent:?}");
    }

    #[test]
    fn cool_fast_and_a_nap_are_checked_too() {
        // Cool fast for 30 minutes at 01:00.
        let mut s = mid_night();
        s.cool_fast(Zone::Left, 30, at(8, 1, 0), LIMITS);
        let sent = watch(&mut s, at(8, 1, 0), 60, report(false, 27));
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0].1.level, Some(-100));
        // Its end hands back to the night, which is checked from then on.
        let sent = watch(&mut s, at(8, 1, 1), 30 * 60, report(true, -100));
        let sent: Vec<_> = sent.iter().map(|(t, e)| (*t, e.level)).collect();
        assert_eq!(sent, [(29 * 60, Some(-20)), (29 * 60 + 35, Some(-20))], "handed back at 01:30, then checked");

        // A 40-minute nap at noon: on, at whatever level the side has.
        let mut s = scheduler(at(8, 12, 0));
        s.save_profile(alex("left"), LIMITS).unwrap();
        s.start_nap("A1", 40, at(8, 12, 0)).unwrap();
        assert_eq!(watch(&mut s, at(8, 12, 0), 300, report(true, 0)), []);
        let sent = watch(&mut s, at(8, 12, 5), 60, report(false, 27));
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!((sent[0].1.level, sent[0].1.seconds), (None, 35 * 60 - 21));
    }

    #[test]
    fn a_resend_frank_missed_is_not_counted_as_a_new_level() {
        let mut s = mid_night();
        let sent = watch(&mut s, at(8, 1, 0), 40, report(false, 27));
        assert_eq!(sent.len(), 1);
        // The send failed: the scheduler thread hands it back, and the next
        // tick sends it again. It is still the first resend.
        s.failed(&[sent[0].1]);
        let again = watch(&mut s, at(8, 1, 0) + 40 * SECOND, 1, report(false, 27));
        assert_eq!(again.len(), 1);
        let later = watch(&mut s, at(8, 1, 0) + 41 * SECOND, 4 * 3600, report(false, 27));
        assert_eq!(later.iter().filter(|(_, e)| e.level == Some(-20)).count(), 2, "two more, not three");
    }

    #[test]
    fn a_clock_jump_moves_the_check_with_it() {
        let mut s = mid_night();
        watch(&mut s, at(8, 1, 0), 60, report(true, -20));
        // The clock was an hour behind.
        s.clock_jumped(3600 * SECOND);
        let sent = watch(&mut s, at(8, 2, 1), 60, report(false, 27));
        assert_eq!(sent.len(), 1, "{sent:?}");
        let left = (at(8, 8, 30) - at(8, 2, 1) - sent[0].0 * SECOND) / 1000;
        assert_eq!(i64::from(sent[0].1.seconds), left, "the same real time left");
    }
}
