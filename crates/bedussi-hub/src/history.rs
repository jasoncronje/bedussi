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
//! Sessions can be fixed by hand ([`Store::edit_session`]): deleted, flipped
//! between night and nap, or given other in and out times. A deleted
//! session keeps its row, marked, so a rebuild (`rebuild.rs`) leaves its
//! time alone and v2 tuning can learn from it.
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
    // Hand edits, added 2026-12-11. `original` is the kind and times from
    // before the first edit, as JSON.
    for (name, decl) in [("edited", "INTEGER NOT NULL DEFAULT 0"), ("deleted", "INTEGER NOT NULL DEFAULT 0"), ("original", "TEXT")] {
        let has = conn.prepare("SELECT 1 FROM pragma_table_info('sessions') WHERE name = ?1")?.exists([name])?;
        if !has {
            conn.execute_batch(&format!("ALTER TABLE sessions ADD COLUMN {name} {decl}"))?;
        }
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
    /// The share of the measured in-bed time spent moving, 0 to 1, to 3
    /// decimals: the mean of the windows' `movement`. None when no window
    /// has one (hubs before 2026-12-11, imports), and on summaries stored
    /// before this field.
    pub movement: Option<f64>,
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
    /// Changed by hand (kind or times).
    pub edited: bool,
    /// Deleted by hand. Kept, so a rebuild leaves its time alone.
    pub deleted: bool,
    /// The kind and times from before the first hand edit.
    pub original: Option<Original>,
    /// Always true until metrics are benchmarked (v2).
    pub uncalibrated: bool,
}

/// What a session was before it was edited by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Original {
    pub kind: Kind,
    pub in_ms: i64,
    pub out_ms: i64,
}

/// A hand edit (docs/SESSIONS.md). Fields left out stay as they are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edit {
    pub kind: Option<Kind>,
    pub in_ms: Option<i64>,
    pub out_ms: Option<i64>,
    /// `false` brings a deleted session back; `true` deletes it.
    pub deleted: Option<bool>,
}

/// Why a hand edit was turned down.
#[derive(Debug)]
pub enum EditError {
    NotFound,
    /// The body asks for something that can't be (400).
    Bad(String),
    /// It would collide with another session (409).
    Conflict(String),
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for EditError {
    fn from(e: rusqlite::Error) -> Self {
        EditError::Db(e)
    }
}

/// The longest a session can be made by hand.
pub const MAX_EDIT_MS: i64 = 36 * 3_600_000;

/// A session's stretches and counts after its in and out times were moved
/// by hand: stretches are cut to the new times, and the first and last are
/// stretched to reach them. Sessions without stretches keep none.
fn retime(s: &Stored, in_ms: i64, out_ms: i64) -> (Vec<[i64; 2]>, i64, u32, i64, i64, bool) {
    if s.stretches.is_empty() {
        let span = out_ms - in_ms;
        let exit_ms = s.exit_ms.min(span);
        let unknown_ms = s.unknown_ms.min(span - exit_ms);
        return (Vec::new(), span - exit_ms - unknown_ms, s.exits, exit_ms, unknown_ms, s.data_gap);
    }
    let mut v: Vec<[i64; 2]> =
        s.stretches.iter().map(|&[a, b]| [a.max(in_ms), b.min(out_ms)]).filter(|[a, b]| a < b).collect();
    if v.is_empty() {
        v.push([in_ms, out_ms]);
    } else {
        let last = v.len() - 1;
        v[0][0] = in_ms;
        v[last][1] = out_ms;
    }
    let in_bed: i64 = v.iter().map(|[a, b]| b - a).sum();
    let gaps = v.len() as u32 - 1;
    let away = out_ms - in_ms - in_bed;
    // Which of the gaps that are left were exits and which were data gaps
    // isn't stored; exits come first.
    let exits = s.exits.min(gaps);
    let unknown_ms = if exits == 0 { away } else if gaps > exits { s.unknown_ms.min(away) } else { 0 };
    (v, in_bed, exits, away - unknown_ms, unknown_ms, s.data_gap && unknown_ms > 0)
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
/// each window takes the side with the better quality for each measure,
/// and for movement (which has no quality) the side that moved more.
pub fn summarize(points: &[Point]) -> Summary {
    let (mut hr, mut br, mut hrv, mut temp) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut moved, mut measured) = (0.0, 0_u32);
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
        if let Some(m) = w.iter().filter_map(|p| p.movement).max_by(f64::total_cmp) {
            moved += m.clamp(0.0, 1.0);
            measured += 1;
        }
        i = j;
    }
    Summary {
        hr: stat(hr, windows),
        br: stat(br, windows),
        hrv: stat(hrv, windows),
        bed_temp: stat(temp, windows),
        // Not `stat`'s one decimal: a night's share is a few hundredths.
        movement: (measured > 0).then(|| (moved / f64::from(measured) * 1000.0).round() / 1000.0),
        windows: windows as u32,
    }
}

pub(crate) fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Night => "night",
        Kind::Nap => "nap",
    }
}

const COLUMNS: &str = "id, who, kind, date, in_ms, out_ms, in_bed_ms, exits, exit_ms, unknown_ms, data_gap, stretches, \
     summary, source, edited, deleted, original";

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
        edited: r.get(14)?,
        deleted: r.get(15)?,
        original: r.get::<_, Option<String>>(16)?.and_then(|t| serde_json::from_str(&t).ok()),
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
    /// Also sessions deleted by hand.
    pub deleted: bool,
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

    /// Stores a closed session (or one stored early) with its summary. A
    /// session with the same tracker and in time is kept as it was, unless
    /// it is the hub's own, nobody edited or deleted it, and `s` ends later:
    /// one stored early that went on (docs/SESSIONS.md rule 9). Returns the
    /// row id, or None when nothing changed.
    pub fn add_session(&self, who: Who, s: &Session, tz: &TimeZone) -> rusqlite::Result<Option<i64>> {
        let summary = summarize(&self.session_points(who, s.in_at, s.out_at, &s.stretches)?);
        let date = s.date(tz).map(|d| d.to_string()).unwrap_or_default();
        let conn = self.conn();
        if let Some(id) = insert_session(&conn, OWN, who, s, &date, &summary)? {
            return Ok(Some(id));
        }
        conn.query_row(
            "UPDATE sessions SET kind = ?3, date = ?4, out_ms = ?5, in_bed_ms = ?6, exits = ?7, exit_ms = ?8,
               unknown_ms = ?9, data_gap = ?10, stretches = ?11, summary = ?12
             WHERE who = ?1 AND in_ms = ?2 AND source = ?13 AND NOT edited AND NOT deleted AND out_ms < ?5
             RETURNING id",
            params![
                who.name(),
                s.in_at,
                kind_name(s.kind),
                date,
                s.out_at,
                s.in_bed_ms,
                s.exits,
                s.exit_ms,
                s.unknown_ms,
                s.data_gap,
                serde_json::to_string(&s.stretches).unwrap_or_else(|_| "[]".into()),
                serde_json::to_string(&summary).unwrap_or_else(|_| "{}".into()),
                OWN,
            ],
            |r| r.get(0),
        )
        .optional()
    }

    /// Sessions matching `f`, newest first.
    pub fn sessions(&self, f: &Filter) -> rusqlite::Result<Vec<Stored>> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM sessions
             WHERE (?1 IS NULL OR who = ?1) AND (?2 IS NULL OR out_ms >= ?2) AND (?3 IS NULL OR in_ms < ?3)
               AND (?4 IS NULL OR date >= ?4) AND (?5 IS NULL OR date <= ?5) AND (?7 OR NOT deleted)
             ORDER BY out_ms DESC, id DESC LIMIT ?6"
        ))?;
        let rows = st.query_map(
            params![
                f.who.map(Who::name),
                f.from_ms,
                f.to_ms,
                f.from_date,
                f.to_date,
                f.limit.min(MAX_LIMIT) as i64,
                f.deleted
            ],
            row,
        )?;
        rows.collect()
    }

    /// Every session that ends at or after `from_ms`, deleted ones too,
    /// oldest first. For rebuilds.
    pub fn sessions_from(&self, from_ms: i64) -> rusqlite::Result<Vec<Stored>> {
        let conn = self.conn();
        let mut st =
            conn.prepare_cached(&format!("SELECT {COLUMNS} FROM sessions WHERE out_ms >= ?1 ORDER BY in_ms, id"))?;
        let rows = st.query_map(params![from_ms], row)?;
        rows.collect()
    }

    /// A session's summary over `stretches`, or None when the hub has no
    /// 10 s data there (older than the retention, or imported).
    pub fn summary_of(&self, who: Who, in_ms: i64, out_ms: i64, stretches: &[[i64; 2]]) -> rusqlite::Result<Option<Summary>> {
        let sum = summarize(&self.session_points(who, in_ms, out_ms, stretches)?);
        Ok((sum.windows > 0).then_some(sum))
    }

    /// Applies a hand edit and marks the session. Times that change cut or
    /// stretch its in-bed stretches ([`retime`]) and redo the wake date and,
    /// where the hub still has the 10 s data, the summary. The kind only
    /// changes when the edit names one. A deleted session takes no edit but
    /// `deleted: false`.
    pub fn edit_session(&self, id: i64, e: &Edit, tz: &TimeZone) -> Result<Stored, EditError> {
        let old = self.session(id)?.ok_or(EditError::NotFound)?;
        if *e == Edit::default() {
            return Err(EditError::Bad("nothing to change: send kind, inMs, outMs or deleted".into()));
        }
        let deleted = e.deleted.unwrap_or(old.deleted);
        if old.deleted && deleted {
            return Err(EditError::Conflict("the session is deleted; send {\"deleted\": false} to bring it back".into()));
        }
        let (in_ms, out_ms) = (e.in_ms.unwrap_or(old.in_ms), e.out_ms.unwrap_or(old.out_ms));
        if in_ms < 0 || out_ms <= in_ms {
            return Err(EditError::Bad("outMs must be after inMs".into()));
        }
        if out_ms - in_ms > MAX_EDIT_MS {
            return Err(EditError::Bad(format!("a session can be at most {} h long", MAX_EDIT_MS / 3_600_000)));
        }
        let kind = e.kind.unwrap_or(old.kind);
        let retimed = (in_ms, out_ms) != (old.in_ms, old.out_ms);
        let edited = old.edited || retimed || kind != old.kind;
        let original = old.original.or((edited && !old.edited).then_some(Original {
            kind: old.kind,
            in_ms: old.in_ms,
            out_ms: old.out_ms,
        }));
        let mut new = Stored { kind, in_ms, out_ms, edited, deleted, original, ..old.clone() };
        if retimed {
            (new.stretches, new.in_bed_ms, new.exits, new.exit_ms, new.unknown_ms, new.data_gap) = retime(&old, in_ms, out_ms);
            new.date = jiff::Timestamp::from_millisecond(out_ms)
                .map(|t| t.to_zoned(tz.clone()).date().to_string())
                .unwrap_or(old.date.clone());
            if let Some(sum) = self.summary_of(new.who, in_ms, out_ms, &new.stretches)? {
                new.summary = sum;
            }
        }
        let conn = self.conn();
        if !deleted && (retimed || old.deleted) {
            let clash: bool = conn
                .prepare_cached(
                    "SELECT 1 FROM sessions WHERE who = ?1 AND id != ?2 AND NOT deleted AND in_ms < ?4 AND out_ms > ?3",
                )?
                .exists(params![new.who.name(), id, in_ms, out_ms])?;
            if clash {
                return Err(EditError::Conflict("another session covers part of that time".into()));
            }
        }
        let done = conn.execute(
            "UPDATE sessions SET kind = ?2, date = ?3, in_ms = ?4, out_ms = ?5, in_bed_ms = ?6, exits = ?7, exit_ms = ?8,
               unknown_ms = ?9, data_gap = ?10, stretches = ?11, summary = ?12, edited = ?13, deleted = ?14, original = ?15
             WHERE id = ?1",
            params![
                id,
                kind_name(new.kind),
                new.date,
                new.in_ms,
                new.out_ms,
                new.in_bed_ms,
                new.exits,
                new.exit_ms,
                new.unknown_ms,
                new.data_gap,
                serde_json::to_string(&new.stretches).unwrap_or_else(|_| "[]".into()),
                serde_json::to_string(&new.summary).unwrap_or_else(|_| "{}".into()),
                new.edited,
                new.deleted,
                new.original.and_then(|o| serde_json::to_string(&o).ok()),
            ],
        );
        match done {
            Ok(_) => Ok(new),
            // UNIQUE (who, in_ms): a deleted session starts at that time.
            Err(rusqlite::Error::SqliteFailure(f, _)) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
                Err(EditError::Conflict("another session starts at that time".into()))
            }
            Err(e) => Err(e.into()),
        }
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
    fn a_session_stored_early_grows_in_place() {
        let dir = files::test_dir("history-early");
        let store = Store::open(&dir).unwrap();
        let tz = jiff::tz::db().get("Europe/London").unwrap();
        let t0: i64 = "2026-12-08T23:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond();
        let h = 3_600_000;
        fill(&store, t0, t0 + 9 * h);
        let early = night(t0, vec![[t0, t0 + 7 * h]]);
        let id = store.add_session(Who::Left, &early, &tz).unwrap().unwrap();
        // Back in bed: the night went on to 08:00.
        let full = night(t0, vec![[t0, t0 + 7 * h], [t0 + 7 * h + h / 4, t0 + 8 * h]]);
        assert_eq!(store.add_session(Who::Left, &full, &tz).unwrap(), Some(id));
        let got = store.session(id).unwrap().unwrap();
        assert_eq!((got.out_ms, got.in_bed_ms), (full.out_at, full.in_bed_ms));
        assert!(got.summary.windows > 0);
        // Never shrinks.
        assert_eq!(store.add_session(Who::Left, &early, &tz).unwrap(), None);
        assert_eq!(store.session(id).unwrap().unwrap().out_ms, full.out_at);
        // A hand edit wins over a later close.
        store.edit_session(id, &Edit { kind: Some(Kind::Nap), ..Edit::default() }, &tz).unwrap();
        let longer = night(t0, vec![[t0, t0 + 9 * h]]);
        assert_eq!(store.add_session(Who::Left, &longer, &tz).unwrap(), None);
        assert_eq!(store.session(id).unwrap().unwrap().out_ms, full.out_at);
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
        assert_eq!(sum.movement, Some(0.0), "measured and still is 0, not null");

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

    fn point(side: Side, start_ms: i64, movement: Option<f64>) -> Point {
        Point {
            side,
            start_ms,
            hr: None,
            hr_quality: None,
            br: None,
            br_quality: None,
            hrv: None,
            hrv_quality: None,
            movement,
            bed_temp: None,
        }
    }

    #[test]
    fn movement_is_the_share_of_measured_time_spent_moving() {
        // 3 of 300 windows with 2 s of 10 moving: 0.6 of 300 → 0.002, which
        // one decimal would round to nothing.
        let quiet: Vec<Point> =
            (0..300).map(|i| point(Side::Left, i * W, Some(if i % 100 == 0 { 0.2 } else { 0.0 }))).collect();
        let s = summarize(&quiet);
        assert_eq!((s.movement, s.windows), (Some(0.002), 300));
        // Three decimals, rounded: 1/3.
        let third = [point(Side::Left, 0, Some(1.0)), point(Side::Left, W, Some(0.0)), point(Side::Left, 2 * W, Some(0.0))];
        assert_eq!(summarize(&third).movement, Some(0.333));
        // Windows without a figure (the first 30 s, older points) are left
        // out of the mean rather than counted as still.
        let partly = [point(Side::Left, 0, None), point(Side::Left, W, Some(0.5)), point(Side::Left, 2 * W, None)];
        assert_eq!(summarize(&partly).movement, Some(0.5));
        // None measured, or no windows: no figure, not 0.
        assert_eq!(summarize(&[point(Side::Left, 0, None)]).movement, None);
        assert_eq!(summarize(&[]).movement, None);
        // One sleeper across both sides: each window takes the side that
        // moved more, once.
        let bed = [
            point(Side::Left, 0, Some(0.1)),
            point(Side::Right, 0, Some(0.4)),
            point(Side::Left, W, Some(0.2)),
            point(Side::Right, W, None),
        ];
        let s = summarize(&bed);
        assert_eq!((s.movement, s.windows), (Some(0.3), 2));
        // Never outside 0 to 1, whatever a stored point holds.
        assert_eq!(summarize(&[point(Side::Left, 0, Some(1.7))]).movement, Some(1.0));
    }

    #[test]
    fn a_summary_stored_before_movement_still_reads() {
        let old = r#"{"hr":{"avg":58.3,"low":54.0,"high":63.1,"coverage":0.92},"br":null,"hrv":null,"bedTemp":null,"windows":12}"#;
        let s: Summary = serde_json::from_str(old).unwrap();
        assert_eq!((s.movement, s.windows), (None, 12));
        let v = serde_json::to_value(summarize(&[point(Side::Left, 0, Some(0.25))])).unwrap();
        assert_eq!(v["movement"], 0.25);
        assert!(serde_json::to_value(s).unwrap()["movement"].is_null());
    }

    #[test]
    fn hand_edits_mark_retime_and_delete() {
        let dir = files::test_dir("history-edit");
        let store = Store::open(&dir).unwrap();
        let tz = jiff::tz::db().get("Europe/London").unwrap();
        let t0: i64 = "2026-12-08T23:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond();
        let h = 3_600_000;
        fill(&store, t0 - h, t0 + 9 * h);
        // In 23:00 to 03:00 and 03:30 to 07:00.
        let s = night(t0, vec![[t0, t0 + 4 * h], [t0 + 4 * h + h / 2, t0 + 8 * h]]);
        let id = store.add_session(Who::Left, &s, &tz).unwrap().unwrap();
        let edit = |e: Edit| store.edit_session(id, &e, &tz);

        // Night to nap: marked, with what it was.
        let got = edit(Edit { kind: Some(Kind::Nap), ..Edit::default() }).unwrap();
        assert_eq!((got.kind, got.edited, got.deleted), (Kind::Nap, true, false));
        assert_eq!(got.original, Some(Original { kind: Kind::Night, in_ms: t0, out_ms: t0 + 8 * h }));
        assert_eq!((got.in_bed_ms, got.exits), (15 * h / 2, 1), "times untouched");

        // In at 22:30 and out at 02:00: the first stretch reaches back, the
        // second goes, and with it the exit. The kind stays as set by hand.
        let got = edit(Edit { in_ms: Some(t0 - h / 2), out_ms: Some(t0 + 3 * h), ..Edit::default() }).unwrap();
        assert_eq!(got.stretches, vec![[t0 - h / 2, t0 + 3 * h]]);
        assert_eq!((got.in_bed_ms, got.exits, got.exit_ms, got.kind), (7 * h / 2, 0, 0, Kind::Nap));
        assert_eq!(i64::from(got.summary.windows), (7 * h / 2) / W, "summary redone over the new stretch");
        assert_eq!(got.original.map(|o| o.in_ms), Some(t0), "the first values stay");
        assert_eq!(store.session(id).unwrap().unwrap(), got);
        // Out on the 10th: the wake date follows.
        let got = edit(Edit { out_ms: Some(t0 + 26 * h), ..Edit::default() }).unwrap();
        assert_eq!(got.date, "2026-12-10");

        // Refused: nothing to change, out before in, too long, onto another session.
        assert!(matches!(edit(Edit::default()), Err(EditError::Bad(_))));
        assert!(matches!(edit(Edit { out_ms: Some(t0 - h), ..Edit::default() }), Err(EditError::Bad(_))));
        assert!(matches!(edit(Edit { out_ms: Some(t0 + 40 * h), ..Edit::default() }), Err(EditError::Bad(_))));
        let nap = night(t0 + 30 * h, vec![[t0 + 30 * h, t0 + 31 * h]]);
        let other = store.add_session(Who::Left, &nap, &tz).unwrap().unwrap();
        assert!(matches!(edit(Edit { out_ms: Some(t0 + 30 * h + 1), ..Edit::default() }), Err(EditError::Conflict(_))));
        assert!(matches!(store.edit_session(999, &Edit { kind: Some(Kind::Nap), ..Edit::default() }, &tz), Err(EditError::NotFound)));

        // Deleted: kept and marked, out of the list unless asked for.
        let gone = edit(Edit { deleted: Some(true), ..Edit::default() }).unwrap();
        assert!(gone.deleted);
        let list = |deleted| store.sessions(&Filter { limit: 10, deleted, ..Filter::default() }).unwrap();
        assert_eq!(list(false).iter().map(|s| s.id).collect::<Vec<_>>(), vec![other]);
        assert_eq!(list(true).len(), 2);
        assert!(matches!(edit(Edit { kind: Some(Kind::Night), ..Edit::default() }), Err(EditError::Conflict(_))));
        // The other session may now take its time, and then it can't come back.
        let wide = Edit { in_ms: Some(t0 + 20 * h), ..Edit::default() };
        store.edit_session(other, &wide, &tz).unwrap();
        assert!(matches!(edit(Edit { deleted: Some(false), ..Edit::default() }), Err(EditError::Conflict(_))));
        store.edit_session(other, &Edit { in_ms: Some(t0 + 30 * h), ..Edit::default() }, &tz).unwrap();
        let back = edit(Edit { deleted: Some(false), ..Edit::default() }).unwrap();
        assert!(!back.deleted && back.edited);
        assert_eq!(list(false).len(), 2);
    }

    #[test]
    fn retiming_cuts_and_stretches() {
        let base = |stretches: Vec<[i64; 2]>, exits, exit_ms, unknown_ms| Stored {
            id: 1,
            who: Who::Left,
            kind: Kind::Night,
            date: String::new(),
            in_ms: 0,
            out_ms: 1000,
            in_bed_ms: 1000 - exit_ms - unknown_ms,
            exits,
            exit_ms,
            unknown_ms,
            data_gap: unknown_ms > 0,
            stretches,
            summary: Summary::default(),
            source: OWN.into(),
            edited: false,
            deleted: false,
            original: None,
            uncalibrated: true,
        };
        // An exit (300 to 400) and a data gap (600 to 650).
        let s = base(vec![[0, 300], [400, 600], [650, 1000]], 1, 100, 50);
        assert_eq!(retime(&s, 0, 1000), (s.stretches.clone(), 850, 1, 100, 50, true));
        // Cut to the first two stretches: one gap left, counted as the exit.
        assert_eq!(retime(&s, 100, 500), (vec![[100, 300], [400, 500]], 300, 1, 100, 0, false));
        // Wider than it was: the ends stretch.
        assert_eq!(retime(&s, -50, 1100).0, vec![[-50, 300], [400, 600], [650, 1100]]);
        // Wholly inside the exit: one stretch.
        assert_eq!(retime(&s, 320, 380), (vec![[320, 380]], 60, 0, 0, 0, false));
        // No stretches kept (from sessions.jsonl): none made up.
        let old = base(Vec::new(), 1, 100, 0);
        assert_eq!(retime(&old, 0, 500), (Vec::new(), 400, 1, 100, 0, false));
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
