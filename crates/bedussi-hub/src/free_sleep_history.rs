//! Importing a free-sleep hub's health history, for `tools/hub/migrate.sh`
//! (docs/migrating-from-free-sleep.md).
//!
//! free-sleep's biometrics (`free-sleep-stream`) write to SQLite at
//! `/persistent/free-sleep-data/free-sleep.db` (free-sleep `README.md:79`,
//! `biometrics/db.py`, `server/prisma/schema.prisma`, read at commit
//! `e517213`):
//!
//! - `sleep_records`: one row per side and night. Unix seconds;
//!   `present_intervals` and `not_present_intervals` are JSON
//!   `[[start, end], ...]`. Unique on side and `entered_bed_at`.
//! - `vitals`: heart rate, HRV and breathing per side, every few minutes,
//!   rounded down to whole numbers. A missing HRV or breathing rate is
//!   stored as 0. Unique on side and `timestamp`.
//! - `movement`: not imported (Bedussi has nothing like it).
//!
//! Each sleep record becomes a session in the hub's `sessions` table with
//! `source` `free-sleep`; the readings go to `imported_vitals`, apart from
//! the hub's own 10 s metrics, and are kept forever. Both use the tables'
//! unique keys, so a second import adds nothing twice. A record that
//! overlaps one of the hub's own sessions on the same side is skipped: the
//! hub's own night wins.
//!
//! free-sleep's file is never opened in place: the database and its WAL
//! are copied first and the copy is read, so nothing of free-sleep's
//! changes, not even its `-shm`.

use std::fs;
use std::path::{Path, PathBuf};

use jiff::tz::TimeZone;
use presence::Side;
use rusqlite::{Connection, params};

use crate::history::{self, Stat, Summary, Who};
use crate::sessions::{Kind, Session};
use crate::store::Store;

/// The `source` of imported sessions and readings.
pub const SOURCE: &str = "free-sleep";

/// One `sleep_records` row, in Unix ms.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub who: Who,
    pub in_ms: i64,
    pub out_ms: i64,
    pub sleep_ms: i64,
    pub exits: u32,
    pub present: Vec<[i64; 2]>,
    pub absent: Vec<[i64; 2]>,
}

/// One `vitals` row. free-sleep's zeros are None.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub side: Side,
    pub at_ms: i64,
    pub hr: Option<f64>,
    pub br: Option<f64>,
    pub hrv: Option<f64>,
}

/// What free-sleep's database holds.
#[derive(Debug, Default)]
pub struct History {
    pub records: Vec<Record>,
    pub readings: Vec<Reading>,
    /// Rows that couldn't be read (unknown side, bad intervals, no values).
    pub unreadable: usize,
}

/// What an import did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub sessions_added: usize,
    pub sessions_there: usize,
    pub sessions_overlapping: usize,
    pub readings_added: usize,
    pub readings_there: usize,
}

fn side(s: &str) -> Option<Side> {
    match s {
        "left" => Some(Side::Left),
        "right" => Some(Side::Right),
        _ => None,
    }
}

fn some(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite() && *x > 0.0)
}

/// `[[start, end], ...]` in seconds to ms, in order, dropping empty or
/// backwards pairs.
fn intervals(json: &str) -> Option<Vec<[i64; 2]>> {
    let pairs: Vec<[i64; 2]> = serde_json::from_str(json).ok()?;
    let mut v: Vec<[i64; 2]> =
        pairs.into_iter().filter(|[a, b]| b > a).map(|[a, b]| [a.saturating_mul(1000), b.saturating_mul(1000)]).collect();
    v.sort_unstable();
    Some(v)
}

fn has_table(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    conn.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1")?.exists([name])
}

/// Reads free-sleep's database at `db` from a copy made in `work` (removed
/// afterwards).
pub fn read(db: &Path, work: &Path) -> Result<History, String> {
    if !db.is_file() {
        return Err(format!("{}: not found", db.display()));
    }
    let _ = fs::remove_dir_all(work);
    fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = copy_and_read(db, work);
    let _ = fs::remove_dir_all(work);
    result
}

fn copy_and_read(db: &Path, work: &Path) -> Result<History, String> {
    let copy = work.join("free-sleep.db");
    fs::copy(db, &copy).map_err(|e| format!("copying {}: {e}", db.display()))?;
    let wal = PathBuf::from(format!("{}-wal", db.display()));
    if wal.is_file() {
        fs::copy(&wal, work.join("free-sleep.db-wal")).map_err(|e| format!("copying {}: {e}", wal.display()))?;
    }
    let conn = Connection::open(&copy).map_err(|e| e.to_string())?;
    read_conn(&conn).map_err(|e| format!("{}: {e}", db.display()))
}

fn read_conn(conn: &Connection) -> rusqlite::Result<History> {
    let mut h = History::default();
    if has_table(conn, "sleep_records")? {
        let mut st = conn.prepare(
            "SELECT side, entered_bed_at, left_bed_at, sleep_period_seconds, times_exited_bed,
                    present_intervals, not_present_intervals
             FROM sleep_records ORDER BY entered_bed_at, side",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
            ))
        })?;
        for row in rows {
            let (s, entered, left, sleep, exits, present, absent) = row?;
            let parsed = (|| {
                let who = match side(&s)? {
                    Side::Left => Who::Left,
                    Side::Right => Who::Right,
                };
                (left > entered).then_some(())?;
                Some(Record {
                    who,
                    in_ms: entered * 1000,
                    out_ms: left * 1000,
                    sleep_ms: sleep.max(0) * 1000,
                    exits: u32::try_from(exits).unwrap_or(0),
                    present: intervals(&present)?,
                    absent: intervals(&absent)?,
                })
            })();
            match parsed {
                Some(r) => h.records.push(r),
                None => h.unreadable += 1,
            }
        }
    }
    if has_table(conn, "vitals")? {
        let mut st =
            conn.prepare("SELECT side, timestamp, heart_rate, breathing_rate, hrv FROM vitals ORDER BY timestamp, side")?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<f64>>(2)?,
                r.get::<_, Option<f64>>(3)?,
                r.get::<_, Option<f64>>(4)?,
            ))
        })?;
        for row in rows {
            let (s, at, hr, br, hrv) = row?;
            let reading = side(&s).map(|side| Reading { side, at_ms: at * 1000, hr: some(hr), br: some(br), hrv: some(hrv) });
            match reading.filter(|r| r.hr.is_some() || r.br.is_some() || r.hrv.is_some()) {
                Some(r) => h.readings.push(r),
                None => h.unreadable += 1,
            }
        }
    }
    Ok(h)
}

/// A record as a session: its in-bed stretches (in to out when it has
/// none), time in bed, exits, and night or nap by the hub's default cutoff.
#[must_use]
pub fn session(r: &Record) -> Session {
    let clip = |v: &[[i64; 2]]| -> Vec<[i64; 2]> {
        v.iter().map(|[a, b]| [(*a).max(r.in_ms), (*b).min(r.out_ms)]).filter(|[a, b]| b > a).collect()
    };
    let mut stretches = clip(&r.present);
    if stretches.is_empty() {
        stretches = vec![[r.in_ms, r.out_ms]];
    }
    let in_bed_ms = if r.present.is_empty() && r.sleep_ms > 0 {
        r.sleep_ms.min(r.out_ms - r.in_ms)
    } else {
        stretches.iter().map(|[a, b]| b - a).sum()
    };
    let exit_ms = clip(&r.absent).iter().map(|[a, b]| b - a).sum();
    let night_ms = i64::from(crate::sessions::Settings::default().night_minutes) * 60_000;
    Session {
        kind: if in_bed_ms >= night_ms { Kind::Night } else { Kind::Nap },
        in_at: r.in_ms,
        out_at: r.out_ms,
        in_bed_ms,
        exits: r.exits,
        exit_ms,
        unknown_ms: 0,
        data_gap: false,
        stretches,
    }
}

/// Mean and 10th/90th percentiles of a measure over the readings in a
/// session's stretches; coverage is the share of those readings that had it.
fn summary(s: &Session, side: Side, readings: &[Reading]) -> Summary {
    let inside: Vec<&Reading> = readings
        .iter()
        .filter(|x| x.side == side && s.stretches.iter().any(|[a, b]| x.at_ms >= *a && x.at_ms < *b))
        .collect();
    let n = inside.len();
    let of = |f: fn(&Reading) -> Option<f64>| -> Option<Stat> { history::stat(inside.iter().filter_map(|x| f(x)).collect(), n) };
    Summary {
        hr: of(|x| x.hr),
        br: of(|x| x.br),
        hrv: of(|x| x.hrv),
        bed_temp: None,
        // free-sleep keeps no movement.
        movement: None,
        windows: u32::try_from(n).unwrap_or(u32::MAX),
    }
}

/// Adds the history to the hub's store in one transaction.
pub fn apply(store: &Store, h: &History, tz: &TimeZone) -> rusqlite::Result<Outcome> {
    let mut out = Outcome::default();
    let mut conn = store.conn();
    let tx = conn.transaction()?;
    {
        let mut overlap = tx.prepare(
            "SELECT 1 FROM sessions WHERE who = ?1 AND source = ?2 AND in_ms < ?3 AND out_ms > ?4",
        )?;
        for r in &h.records {
            if overlap.exists(params![r.who.name(), history::OWN, r.out_ms, r.in_ms])? {
                out.sessions_overlapping += 1;
                continue;
            }
            let s = session(r);
            let side = r.who.side().unwrap_or(Side::Left);
            let date = s.date(tz).map(|d| d.to_string()).unwrap_or_default();
            match history::insert_session(&tx, SOURCE, r.who, &s, &date, &summary(&s, side, &h.readings))? {
                Some(_) => out.sessions_added += 1,
                None => out.sessions_there += 1,
            }
        }
        let mut st = tx.prepare(
            "INSERT OR IGNORE INTO imported_vitals (source, side, at_ms, hr, br, hrv) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for x in &h.readings {
            match st.execute(params![SOURCE, x.side.index() as i64, x.at_ms, x.hr, x.br, x.hrv])? {
                0 => out.readings_there += 1,
                _ => out.readings_added += 1,
            }
        }
    }
    tx.commit()?;
    Ok(out)
}

fn day(ms: i64, tz: &TimeZone) -> String {
    jiff::Timestamp::from_millisecond(ms).map(|t| t.to_zoned(tz.clone()).date().to_string()).unwrap_or_default()
}

/// The history in plain words, for the migrate script's preview.
#[must_use]
pub fn describe(h: &History, tz: &TimeZone) -> String {
    let mut out = String::new();
    let count = |w: Who| h.records.iter().filter(|r| r.who == w).count();
    match (h.records.first(), h.records.last()) {
        (Some(a), Some(b)) => out.push_str(&format!(
            "Sleep records: {} ({} left, {} right), {} to {}\n",
            h.records.len(),
            count(Who::Left),
            count(Who::Right),
            day(a.out_ms, tz),
            day(b.out_ms, tz)
        )),
        _ => out.push_str("Sleep records: none\n"),
    }
    let with = |f: fn(&Reading) -> Option<f64>| h.readings.iter().filter(|x| f(x).is_some()).count();
    match (h.readings.first(), h.readings.last()) {
        (Some(a), Some(b)) => out.push_str(&format!(
            "Vitals readings: {} ({} heart rate, {} breathing, {} HRV), {} to {}\n",
            h.readings.len(),
            with(|x| x.hr),
            with(|x| x.br),
            with(|x| x.hrv),
            day(a.at_ms, tz),
            day(b.at_ms, tz)
        )),
        _ => out.push_str("Vitals readings: none\n"),
    }
    if h.unreadable > 0 {
        out.push_str(&format!("Unreadable rows, skipped: {}\n", h.unreadable));
    }
    out
}

const USAGE: &str = "usage: bedussi-hub import-free-sleep-history [--dir DIR] [--write] DB
  Shows what free-sleep's health database (free-sleep.db) holds: sleep
  records and heart rate, breathing and HRV readings. --write instead adds them to
  DIR/bedussi.db (default /persistent/bedussi), marked as from free-sleep;
  running it again adds nothing twice. Only with bedussi-hub stopped.
  free-sleep's database is copied first and never changed.";

/// `bedussi-hub import-free-sleep-history`. Exit 0 done, 1 error, 2 usage.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let mut dir = PathBuf::from("/persistent/bedussi");
    let mut write = false;
    let mut files = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dir" => match it.next() {
                Some(d) => dir = d.into(),
                None => return usage("--dir needs a value"),
            },
            "--write" => write = true,
            "-h" | "--help" => return usage(""),
            f if f.starts_with('-') => return usage(&format!("unknown argument {f}")),
            f => files.push(PathBuf::from(f)),
        }
    }
    let [db] = files.as_slice() else { return usage("needs DB") };
    let tz = crate::schedule::Scheduler::load(&dir, 0)
        .ok()
        .and_then(|s| s.view().time_zone)
        .and_then(|n| jiff::tz::db().get(&n).ok())
        .unwrap_or(TimeZone::UTC);
    let h = match read(db, &dir.join("free-sleep-history.tmp")) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("bedussi-hub: {e}");
            return 1;
        }
    };
    if !write {
        print!("{}", describe(&h, &tz));
        return 0;
    }
    match Store::open(&dir).and_then(|store| apply(&store, &h, &tz)) {
        Ok(o) => {
            println!(
                "Imported {} sleep records and {} readings into {}.",
                o.sessions_added,
                o.readings_added,
                dir.join("bedussi.db").display()
            );
            if o.sessions_there + o.readings_there > 0 {
                println!("Already there from an earlier import: {} records, {} readings.", o.sessions_there, o.readings_there);
            }
            if o.sessions_overlapping > 0 {
                println!("Skipped {} records that overlap Bedussi's own nights.", o.sessions_overlapping);
            }
            0
        }
        Err(e) => {
            eprintln!("bedussi-hub: {}: {e}", dir.join("bedussi.db").display());
            1
        }
    }
}

fn usage(e: &str) -> i32 {
    if !e.is_empty() {
        eprintln!("bedussi-hub: {e}");
    }
    eprintln!("{USAGE}");
    2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files;
    use crate::history::Filter;

    /// free-sleep's two Prisma migrations at e517213, verbatim
    /// (`server/prisma/migrations/*/migration.sql`).
    const SCHEMA: &str = r#"
CREATE TABLE "sleep_records" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "side" TEXT NOT NULL,
    "entered_bed_at" INTEGER NOT NULL,
    "left_bed_at" INTEGER NOT NULL,
    "sleep_period_seconds" INTEGER NOT NULL,
    "times_exited_bed" INTEGER NOT NULL,
    "present_intervals" TEXT NOT NULL,
    "not_present_intervals" TEXT NOT NULL
);
CREATE TABLE "vitals" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "side" TEXT NOT NULL,
    "timestamp" INTEGER NOT NULL,
    "heart_rate" REAL,
    "hrv" REAL,
    "breathing_rate" REAL
);
CREATE INDEX "sleep_records_side_entered_bed_at_idx" ON "sleep_records"("side", "entered_bed_at");
CREATE UNIQUE INDEX "sleep_records_side_entered_bed_at_key" ON "sleep_records"("side", "entered_bed_at");
CREATE INDEX "vitals_side_timestamp_idx" ON "vitals"("side", "timestamp");
CREATE UNIQUE INDEX "vitals_side_timestamp_key" ON "vitals"("side", "timestamp");
CREATE TABLE "movement" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "timestamp" INTEGER NOT NULL,
    "side" TEXT NOT NULL,
    "total_movement" INTEGER NOT NULL
);
CREATE INDEX "movement_side_timestamp_idx" ON "movement"("side", "timestamp");
CREATE UNIQUE INDEX "movement_side_timestamp_key" ON "movement"("side", "timestamp");
"#;

    const H: i64 = 3600;
    /// 2026-12-07 23:00 UTC, in seconds.
    const T0: i64 = 1_796_684_400;

    /// A free-sleep database as free-sleep-stream leaves it while running:
    /// WAL mode, the newest rows still in the WAL. The connection is
    /// returned open so they stay there.
    fn fixture(dir: &Path) -> Connection {
        let conn = Connection::open(dir.join("free-sleep.db")).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        // As biometrics/db.py writes them: left 23:00 to 07:00 with one
        // 20-minute exit at 03:00; right 00:00 to 02:00 (a nap).
        let rec = "INSERT OR IGNORE INTO sleep_records (side, entered_bed_at, left_bed_at, sleep_period_seconds,
                   times_exited_bed, present_intervals, not_present_intervals) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
        let (a, b, c, d) = (T0, T0 + 4 * H, T0 + 4 * H + 1200, T0 + 8 * H);
        conn.execute(rec, params!["left", a, d, 8 * H, 1, format!("[[{a},{b}],[{c},{d}]]"), format!("[[{b},{c}]]")])
            .unwrap();
        conn.execute(rec, params!["right", T0 + H, T0 + 3 * H, 2 * H, 0, format!("[[{},{}]]", T0 + H, T0 + 3 * H), "[]"])
            .unwrap();
        conn.execute(rec, params!["middle", T0, T0 + H, H, 0, "[]", "[]"]).unwrap();
        // Vitals every 5 minutes on the left all night; HRV and breathing
        // 0 (free-sleep's "none") on every other one. One empty row.
        let vit = "INSERT INTO vitals (side, timestamp, heart_rate, hrv, breathing_rate) VALUES (?1, ?2, ?3, ?4, ?5)";
        let mut t = T0;
        let mut i = 0;
        while t < T0 + 8 * H {
            let odd = i % 2 == 1;
            conn.execute(vit, params!["left", t, 60.0, if odd { 0.0 } else { 40.0 }, if odd { 0.0 } else { 14.0 }]).unwrap();
            t += 300;
            i += 1;
        }
        conn.execute(vit, params!["right", T0 + H, 70.0, 0.0, 0.0]).unwrap();
        conn.execute(vit, params!["right", T0 + H + 300, 0.0, 0.0, 0.0]).unwrap();
        conn
    }

    fn bytes(p: &Path) -> Option<Vec<u8>> {
        fs::read(p).ok()
    }

    #[test]
    fn reads_records_and_readings_without_touching_free_sleep() {
        let dir = files::test_dir("fs-history-read");
        let live = fixture(&dir);
        let db = dir.join("free-sleep.db");
        let wal = dir.join("free-sleep.db-wal");
        assert!(bytes(&wal).is_some_and(|w| !w.is_empty()), "rows are still in the WAL");
        let before = (bytes(&db), bytes(&wal), bytes(&dir.join("free-sleep.db-shm")));

        let h = read(&db, &dir.join("work")).unwrap();
        assert_eq!(h.records.len(), 2);
        assert_eq!(h.readings.len(), 96 + 1);
        assert_eq!(h.unreadable, 2, "the middle side and the empty reading");
        let l = &h.records[0];
        assert_eq!((l.who, l.in_ms, l.out_ms, l.exits), (Who::Left, T0 * 1000, (T0 + 8 * H) * 1000, 1));
        assert_eq!(h.readings[1].hrv, None, "free-sleep's 0 is no reading");
        assert!(!dir.join("work").exists(), "the copy is removed");
        assert_eq!((bytes(&db), bytes(&wal), bytes(&dir.join("free-sleep.db-shm"))), before, "free-sleep's files unchanged");
        drop(live);

        let tz = jiff::tz::db().get("Europe/London").unwrap();
        let text = describe(&h, &tz);
        assert!(text.contains("Sleep records: 2 (1 left, 1 right), 2026-12-08 to 2026-12-08"), "{text}");
        assert!(text.contains("Vitals readings: 97 (97 heart rate, 48 breathing, 48 HRV)"), "{text}");
    }

    #[test]
    fn maps_a_record_onto_a_session() {
        let r = Record {
            who: Who::Left,
            in_ms: 0,
            out_ms: 8 * H * 1000,
            sleep_ms: 8 * H * 1000,
            exits: 1,
            present: vec![[0, 4 * H * 1000], [4 * H * 1000 + 1_200_000, 8 * H * 1000]],
            absent: vec![[4 * H * 1000, 4 * H * 1000 + 1_200_000]],
        };
        let s = session(&r);
        assert_eq!(s.kind, Kind::Night);
        assert_eq!((s.in_bed_ms, s.exit_ms, s.exits), (8 * H * 1000 - 1_200_000, 1_200_000, 1));
        assert_eq!(s.stretches, r.present);
        let nap = session(&Record { out_ms: H * 1000, present: vec![], absent: vec![], sleep_ms: H * 1000, ..r });
        assert_eq!((nap.kind, nap.in_bed_ms, nap.stretches.clone()), (Kind::Nap, H * 1000, vec![[0, H * 1000]]));
    }

    #[test]
    fn imports_once_marked_and_skips_the_hubs_own_nights() {
        let dir = files::test_dir("fs-history-apply");
        drop(fixture(&dir));
        let h = read(&dir.join("free-sleep.db"), &dir.join("work")).unwrap();
        let hub = dir.join("hub");
        fs::create_dir_all(&hub).unwrap();
        let store = Store::open(&hub).unwrap();
        let tz = jiff::tz::db().get("Europe/London").unwrap();
        // The hub already recorded the right side's nap itself (shadow mode).
        let own = Session {
            kind: Kind::Nap,
            in_at: (T0 + H + 60) * 1000,
            out_at: (T0 + 3 * H) * 1000,
            in_bed_ms: 2 * H * 1000 - 60_000,
            exits: 0,
            exit_ms: 0,
            unknown_ms: 0,
            data_gap: false,
            stretches: vec![],
        };
        store.add_session(Who::Right, &own, &tz).unwrap().unwrap();

        let first = apply(&store, &h, &tz).unwrap();
        assert_eq!(
            first,
            Outcome { sessions_added: 1, sessions_there: 0, sessions_overlapping: 1, readings_added: 97, readings_there: 0 }
        );
        let again = apply(&store, &h, &tz).unwrap();
        assert_eq!(
            again,
            Outcome { sessions_added: 0, sessions_there: 1, sessions_overlapping: 1, readings_added: 0, readings_there: 97 }
        );

        let all = store.sessions(&Filter { limit: 10, ..Filter::default() }).unwrap();
        assert_eq!(all.len(), 2);
        let fs = all.iter().find(|s| s.source == SOURCE).unwrap();
        assert_eq!((fs.who, fs.kind, fs.date.as_str(), fs.exits), (Who::Left, Kind::Night, "2026-12-08", 1));
        assert_eq!(fs.stretches.len(), 2);
        // Readings in the 20-minute exit don't count; 0s are no reading.
        let sum = fs.summary;
        assert_eq!(sum.windows, 92);
        assert_eq!(sum.hr.map(|x| (x.avg, x.coverage)), Some((60.0, 1.0)));
        assert_eq!(sum.br.map(|x| (x.avg, x.coverage)), Some((14.0, 0.5)));
        assert_eq!(sum.hrv.map(|x| x.avg), Some(40.0));
        assert!(sum.bed_temp.is_none());
        assert!(all.iter().any(|s| s.source == history::OWN));

        // Its readings, not the hub's 10 s windows; the hub's metrics stay empty.
        let pts = store.imported_points(fs, fs.out_ms).unwrap();
        assert_eq!(pts.len(), 96);
        assert!(pts.iter().all(|p| p.side == Side::Left && p.hr_quality.is_none()));
        assert!(store.series(None, T0 * 1000, (T0 + 8 * H) * 1000).unwrap().is_empty());
        // Pruning the hub's own data keeps the import.
        store.prune(i64::MAX / 2).unwrap();
        assert_eq!(store.imported_points(fs, fs.out_ms).unwrap().len(), 96);
    }

    #[test]
    fn an_older_hub_file_gets_the_source_column() {
        let dir = files::test_dir("fs-history-old");
        let conn = Connection::open(dir.join("bedussi.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (id INTEGER PRIMARY KEY AUTOINCREMENT, who TEXT NOT NULL, kind TEXT NOT NULL,
               date TEXT NOT NULL, in_ms INTEGER NOT NULL, out_ms INTEGER NOT NULL, in_bed_ms INTEGER NOT NULL,
               exits INTEGER NOT NULL, exit_ms INTEGER NOT NULL, unknown_ms INTEGER NOT NULL, data_gap INTEGER NOT NULL,
               stretches TEXT NOT NULL, summary TEXT NOT NULL, UNIQUE (who, in_ms));
             INSERT INTO sessions VALUES (1, 'left', 'night', '2026-12-08', 1, 2, 1, 0, 0, 0, 0, '[]', '{}');",
        )
        .unwrap();
        drop(conn);
        let store = Store::open(&dir).unwrap();
        let s = store.session(1).unwrap().unwrap();
        assert_eq!(s.source, history::OWN);
        drop(store);
        assert_eq!(Store::open(&dir).unwrap().session(1).unwrap().unwrap().source, history::OWN, "opens twice");
    }

    #[test]
    fn a_missing_or_empty_database() {
        let dir = files::test_dir("fs-history-missing");
        assert!(read(&dir.join("nope.db"), &dir.join("work")).is_err());
        Connection::open(dir.join("empty.db")).unwrap().execute_batch("CREATE TABLE x (a);").unwrap();
        let h = read(&dir.join("empty.db"), &dir.join("work")).unwrap();
        assert!(h.records.is_empty() && h.readings.is_empty());
        assert_eq!(describe(&h, &TimeZone::UTC), "Sleep records: none\nVitals readings: none\n");
    }
}
