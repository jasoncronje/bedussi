//! Rebuilding sessions from the kept 10 s buckets (docs/SESSIONS.md,
//! Rebuilding), and the hindsight rerun after a session closes
//! (docs/PRESENCE.md, Scope).
//!
//! A rebuild runs the same detector and session engine as live presence over
//! the stored buckets, with the baselines, session settings and bed mode of
//! the moment it starts, and puts the result in table `sessions`:
//!
//! - It covers at most the buckets the hub still has
//!   ([`crate::store::RETENTION_DAYS`]). Older sessions stay as they were.
//! - Per tracker of the bed mode in use, it stops where that tracker's open
//!   session began, or where its own run still has a session open. Live
//!   presence carries on from there; its trackers are not touched.
//! - Only the hub's own sessions that nobody edited or deleted, of that
//!   tracker, wholly inside the rebuilt time, are replaced. Every other
//!   session there is protected: hand-edited and deleted ones, imported ones,
//!   ones that began before the rebuilt time, and ones of a tracker the mode
//!   doesn't use that share the bed (`bed` against a side). A rebuilt
//!   session that overlaps a protected one is dropped, and the stored
//!   sessions under it stay as they were.
//! - A rebuilt session that starts when a stored one did keeps its id; one
//!   that is the same in every number is not written at all.
//!
//! Three things start one: a session setting changed with "on settings
//! change" on rebuild, `POST /v1/sessions/rebuild`, and a session closing
//! (hindsight, over that session and the day before it).

use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use jiff::tz::TimeZone;
use presence::detect;
use rusqlite::params;
use serde::Serialize;

use crate::history::{self, OWN, Stored, Summary, Who};
use crate::occupancy::{BedMode, Occupancy, Plan};
use crate::schedule::Scheduler;
use crate::sessions::{Session, Tracker};
use crate::store::{RETENTION_DAYS, Store};

const DAY_MS: i64 = 86_400_000;
/// How far before the earliest session that closed a hindsight rerun starts:
/// longer than any exit that can join (12 h at most), so what came before
/// joins as it did live.
const HINDSIGHT_MARGIN_MS: i64 = DAY_MS;
/// How often the hindsight thread looks for closed sessions.
const HINDSIGHT_EVERY: Duration = Duration::from_secs(60);

pub const BUSY: &str = "a rebuild is already running";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// A session setting changed with "on settings change" on rebuild.
    Settings,
    /// `POST /v1/sessions/rebuild`.
    Manual,
    /// A session closed.
    Hindsight,
}

/// What a rebuild did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub reason: Reason,
    /// When it started, Unix ms.
    pub at_ms: i64,
    /// The time it rebuilt, Unix ms. Null when it failed before that.
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    /// New sessions.
    pub added: u32,
    /// Sessions whose numbers changed (same id).
    pub changed: u32,
    /// Sessions the rebuild no longer finds.
    pub removed: u32,
    /// Sessions that came out the same, or were left because a protected
    /// session shares their time.
    pub unchanged: u32,
    /// Rebuilt sessions dropped because a hand-edited, deleted, imported or
    /// otherwise protected session covers part of their time.
    pub protected: u32,
    pub error: Option<String>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The bed mode the profiles imply and the bed's time zone (UTC until one
/// is set), which every rebuild needs.
pub fn context(schedule: &Mutex<Scheduler>) -> (BedMode, TimeZone) {
    let s = lock(schedule);
    (BedMode::from_profiles(&s.view().profiles), s.tz().unwrap_or(TimeZone::UTC))
}

/// A rebuild that has claimed its turn ([`start`]) and not yet run.
pub struct Job {
    presence: Arc<Mutex<Occupancy>>,
    store: Arc<Store>,
    plan: Plan,
    tz: TimeZone,
    reason: Reason,
    from_ms: Option<i64>,
    now: i64,
}

/// Claims the one rebuild slot. Err ([`BUSY`]) when a rebuild is running.
/// `auto` is the bed mode the profiles imply; `from_ms` narrows the rebuilt
/// time (None: everything the hub still has buckets for).
pub fn start(
    presence: &Arc<Mutex<Occupancy>>,
    store: &Arc<Store>,
    (auto, tz): (BedMode, TimeZone),
    reason: Reason,
    from_ms: Option<i64>,
    now: i64,
) -> Result<Job, String> {
    let mut o = lock(presence);
    let mode = o.mode_for(auto);
    let plan = o.begin_rebuild(mode, now)?;
    Ok(Job { presence: presence.clone(), store: store.clone(), plan, tz, reason, from_ms, now })
}

impl Job {
    /// Runs the rebuild and frees the slot. Takes a few seconds for 30 days
    /// on the hub, so not on a request's thread.
    pub fn run(self) -> Report {
        let mut report = Report {
            reason: self.reason,
            at_ms: self.now,
            from_ms: None,
            to_ms: None,
            added: 0,
            changed: 0,
            removed: 0,
            unchanged: 0,
            protected: 0,
            error: None,
        };
        if let Err(e) = rebuild(&self.store, &self.plan, &self.tz, self.from_ms, self.now, &mut report) {
            report.error = Some(e);
        }
        match &report.error {
            Some(e) => eprintln!("bedussi-hub: sessions: {:?} rebuild failed: {e}", report.reason),
            None if report.added + report.changed + report.removed > 0 => eprintln!(
                "bedussi-hub: sessions: {:?} rebuild: {} added, {} changed, {} removed, {} the same, {} held back by protected sessions",
                report.reason, report.added, report.changed, report.removed, report.unchanged, report.protected
            ),
            None => {}
        }
        lock(&self.presence).end_rebuild(report.clone());
        report
    }

    /// Runs it on its own thread.
    pub fn spawn(self) {
        thread::spawn(move || self.run());
    }
}

/// One tracker's run over the buckets.
struct Run {
    who: Who,
    /// Readings from this time on are live presence's.
    cutoff: i64,
    tracker: Tracker,
    done: Vec<Session>,
}

/// The oldest bucket's window start.
fn oldest_bucket(store: &Store) -> rusqlite::Result<Option<i64>> {
    store.conn().query_row(
        "SELECT min(m) FROM (SELECT min(start_ms) AS m FROM buckets WHERE side = 0
                             UNION ALL SELECT min(start_ms) FROM buckets WHERE side = 1)",
        [],
        |r| r.get(0),
    )
}

fn rebuild(store: &Store, plan: &Plan, tz: &TimeZone, from_ms: Option<i64>, now: i64, report: &mut Report) -> Result<(), String> {
    let db = |e: rusqlite::Error| e.to_string();
    for &(who, _) in &plan.open {
        let needs = |s: &&presence::Side| who.side().is_none_or(|w| w == **s);
        if let Some(s) = presence::Side::BOTH.iter().filter(needs).find(|s| plan.baselines[s.index()].is_none()) {
            return Err(format!("the {} side has no baseline yet; calibrate first", s.name()));
        }
    }
    let oldest = oldest_bucket(store).map_err(db)?.ok_or("the hub has no 10 s data to rebuild from")?;
    let mut from = oldest.max(now - RETENTION_DAYS * DAY_MS).max(from_ms.unwrap_or(i64::MIN));
    if report.reason == Reason::Hindsight {
        // Forward only: sessions closed before the settings changed stay.
        from = from.max(plan.settings_changed_ms.unwrap_or(i64::MIN));
    }
    if from >= now {
        return Err("nothing to rebuild yet".into());
    }
    (report.from_ms, report.to_ms) = (Some(from), Some(now));

    let s = plan.settings;
    let mut runs: Vec<Run> = plan
        .open
        .iter()
        .map(|&(who, open)| Run { who, cutoff: open.unwrap_or(now).min(now), tracker: Tracker::default(), done: Vec::new() })
        .collect();
    // A day of buckets at a time: 30 days at once is too much for the hub.
    let mut a = from;
    while a < now {
        let b = (a + DAY_MS).min(now);
        let buckets = store.buckets(a, b).map_err(db)?;
        let mut i = 0;
        while i < buckets.len() {
            let at = buckets[i].start;
            let (mut pair, mut seen) = ([None; 2], [false; 2]);
            while i < buckets.len() && buckets[i].start == at {
                let side = buckets[i].side.index();
                seen[side] = true;
                pair[side] = detect::classify(&buckets[i], plan.baselines[side].as_ref(), &plan.cfg).in_bed();
                i += 1;
            }
            for (who, v) in plan.mode.feed(pair, seen) {
                if let Some(run) = runs.iter_mut().find(|r| r.who == who && at < r.cutoff) {
                    run.done.extend(run.tracker.push(&s, at, v));
                }
            }
        }
        a = b;
    }

    let existing = store.sessions_from(from).map_err(db)?;
    let mut ops = Vec::new();
    for mut run in runs {
        run.done.extend(run.tracker.tick(&s, run.cutoff));
        // A session still open at the end is live presence's to close.
        let end = run.tracker.live(run.cutoff).map_or(run.cutoff, |l| l.in_at);
        plan_tracker(store, tz, &existing, run.who, from, end, run.done, report, &mut ops).map_err(db)?;
    }
    write(store, &ops).map_err(db)
}

enum Op {
    Insert(Who, Session, String, Summary),
    Update(i64, Session, String, Summary),
    Delete(i64),
}

fn overlap(a: [i64; 2], b: [i64; 2]) -> bool {
    a[0] < b[1] && b[0] < a[1]
}

fn same(old: &Stored, new: &Session) -> bool {
    old.kind == new.kind
        && (old.in_ms, old.out_ms, old.in_bed_ms) == (new.in_at, new.out_at, new.in_bed_ms)
        && (old.exits, old.exit_ms, old.unknown_ms, old.data_gap) == (new.exits, new.exit_ms, new.unknown_ms, new.data_gap)
        && old.stretches == new.stretches
}

/// Works out what one tracker's rebuilt sessions change in the table.
#[allow(clippy::too_many_arguments)]
fn plan_tracker(
    store: &Store,
    tz: &TimeZone,
    existing: &[Stored],
    who: Who,
    from: i64,
    end: i64,
    mut new: Vec<Session>,
    report: &mut Report,
    ops: &mut Vec<Op>,
) -> rusqlite::Result<()> {
    let replaceable = |s: &Stored| {
        s.who == who && s.source == OWN && !s.edited && !s.deleted && s.in_ms >= from && s.out_ms <= end
    };
    // A side's sessions and the other side's don't share the bed; `bed`
    // sessions share it with both.
    let shares = |s: &Stored| s.who == who || (s.who == Who::Bed) != (who == Who::Bed);
    let mut protected: Vec<[i64; 2]> =
        existing.iter().filter(|&s| shares(s) && !replaceable(s)).map(|s| [s.in_ms, s.out_ms]).collect();
    let mut old: Vec<&Stored> = existing.iter().filter(|&s| replaceable(s)).collect();
    loop {
        let (keep, dropped): (Vec<Session>, Vec<Session>) =
            new.into_iter().partition(|r| !protected.iter().any(|&p| overlap(p, [r.in_at, r.out_at])));
        new = keep;
        if dropped.is_empty() {
            break;
        }
        report.protected += dropped.len() as u32;
        // What is stored under a dropped session stays, and is protected
        // in turn.
        let (stay, rest): (Vec<&Stored>, Vec<&Stored>) =
            old.into_iter().partition(|s| dropped.iter().any(|d| overlap([d.in_at, d.out_at], [s.in_ms, s.out_ms])));
        report.unchanged += stay.len() as u32;
        protected.extend(stay.iter().map(|s| [s.in_ms, s.out_ms]));
        old = rest;
    }
    let detail = |r: &Session| -> rusqlite::Result<(String, Summary)> {
        let date = r.date(tz).map(|d| d.to_string()).unwrap_or_default();
        Ok((date, history::summarize(&store.session_points(who, r.in_at, r.out_at, &r.stretches)?)))
    };
    for s in old {
        match new.iter().position(|r| r.in_at == s.in_ms) {
            Some(i) => {
                let r = new.remove(i);
                if same(s, &r) {
                    report.unchanged += 1;
                } else {
                    let (date, summary) = detail(&r)?;
                    report.changed += 1;
                    ops.push(Op::Update(s.id, r, date, summary));
                }
            }
            None => {
                report.removed += 1;
                ops.push(Op::Delete(s.id));
            }
        }
    }
    for r in new {
        let (date, summary) = detail(&r)?;
        report.added += 1;
        ops.push(Op::Insert(who, r, date, summary));
    }
    Ok(())
}

/// Writes every change in one transaction. Deletes go first, so a session
/// that moved onto the in time of one that went can take it.
fn write(store: &Store, ops: &[Op]) -> rusqlite::Result<()> {
    if ops.is_empty() {
        return Ok(());
    }
    let mut conn = store.conn();
    let tx = conn.transaction()?;
    for op in ops {
        if let Op::Delete(id) = op {
            tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        }
    }
    for op in ops {
        match op {
            Op::Delete(_) => {}
            Op::Insert(who, s, date, summary) => {
                history::insert_session(&tx, OWN, *who, s, date, summary)?;
            }
            Op::Update(id, s, date, summary) => {
                tx.execute(
                    "UPDATE sessions SET kind = ?2, date = ?3, out_ms = ?4, in_bed_ms = ?5, exits = ?6, exit_ms = ?7,
                       unknown_ms = ?8, data_gap = ?9, stretches = ?10, summary = ?11
                     WHERE id = ?1",
                    params![
                        id,
                        history::kind_name(s.kind),
                        date,
                        s.out_at,
                        s.in_bed_ms,
                        s.exits,
                        s.exit_ms,
                        s.unknown_ms,
                        s.data_gap,
                        serde_json::to_string(&s.stretches).unwrap_or_else(|_| "[]".into()),
                        serde_json::to_string(summary).unwrap_or_else(|_| "{}".into()),
                    ],
                )?;
            }
        }
    }
    tx.commit()
}

/// The hindsight rerun, if sessions closed since the last one: the detector
/// and the session engine again over those sessions and the day before
/// them, from the stored buckets. Its result replaces what live presence
/// stored (PRESENCE.md: the source of truth for a session's times).
pub fn hindsight_if_due(
    presence: &Arc<Mutex<Occupancy>>,
    store: &Arc<Store>,
    schedule: &Mutex<Scheduler>,
    now: i64,
) -> Option<Report> {
    let due = lock(presence).take_hindsight()?;
    match start(presence, store, context(schedule), Reason::Hindsight, Some(due.from_ms - HINDSIGHT_MARGIN_MS), now) {
        Ok(job) => Some(job.run()),
        Err(_) => {
            // Another rebuild has the slot; next time.
            lock(presence).want_hindsight(due.from_ms);
            None
        }
    }
}

/// Runs the hindsight rerun within about a minute of a session closing.
pub fn spawn_hindsight(presence: Arc<Mutex<Occupancy>>, store: Arc<Store>, schedule: Arc<Mutex<Scheduler>>) {
    thread::spawn(move || {
        loop {
            thread::sleep(HINDSIGHT_EVERY);
            hindsight_if_due(&presence, &store, &schedule, crate::now_ms_i64());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files;
    use crate::history::{Edit, Filter};
    use crate::occupancy::ModeSetting;
    use crate::occupancy::tests::{both, feed};
    use crate::sessions::{Kind, Settings};
    use presence::Config;

    const S: i64 = 1000;
    const EMPTY: ([f64; 2], [f64; 2]) = ([1000.0; 2], [500.0; 2]);
    /// Someone on the left: load and a pulse.
    const LEFT: ([f64; 2], [f64; 2]) = ([1100.0, 1000.0], [50_000.0, 500.0]);

    struct Hub {
        presence: Arc<Mutex<Occupancy>>,
        store: Arc<Store>,
    }

    /// A hub calibrated on an empty bed over the first 10 minutes.
    fn hub(name: &str) -> Hub {
        let dir = files::test_dir(name);
        let h = Hub {
            presence: Arc::new(Mutex::new(Occupancy::load(&dir, Config::default()))),
            store: Arc::new(Store::open(&dir).unwrap()),
        };
        h.live(0, 600, EMPTY);
        lock(&h.presence).auto_calibrate(600 * S, |_| false);
        h
    }

    impl Hub {
        /// Buckets from `from` to `to` (seconds) into the database only, as
        /// if live presence missed them.
        fn stored(&self, from: i64, to: i64, (cap, piezo): ([f64; 2], [f64; 2])) {
            self.store.insert(&both(from, to, cap, piezo)).unwrap();
        }

        /// Buckets into the database and through live presence, which
        /// stores the sessions it closes, as the hub does.
        fn live(&self, from: i64, to: i64, (cap, piezo): ([f64; 2], [f64; 2])) -> usize {
            self.stored(from, to, (cap, piezo));
            let mut o = lock(&self.presence);
            let mode = o.mode_for(BedMode::TwoSleepers);
            let closed = feed(&mut o, both(from, to, cap, piezo), mode);
            for c in &closed {
                self.store.add_session(c.who, &c.session, &TimeZone::UTC).unwrap();
            }
            closed.len()
        }

        fn rebuild(&self, reason: Reason, from: Option<i64>, now: i64) -> Report {
            let job = start(&self.presence, &self.store, (BedMode::TwoSleepers, TimeZone::UTC), reason, from, now * S).unwrap();
            let r = job.run();
            assert_eq!(lock(&self.presence).rebuild_state(), (false, Some(&r)));
            r
        }

        fn sessions(&self) -> Vec<Stored> {
            let mut v = self.store.sessions(&Filter { limit: 100, deleted: true, ..Filter::default() }).unwrap();
            v.reverse();
            v
        }

        fn settings(&self, s: Settings, mode: ModeSetting) {
            lock(&self.presence).set_settings(s, mode, 1).unwrap();
        }
    }

    fn counts(r: &Report) -> (u32, u32, u32, u32, u32) {
        assert_eq!(r.error, None);
        (r.added, r.changed, r.removed, r.unchanged, r.protected)
    }

    #[test]
    fn a_rebuild_finds_what_live_presence_missed_and_keeps_ids() {
        let h = hub("rebuild");
        // 40 minutes on the left that live presence never saw, then empty.
        h.stored(600, 3600, EMPTY);
        h.stored(3600, 6000, LEFT);
        h.stored(6000, 9600, EMPTY);
        let r = h.rebuild(Reason::Manual, None, 9600);
        assert_eq!(counts(&r), (1, 0, 0, 0, 0));
        assert_eq!((r.from_ms, r.to_ms), (Some(0), Some(9600 * S)));
        let got = h.sessions();
        assert_eq!(got.len(), 1);
        let nap = &got[0];
        assert_eq!((nap.who, nap.kind, nap.in_ms, nap.out_ms), (Who::Left, Kind::Nap, 3600 * S, 6000 * S));
        assert_eq!(nap.stretches, vec![[3600 * S, 6000 * S]]);
        assert_eq!(i64::from(nap.summary.windows), 2400 / 10);
        assert!(!nap.edited && nap.source == OWN);

        // Again: the same, nothing written.
        assert_eq!(counts(&h.rebuild(Reason::Manual, None, 9600)), (0, 0, 0, 1, 0));
        assert_eq!(h.sessions(), got);

        // Shortest session 60 min: the nap goes. Back to 15: it returns.
        h.settings(Settings { shortest_minutes: 60, ..Settings::default() }, ModeSetting::Auto);
        assert_eq!(counts(&h.rebuild(Reason::Settings, None, 9600)), (0, 0, 1, 0, 0));
        assert!(h.sessions().is_empty());
        h.settings(Settings::default(), ModeSetting::Auto);
        assert_eq!(counts(&h.rebuild(Reason::Settings, None, 9600)), (1, 0, 0, 0, 0));

        // Night cutoff 30 min: a night could still be joined (an hour out,
        // long-exit limit 2 h), so it is live presence's and stays as it is.
        let id = h.sessions()[0].id;
        h.settings(Settings { night_minutes: 30, ..Settings::default() }, ModeSetting::Auto);
        assert_eq!(counts(&h.rebuild(Reason::Settings, None, 9600)), (0, 0, 0, 0, 0));
        assert_eq!(h.sessions()[0].kind, Kind::Nap);
        // With a 15 min long-exit limit it has closed: now a night, same id.
        h.settings(Settings { night_minutes: 30, long_exit_minutes: 15, ..Settings::default() }, ModeSetting::Auto);
        assert_eq!(counts(&h.rebuild(Reason::Settings, None, 9600)), (0, 1, 0, 0, 0));
        let got = h.sessions();
        assert_eq!((got[0].id, got[0].kind), (id, Kind::Night));
    }

    #[test]
    fn hand_edited_and_deleted_sessions_are_left_alone() {
        let h = hub("rebuild-edits");
        // Two naps an hour apart.
        h.stored(600, 3600, EMPTY);
        h.stored(3600, 6000, LEFT);
        h.stored(6000, 9600, EMPTY);
        h.stored(9600, 12_000, LEFT);
        h.stored(12_000, 15_600, EMPTY);
        assert_eq!(counts(&h.rebuild(Reason::Manual, None, 15_600)), (2, 0, 0, 0, 0));
        let ids: Vec<i64> = h.sessions().iter().map(|s| s.id).collect();
        // The first is cut short by hand, the second deleted (a pet).
        let tz = TimeZone::UTC;
        let cut = h.store.edit_session(ids[0], &Edit { out_ms: Some(5000 * S), ..Edit::default() }, &tz).unwrap();
        let gone = h.store.edit_session(ids[1], &Edit { deleted: Some(true), ..Edit::default() }, &tz).unwrap();
        // Shortest session 5 min would rebuild both: neither is touched or doubled.
        h.settings(Settings { shortest_minutes: 5, ..Settings::default() }, ModeSetting::Auto);
        assert_eq!(counts(&h.rebuild(Reason::Settings, None, 15_600)), (0, 0, 0, 0, 2));
        assert_eq!(h.sessions(), vec![cut, gone]);
    }

    #[test]
    fn an_open_session_and_other_trackers_sessions_stay() {
        let h = hub("rebuild-open");
        // A nap live presence closed, then in bed again and still there.
        assert_eq!(h.live(600, 3000, LEFT), 0);
        assert_eq!(h.live(3000, 6600, EMPTY), 1);
        assert_eq!(h.live(6600, 9000, LEFT), 0);
        let before = h.sessions();
        assert_eq!(before.len(), 1);
        // The rebuild stops where the open session began.
        assert_eq!(counts(&h.rebuild(Reason::Manual, None, 9000)), (0, 0, 0, 1, 0));
        assert_eq!(h.sessions(), before);
        // Live presence closes it as before.
        assert_eq!(h.live(9000, 12_600, EMPTY), 1);
        assert_eq!(h.sessions().len(), 2);

        // One sleeper from now on: the rebuilt `bed` sessions would cover
        // the sides' sessions, so they are held back and the sides' stay.
        h.settings(Settings::default(), ModeSetting::OneSleeper);
        assert_eq!(counts(&h.rebuild(Reason::Manual, None, 12_600)), (0, 0, 0, 0, 2));
        assert_eq!(h.sessions().len(), 2);
        assert!(h.sessions().iter().all(|s| s.who == Who::Left));
    }

    #[test]
    fn hindsight_reruns_what_closed() {
        let dir = files::test_dir("rebuild-hindsight-schedule");
        let schedule = Mutex::new(Scheduler::load(&dir, 0).unwrap());
        let h = hub("rebuild-hindsight");
        assert_eq!(hindsight_if_due(&h.presence, &h.store, &schedule, 600 * S), None, "nothing closed");
        assert_eq!(h.live(600, 3000, LEFT), 0);
        assert_eq!(h.live(3000, 6600, EMPTY), 1);
        // The same data and baseline: the same session.
        let r = hindsight_if_due(&h.presence, &h.store, &schedule, 6600 * S).unwrap();
        assert_eq!((r.reason, counts(&r)), (Reason::Hindsight, (0, 0, 0, 1, 0)));
        assert_eq!(hindsight_if_due(&h.presence, &h.store, &schedule, 6700 * S), None, "once per close");

        // The hub was down for the first 20 minutes of the next nap: the
        // buckets are there (another hub's export, say), live presence saw
        // only the rest. Hindsight gives the session its real in time.
        h.stored(6600, 7800, LEFT);
        assert_eq!(h.live(7800, 9000, LEFT), 0);
        assert_eq!(h.live(9000, 12_600, EMPTY), 1);
        let live = h.sessions()[1].clone();
        assert_eq!(live.in_bed_ms, 1200 * S);
        let r = hindsight_if_due(&h.presence, &h.store, &schedule, 12_600 * S).unwrap();
        assert_eq!(counts(&r), (1, 0, 1, 1, 0));
        let got = h.sessions();
        assert_eq!((got[1].in_ms, got[1].out_ms, got[1].in_bed_ms), (6600 * S, 9000 * S, 2400 * S));

        // Forward only: after a settings change, hindsight leaves what
        // closed before it.
        lock(&h.presence).set_settings(Settings { shortest_minutes: 60, ..Settings::default() }, ModeSetting::Auto, 12_600 * S).unwrap();
        lock(&h.presence).want_hindsight(9000 * S);
        let r = hindsight_if_due(&h.presence, &h.store, &schedule, 12_700 * S).unwrap();
        assert_eq!((r.from_ms, counts(&r)), (Some(12_600 * S), (0, 0, 0, 0, 0)));
        assert_eq!(h.sessions(), got);
    }

    #[test]
    fn no_baseline_or_a_running_rebuild_refuses() {
        let dir = files::test_dir("rebuild-refuse");
        let presence = Arc::new(Mutex::new(Occupancy::load(&dir, Config::default())));
        let store = Arc::new(Store::open(&dir).unwrap());
        let context = || (BedMode::TwoSleepers, TimeZone::UTC);
        let job = start(&presence, &store, context(), Reason::Manual, None, 1000).unwrap();
        assert_eq!(start(&presence, &store, context(), Reason::Manual, None, 1000).err().as_deref(), Some(BUSY));
        let r = job.run();
        assert!(r.error.as_deref().is_some_and(|e| e.contains("no baseline")), "{r:?}");
        // The slot is free again.
        assert!(start(&presence, &store, context(), Reason::Manual, None, 1000).is_ok());
    }
}
