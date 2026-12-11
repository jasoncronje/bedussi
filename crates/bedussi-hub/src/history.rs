//! Closed sleep sessions in the hub's SQLite file (docs/SESSIONS.md), each
//! with a summary of heart rate, breathing, HRV and bed temperature over its
//! in-bed stretches (PRD 5.7). Kept forever (PRD 5.8), unlike the 10 s
//! data they summarise.
//!
//! Sessions can also come from another program the hub replaced
//! (`source`, e.g. `free-sleep`, `free_sleep_history.rs`). Those keep their
//! own readings in `imported_vitals`, apart from the hub's 10 s metrics, and
//! are never pruned.
//!
//! Before this table, closed sessions were appended to `sessions.jsonl`.
//! [`import_jsonl`] moves that file in once at start and renames it
//! `sessions.jsonl.imported`.

use std::fs;
use std::io;
use std::path::Path;

use jiff::tz::TimeZone;
use presence::Side;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::metrics::Point;
use crate::sessions::{Kind, Session};
use crate::store::Store;

/// Most sessions one list returns.
pub const MAX_LIMIT: usize = 1000;

pub(crate) fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sessions (
           id INTEGER PRIMARY KEY AUTOINCREMENT,
           who TEXT NOT NULL,
           kind TEXT NOT NULL,
           date TEXT NOT NULL,
           in_ms INTEGER NOT NULL,
           out_ms INTEGER NOT NULL,
           in_bed_ms INTEGER NOT NULL,
           exits INTEGER NOT NULL,
           exit_ms INTEGER NOT NULL,
           unknown_ms INTEGER NOT NULL,
           data_gap INTEGER NOT NULL,
           stretches TEXT NOT NULL,
           summary TEXT NOT NULL,
           UNIQUE (who, in_ms)
         );
         CREATE INDEX IF NOT EXISTS sessions_out ON sessions (out_ms);
         CREATE INDEX IF NOT EXISTS sessions_date ON sessions (date);
         CREATE TABLE IF NOT EXISTS imported_vitals (
           source TEXT NOT NULL,
           side INTEGER NOT NULL,
           at_ms INTEGER NOT NULL,
           hr REAL, br REAL, hrv REAL,
           PRIMARY KEY (source, side, at_ms)
         ) WITHOUT ROWID;",
    )?;
    // Files from before imports: every session there is the hub's own.
    let has_source = conn
        .prepare("SELECT 1 FROM pragma_table_info('sessions') WHERE name = 'source'")?
        .exists([])?;
    if !has_source {
        conn.execute_batch("ALTER TABLE sessions ADD COLUMN source TEXT NOT NULL DEFAULT 'hub'")?;
    }
    Ok(())
}

/// The `source` of the hub's own sessions.
pub const OWN: &str = "hub";

/// Whose session: a side, or one sleeper across the bed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Who {
    Left,
    Right,
    Bed,
}

impl Who {
    pub fn name(self) -> &'static str {
        match self {
            Who::Left => "left",
            Who::Right => "right",
            Who::Bed => "bed",
        }
    }

    pub fn parse(s: &str) -> Option<Who> {
        match s {
            "left" => Some(Who::Left),
            "right" => Some(Who::Right),
            "bed" => Some(Who::Bed),
            _ => None,
        }
    }

    /// The sensor side, or None for both.
    pub fn side(self) -> Option<Side> {
        match self {
            Who::Left => Some(Side::Left),
            Who::Right => Some(Side::Right),
            Who::Bed => None,
        }
    }
}

/// One measure over a session: mean, 10th and 90th percentile of its 10 s
/// values, and the share of the session's in-bed windows that had one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stat {
    pub avg: f64,
    pub low: f64,
    pub high: f64,
    pub coverage: f64,
}

/// What a session's vitals and bed temperature came to. All uncalibrated;
/// HRV experimental.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Heart rate, beats a minute.
    pub hr: Option<Stat>,
    /// Breathing rate, breaths a minute.
    pub br: Option<Stat>,
    /// HRV (RMSSD over 300 s; SDNN before 2026-12-10), ms. Experimental.
    pub hrv: Option<Stat>,
    /// Bed temperature, °C.
    pub bed_temp: Option<Stat>,
    /// In-bed 10 s windows the summary looked at.
    pub windows: u32,
}

/// A stored session, as the API shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stored {
    pub id: i64,
    pub who: Who,
    pub kind: Kind,
    /// The wake date (local date of the out time), `YYYY-MM-DD`.
    pub date: String,
    pub in_ms: i64,
    pub out_ms: i64,
    pub in_bed_ms: i64,
    pub exits: u32,
    pub exit_ms: i64,
    pub unknown_ms: i64,
    pub data_gap: bool,
    pub stretches: Vec<[i64; 2]>,
    pub summary: Summary,
    /// Who recorded it: `hub`, or the program it was imported from
    /// (`free-sleep`).
    pub source: String,
    /// Always true until metrics are benchmarked (v2).
    pub uncalibrated: bool,
}

pub(crate) fn stat(mut v: Vec<f64>, windows: usize) -> Option<Stat> {
    if v.is_empty() || windows == 0 {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let at = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    let r = |x: f64| (x * 10.0).round() / 10.0;
    Some(Stat {
        avg: r(v.iter().sum::<f64>() / v.len() as f64),
        low: r(at(0.1)),
        high: r(at(0.9)),
        coverage: ((v.len() as f64 / windows as f64).min(1.0) * 100.0).round() / 100.0,
    })
}

/// Summarises the windows of one session. With both sides (one sleeper),
/// each window takes the side with the better quality for each measure.
pub fn summarize(points: &[Point]) -> Summary {
    let (mut hr, mut br, mut hrv, mut temp) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut windows = 0;
    let mut i = 0;
    while i < points.len() {
        let start = points[i].start_ms;
        let mut j = i;
        while j < points.len() && points[j].start_ms == start {
            j += 1;
        }
        let w = &points[i..j];
        windows += 1;
        let best = |v: fn(&Point) -> (Option<f64>, Option<f64>)| {
            w.iter().filter_map(|p| v(p).0.map(|x| (x, v(p).1.unwrap_or(0.0)))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|t| t.0)
        };
        hr.extend(best(|p| (p.hr, p.hr_quality)));
        br.extend(best(|p| (p.br, p.br_quality)));
        hrv.extend(best(|p| (p.hrv, p.hrv_quality)));
        let temps: Vec<f64> = w.iter().filter_map(|p| p.bed_temp).collect();
        if !temps.is_empty() {
            temp.push(temps.iter().sum::<f64>() / temps.len() as f64);
        }
        i = j;
    }
    Summary {
        hr: stat(hr, windows),
        br: stat(br, windows),
        hrv: stat(hrv, windows),
        bed_temp: stat(temp, windows),
        windows: windows as u32,
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Night => "night",
        Kind::Nap => "nap",
    }
}

const COLUMNS: &str =
    "id, who, kind, date, in_ms, out_ms, in_bed_ms, exits, exit_ms, unknown_ms, data_gap, stretches, summary, source";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Stored> {
    let text = |i: usize| -> rusqlite::Result<String> { r.get(i) };
    Ok(Stored {
        id: r.get(0)?,
        who: Who::parse(&text(1)?).unwrap_or(Who::Bed),
        kind: if text(2)? == "night" { Kind::Night } else { Kind::Nap },
        date: text(3)?,
        in_ms: r.get(4)?,
        out_ms: r.get(5)?,
        in_bed_ms: r.get(6)?,
        exits: r.get(7)?,
        exit_ms: r.get(8)?,
        unknown_ms: r.get(9)?,
        data_gap: r.get(10)?,
        stretches: serde_json::from_str(&text(11)?).unwrap_or_default(),
        summary: serde_json::from_str(&text(12)?).unwrap_or_default(),
        source: text(13)?,
        uncalibrated: true,
    })
}

/// Which sessions to list.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub who: Option<Who>,
    /// Sessions that end at or after this, Unix ms.
    pub from_ms: Option<i64>,
    /// Sessions that start before this, Unix ms.
    pub to_ms: Option<i64>,
    /// Wake dates from this (inclusive), `YYYY-MM-DD`.
    pub from_date: Option<String>,
    /// Wake dates up to this (inclusive).
    pub to_date: Option<String>,
    pub limit: usize,
}

impl Store {
    /// The windows a session covers: its stretches (or in to out when it has
    /// none), on its side or both.
    pub fn session_points(&self, who: Who, in_ms: i64, out_ms: i64, stretches: &[[i64; 2]]) -> rusqlite::Result<Vec<Point>> {
        let spans: Vec<[i64; 2]> = if stretches.is_empty() { vec![[in_ms, out_ms]] } else { stretches.to_vec() };
        let mut out = Vec::new();
        for [a, b] in spans {
            out.extend(self.series(who.side(), a, b)?);
        }
        Ok(out)
    }

    /// Stores a closed session with its summary. A session with the same
    /// tracker and in time is kept as it was. Returns the row id, or None
    /// when it was already there.
    pub fn add_session(&self, who: Who, s: &Session, tz: &TimeZone) -> rusqlite::Result<Option<i64>> {
        let summary = summarize(&self.session_points(who, s.in_at, s.out_at, &s.stretches)?);
        let date = s.date(tz).map(|d| d.to_string()).unwrap_or_default();
        insert_session(&self.conn(), OWN, who, s, &date, &summary)
    }

    /// Sessions matching `f`, newest first.
    pub fn sessions(&self, f: &Filter) -> rusqlite::Result<Vec<Stored>> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM sessions
             WHERE (?1 IS NULL OR who = ?1) AND (?2 IS NULL OR out_ms >= ?2) AND (?3 IS NULL OR in_ms < ?3)
               AND (?4 IS NULL OR date >= ?4) AND (?5 IS NULL OR date <= ?5)
             ORDER BY out_ms DESC, id DESC LIMIT ?6"
        ))?;
        let rows = st.query_map(
            params![f.who.map(Who::name), f.from_ms, f.to_ms, f.from_date, f.to_date, f.limit.min(MAX_LIMIT) as i64],
            row,
        )?;
        rows.collect()
    }

    pub fn session(&self, id: i64) -> rusqlite::Result<Option<Stored>> {
        self.conn().query_row(&format!("SELECT {COLUMNS} FROM sessions WHERE id = ?1"), params![id], row).optional()
    }
}

/// Inserts a session unless one with the same tracker and in time is there.
pub(crate) fn insert_session(
    conn: &Connection,
    source: &str,
    who: Who,
    s: &Session,
    date: &str,
    summary: &Summary,
) -> rusqlite::Result<Option<i64>> {
    let n = conn.execute(
        "INSERT OR IGNORE INTO sessions (who, kind, date, in_ms, out_ms, in_bed_ms, exits, exit_ms, unknown_ms,
           data_gap, stretches, summary, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            who.name(),
            kind_name(s.kind),
            date,
            s.in_at,
            s.out_at,
            s.in_bed_ms,
            s.exits,
            s.exit_ms,
            s.unknown_ms,
            s.data_gap,
            serde_json::to_string(&s.stretches).unwrap_or_else(|_| "[]".into()),
            serde_json::to_string(summary).unwrap_or_else(|_| "{}".into()),
            source,
        ],
    )?;
    Ok((n == 1).then(|| conn.last_insert_rowid()))
}

impl Store {
    /// An imported session's readings from in to out, as points with no
    /// quality or bed temperature. Empty for the hub's own sessions.
    pub fn imported_points(&self, s: &Stored, to_ms: i64) -> rusqlite::Result<Vec<Point>> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT side, at_ms, hr, br, hrv FROM imported_vitals
             WHERE source = ?1 AND at_ms >= ?2 AND at_ms < ?3 AND (?4 < 0 OR side = ?4)
             ORDER BY at_ms, side",
        )?;
        let side = s.who.side().map_or(-1, |x| x.index() as i64);
        let rows = st.query_map(params![s.source, s.in_ms, to_ms, side], |r| {
            Ok(Point {
                side: if r.get::<_, i64>(0)? == 0 { Side::Left } else { Side::Right },
                start_ms: r.get(1)?,
                hr: r.get(2)?,
                hr_quality: None,
                br: r.get(3)?,
                br_quality: None,
                hrv: r.get(4)?,
                hrv_quality: None,
                movement: None,
                bed_temp: None,
            })
        })?;
        rows.collect()
    }
}

/// A line of the old `sessions.jsonl`.
#[derive(Deserialize)]
struct Line {
    who: String,
    #[serde(flatten)]
    session: Session,
}

/// Moves `sessions.jsonl` (from before the table) into the database once,
/// then renames it `sessions.jsonl.imported`. Returns how many sessions were
/// added. Unreadable lines are skipped and logged.
pub fn import_jsonl(store: &Store, dir: &Path, tz: &TimeZone) -> io::Result<usize> {
    let path = dir.join("sessions.jsonl");
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut added = 0;
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let parsed: Result<Line, _> = serde_json::from_str(line);
        let Some((who, s)) = parsed.ok().and_then(|l| Some((Who::parse(&l.who)?, l.session))) else {
            eprintln!("bedussi-hub: {}: line {} unreadable, skipped", path.display(), n + 1);
            continue;
        };
        if store.add_session(who, &s, tz).map_err(io::Error::other)?.is_some() {
            added += 1;
        }
    }
    fs::rename(&path, dir.join("sessions.jsonl.imported"))?;
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files;
    use crate::metrics::Row;
    use presence::bucket::Bucket;
    use vitals::Vitals;

    const W: i64 = 10_000;

    fn night(in_at: i64, stretches: Vec<[i64; 2]>) -> Session {
        let out_at = stretches.last().map_or(in_at, |s| s[1]);
        let in_bed_ms = stretches.iter().map(|s| s[1] - s[0]).sum();
        Session {
            kind: Kind::Night,
            in_at,
            out_at,
            in_bed_ms,
            exits: stretches.len().saturating_sub(1) as u32,
            exit_ms: out_at - in_at - in_bed_ms,
            unknown_ms: 0,
            data_gap: false,
            stretches,
        }
    }

    /// Buckets (bed temperature 30 + side) and vitals for both sides every
    /// 10 s from `from` to `to`: left heart rate 60, right 70 at lower
    /// quality; breathing and HRV only on the left.
    fn fill(store: &Store, from: i64, to: i64) {
        let (mut buckets, mut rows) = (Vec::new(), Vec::new());
        let mut t = from;
        while t < to {
            for side in Side::BOTH {
                let mut b = Bucket::new(side, t, false);
                b.temp_n = 1;
                b.temp_sum = 30.0 + side.index() as f64;
                buckets.push(b);
                let left = side == Side::Left;
                rows.push(Row {
                    side,
                    start: t,
                    vitals: Vitals {
                        hr: Some(if left { 60.0 } else { 70.0 }),
                        hr_quality: if left { 0.8 } else { 0.4 },
                        br: left.then_some(15.0),
                        br_quality: 0.6,
                        hrv: left.then_some(50.0),
                        hrv_quality: 0.9,
                        movement: Some(0.0),
                    },
                });
            }
            t += W;
        }
        store.insert(&buckets).unwrap();
        store.insert_vitals(&rows).unwrap();
    }

    #[test]
    fn sessions_store_summaries_and_list() {
        let dir = files::test_dir("history");
        let store = Store::open(&dir).unwrap();
        let tz = jiff::tz::db().get("Europe/London").unwrap();
        let t0: i64 = "2026-12-08T23:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond();
        let h = 3_600_000;
        fill(&store, t0, t0 + 9 * h);
        // In 23:00 to 03:00 and 03:30 to 07:00; the exit is out of bed.
        let s = night(t0, vec![[t0, t0 + 4 * h], [t0 + 4 * h + h / 2, t0 + 8 * h]]);
        let id = store.add_session(Who::Left, &s, &tz).unwrap().unwrap();
        assert_eq!(store.add_session(Who::Left, &s, &tz).unwrap(), None, "the same session twice is one");
        let got = store.session(id).unwrap().unwrap();
        assert_eq!(got.date, "2026-12-09");
        assert_eq!(got.stretches, s.stretches);
        let sum = got.summary;
        assert_eq!(i64::from(sum.windows), (15 * h / 2) / W);
        assert_eq!(sum.hr.map(|x| (x.avg, x.coverage)), Some((60.0, 1.0)));
        assert_eq!(sum.hrv.map(|x| x.avg), Some(50.0));
        assert_eq!(sum.bed_temp.map(|x| x.avg), Some(30.0));

        // One sleeper: the better side per window, both temperatures.
        let b = night(t0, vec![[t0, t0 + h / 2]]);
        let bid = store.add_session(Who::Bed, &b, &tz).unwrap().unwrap();
        let bs = store.session(bid).unwrap().unwrap().summary;
        assert_eq!(bs.hr.map(|x| x.avg), Some(60.0));
        assert_eq!(bs.bed_temp.map(|x| x.avg), Some(30.5));

        // Lists: newest first, by side, by date.
        let all = store.sessions(&Filter { limit: 10, ..Filter::default() }).unwrap();
        assert_eq!(all.iter().map(|s| s.id).collect::<Vec<_>>(), vec![id, bid]);
        let left = store.sessions(&Filter { who: Some(Who::Left), limit: 10, ..Filter::default() }).unwrap();
        assert_eq!(left.len(), 1);
        let day = |d: &str| Filter { from_date: Some(d.into()), to_date: Some(d.into()), limit: 10, ..Filter::default() };
        assert_eq!(store.sessions(&day("2026-12-09")).unwrap().len(), 1);
        assert_eq!(store.sessions(&day("2026-12-08")).unwrap().len(), 1, "the 30 min bed session woke on the 8th");
        let late = Filter { from_ms: Some(t0 + 2 * h), limit: 10, ..Filter::default() };
        assert_eq!(store.sessions(&late).unwrap().len(), 1);
    }

    #[test]
    fn the_old_jsonl_is_imported_once() {
        let dir = files::test_dir("history-import");
        let store = Store::open(&dir).unwrap();
        let tz = TimeZone::UTC;
        let line = r#"{"who":"right","kind":"nap","inAt":1000,"outAt":2000000,"inBedMs":1999000,"exits":0,"exitMs":0,"unknownMs":0,"dataGap":false}"#;
        fs::write(dir.join("sessions.jsonl"), format!("{line}\nnot json\n{line}\n")).unwrap();
        assert_eq!(import_jsonl(&store, &dir, &tz).unwrap(), 1);
        assert!(!dir.join("sessions.jsonl").exists() && dir.join("sessions.jsonl.imported").exists());
        assert_eq!(import_jsonl(&store, &dir, &tz).unwrap(), 0);
        let got = store.sessions(&Filter { limit: 5, ..Filter::default() }).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].who, got[0].kind, got[0].date.as_str()), (Who::Right, Kind::Nap, "1970-01-01"));
        assert!(got[0].stretches.is_empty() && got[0].summary.hr.is_none());
    }
}
