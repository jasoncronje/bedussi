//! Replay one case with BEDUSSI_CASE=42 cargo test -j3 -p bedussi-hub seeded_nights.
//! Run the full sweep with cargo test -j3 -p bedussi-hub stress_nights -- --ignored.

use super::Saved;
use crate::control::Zone;
use crate::schedule::tests::{LIMITS, alex, at, scheduler};
use crate::schedule::{Effect, MINUTE_MS, Scheduler};
use frank_proto::Side;
use jiff::Timestamp;

const SEED: u64 = 0xbed0_5510_2026_1213;

// Independent streams keep individual cases replayable when earlier cases change.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % u64::from(bound)) as u32
    }

    fn coin(&mut self) -> bool {
        self.below(2) == 1
    }

    fn sides(&mut self) -> (Zone, Side, Side) {
        if self.coin() {
            (Zone::Left, Side::Left, Side::Right)
        } else {
            (Zone::Right, Side::Right, Side::Left)
        }
    }

    // Exercise both JSON formats and the production restore path without disk I/O.
    fn restart(&mut self, s: &mut Scheduler, saved_at: i64, now: i64) {
        let reboot = self.coin();
        eprintln!("restart {saved_at} -> {now}, reboot={reboot}");
        let saved = Saved {
            boot_id: Some("before".into()),
            saved_at_ms: saved_at,
            last_tick_ms: s.book.last_trusted_ms.or(s.book.catch_up_from),
            state: s.runtime_state(),
        };
        let bytes = serde_json::to_vec(&(&s.stored, saved)).unwrap();
        let (stored, saved) = serde_json::from_slice(&bytes).unwrap();
        *s = Scheduler::new(stored, now);
        s.book.boot_id = Some(if reboot { "after" } else { "before" }.into());
        s.restore(saved, now);
    }
}

fn buzzes(s: &mut Scheduler, sides: &[Side]) {
    let actual = s.take_buzzes();
    assert_eq!(actual.len(), sides.len(), "{actual:?}, wanted {sides:?}");
    for side in sides {
        assert!(actual.iter().any(|b| b.side == *side), "{actual:?}, missing {side:?}");
    }
}

fn alarm(rng: &mut Random) {
    // Independent UTC anchors for LA's missing 02:xx and first 01:xx.
    let (hour, utc) = match rng.below(3) {
        0 => (2, "2026-03-08T10:00:00Z"),
        1 => (1, "2026-11-01T08:00:00Z"),
        _ => (7, "2026-12-12T15:00:00Z"),
    };
    let minute = rng.below(60) as i32;
    let fire = utc.parse::<Timestamp>().unwrap().as_millisecond() + i64::from(minute) * MINUTE_MS;
    let warm = 5 + rng.below(55) as i32;
    let delay = rng.below(61) as i32;
    let start = fire - i64::from(warm) * MINUTE_MS;
    let end = fire + i64::from(delay) * MINUTE_MS;
    let mut s = scheduler(start - 1000);
    let mut p = alex("both");
    p.routines = Some(vec![]);
    p.night.off_after_alarm_minutes = delay;
    p.alarms[0].time.minutes = hour * 60 + minute;
    p.alarms[0].thermal_wake_minutes = warm;
    p.alarms[0].weekdays = if rng.coin() { vec![] } else { (1..=7).collect() };
    s.save_profile(p.clone(), LIMITS).unwrap();
    let (zone, side, partner) = rng.sides();
    let replace_first = rng.coin();
    eprintln!("fire={fire} warm={warm} delay={delay} off={side:?} replace_first={replace_first}");
    p.alarms[0].id = "new".into();
    if replace_first {
        s.save_profile(p.clone(), LIMITS).unwrap();
    }
    s.turned_off(zone, start - 500);
    if !replace_first {
        s.save_profile(p, LIMITS).unwrap();
    }
    let heat = |side, now| Effect {
        side,
        level: Some(30),
        seconds: u32::try_from((end - now) / 1000).unwrap(),
    };
    let effects = s.tick(start, LIMITS).0;
    let eligible = if replace_first {
        std::slice::from_ref(&partner)
    } else {
        &Side::BOTH[..]
    };
    assert_eq!(
        effects,
        eligible.iter().map(|&side| heat(side, start)).collect::<Vec<_>>()
    );
    s.failed(&effects);
    let retry = start + i64::from(1 + rng.below(120)) * 1000;
    if replace_first {
        s.turned_on(zone, retry);
    }
    assert_eq!(s.tick(retry, LIMITS).0, Side::BOTH.map(|side| heat(side, retry)));
    buzzes(&mut s, &[]);
    let late = if rng.coin() { 0 } else { 1680 + rng.below(120) };
    let now = fire + i64::from(late) * 1000;
    rng.restart(&mut s, retry, now);
    assert!(s.tick(now, LIMITS).0.is_empty());
    let failed = s.take_buzzes();
    assert_eq!(failed.iter().map(|b| b.side).collect::<Vec<_>>(), Side::BOTH);
    for buzz in &failed {
        assert_eq!(buzz.seconds, (1800 - late).min(180));
    }
    s.buzz_failed(failed, now);
    if late > 0 && rng.coin() {
        s.tick(fire + 30 * MINUTE_MS, LIMITS);
        buzzes(&mut s, &[]);
    } else {
        snooze(rng, &mut s, now);
    }
    s.tick(fire + 60 * MINUTE_MS, LIMITS);
    buzzes(&mut s, &[]);
}

fn snooze(rng: &mut Random, s: &mut Scheduler, now: i64) {
    let minutes = 1 + rng.below(30) as i32;
    s.snooze_alarm("new", minutes, now).unwrap();
    let due = now + i64::from(minutes) * MINUTE_MS;
    let mut survivors = Side::BOTH.to_vec();
    let mut p = s.stored.profiles[0].clone();

    // Once a side loses this snooze, later edits cannot bring it back.
    for step in 1..=1 + rng.below(6) {
        let time = now + i64::from(step) * 1000;
        let (zone, side, _) = rng.sides();
        let action = rng.below(7);
        eprintln!("snooze={minutes} step={step} action={action} side={side:?} survivors={survivors:?}");
        match action {
            0 => {
                p.is_away = !p.is_away;
                survivors.clear();
            }
            1 => {
                p.alarms.clear();
                survivors.clear();
            }
            2 => {
                p.zone = zone;
                survivors.retain(|s| *s == side);
            }
            3 => {
                s.turned_off(zone, time);
                survivors.retain(|s| *s != side);
            }
            4 => {
                s.stop_alarm("new", time);
                survivors.clear();
            }
            5 => rng.restart(s, time, time),
            _ => p.zone = Zone::Both,
        }
        s.save_profile(p.clone(), LIMITS).unwrap();
        buzzes(s, &[]);
    }
    rng.restart(s, now + 7000, due - 1);
    s.tick(due - 1, LIMITS);
    buzzes(s, &[]);
    s.tick(due, LIMITS);
    buzzes(s, &survivors);
    s.stop_alarm("new", due);
}

fn night(rng: &mut Random) {
    let start = at(7, 21, 30);
    let mut s = scheduler(start - 1000);
    let mut p = alex("both");
    p.night.night_level = if rng.coin() { 0 } else { -20 };
    s.save_profile(p.clone(), LIMITS).unwrap();
    let (zone, side, partner) = rng.sides();
    let off = start + i64::from(rng.below(89)) * MINUTE_MS;
    eprintln!("off={side:?} at {off} night={}", p.night.night_level);
    let initial = s.tick(start, LIMITS).0;
    assert_eq!(initial.len(), 2);
    s.failed(&initial);
    s.turned_off(zone, off);
    if rng.coin() {
        rng.restart(&mut s, off, off + 1000);
    }
    assert!(s.tick(off + 1000, LIMITS).0.iter().all(|e| e.side == partner));
    for (time, level) in [
        (at(7, 23, 0), p.night.night_level),
        (at(8, 3, 0), 0),
        (at(8, 6, 40), 30),
    ] {
        let seconds = u32::try_from((at(8, 7, 30) - time) / 1000).unwrap();
        assert_eq!(
            s.tick(time, LIMITS).0,
            [Effect {
                side: partner,
                level: Some(level),
                seconds
            }]
        );
    }
    s.tick(at(8, 7, 0), LIMITS);
    buzzes(&mut s, &[partner]);
    s.stop_alarm("W1", at(8, 7, 0)).unwrap();
    s.tick(at(8, 7, 30), LIMITS);
    let next = at(8, 22, 0) + i64::from(rng.below(60)) * MINUTE_MS;
    assert_eq!(s.tick(next, LIMITS).0.len(), 2);
    p.zone = zone;
    s.save_profile(p, LIMITS).unwrap();
    assert_eq!(
        s.tick(next + 1000, LIMITS).0,
        [Effect {
            side: partner,
            level: None,
            seconds: 0
        }]
    );
}

fn nap(rng: &mut Random) {
    let start = at(8, 13, 0);
    let mut s = scheduler(start);
    s.save_profile(alex("both"), LIMITS).unwrap();
    s.tick(start, LIMITS);
    let minutes = 20 + rng.below(100) as i32;
    let effects = s.start_nap("A1", minutes, start).unwrap();
    assert_eq!(effects.len(), 2);
    let (zone, side, partner) = rng.sides();
    let jump = (i64::from(rng.below(121)) - 60) * MINUTE_MS;
    let cooling = 1 + rng.below(10) as i32;
    eprintln!("nap={minutes} cool={cooling} off={side:?} jump={jump}");
    let cool_first = rng.coin();
    eprintln!("cool_first={cool_first}");
    if cool_first {
        s.cool_fast(Zone::Both, cooling, start, LIMITS);
    }
    s.turned_off(zone, start);
    s.turned_on(zone, start);
    if !cool_first {
        let other = if side == Side::Left { Zone::Right } else { Zone::Left };
        s.cool_fast(other, cooling, start, LIMITS);
    }
    s.clock_jumped(jump);
    let resume = start + jump + i64::from(cooling) * MINUTE_MS;
    let end = start + jump + i64::from(minutes) * MINUTE_MS;
    rng.restart(&mut s, start + jump, resume);
    let restored = s.tick(resume, LIMITS).0;
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].side, partner);
    assert_eq!(restored[0].level, Some(0));
    assert_eq!(i64::from(restored[0].seconds) * 1000, end - resume);
    s.tick(end - 1, LIMITS);
    buzzes(&mut s, &[]);
    assert_eq!(
        s.tick(end, LIMITS).0,
        [Effect {
            side: partner,
            level: None,
            seconds: 0
        }]
    );
    buzzes(&mut s, &[partner]);
    let id = s.view().alarms[0].id.clone();
    s.snooze_alarm(&id, 5, end).unwrap();
    rng.restart(&mut s, end, end + 5 * MINUTE_MS);
    s.tick(end + 5 * MINUTE_MS, LIMITS);
    buzzes(&mut s, &[partner]);
    s.stop_alarm(&id, end + 5 * MINUTE_MS).unwrap();
}

fn simulate(case: u64) {
    eprintln!("seed={SEED:#x} BEDUSSI_CASE={case}");
    let mut rng = Random(SEED ^ case.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    match case % 3 {
        0 => alarm(&mut rng),
        1 => night(&mut rng),
        _ => nap(&mut rng),
    }
}

#[test]
fn seeded_nights() {
    if let Ok(case) = std::env::var("BEDUSSI_CASE") {
        simulate(case.parse().unwrap());
    } else {
        (0..60).for_each(simulate);
    }
}

#[test]
#[ignore = "extended scheduler sweep"]
fn stress_nights() {
    (0..12_000).for_each(simulate);
}
