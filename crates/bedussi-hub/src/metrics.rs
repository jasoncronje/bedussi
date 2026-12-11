//! Vitals per side per 10 s window in the hub's SQLite file (PRD 5.7,
//! `crates/vitals`): heart rate, breathing rate and HRV with their quality,
//! and movement. All uncalibrated; HRV experimental.
//!
//! A row exists only for windows the hub computed: the side showed a pulse
//! (its piezo range reached presence's threshold, which every in-bed window
//! does). Other windows have no row, which the API shows as null. Kept as
//! long as the buckets ([`crate::store::RETENTION_DAYS`]) and part of
//! `/v1/export`.

use presence::Side;
use rusqlite::{Connection, params};
use serde::Serialize;
use vitals::Vitals;

use crate::store::Store;

/// Longest range one series request may cover.
pub const MAX_RANGE_MS: i64 = 36 * 3_600_000;

/// One side's vitals for the window starting at `start`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub side: Side,
    pub start: i64,
    pub vitals: Vitals,
}

/// One window in the series API: the bucket's bed temperature plus the
/// vitals, if any were computed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub side: Side,
    pub start_ms: i64,
    pub hr: Option<f64>,
    pub hr_quality: Option<f64>,
    pub br: Option<f64>,
    pub br_quality: Option<f64>,
    pub hrv: Option<f64>,
    pub hrv_quality: Option<f64>,
    /// Share of the window's seconds the sleeper was moving, 0 to 1.
    pub movement: Option<f64>,
    /// Mean bed temperature over the window, °C.
    pub bed_temp: Option<f64>,
}

pub(crate) fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS vitals (
           side INTEGER NOT NULL,
           start_ms INTEGER NOT NULL,
           hr REAL, hr_q REAL NOT NULL,
           br REAL, br_q REAL NOT NULL,
           hrv REAL, hrv_q REAL NOT NULL,
           PRIMARY KEY (side, start_ms)
         ) WITHOUT ROWID;",
    )?;
    // Added 2026-12-11; older rows keep NULL.
    let has: bool = conn
        .prepare("SELECT 1 FROM pragma_table_info('vitals') WHERE name = 'movement'")?
        .exists([])?;
    if !has {
        conn.execute_batch("ALTER TABLE vitals ADD COLUMN movement REAL;")?;
    }
    Ok(())
}

fn round(v: f64, places: i32) -> f64 {
    let f = 10_f64.powi(places);
    (v * f).round() / f
}

impl Store {
    /// Writes vitals rows in one transaction; a row for the same side and
    /// window is replaced.
    pub fn insert_vitals(&self, rows: &[Row]) -> rusqlite::Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut st = tx.prepare_cached("INSERT OR REPLACE INTO vitals (side, start_ms, hr, hr_q, br, br_q, hrv, hrv_q, movement)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for r in rows {
                let v = r.vitals;
                st.execute(params![
                    r.side.index() as i64,
                    r.start,
                    v.hr.map(|x| round(x, 1)),
                    round(v.hr_quality, 2),
                    v.br.map(|x| round(x, 1)),
                    round(v.br_quality, 2),
                    v.hrv.map(|x| round(x, 1)),
                    round(v.hrv_quality, 2),
                    v.movement.map(|x| round(x, 2)),
                ])?;
            }
        }
        tx.commit()
    }

    /// Every bucket window with `from_ms <= start < to_ms` on `side` (both
    /// when None), with its vitals if there are any, in time order (left
    /// before right).
    pub fn series(&self, side: Option<Side>, from_ms: i64, to_ms: i64) -> rusqlite::Result<Vec<Point>> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(
            "SELECT b.side, b.start_ms, v.hr, v.hr_q, v.br, v.br_q, v.hrv, v.hrv_q, v.movement,
                    CASE WHEN b.temp_n > 0 THEN b.temp_sum / b.temp_n END
             FROM buckets b LEFT JOIN vitals v ON v.side = b.side AND v.start_ms = b.start_ms
             WHERE b.start_ms >= ?1 AND b.start_ms < ?2 AND (?3 < 0 OR b.side = ?3)
             ORDER BY b.start_ms, b.side",
        )?;
        let side = side.map_or(-1, |s| s.index() as i64);
        let rows = st.query_map(params![from_ms, to_ms, side], |r| {
            Ok(Point {
                side: if r.get::<_, i64>(0)? == 0 { Side::Left } else { Side::Right },
                start_ms: r.get(1)?,
                hr: r.get(2)?,
                hr_quality: r.get(3)?,
                br: r.get(4)?,
                br_quality: r.get(5)?,
                hrv: r.get(6)?,
                hrv_quality: r.get(7)?,
                movement: r.get(8)?,
                bed_temp: r.get::<_, Option<f64>>(9)?.map(|t| round(t, 2)),
            })
        })?;
        rows.collect()
    }

    /// Drops vitals older than `cut_ms`. Returns how many.
    pub(crate) fn prune_vitals(&self, cut_ms: i64) -> rusqlite::Result<usize> {
        self.conn().execute("DELETE FROM vitals WHERE start_ms < ?1", params![cut_ms])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A database from before movement gets the column; its rows read null.
    #[test]
    fn an_older_vitals_table_gains_movement() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE vitals (
               side INTEGER NOT NULL, start_ms INTEGER NOT NULL,
               hr REAL, hr_q REAL NOT NULL, br REAL, br_q REAL NOT NULL, hrv REAL, hrv_q REAL NOT NULL,
               PRIMARY KEY (side, start_ms)
             ) WITHOUT ROWID;
             INSERT INTO vitals VALUES (0, 10000, 58.0, 0.7, NULL, 0.0, NULL, 0.0);",
        )
        .unwrap();
        init(&conn).unwrap();
        init(&conn).unwrap();
        let (hr, movement): (f64, Option<f64>) =
            conn.query_row("SELECT hr, movement FROM vitals", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((hr, movement), (58.0, None));
    }
}
