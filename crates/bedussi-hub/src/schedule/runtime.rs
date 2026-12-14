//! What the schedule is doing right now, kept across a restart of the hub
//! (PRD 5.10, `docs/notes/crash-recovery.md`).
//!
//! `schedule.json` holds the plan; this file holds the night's progress:
//! the phase and level each profile last applied, Cool
//! fast, warm-ups, alarms ringing or snoozed, skipped and handled wakes,
//! pending commands and the last tick on a trusted clock. The scheduler
//! saves changed state after dispatch. One-time alarms and tap cancellations
//! also save before dispatch, with unsent effects marked pending. The API
//! saves manual alarm and power changes before it replies.
//!
//! On start:
//!
//! - Alarms ringing or snoozed come back while their time lasts. A ringing
//!   one vibrates again at once (frank may have stopped, or rebooted) and
//!   its sound plays again.
//! - An alarm due while the hub was down rings late, while it would still
//!   be ringing ([`super::RING_MS`] after its time).
//! - Cool fast carries on until its end. One that ended while the hub was
//!   down hands back to the night (or nothing, outside one: frank's
//!   duration already switched the side off).
//! - What frank is checked against (`super::watch`) comes back while its
//!   time lasts, after a reboot too: frank then reports the sides off, and
//!   a nap or Cool fast is sent again.
//! - The level a profile applied is kept only when the Pod did not reboot
//!   (same Linux boot id) and it is still the same night. Then a restart
//!   within a phase keeps manual changes until the next phase. After a
//!   reboot, or another night, the current phase is applied again.

use std::collections::BTreeMap;
use std::path::Path;

use frank_proto::Side;
use serde::{Deserialize, Serialize};

use super::{Buzz, Effect, PREVIEW, Phase, RING_MS, Ring, Ringing, Scheduler, side_index, watch};
use crate::files;

pub const FILE: &str = "schedule-runtime.json";

/// Pending effects are sent again after a restart only this soon after
/// they failed; later the phase decides.
const PENDING_FOR_MS: i64 = 15 * 60_000;

/// The Linux boot id, which changes at every boot of the Pod.
#[must_use]
pub fn boot_id() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    #[serde(default)]
    boot_id: Option<String>,
    /// When this was written (Unix ms).
    #[serde(default)]
    saved_at_ms: i64,
    /// The last tick on a trusted clock (Unix ms). Alarms due after it and
    /// before a restart ring late.
    #[serde(default)]
    last_tick_ms: Option<i64>,
    #[serde(flatten)]
    state: State,
}

/// The part compared to decide whether to write.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    /// Profile id → the level its night last applied.
    #[serde(default)]
    applied: BTreeMap<String, i32>,
    /// Missing in older checkpoints, which assumed the current assignments.
    #[serde(default)]
    tick_owners: Option<[Option<String>; 2]>,
    /// Keep the numeric applied map readable by older hubs.
    #[serde(default)]
    applied_phases: BTreeMap<String, Phase>,
    /// Older hubs shared warm-ups across the profile's sides.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    warmups: BTreeMap<String, i64>,
    #[serde(default)]
    wakes: super::wakes::Progress,
    /// Left, right.
    #[serde(default)]
    cool_fast_until_ms: [Option<i64>; 2],
    #[serde(default)]
    before_cooling: [Option<i32>; 2],
    #[serde(default)]
    ringing: Vec<SavedRing>,
    #[serde(default)]
    snoozes: Vec<SavedRing>,
    #[serde(default)]
    pending: Vec<SavedEffect>,
    /// Profile id → the bedtime whose sound was asked for (`bedtime_sound`).
    #[serde(default)]
    bedtime_sounds: BTreeMap<String, i64>,
    /// Per side the schedule left on: what frank is checked against
    /// (`super::watch`).
    #[serde(default)]
    watch: Vec<SavedWatch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedWatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    standalone_profile: Option<String>,
    right: bool,
    level: Option<i32>,
    until_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedRing {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    nap_owner: Option<String>,
    alarm: String,
    vibrates: bool,
    #[serde(default)]
    sound: Option<String>,
    #[serde(default)]
    volume: Option<i32>,
    right: bool,
    intensity: i32,
    pattern: String,
    seconds: u32,
    /// Ringing: when it started. Snoozed: when it rings again.
    at_ms: i64,
    /// Ringing only: it rings until here.
    #[serde(default)]
    until_ms: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedEffect {
    right: bool,
    level: Option<i32>,
    seconds: u32,
}

fn side(right: bool) -> Side {
    if right { Side::Right } else { Side::Left }
}

impl SavedRing {
    fn of(ring: &Ring, buzz: &Buzz, until: Option<i64>) -> SavedRing {
        SavedRing {
            nap_owner: ring.nap_owner.clone(),
            alarm: ring.alarm.clone(),
            vibrates: ring.vibrates,
            sound: ring.sound.clone(),
            volume: ring.volume,
            right: buzz.side == Side::Right,
            intensity: buzz.intensity,
            pattern: buzz.pattern.clone(),
            seconds: buzz.seconds,
            at_ms: buzz.at_ms,
            until_ms: until,
        }
    }

    fn parts(&self) -> (Ring, Buzz) {
        let ring = Ring {
            alarm: self.alarm.clone(),
            nap_owner: self.nap_owner.clone(),
            vibrates: self.vibrates,
            sound: self.sound.clone(),
            volume: self.volume,
        };
        let buzz = Buzz {
            side: side(self.right),
            intensity: self.intensity,
            pattern: self.pattern.clone(),
            seconds: self.seconds,
            at_ms: self.at_ms,
        };
        (ring, buzz)
    }
}

/// What the scheduler keeps about this file.
#[derive(Debug, Default)]
pub struct Book {
    pub(super) boot_id: Option<String>,
    /// The last tick on a trusted clock.
    pub(super) last_trusted_ms: Option<i64>,
    /// Alarms are checked from here (not from the last tick) at the next
    /// trusted tick: the last tick before a restart.
    pub(super) catch_up_from: Option<i64>,
    written: Option<State>,
}

impl Book {
    /// Persist a fresh lower bound after a clock hold or a schedule edit.
    /// Otherwise a restart can replay an alarm from before it was enabled.
    pub(super) fn invalidate(&mut self) {
        self.written = None;
    }
}

impl Scheduler {
    fn runtime_state(&self) -> State {
        let ringing = self
            .ringing
            .iter()
            .filter(|r| r.ring.alarm != PREVIEW)
            .map(|r| SavedRing::of(&r.ring, &r.buzz, Some(r.until)))
            .collect();
        State {
            applied: self.applied.iter().map(|(id, &(_, level))| (id.clone(), level)).collect(),
            tick_owners: Some(self.tick_owners.clone()),
            applied_phases: self.applied.iter().map(|(id, &(phase, _))| (id.clone(), phase)).collect(),
            warmups: BTreeMap::new(),
            wakes: self.wakes.clone(),
            cool_fast_until_ms: self.cool_fast_until,
            before_cooling: self.before_cooling,
            ringing,
            snoozes: self.snoozes.iter().map(|(r, b)| SavedRing::of(r, b, None)).collect(),
            bedtime_sounds: self.sounds.nights.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            pending: self
                .pending
                .iter()
                .flatten()
                .map(|e| SavedEffect { right: e.side == Side::Right, level: e.level, seconds: e.seconds })
                .collect(),
            watch: (self.watcher.sides.iter().zip([false, true]))
                .filter_map(|(w, right)| {
                    let w = w.as_ref()?;
                    Some(SavedWatch {
                        standalone_profile: w.standalone_profile.clone(),
                        right,
                        level: w.level,
                        until_ms: w.until,
                    })
                })
                .collect(),
        }
    }

    /// A one-time alarm or a tap must survive a crash before the sends.
    /// Mark any unsent temperatures as pending until the normal post-send save.
    pub fn save_before_dispatch(&mut self, now: i64, effects: &[Effect]) {
        self.failed(effects);
        self.save_runtime(now);
        self.pending = [None; 2];
    }

    /// Writes the night's progress if it changed since the last write. Call
    /// after the tick's commands went to frank (or failed and were kept).
    pub fn save_runtime(&mut self, now: i64) {
        let Some(path) = self.path.as_ref().map(|p| p.with_file_name(FILE)) else { return };
        let state = self.runtime_state();
        if self.book.written.as_ref() == Some(&state) {
            return;
        }
        let saved = Saved {
            boot_id: self.book.boot_id.clone(),
            saved_at_ms: now,
            last_tick_ms: self.book.last_trusted_ms.or(self.book.catch_up_from),
            state: state.clone(),
        };
        match serde_json::to_vec_pretty(&saved).map_err(std::io::Error::other).and_then(|b| files::write_atomic(&path, &b)) {
            Ok(()) => self.book.written = Some(state),
            Err(e) => eprintln!("bedussi-hub: saving {FILE}: {e}"),
        }
    }

    /// Puts back what `dir/schedule-runtime.json` holds (module docs).
    /// `boot_id` is this boot's ([`boot_id`]). Returns what it restored, for
    /// the log.
    pub fn restore_runtime(&mut self, dir: &Path, boot_id: Option<String>, now: i64) -> Vec<String> {
        self.book.boot_id = boot_id;
        let saved: Option<Saved> = std::fs::read(dir.join(FILE)).ok().and_then(|b| {
            serde_json::from_slice(&b)
                .map_err(|e| eprintln!("bedussi-hub: {FILE} unreadable, ignored: {e}"))
                .ok()
        });
        let Some(saved) = saved else { return Vec::new() };
        let restored = self.restore(saved, now);
        // What is restored is what the file holds now, less what ended.
        self.book.written = None;
        restored
    }

    fn restore(&mut self, saved: Saved, now: i64) -> Vec<String> {
        let mut log = Vec::new();
        let same_boot = saved.boot_id.is_some() && saved.boot_id == self.book.boot_id;
        let st = saved.state;

        // A quiet night can leave a checkpoint hours old. Clamp the search
        // at the first trusted tick, independently of checkpoint age.
        self.book.catch_up_from = saved.last_tick_ms;
        self.tick_owners = st.tick_owners.unwrap_or_else(|| Side::BOTH.map(|side| self.owner(side).map(|p| p.id.clone())));
        self.wakes = st.wakes;
        if let Some(tz) = &self.tz
            && self.wakes.finish_consumed(&mut self.stored, tz)
            && let Err(e) = self.save()
        {
            eprintln!("bedussi-hub: {e}");
        }
        for (id, fire) in st.warmups {
            for side in &mut self.wakes.sides {
                side.warmed.insert(id.clone(), fire);
            }
        }

        for r in &st.ringing {
            let (ring, buzz) = r.parts();
            let Some(until) = r.until_ms.filter(|&u| u > now) else { continue };
            if let Some(id) = &ring.nap_owner {
                let Some(i) = self.index(id) else { continue };
                let p = &mut self.stored.profiles[i];
                if !p.is_running() || !p.zone.sides().contains(&buzz.side) {
                    continue;
                }
                // A crash can leave the original timer in schedule.json after
                // the runtime checkpoint already recorded the ringing wake.
                if let Some(end) = p.nap_end() {
                    if end != until - RING_MS {
                        continue;
                    }
                    p.clear_nap();
                    if let Err(e) = self.save() {
                        eprintln!("bedussi-hub: {e}");
                    }
                }
            }
            log.push(format!("alarm {} rings on until {until}", ring.alarm));
            // `next_ms` now: the next tick vibrates again at once.
            self.ringing.push(Ringing { ring, buzz, until, next_ms: now });
        }
        for r in &st.snoozes {
            let (ring, buzz) = r.parts();
            // A profile edit may have reached schedule.json just before
            // the restart. A consumed one-time alarm can still snooze.
            if !self.owner(buzz.side).is_some_and(|p| {
                p.is_running() && match &ring.nap_owner {
                    Some(id) => id == &p.id && p.nap_end().is_none(),
                    None => p.alarms.iter().any(|a| a.id == ring.alarm && (a.is_enabled || a.weekdays.is_empty())),
                }
            }) {
                continue;
            }
            if buzz.at_ms + RING_MS <= now {
                continue;
            }
            log.push(format!("alarm {} snoozed until {}", ring.alarm, buzz.at_ms));
            self.snoozes.push((ring, buzz));
        }
        // Asked for before the restart: not again that night.
        self.sounds.nights = st.bedtime_sounds.into_iter().collect();

        if same_boot {
            for (id, level) in st.applied {
                let Some(tz) = &self.tz else { continue };
                let Some(p) = self.stored.profiles.iter().find(|p| p.id == id) else { continue };
                let Some(night) = p.night_at(saved.saved_at_ms, tz, &self.stored) else { continue };
                if p.night_at(now, tz, &self.stored) != Some(night) {
                    continue;
                }
                // Older files only recorded the level. Infer the phase before downtime.
                let phase = st.applied_phases.get(&id).copied().or_else(|| {
                    p.target(saved.saved_at_ms, tz, &self.stored).map(|(phase, _)| phase)
                });
                if let Some(phase) = phase {
                    log.push(format!("{:?} keeps {phase:?} level {level} (same night)", p.name));
                    self.applied.insert(id, (phase, level));
                }
            }
            if now - saved.saved_at_ms < PENDING_FOR_MS {
                for e in st.pending {
                    let s = side(e.right);
                    log.push(format!("resends {s:?}: level {:?} for {} s", e.level, e.seconds));
                    self.pending[side_index(s)] = Some(Effect { side: s, level: e.level, seconds: e.seconds });
                }
            }
        } else if !st.applied.is_empty() {
            log.push("the Pod rebooted: the night's phase is applied again".into());
        }

        // After a reboot too: frank comes back with both sides off, and a
        // nap or Cool fast is not applied again by a phase.
        for w in st.watch.iter().filter(|w| w.until_ms > now) {
            let s = side(w.right);
            log.push(format!("checks frank keeps {s:?} on{} until {}", w.level.map_or(String::new(), |l| format!(" at level {l}")), w.until_ms));
            let mut restored = watch::Watch::new(w.level, w.until_ms, now);
            restored.standalone_profile.clone_from(&w.standalone_profile);
            self.watcher.sides[side_index(s)] = Some(restored);
        }

        // Keep expired overrides until the first tick can hand back to
        // a nap or night with the current temperature limits.
        self.cool_fast_until = st.cool_fast_until_ms;
        self.before_cooling = st.before_cooling;
        for s in Side::BOTH {
            if let Some(until) = self.cool_fast_until[side_index(s)].filter(|&end| end > now) {
                log.push(format!("Cool fast on {s:?} until {until}"));
            }
        }
        log
    }
}

#[cfg(test)]
mod stress;

#[cfg(test)]
mod tests {
    use super::super::tests::{LIMITS, alex, at};
    use super::*;
    use crate::control::Zone;

    const BOOT: &str = "boot-1";

    /// A scheduler with `alex` on `zone`, saving to its own directory.
    fn hub(name: &str, zone: &str, now: i64) -> (Scheduler, std::path::PathBuf) {
        let dir = files::test_dir(name);
        let mut s = Scheduler::load(&dir, now).unwrap();
        s.set_time_zone("America/Los_Angeles").unwrap();
        s.save_profile(alex(zone), LIMITS).unwrap();
        s.book.boot_id = Some(BOOT.into());
        (s, dir)
    }

    /// The hub restarts at `now`: a new scheduler from the same files.
    fn restart(dir: &Path, boot: &str, now: i64) -> Scheduler {
        let mut s = Scheduler::load(dir, now).unwrap();
        s.restore_runtime(dir, Some(boot.into()), now);
        s
    }

    /// Ticks like the scheduler thread: tick, then save.
    fn step(s: &mut Scheduler, now: i64) -> Vec<Effect> {
        let (effects, _) = s.tick(now, LIMITS);
        s.save_runtime(now);
        effects
    }

    #[test]
    fn a_running_night_moves_across_schedule_and_runtime_writes() {
        let start = at(7, 23, 0);
        let now = at(7, 23, 1);
        for checkpoint in [false, true] {
            let (mut s, dir) = hub("night-transfer", "left", start);
            assert_eq!(step(&mut s, start)[0].level, Some(-20));
            s.save_profile(alex("right"), LIMITS).unwrap();
            // A crash can also fall between schedule.json and the API checkpoint.
            if checkpoint {
                s.save_runtime(now);
            }
            let mut s = restart(&dir, BOOT, now);
            let effects = s.tick(now, LIMITS).0;
            assert_eq!(effects, [
                Effect { side: Side::Left, level: None, seconds: 0 },
                Effect { side: Side::Right, level: Some(-20), seconds: 509 * 60 },
            ]);
            s.failed(&effects);
            s.save_runtime(now);
            let mut s = restart(&dir, BOOT, now + 1000);
            assert_eq!(step(&mut s, now + 1000), effects);
            let mut s = restart(&dir, BOOT, now + 2000);
            assert!(step(&mut s, now + 2000).is_empty());
            assert!(s.watcher.sides[0].is_none());
            assert_eq!(s.watcher.sides[1].as_ref().unwrap().level, Some(-20));
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn failed_profile_writes_preserve_the_live_night_and_disk() {
        let now = at(8, 7, 0);
        let (mut s, dir) = hub("profile-write-error", "left", at(8, 6, 58));
        step(&mut s, now);
        assert!(s.snooze_alarm("W1", 9, now).is_some());
        let effects = s.start_nap("A1", 20, now).unwrap();
        s.failed(&effects);
        s.save_runtime(now);
        let runtime = s.runtime_state();
        let stored = s.stored.clone();
        let schedule = std::fs::read(dir.join("schedule.json")).unwrap();
        let checkpoint = std::fs::read(dir.join(FILE)).unwrap();
        let mut paused = alex("left");
        paused.is_paused = true;
        let mut incoming = alex("left");
        incoming.id = "B2".into();
        incoming.name = "Sam".into();
        let owners = [crate::control::ProfileConflict { id: "a1".into(), revision: "rev".into() }];

        // Block the atomic writer even when tests run with elevated permissions.
        std::fs::create_dir(dir.join("schedule.tmp")).unwrap();
        for operation in ["save", "claim", "delete"] {
            let result = match operation {
                "save" => s.save_profile(paused.clone(), LIMITS),
                "claim" => s.claim_profile(incoming.clone(), &owners, LIMITS),
                _ => s.delete_profile("a1"),
            };
            assert!(result.unwrap_err().starts_with("saving the schedule:"));
            assert_eq!(s.stored, stored);
            assert_eq!(s.runtime_state(), runtime);
            assert_eq!(s.book.written.as_ref(), Some(&runtime));
            assert_eq!(std::fs::read(dir.join("schedule.json")).unwrap(), schedule);
            assert_eq!(std::fs::read(dir.join(FILE)).unwrap(), checkpoint);
        }

        std::fs::remove_dir(dir.join("schedule.tmp")).unwrap();
        s.claim_profile(incoming, &owners, LIMITS).unwrap();
        assert!(s.snoozes.is_empty());
        assert!(s.stored.profiles[0].nap_end().is_none());
        assert!(s.book.written.is_none());
        s.save_runtime(now);
        let mut restored = restart(&dir, BOOT, now);
        assert!(restored.snoozes.is_empty());
        assert_eq!(restored.owner(Side::Left).unwrap().id, "B2");
        restored.delete_profile("b2").unwrap();
        assert!(Scheduler::load(&dir, now).unwrap().index("B2").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn off_then_on_during_a_shared_nap_keeps_the_new_session() {
        let start = at(8, 14, 0);
        let (mut s, dir) = hub("nap-off-on", "both", start);
        s.start_nap("A1", 30, start).unwrap();
        s.turned_off(Zone::Left, at(8, 14, 5));
        s.manual(Zone::Left);
        s.turned_on(Zone::Left, at(8, 14, 10));
        s.save_runtime(at(8, 14, 10));
        let mut s = restart(&dir, BOOT, at(8, 14, 15));
        assert!(step(&mut s, at(8, 14, 15)).is_empty());
        assert_eq!(step(&mut s, at(8, 14, 30)), [Effect { side: Side::Right, level: None, seconds: 0 }]);
        assert_eq!(s.view().alarms[0].sides, ["right"]);
        assert_eq!(s.take_buzzes().iter().map(|b| b.side).collect::<Vec<_>>(), [Side::Right]);
    }

    #[test]
    fn nap_wake_keeps_its_id_and_remaining_side_across_reboots() {
        let start = at(8, 14, 0);
        let (mut s, dir) = hub("nap-reboot", "both", start);
        s.start_nap("a1", 20, start).unwrap();
        s.turned_off(Zone::Left, at(8, 14, 10));
        s.save_runtime(at(8, 14, 10));
        let now = at(8, 14, 22);
        let mut s = restart(&dir, "boot-2", now);
        let effects = step(&mut s, now);
        assert_eq!(effects, [Effect { side: Side::Right, level: None, seconds: 0 }]);
        let alarms = s.view().alarms;
        assert_eq!(alarms.len(), 1);
        let id = &alarms[0].id;
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        let wire = serde_json::to_value(&alarms[0]).unwrap();
        assert_eq!(wire["profileId"], "A1");
        assert_eq!(wire["isNap"], true);
        assert_eq!(alarms[0].sides, ["right"]);
        assert_eq!(alarms[0].ringing_until_ms, Some(at(8, 14, 50)));
        assert_eq!(s.alarm_sound(now).unwrap().sound, crate::speaker::CHIMES);
        assert_eq!(s.take_buzzes()[0].side, Side::Right);

        let mut s = restart(&dir, "boot-3", now);
        step(&mut s, now);
        assert_eq!(s.view().alarms, alarms);
        assert_eq!(s.take_buzzes().len(), 1);
        s.snooze_alarm(&id.to_lowercase(), 9, now).unwrap();
        s.save_runtime(now);
        let mut s = restart(&dir, "boot-4", at(8, 14, 25));
        let snoozed = &s.view().alarms[0];
        assert_eq!(&snoozed.id, id);
        assert!(snoozed.is_nap);
        assert_eq!(snoozed.profile_id.as_deref(), Some("A1"));
        assert_eq!(snoozed.snoozed_until_ms, Some(at(8, 14, 31)));
        assert!(s.alarm_sound(now).is_none());
        step(&mut s, at(8, 14, 31));
        assert_eq!(&s.view().alarms[0].id, id);
        assert_eq!(s.take_buzzes()[0].side, Side::Right);
        s.stop_alarm(id, at(8, 14, 32)).unwrap();
        s.save_runtime(at(8, 14, 32));
        let mut s = restart(&dir, "boot-5", at(8, 14, 33));
        step(&mut s, at(8, 14, 33));
        assert!(s.view().alarms.is_empty());
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn nap_checkpoint_prevents_replay_after_an_interrupted_schedule_write() {
        let start = at(8, 14, 0);
        let (mut s, dir) = hub("nap-checkpoint", "both", start);
        s.start_nap("A1", 20, start).unwrap();
        let old = s.stored.clone();
        step(&mut s, at(8, 14, 20));
        let alarms = s.view().alarms;
        assert_eq!(alarms[0].sides, ["left", "right"]);
        s.stored = old;
        s.save().unwrap();
        let mut s = restart(&dir, "boot-2", at(8, 14, 21));
        step(&mut s, at(8, 14, 21));
        assert_eq!(s.view().alarms, alarms);
        assert_eq!(s.take_buzzes().len(), 2);
        assert!(s.view().profiles[0].nap_ends_at.is_none());
    }

    #[test]
    fn a_quiet_night_recovers_once_even_if_the_first_boot_waits_for_time() {
        let (mut s, dir) = hub("rt-quiet", "left", at(8, 5, 59));
        let mut p = alex("left");
        p.alarms[0].thermal_wake_minutes = 0;
        s.save_profile(p, LIMITS).unwrap();
        step(&mut s, at(8, 6, 0));
        step(&mut s, at(8, 7, 0) - 1000);
        let mut s = restart(&dir, "boot-2", at(8, 7, 0) + 1000);
        s.hold(at(8, 7, 1));
        s.save_runtime(at(8, 7, 1));
        let mut s = restart(&dir, "boot-3", at(8, 7, 2));
        step(&mut s, at(8, 7, 2));
        assert_eq!(s.take_buzzes().len(), 1);
        assert_eq!(s.view().alarm_ringing_until_ms[0], Some(at(8, 7, 30)));
        s.stop_alarm("W1", at(8, 7, 3));
        s.save_runtime(at(8, 7, 3));
        let mut s = restart(&dir, BOOT, at(8, 7, 4));
        step(&mut s, at(8, 7, 4));
        assert!(s.take_buzzes().is_empty());
        assert!(s.view().alarms.is_empty());
    }

    #[test]
    fn off_survives_a_restart_and_reboot_without_muting_the_partner() {
        for boot in [BOOT, "boot-2"] {
            let (mut s, dir) = hub("rt-off", "both", at(8, 1, 0));
            step(&mut s, at(8, 1, 1));
            s.turned_off(Zone::Left, at(8, 1, 2));
            s.save_runtime(at(8, 1, 2));
            let mut s = restart(&dir, boot, at(8, 1, 3));
            for time in [at(8, 1, 3), at(8, 3, 0), at(8, 6, 40)] {
                let effects = step(&mut s, time);
                assert!(effects.iter().all(|e| e.side == Side::Right));
            }
            assert_eq!(s.next_alarms(at(8, 6, 41)), [Some(at(9, 7, 0)), Some(at(8, 7, 0))]);
            step(&mut s, at(8, 7, 0));
            assert_eq!(s.take_buzzes().iter().map(|b| b.side).collect::<Vec<_>>(), [Side::Right]);
        }
    }

    #[test]
    fn a_failed_clear_retries_only_while_the_cancelled_side_can_still_vibrate() {
        let (mut s, dir) = hub("rt-clear", "both", at(8, 6, 59));
        step(&mut s, at(8, 7, 0));
        assert_eq!(s.take_buzzes().len(), 2);
        let off = at(8, 7, 1);
        assert!(s.turned_off(Zone::Left, off));
        s.save_runtime(off);
        let mut s = restart(&dir, BOOT, off + 1000);
        for now in [off + 1000, off + 2000] {
            assert!(s.retry_alarm_clear(now));
            step(&mut s, now);
            let buzzes = s.take_buzzes();
            assert_eq!(buzzes.len(), 1);
            assert_eq!(buzzes[0].side, Side::Right);
        }
        assert!(!s.retry_alarm_clear(off + 180_000));
        s.alarm_cleared();
        s.save_runtime(off + 2000);
        let mut s = restart(&dir, BOOT, off + 3000);
        assert!(!s.retry_alarm_clear(off + 3000));
    }

    #[test]
    fn a_crash_between_one_time_writes_resumes_only_the_original_wake() {
        let (mut s, dir) = hub("rt-once-crash", "left", at(8, 6, 59));
        let mut p = alex("left");
        p.alarms[0].weekdays.clear();
        s.save_profile(p, LIMITS).unwrap();
        let path = dir.join("schedule.json");
        let before = std::fs::read(&path).unwrap();
        s.tick(at(8, 7, 0), LIMITS);
        // Only the first file reached disk.
        std::fs::write(&path, before).unwrap();
        let mut s = restart(&dir, BOOT, at(8, 7, 1));
        step(&mut s, at(8, 7, 1));
        assert_eq!(s.take_buzzes().len(), 1);
        assert_eq!(s.next_alarms(at(8, 7, 1)), [None, None]);
        let recovered = Scheduler::load(&dir, at(8, 7, 1)).unwrap();
        assert!(!recovered.view().profiles[0].alarms[0].is_enabled);
        assert_eq!(recovered.scheduled_seconds(recovered.owner(Side::Left), Side::Left, at(8, 7, 1)), Some(29 * 60));
        let mut p = s.view().profiles.remove(0);
        p.alarms[0].is_enabled = true;
        s.save_profile(p, LIMITS).unwrap();
        s.save_runtime(at(8, 7, 2));
        let s = restart(&dir, BOOT, at(8, 7, 3));
        assert_eq!(s.next_alarms(at(8, 7, 3))[0], Some(at(9, 7, 0)));
    }

    #[test]
    fn a_one_time_snooze_keeps_only_the_side_that_is_still_on() {
        let (mut s, dir) = hub("rt-once", "both", at(8, 6, 59));
        let mut p = alex("both");
        p.alarms[0].weekdays.clear();
        s.save_profile(p, LIMITS).unwrap();
        step(&mut s, at(8, 7, 0));
        s.snooze_alarm("W1", 9, at(8, 7, 1));
        s.turned_off(Zone::Left, at(8, 7, 2));
        s.save_runtime(at(8, 7, 2));
        let mut s = restart(&dir, "boot-2", at(8, 7, 5));
        assert_eq!(s.next_alarms(at(8, 7, 5)), [None, Some(at(8, 7, 10))]);
        step(&mut s, at(8, 7, 39));
        let buzzes = s.take_buzzes();
        assert_eq!(buzzes.len(), 1);
        assert_eq!((buzzes[0].side, buzzes[0].seconds), (Side::Right, 60));
    }

    #[test]
    fn a_restart_mid_night_sends_nothing_and_keeps_a_manual_change() {
        let (mut s, dir) = hub("rt-mid-night", "left", at(8, 0, 0));
        assert_eq!(step(&mut s, at(8, 1, 0)).len(), 1, "Night at -20 applied");
        // Set to -50 by hand at 01:30; the hub is killed at 02:00.
        s.manual(Zone::Left);
        step(&mut s, at(8, 1, 30));
        let mut s = restart(&dir, BOOT, at(8, 2, 0));
        for m in 0..10 {
            assert!(step(&mut s, at(8, 2, m)).is_empty(), "nothing sent at 02:{m:02}");
        }
        // Dawn at 03:00 still comes.
        assert_eq!(step(&mut s, at(8, 3, 0))[0].level, Some(0));
    }

    #[test]
    fn restart_respects_equal_level_boundaries_with_and_without_saved_phases() {
        for legacy in [false, true] {
            let now = at(7, 22, 30);
            let (mut s, dir) = hub("rt-equal-level", "left", now);
            let mut p = alex("left");
            p.night.night_level = 0;
            s.save_profile(p, LIMITS).unwrap();
            step(&mut s, now);
            s.manual(Zone::Left);
            s.save_runtime(now);
            let file = dir.join(FILE);
            let mut saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            assert_eq!(saved["applied"]["A1"], 0);
            assert_eq!(saved["appliedPhases"]["A1"], "bedtime");
            if legacy {
                saved.as_object_mut().unwrap().remove("appliedPhases");
                std::fs::write(&file, serde_json::to_vec(&saved).unwrap()).unwrap();
            }
            let mut s = restart(&dir, BOOT, at(7, 22, 45));
            assert!(s.tick(at(7, 22, 45), LIMITS).0.is_empty());
            let mut s = restart(&dir, BOOT, at(7, 23, 5));
            assert_eq!(step(&mut s, at(7, 23, 5))[0].level, Some(0));
            let mut s = restart(&dir, BOOT, at(7, 23, 6));
            assert!(step(&mut s, at(7, 23, 6)).is_empty());
        }
    }

    #[test]
    fn a_restart_never_switches_a_side_off() {
        // Outside a night, mid-night, Away, paused: nothing on the first ticks.
        for (now, away, paused) in [
            (at(8, 12, 0), false, false),
            (at(8, 1, 0), false, false),
            (at(8, 1, 0), true, false),
            (at(8, 1, 0), false, true),
        ] {
            let (mut s, dir) = hub("rt-no-off", "both", now - 60_000);
            let mut p = alex("both");
            p.is_away = away;
            p.is_paused = paused;
            s.save_profile(p, LIMITS).unwrap();
            step(&mut s, now - 60_000);
            for boot in [BOOT, "boot-2"] {
                let mut s = restart(&dir, boot, now);
                for t in 0..5 {
                    let effects = step(&mut s, now + t * 1000);
                    assert!(effects.iter().all(|e| e.seconds > 0), "{boot} away={away} paused={paused}: {effects:?}");
                }
            }
        }
    }

    #[test]
    fn after_a_reboot_the_phase_is_applied_again() {
        let (mut s, dir) = hub("rt-reboot", "left", at(8, 0, 0));
        step(&mut s, at(8, 1, 0));
        let mut s = restart(&dir, "boot-2", at(8, 2, 0));
        let effects = step(&mut s, at(8, 2, 0));
        assert_eq!(effects.len(), 1);
        assert_eq!((effects[0].level, effects[0].seconds > 0), (Some(-20), true));
    }

    #[test]
    fn the_next_night_applies_its_phase_after_a_restart() {
        // Saved on Monday night; restarted on Tuesday night in the same boot.
        let (mut s, dir) = hub("rt-next-night", "left", at(7, 22, 59));
        step(&mut s, at(7, 23, 0));
        let mut s = restart(&dir, BOOT, at(8, 23, 0));
        assert_eq!(step(&mut s, at(8, 23, 0))[0].level, Some(-20));
    }

    #[test]
    fn a_ringing_alarm_rings_on_after_a_restart() {
        let (mut s, dir) = hub("rt-ringing", "left", at(8, 6, 59));
        step(&mut s, at(8, 7, 0));
        assert_eq!(s.take_buzzes().len(), 1);
        for boot in [BOOT, "boot-2"] {
            let mut s = restart(&dir, boot, at(8, 7, 2));
            assert_eq!(s.view().alarm_ringing_until_ms, [Some(at(8, 7, 30)), None]);
            assert_eq!(s.alarm_sound(at(8, 7, 2)), None, "alex's alarm has no sound");
            step(&mut s, at(8, 7, 2));
            let buzzes = s.take_buzzes();
            assert_eq!((buzzes.len(), buzzes[0].at_ms, buzzes[0].pattern.as_str()), (1, at(8, 7, 2), "double"));
            // And it still stops.
            assert!(s.stop_alarm("W1", at(8, 7, 3)).is_some());
        }
        // Rung out while the hub was down: nothing.
        let mut s = restart(&dir, BOOT, at(8, 7, 31));
        assert_eq!(s.view().alarms, []);
        step(&mut s, at(8, 7, 31));
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn a_ringing_alarms_sound_plays_again() {
        let (mut s, dir) = hub("rt-sound", "left", at(8, 6, 59));
        let mut p = alex("left");
        p.alarms[0].sound_id = Some("chimes".into());
        s.save_profile(p, LIMITS).unwrap();
        step(&mut s, at(8, 7, 0));
        let s = restart(&dir, BOOT, at(8, 7, 5));
        let sound = s.alarm_sound(at(8, 7, 5)).unwrap();
        assert_eq!((sound.alarm.as_str(), sound.until_ms), ("W1", at(8, 7, 30)));
    }

    #[test]
    fn a_snoozed_alarm_rings_again_after_a_restart() {
        let (mut s, dir) = hub("rt-snooze", "left", at(8, 6, 59));
        step(&mut s, at(8, 7, 0));
        s.snooze_alarm("W1", 9, at(8, 7, 1));
        step(&mut s, at(8, 7, 1));
        s.take_buzzes();
        let mut s = restart(&dir, "boot-2", at(8, 7, 5));
        assert_eq!(s.view().alarms[0].snoozed_until_ms, Some(at(8, 7, 10)));
        step(&mut s, at(8, 7, 9));
        assert!(s.take_buzzes().is_empty());
        step(&mut s, at(8, 7, 10));
        assert_eq!(s.take_buzzes().len(), 1);
    }

    #[test]
    fn a_stopped_alarm_stays_stopped_after_a_restart() {
        let (mut s, dir) = hub("rt-stopped", "left", at(8, 6, 59));
        step(&mut s, at(8, 7, 0));
        s.stop_alarm("W1", at(8, 7, 1));
        step(&mut s, at(8, 7, 1));
        let mut s = restart(&dir, BOOT, at(8, 7, 3));
        step(&mut s, at(8, 7, 3));
        assert!(s.take_buzzes().is_empty());
        assert_eq!(s.view().alarms, []);
    }

    #[test]
    fn an_alarm_due_while_the_hub_was_down_rings_late() {
        let (mut s, dir) = hub("rt-missed", "left", at(8, 6, 50));
        step(&mut s, at(8, 6, 58));
        // Down from 06:58 to 07:02 (a reboot).
        let mut s = restart(&dir, "boot-2", at(8, 7, 2));
        step(&mut s, at(8, 7, 2));
        let buzzes = s.take_buzzes();
        assert_eq!((buzzes.len(), buzzes[0].at_ms), (1, at(8, 7, 2)));
        assert_eq!(s.view().alarm_ringing_until_ms, [Some(at(8, 7, 30)), None]);
        // Down past its ringing time: not rung.
        let (mut s, dir) = hub("rt-missed-long", "left", at(8, 6, 50));
        step(&mut s, at(8, 6, 58));
        let mut s = restart(&dir, BOOT, at(8, 7, 31));
        step(&mut s, at(8, 7, 31));
        assert!(s.take_buzzes().is_empty());
    }

    #[test]
    fn catch_up_waits_for_a_trusted_clock() {
        let (mut s, dir) = hub("rt-untrusted", "left", at(8, 6, 50));
        step(&mut s, at(8, 6, 58));
        let mut s = restart(&dir, "boot-2", at(8, 7, 1));
        // After a reboot the clock waits for NTP a while.
        for m in 1..4 {
            s.hold(at(8, 7, m));
        }
        step(&mut s, at(8, 7, 4));
        assert_eq!(s.take_buzzes().len(), 1);
    }

    #[test]
    fn cool_fast_restores_the_nap_after_a_restart_during_or_after_cooling() {
        for minute in [3, 12] {
            let start = at(8, 12, 0);
            let (mut s, dir) = hub("rt-cooling-nap", "left", start);
            s.start_nap("A1", 30, start).unwrap();
            s.frank_reported(frank(true, 23));
            s.cool_fast(Zone::Left, 10, start, LIMITS);
            s.save_runtime(start);
            let mut s = restart(&dir, "boot-2", at(8, 12, minute));
            if minute < 10 {
                assert!(step(&mut s, at(8, 12, minute)).is_empty());
            }
            let resume = minute.max(10);
            let effects = step(&mut s, at(8, 12, resume));
            let seconds = u32::try_from(30 - resume).unwrap() * 60;
            assert_eq!(effects, [Effect { side: Side::Left, level: Some(23), seconds }]);
        }
    }

    #[test]
    fn cooling_across_equal_phases_restores_only_the_cooled_side() {
        let start = at(7, 22, 55);
        let (mut s, dir) = hub("cool-equal", "both", start);
        let mut p = alex("both");
        p.night.night_level = p.night.bedtime_level;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(step(&mut s, start).len(), 2);
        s.manual(Zone::Right);
        s.cool_fast(Zone::Left, 10, start, LIMITS);
        s.save_runtime(start);

        let mut s = restart(&dir, BOOT, at(7, 22, 59));
        assert!(step(&mut s, at(7, 22, 59)).is_empty());
        // The new phase resets the manual change, but cooling still owns the left.
        let night = step(&mut s, at(7, 23, 0));
        assert_eq!(night.len(), 1);
        assert_eq!((night[0].side, night[0].level), (Side::Right, Some(0)));
        s.manual(Zone::Right);
        let resumed = step(&mut s, at(7, 23, 5));
        assert_eq!(resumed.len(), 1);
        assert_eq!((resumed[0].side, resumed[0].level), (Side::Left, Some(0)));
    }

    #[test]
    fn cool_fast_carries_on_or_hands_back() {
        let (mut s, dir) = hub("rt-cool", "left", at(8, 0, 59));
        step(&mut s, at(8, 1, 0));
        s.cool_fast(Zone::Left, 30, at(8, 1, 0), LIMITS);
        step(&mut s, at(8, 1, 0));
        // Restarted during it: it carries on, nothing sent.
        let mut s2 = restart(&dir, BOOT, at(8, 1, 10));
        assert!(step(&mut s2, at(8, 1, 10)).is_empty());
        assert_eq!(s2.view().cool_fast_until_ms, [Some(at(8, 1, 30)), None]);
        // Ended while the hub was down: back to the night at once.
        let mut s3 = restart(&dir, BOOT, at(8, 1, 40));
        assert_eq!(step(&mut s3, at(8, 1, 40))[0].level, Some(-20));
        assert_eq!(step(&mut s2, at(8, 1, 30))[0].level, Some(-20), "hands back at its end");
    }

    fn frank(left_on: bool, left_level: i32) -> Option<watch::Report> {
        let side = |on, level| watch::SideReport { is_on: Some(on), target_level: Some(level) };
        Some(watch::Report { priming: Some(false), sides: [side(left_on, left_level), side(false, 27)] })
    }

    /// Ticks once a second for a minute from `from`, frank reporting `seen`.
    fn minute(s: &mut Scheduler, from: i64, seen: Option<watch::Report>) -> Vec<Effect> {
        s.frank_reported(seen);
        (1..=60).flat_map(|t| step(s, from + t * 1000)).collect()
    }

    #[test]
    fn frank_is_still_checked_after_a_restart() {
        let (mut s, dir) = hub("rt-watch", "left", at(8, 0, 0));
        step(&mut s, at(8, 1, 0));
        // Killed: frank kept the side, nothing is sent.
        let mut s = restart(&dir, BOOT, at(8, 2, 0));
        assert!(minute(&mut s, at(8, 2, 0), frank(true, -20)).is_empty());
        // frank restarts on its own later and drops the side: sent again,
        // to the night's end.
        let sent = minute(&mut s, at(8, 2, 1), frank(false, 27));
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!((sent[0].level, sent[0].seconds), (Some(-20), u32::try_from((at(8, 7, 30) - at(8, 2, 1)) / 1000 - 21).unwrap()));
    }

    #[test]
    fn a_manual_change_still_holds_after_a_restart() {
        let (mut s, dir) = hub("rt-watch-manual", "left", at(8, 0, 0));
        step(&mut s, at(8, 1, 0));
        // Switched off by hand at 01:30, killed at 02:00.
        s.manual(Zone::Left);
        step(&mut s, at(8, 1, 30));
        let mut s = restart(&dir, BOOT, at(8, 2, 0));
        assert!(minute(&mut s, at(8, 2, 0), frank(false, -20)).is_empty(), "stays off");
    }

    #[test]
    fn cool_fast_and_a_nap_come_back_after_a_reboot() {
        // Cool fast for 30 minutes at noon, outside a night; the Pod
        // reboots and frank comes back with both sides off.
        let (mut s, dir) = hub("rt-watch-cool", "left", at(8, 11, 59));
        step(&mut s, at(8, 12, 0));
        s.cool_fast(Zone::Left, 30, at(8, 12, 0), LIMITS);
        step(&mut s, at(8, 12, 0));
        let mut s = restart(&dir, "boot-2", at(8, 12, 5));
        // Until frank is connected nothing is compared.
        assert!(minute(&mut s, at(8, 12, 5), None).is_empty());
        let sent = minute(&mut s, at(8, 12, 6), frank(false, 27));
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!((sent[0].level, sent[0].seconds), (Some(-100), 24 * 60 - 21));

        // A 40-minute nap.
        let (mut s, dir) = hub("rt-watch-nap", "left", at(8, 11, 59));
        s.start_nap("A1", 40, at(8, 12, 0)).unwrap();
        step(&mut s, at(8, 12, 0));
        let mut s = restart(&dir, "boot-2", at(8, 12, 5));
        let sent = minute(&mut s, at(8, 12, 5), frank(false, 27));
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!((sent[0].level, sent[0].seconds > 0), (None, true));
        // Back long after its end: nothing.
        let mut s = restart(&dir, "boot-3", at(8, 13, 0));
        assert!(minute(&mut s, at(8, 13, 0), frank(false, 27)).iter().all(|e| e.seconds == 0));
    }

    #[test]
    fn a_runtime_file_from_before_the_check_still_loads() {
        let (mut s, dir) = hub("rt-watch-old", "left", at(8, 0, 0));
        step(&mut s, at(8, 1, 0));
        let file = dir.join(FILE);
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(v["watch"][0]["level"], -20);
        v.as_object_mut().unwrap().remove("watch");
        std::fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
        let mut s = restart(&dir, BOOT, at(8, 2, 0));
        assert!(minute(&mut s, at(8, 2, 0), frank(false, 27)).is_empty(), "no check until the next phase");
    }

    #[test]
    fn a_legacy_checkpoint_preserves_a_shared_warmup_on_both_sides() {
        let (mut s, dir) = hub("rt-legacy-warmup", "both", at(8, 6, 39));
        step(&mut s, at(8, 6, 40));
        let file = dir.join(FILE);
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("wakes");
        v["warmups"] = serde_json::json!({"W1": at(8, 7, 0)});
        std::fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
        let mut s = restart(&dir, BOOT, at(8, 6, 45));
        assert!(step(&mut s, at(8, 6, 45)).is_empty());
        step(&mut s, at(8, 7, 0));
        assert_eq!(s.take_buzzes().len(), 2);
    }

    #[test]
    fn away_replaces_only_the_standalone_owners_retry_after_restart() {
        let (mut s, dir) = hub("rt-away-partner", "left", at(8, 6, 39));
        let mut p = alex("left");
        p.routines = Some(vec![]);
        s.save_profile(p.clone(), LIMITS).unwrap();
        let mut partner = p.clone();
        partner.zone = Zone::Right;
        partner.id = "B2".into();
        partner.name = "Sam".into();
        partner.alarms[0].id = "W2".into();
        s.save_profile(partner, LIMITS).unwrap();
        let heat = step(&mut s, at(8, 6, 40));
        assert_eq!(heat.len(), 2);
        s.failed(&heat);
        s.save_runtime(at(8, 6, 40));
        p.is_away = true;
        s.save_profile(p, LIMITS).unwrap();

        let mut s = restart(&dir, BOOT, at(8, 6, 41));
        let off = Effect { side: Side::Left, level: None, seconds: 0 };
        assert_eq!(step(&mut s, at(8, 6, 41)), [off, Effect { seconds: 49 * 60, ..heat[1] }]);
        assert!(s.watcher.sides[0].is_none());
        assert!(s.watcher.sides[1].is_some());
        assert!(s.pending.iter().all(Option::is_none));
        s.failed(&[off]);
        assert_eq!(step(&mut s, at(8, 6, 42)), [off]);
        assert!(step(&mut s, at(8, 7, 0)).is_empty());
        assert_eq!(s.take_buzzes().iter().map(|b| b.side).collect::<Vec<_>>(), [Side::Right]);
    }

    #[test]
    fn away_stops_standalone_heat_after_fire_until_the_timer_expires() {
        let (mut s, dir) = hub("rt-away-fired", "both", at(8, 6, 39));
        let mut p = alex("both");
        p.routines = Some(vec![]);
        s.save_profile(p.clone(), LIMITS).unwrap();
        assert_eq!(step(&mut s, at(8, 6, 40)).len(), 2);
        step(&mut s, at(8, 7, 0));
        s.manual(Zone::Left);
        step(&mut s, at(8, 7, 30) - 30_000);
        let mut s = restart(&dir, BOOT, at(8, 7, 30) - 20_000);
        p.is_away = true;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(step(&mut s, at(8, 7, 30) - 10_000), [Effect { side: Side::Right, level: None, seconds: 0 }]);
        assert!(s.watcher.sides.iter().all(Option::is_none));
        assert!(step(&mut s, at(8, 7, 30)).is_empty());
    }

    #[test]
    fn standalone_warmup_keeps_its_deadline_across_a_restart() {
        let (mut s, dir) = hub("rt-standalone", "left", at(8, 6, 39));
        let mut p = alex("left");
        p.routines = Some(vec![]);
        p.night.off_after_alarm_minutes = 10;
        s.save_profile(p, LIMITS).unwrap();
        let effects = s.tick(at(8, 6, 40), LIMITS).0;
        assert_eq!(effects[0].seconds, 30 * 60);
        s.failed(&effects);
        s.save_runtime(at(8, 6, 40));

        let mut s = restart(&dir, BOOT, at(8, 6, 45));
        let retry = step(&mut s, at(8, 6, 45));
        assert_eq!(retry[0].seconds, 25 * 60);
        let mut s = restart(&dir, BOOT, at(8, 7, 10));
        assert!(minute(&mut s, at(8, 7, 10), frank(false, 27)).is_empty());
    }

    #[test]
    fn dawn_on_a_late_tick_preserves_one_time_alarm_heat_and_shutoff() {
        let (mut s, dir) = hub("late-dawn", "left", at(8, 6, 39));
        let mut p = alex("left");
        p.alarms[0].weekdays.clear();
        p.night.dawn_after_minutes = 480;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(step(&mut s, at(8, 6, 40))[0].level, Some(30));
        let fire = at(8, 7, 0);
        step(&mut s, fire - 500);
        let mut s = restart(&dir, BOOT, fire + 500);
        assert!(step(&mut s, fire + 500).is_empty());
        assert_eq!(s.take_buzzes().len(), 1);
        assert!(step(&mut s, at(8, 7, 29)).is_empty());
        assert_eq!(step(&mut s, at(8, 7, 30)), [Effect { side: Side::Left, level: None, seconds: 0 }]);
    }

    #[test]
    fn dawn_preserves_alarm_heat_across_a_restart() {
        let (mut s, dir) = hub("rt-dawn", "both", at(8, 6, 39));
        let mut p = alex("both");
        p.night.dawn_after_minutes = 470;
        s.save_profile(p, LIMITS).unwrap();
        assert_eq!(step(&mut s, at(8, 6, 40)).len(), 2);
        s.turned_off(Zone::Left, at(8, 6, 41));
        s.save_runtime(at(8, 6, 41));
        let mut s = restart(&dir, BOOT, at(8, 6, 51));
        assert!(step(&mut s, at(8, 6, 51)).is_empty());
        assert!(step(&mut s, at(8, 7, 0)).is_empty());
        assert_eq!(s.take_buzzes().iter().map(|b| b.side).collect::<Vec<_>>(), [Side::Right]);
    }

    #[test]
    fn dawn_ignores_a_warmup_removed_since_the_last_checkpoint() {
        let (mut s, dir) = hub("rt-dawn-edit", "left", at(8, 6, 39));
        let mut p = alex("left");
        p.night.dawn_after_minutes = 470;
        s.save_profile(p.clone(), LIMITS).unwrap();
        step(&mut s, at(8, 6, 40));
        p.alarms[0].thermal_wake_minutes = 0;
        s.save_profile(p, LIMITS).unwrap();
        let mut s = restart(&dir, BOOT, at(8, 6, 51));
        assert_eq!(step(&mut s, at(8, 6, 51))[0].level, Some(0));
    }

    #[test]
    fn dawn_recovers_alarm_heat_after_a_pod_reboot() {
        let (mut s, dir) = hub("rt-dawn-reboot", "left", at(8, 6, 39));
        let mut p = alex("left");
        p.night.dawn_after_minutes = 470;
        s.save_profile(p, LIMITS).unwrap();
        step(&mut s, at(8, 6, 40));
        let mut s = restart(&dir, "boot-2", at(8, 6, 51));
        let effects = minute(&mut s, at(8, 6, 51), frank(false, 27));
        assert_eq!(effects.iter().map(|e| e.level).collect::<Vec<_>>(), [Some(30)]);
    }

    #[test]
    fn a_warm_up_is_not_sent_twice() {
        let (mut s, dir) = hub("rt-warmup", "left", at(8, 6, 39));
        assert_eq!(step(&mut s, at(8, 6, 40))[0].level, Some(30));
        let mut s = restart(&dir, BOOT, at(8, 6, 45));
        assert!(step(&mut s, at(8, 6, 45)).is_empty());
    }

    #[test]
    fn off_discards_a_queued_temperature_retry_even_after_a_restart() {
        let now = at(7, 23, 0);
        let (mut s, dir) = hub("rt-off-retry", "both", now - 1000);
        let effects = s.tick(now, LIMITS).0;
        s.failed(&effects);
        s.save_runtime(now);
        s.turned_off(Zone::Left, now + 2000);
        s.save_runtime(now + 2000);
        let mut s = restart(&dir, BOOT, now + 5000);
        assert_eq!(step(&mut s, now + 10000), [effects[1]]);
    }

    #[test]
    fn effects_frank_missed_are_sent_after_a_restart() {
        let (mut s, dir) = hub("rt-pending", "left", at(8, 0, 59));
        let effects = step(&mut s, at(8, 1, 0));
        s.failed(&effects);
        s.save_runtime(at(8, 1, 0));
        let mut s = restart(&dir, BOOT, at(8, 1, 1));
        assert_eq!(step(&mut s, at(8, 1, 1)), effects);
    }

    #[test]
    fn writes_only_on_change() {
        let (mut s, dir) = hub("rt-writes", "left", at(8, 0, 59));
        step(&mut s, at(8, 1, 0));
        let file = dir.join(FILE);
        std::fs::remove_file(&file).unwrap();
        step(&mut s, at(8, 1, 1));
        assert!(!file.exists());
        s.manual(Zone::Left);
        s.cool_fast(Zone::Left, 5, at(8, 1, 2), LIMITS);
        step(&mut s, at(8, 1, 2));
        assert!(file.exists());
    }

    #[test]
    fn a_missing_or_broken_file_restores_nothing() {
        let dir = files::test_dir("rt-broken");
        let mut s = Scheduler::load(&dir, at(8, 1, 0)).unwrap();
        assert!(s.restore_runtime(&dir, Some(BOOT.into()), at(8, 1, 0)).is_empty());
        std::fs::write(dir.join(FILE), b"{not json").unwrap();
        assert!(s.restore_runtime(&dir, Some(BOOT.into()), at(8, 1, 0)).is_empty());
    }
}
