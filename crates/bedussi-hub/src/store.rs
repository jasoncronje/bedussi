//! Basic metrics storage: SQLite on the card (PRD 5.8, docs/notes/storage.md).
//!
//! The hub keeps 10-second presence buckets per side (capacitance sums,
//! piezo extremes of the per-second means, bed temperature, priming), which
//! is what presence detection, calibration and session rebuilds replay. That
//! is about 2 MB a day; full-rate raw (~650 MB a day) is not kept here.
//! Rows older than [`RETENTION_DAYS`] are pruned. The whole file can be
//! exported.
//!
//! The sensor stream feeds a [`Recorder`]; buckets are written in one
//! transaction a minute to keep card writes few. The recorder also runs the
//! vitals engine on the raw piezo and stores heart rate, breathing and HRV
//! for every window with a pulse (`metrics.rs`). Closed sessions live in the
//! same file (`history.rs`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use presence::bucket::{Bucket, Bucketer};
use presence::{Config, Side};
use rusqlite::{Connection, params};

use crate::metrics;

/// How long buckets are kept.
pub const RETENTION_DAYS: i64 = 30;
const DAY_MS: i64 = 86_400_000;
const FLUSH_EVERY: Duration = Duration::from_secs(60);

/// The NATS subjects the recorder needs.
pub const SUBJECTS: &[&str] = &["rawmem.sens.capsense", "rawmem.sens.piezo", "rawmem.sens.bedtemp", "rawmem.frz.water"];

pub struct Store {
    path: PathBuf,
    conn: Mutex<Connection>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn side_index(s: Side) -> i64 {
    s.index() as i64
}

fn side_from(i: i64) -> Side {
    if i == 0 { Side::Left } else { Side::Right }
}

/// Finite or NULL: an empty bucket's piezo extremes are infinite.
fn finite(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

/// Totals for the storage API and the app.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub buckets: i64,
    pub oldest_ms: Option<i64>,
    pub newest_ms: Option<i64>,
    pub file_bytes: u64,
}

impl Store {
    pub fn open(dir: &Path) -> rusqlite::Result<Store> {
        let path = dir.join("bedussi.db");
        let conn = Connection::open(&path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS buckets (
               side INTEGER NOT NULL,
               start_ms INTEGER NOT NULL,
               cap_n INTEGER NOT NULL,
               cap_sum0 REAL NOT NULL, cap_sum1 REAL NOT NULL, cap_sum2 REAL NOT NULL,
               cap_sumsq0 REAL NOT NULL, cap_sumsq1 REAL NOT NULL, cap_sumsq2 REAL NOT NULL,
               piezo_n INTEGER NOT NULL,
               piezo_min REAL,
               piezo_max REAL,
               temp_n INTEGER NOT NULL,
               temp_sum REAL NOT NULL,
               priming INTEGER NOT NULL,
               PRIMARY KEY (side, start_ms)
             ) WITHOUT ROWID;",
        )?;
        crate::labels::init(&conn)?;
        crate::metrics::init(&conn)?;
        crate::history::init(&conn)?;
        migrate_celsius(&conn)?;
        Ok(Store { path, conn: Mutex::new(conn) })
    }

    /// Writes buckets in one transaction. A bucket already stored for the
    /// same side and window is replaced.
    pub fn insert(&self, buckets: &[Bucket]) -> rusqlite::Result<()> {
        if buckets.is_empty() {
            return Ok(());
        }
        let mut conn = lock(&self.conn);
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare_cached(
                "INSERT OR REPLACE INTO buckets VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            )?;
            for b in buckets {
                st.execute(params![
                    side_index(b.side),
                    b.start,
                    b.cap_n,
                    b.cap_sum[0],
                    b.cap_sum[1],
                    b.cap_sum[2],
                    b.cap_sumsq[0],
                    b.cap_sumsq[1],
                    b.cap_sumsq[2],
                    b.piezo_n,
                    finite(b.piezo_min),
                    finite(b.piezo_max),
                    b.temp_n,
                    b.temp_sum,
                    b.priming,
                ])?;
            }
        }
        tx.commit()
    }

    /// Buckets with `from_ms <= start < to_ms`, in time order (left before
    /// right within a window). Presence loads the last day at start.
    pub fn buckets(&self, from_ms: i64, to_ms: i64) -> rusqlite::Result<Vec<Bucket>> {
        let conn = lock(&self.conn);
        let mut st = conn.prepare_cached(
            // `side IN` lets the (side, start_ms) key find the range; without
            // it every call reads the whole table.
            "SELECT * FROM buckets WHERE side IN (0, 1) AND start_ms >= ?1 AND start_ms < ?2 ORDER BY start_ms, side",
        )?;
        let rows = st.query_map(params![from_ms, to_ms], |r| {
            Ok(Bucket {
                side: side_from(r.get(0)?),
                start: r.get(1)?,
                cap_n: r.get(2)?,
                cap_sum: [r.get(3)?, r.get(4)?, r.get(5)?],
                cap_sumsq: [r.get(6)?, r.get(7)?, r.get(8)?],
                piezo_n: r.get(9)?,
                piezo_min: r.get::<_, Option<f64>>(10)?.unwrap_or(f64::INFINITY),
                piezo_max: r.get::<_, Option<f64>>(11)?.unwrap_or(f64::NEG_INFINITY),
                temp_n: r.get(12)?,
                temp_sum: r.get(13)?,
                priming: r.get(14)?,
            })
        })?;
        rows.collect()
    }

    /// Drops buckets and vitals older than the retention window. Returns
    /// how many buckets. Sessions are kept forever (PRD 5.8).
    pub fn prune(&self, now_ms: i64) -> rusqlite::Result<usize> {
        let cut = now_ms - RETENTION_DAYS * DAY_MS;
        self.prune_vitals(cut)?;
        lock(&self.conn).execute("DELETE FROM buckets WHERE start_ms < ?1", params![cut])
    }

    /// The connection, for the other tables in this file (`labels.rs`).
    pub(crate) fn conn(&self) -> MutexGuard<'_, Connection> {
        lock(&self.conn)
    }

    pub fn stats(&self) -> rusqlite::Result<Stats> {
        let conn = lock(&self.conn);
        let (buckets, oldest_ms, newest_ms) = conn.query_row(
            "SELECT count(*), min(start_ms), max(start_ms) FROM buckets",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let file_bytes = ["", "-wal"]
            .iter()
            .filter_map(|ext| std::fs::metadata(format!("{}{ext}", self.path.display())).ok())
            .map(|m| m.len())
            .sum();
        Ok(Stats { buckets, oldest_ms, newest_ms, file_bytes })
    }

    /// A consistent copy of the whole database at `to` (replaced if there).
    pub fn export(&self, to: &Path) -> rusqlite::Result<()> {
        let _ = std::fs::remove_file(to);
        let to = to.to_str().ok_or(rusqlite::Error::InvalidPath(to.to_owned()))?;
        lock(&self.conn).execute("VACUUM INTO ?1", params![to])?;
        Ok(())
    }
}

/// Files from before 0.2.0-dev of 2026-12-10 hold bed temperature in the
/// sensor's hundredths of a degree: bucket `temp_sum`s and the `bedTemp` of
/// the hub's own session summaries. Rewrites them in °C, once per file
/// (`user_version` 1). Only values over 100 are touched (no bed is that hot
/// in °C), so running it on a file that is already °C changes nothing.
fn migrate_celsius(conn: &Connection) -> rusqlite::Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version >= 1 {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute("UPDATE buckets SET temp_sum = temp_sum / 100.0 WHERE temp_n > 0 AND temp_sum / temp_n > 100", [])?;
    let rows: Vec<(i64, String)> = tx
        .prepare("SELECT id, summary FROM sessions WHERE summary LIKE '%\"bedTemp\":{%'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, text) in rows {
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        let Some(t) = v.get_mut("bedTemp").and_then(|t| t.as_object_mut()) else { continue };
        if !t.get("avg").and_then(serde_json::Value::as_f64).is_some_and(|a| a > 100.0) {
            continue;
        }
        for k in ["avg", "low", "high"] {
            if let Some(x) = t.get(k).and_then(serde_json::Value::as_f64) {
                t.insert(k.into(), serde_json::json!((x / 10.0).round() / 10.0));
            }
        }
        tx.execute("UPDATE sessions SET summary = ?1 WHERE id = ?2", params![v.to_string(), id])?;
    }
    tx.execute_batch("PRAGMA user_version = 1")?;
    tx.commit()
}

/// A consistent copy of the database file `from` (with what its WAL holds)
/// at `to`, replaced if there. For update backups, from any process.
pub fn copy_file(from: &Path, to: &Path) -> rusqlite::Result<()> {
    let _ = std::fs::remove_file(to);
    let to = to.to_str().ok_or(rusqlite::Error::InvalidPath(to.to_owned()))?;
    Connection::open(from)?.execute("VACUUM INTO ?1", params![to])?;
    Ok(())
}

/// A window closes this long after it ends, so a record that arrives a
/// little late still lands in it.
pub const CLOSE_LAG_MS: i64 = 3_000;

/// Closed buckets waiting for the database and for presence, and the
/// vitals engine.
struct Pending {
    bucketer: Bucketer,
    store: Vec<Bucket>,
    presence: Vec<Bucket>,
    engine: vitals::Engine,
    vitals: Vec<metrics::Row>,
    window_ms: i64,
    pulse: f64,
}

impl Pending {
    fn closed(&mut self, done: Vec<Bucket>) {
        // Vitals only where the side shows a pulse: every in-bed window
        // does, and an empty bed (almost) never. The engine pairs the two
        // sides' windows to pick the clearer sensor (vitals crate docs).
        let mut out = Vec::new();
        for b in &done {
            self.engine.close(b.side, b.start, b.start + self.window_ms, b.piezo_range(), self.pulse, &mut out);
        }
        for w in out {
            if let Some(vitals) = w.vitals {
                self.vitals.push(metrics::Row { side: w.side, start: w.start, vitals });
            }
        }
        self.presence.extend(done.iter().cloned());
        self.store.extend(done);
    }
}

/// Turns the sensor stream into buckets and vitals and stores them.
pub struct Recorder {
    pending: Mutex<Pending>,
    store: Arc<Store>,
}

impl Recorder {
    #[must_use]
    pub fn new(store: Arc<Store>) -> Recorder {
        let cfg = Config::default();
        let pending = Pending {
            bucketer: Bucketer::new(&cfg),
            store: Vec::new(),
            presence: Vec::new(),
            engine: vitals::Engine::new(vitals::Config::default()),
            vitals: Vec::new(),
            window_ms: cfg.window_ms(),
            pulse: cfg.piezo_range_threshold,
        };
        Recorder { pending: Mutex::new(pending), store }
    }

    /// One NATS message. Anything that is not a sensor record is ignored.
    pub fn push(&self, subject: &str, payload: &[u8]) {
        if !SUBJECTS.contains(&subject) {
            return;
        }
        let Ok(rec) = raw_sensor::decode_record(payload) else { return };
        let samples = presence::input::samples(&rec);
        if samples.is_empty() {
            return;
        }
        let mut g = lock(&self.pending);
        let mut done = Vec::new();
        for s in samples {
            g.bucketer.push(s, &mut done);
        }
        // Windows this record closed are computed before its samples go
        // into the engine, so they end where the window ends.
        g.closed(done);
        g.engine.push(&rec);
    }

    fn close(&self, now_ms: i64) -> MutexGuard<'_, Pending> {
        let mut g = lock(&self.pending);
        let mut done = Vec::new();
        g.bucketer.tick(now_ms - CLOSE_LAG_MS, &mut done);
        g.closed(done);
        g
    }

    /// Closes finished windows and hands over the buckets closed since the
    /// last call, for live presence. The database gets them too.
    pub fn drain(&self, now_ms: i64) -> Vec<Bucket> {
        std::mem::take(&mut self.close(now_ms).presence)
    }

    /// Closes finished windows and writes what is done. Returns how many
    /// buckets.
    pub fn flush(&self, now_ms: i64) -> rusqlite::Result<usize> {
        let (done, vitals) = {
            let mut g = self.close(now_ms);
            (std::mem::take(&mut g.store), std::mem::take(&mut g.vitals))
        };
        let n = done.len();
        if let Err(e) = self.store.insert(&done) {
            // Keep them for the next try.
            let mut g = lock(&self.pending);
            g.store.splice(0..0, done);
            g.vitals.splice(0..0, vitals);
            return Err(e);
        }
        if let Err(e) = self.store.insert_vitals(&vitals) {
            lock(&self.pending).vitals.splice(0..0, vitals);
            return Err(e);
        }
        Ok(n)
    }
}

/// Writes buckets once a minute and prunes once a day.
pub fn spawn_writer(recorder: Arc<Recorder>, store: Arc<Store>) {
    thread::spawn(move || {
        let mut last_prune = 0_i64;
        loop {
            thread::sleep(FLUSH_EVERY);
            let now = i64::try_from(crate::now_ms()).unwrap_or(i64::MAX);
            if let Err(e) = recorder.flush(now) {
                eprintln!("bedussi-hub: storing buckets: {e}");
            }
            if now - last_prune >= DAY_MS {
                match store.prune(now) {
                    Ok(n) if n > 0 => eprintln!("bedussi-hub: pruned {n} buckets older than {RETENTION_DAYS} days"),
                    Ok(_) => {}
                    Err(e) => eprintln!("bedussi-hub: pruning buckets: {e}"),
                }
                last_prune = now;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files;

    fn bucket(side: Side, start: i64) -> Bucket {
        let mut b = Bucket::new(side, start, false);
        b.add_cap([1.0, 2.0, 3.0]);
        b.add_cap([3.0, 2.0, 1.0]);
        b.add_piezo(10.0);
        b.add_piezo(-4.0);
        b
    }

    #[test]
    fn buckets_round_trip_and_prune() {
        let dir = files::test_dir("store");
        let s = Store::open(&dir).unwrap();
        let day = DAY_MS;
        let now = 100 * day;
        let old = bucket(Side::Left, now - 31 * day);
        let mut empty = Bucket::new(Side::Right, now - 10_000, true);
        empty.temp_n = 1;
        empty.temp_sum = 30.5;
        let new = bucket(Side::Left, now - 10_000);
        s.insert(&[old.clone(), empty.clone(), new.clone()]).unwrap();
        // Same key replaces.
        s.insert(std::slice::from_ref(&new)).unwrap();
        let got = s.buckets(0, i64::MAX).unwrap();
        assert_eq!(got, vec![old, new.clone(), empty.clone()]);
        assert!(got[2].piezo_range().is_none(), "empty piezo comes back empty");
        assert_eq!(s.stats().unwrap().buckets, 3);

        assert_eq!(s.prune(now).unwrap(), 1);
        assert_eq!(s.buckets(0, i64::MAX).unwrap(), vec![new, empty]);
        let st = s.stats().unwrap();
        assert_eq!((st.buckets, st.oldest_ms), (2, Some(now - 10_000)));

        // Survives reopening; exports a readable copy.
        drop(s);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.stats().unwrap().buckets, 2);
        let out = dir.join("export.db");
        s.export(&out).unwrap();
        assert_eq!(Store::open_copy(&out).buckets(0, i64::MAX).unwrap().len(), 2);
    }

    /// A file from before °C: raw bucket temperatures and session summaries
    /// are rewritten once; °C values and later writes are left alone.
    #[test]
    fn old_files_are_moved_to_celsius() {
        let dir = files::test_dir("store-celsius");
        let s = Store::open(&dir).unwrap();
        let mut raw = Bucket::new(Side::Left, 0, false);
        (raw.temp_n, raw.temp_sum) = (2, 5_200.6);
        let mut c = Bucket::new(Side::Right, 0, false);
        (c.temp_n, c.temp_sum) = (2, 52.0);
        s.insert(&[raw, c]).unwrap();
        {
            let conn = s.conn();
            let ins = "INSERT INTO sessions (who, kind, date, in_ms, out_ms, in_bed_ms, exits, exit_ms, unknown_ms, data_gap, stretches, summary)
                       VALUES ('left', 'night', '2026-12-09', ?1, 2, 1, 0, 0, 0, 0, '[]', ?2)";
            let raw_sum = r#"{"hr":{"avg":58.0,"low":55.0,"high":61.0,"coverage":0.9},"br":null,"hrv":null,"bedTemp":{"avg":2600.3,"low":2581.0,"high":2634.9,"coverage":1.0},"windows":3}"#;
            conn.execute(ins, params![1, raw_sum]).unwrap();
            conn.execute(ins, params![10, r#"{"bedTemp":{"avg":26.1,"low":25.9,"high":26.4,"coverage":1.0},"windows":3}"#]).unwrap();
            conn.execute_batch("PRAGMA user_version = 0").unwrap();
        }
        drop(s);
        let s = Store::open(&dir).unwrap();
        let temps: Vec<f64> = s.buckets(0, i64::MAX).unwrap().iter().map(|b| b.bed_temp().unwrap()).collect();
        assert!((temps[0] - 26.003).abs() < 1e-9 && temps[1] == 26.0, "{temps:?}");
        let got: Vec<crate::history::Summary> = s
            .conn()
            .prepare("SELECT summary FROM sessions ORDER BY in_ms")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|t| serde_json::from_str(&t.unwrap()).unwrap())
            .collect();
        let t = got[0].bed_temp.unwrap();
        assert_eq!((t.avg, t.low, t.high, t.coverage), (26.0, 25.8, 26.3, 1.0));
        assert_eq!(got[0].hr.unwrap().avg, 58.0, "other measures untouched");
        assert_eq!(got[1].bed_temp.unwrap().avg, 26.1, "°C summaries untouched");

        // Once only: a bucket stored later is not scaled again.
        let mut later = Bucket::new(Side::Left, 10_000, false);
        (later.temp_n, later.temp_sum) = (1, 260.0);
        s.insert(&[later]).unwrap();
        drop(s);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.buckets(10_000, 20_000).unwrap()[0].temp_sum, 260.0);
    }

    #[test]
    fn the_recorder_buckets_the_stream() {
        let dir = files::test_dir("recorder");
        let store = Arc::new(Store::open(&dir).unwrap());
        let r = Recorder::new(store.clone());
        let start = 1_765_000_000_i64;
        for rec in raw_sensor::fixtures::records(raw_sensor::fixtures::Model::Pod4, start, 30) {
            let bytes = rec.encode(&raw_sensor::Options::default());
            let subject = match rec.kind {
                raw_sensor::RecordKind::CapSense(_) => "rawmem.sens.capsense",
                raw_sensor::RecordKind::PiezoDual(_) => "rawmem.sens.piezo",
                raw_sensor::RecordKind::BedTemp(_) => "rawmem.sens.bedtemp",
                _ => "rawmem.other",
            };
            r.push(subject, &bytes);
        }
        let live = r.drain((start + 60) * 1000);
        let n = r.flush((start + 60) * 1000).unwrap();
        assert_eq!(live.len(), n, "presence sees every bucket the store gets");
        assert!(n >= 4, "30 s of both sides makes at least 4 buckets, got {n}");
        let got = store.buckets(0, i64::MAX).unwrap();
        assert_eq!(got.len(), n);
        assert!(got.iter().any(|b| b.cap_n > 0 && b.piezo_n > 0));
    }

    /// Windows with a pulse get vitals rows; quiet windows don't.
    #[test]
    fn the_recorder_stores_vitals_where_there_is_a_pulse() {
        use raw_sensor::{Number, PiezoDual, Record, RecordKind};
        let dir = files::test_dir("recorder-vitals");
        let store = Arc::new(Store::open(&dir).unwrap());
        let r = Recorder::new(store.clone());
        let start = 1_765_000_000_i64;
        for s in 0..60_i64 {
            // Left swings slowly (a range far over the pulse threshold);
            // right is flat.
            let left: Vec<i32> = (0..500)
                .map(|i| {
                    let t = s as f64 + f64::from(i) / 500.0;
                    (1_000_000.0 + 200_000.0 * (t * 0.6).sin()) as i32
                })
                .collect();
            let rec = Record {
                ts: Some(Number::from(start + s)),
                seq: None,
                kind: RecordKind::PiezoDual(PiezoDual { left1: Some(left), right1: Some(vec![1_000_000; 500]), ..Default::default() }),
                extra: Vec::new(),
            };
            r.push("rawmem.sens.piezo", &rec.encode(&raw_sensor::Options::default()));
        }
        r.flush((start + 70) * 1000).unwrap();
        let pts = store.series(None, 0, i64::MAX).unwrap();
        assert!(pts.len() >= 10, "{pts:?}");
        assert!(pts.iter().filter(|p| p.side == Side::Left).all(|p| p.hr_quality.is_some()), "{pts:?}");
        assert!(pts.iter().filter(|p| p.side == Side::Right).all(|p| p.hr_quality.is_none()), "{pts:?}");
        // Pruned with the buckets.
        store.prune((start + 70) * 1000 + 31 * DAY_MS).unwrap();
        let n: i64 = store.conn().query_row("SELECT count(*) FROM vitals", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }

    impl Store {
        fn open_copy(path: &Path) -> Store {
            Store { path: path.to_owned(), conn: Mutex::new(Connection::open(path).unwrap()) }
        }
    }
}
