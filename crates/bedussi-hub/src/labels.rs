//! Presence labels: "in bed" / "out of bed" taps from the app, per side.
//!
//! Ground truth for tuning presence (docs/PRESENCE.md, Validation). They
//! change nothing on the bed. Stored in the hub's SQLite file (`store.rs`),
//! kept until deleted (a few a night), and exported as the lines
//! `presence-replay --labels` reads.

use presence::Side;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::store::Store;

/// How far back a label may be dated, and how far ahead (phone clock skew).
pub const MAX_AGE_MS: i64 = 30 * 86_400_000;
pub const MAX_AHEAD_MS: i64 = 60_000;
/// Most labels one list returns.
pub const MAX_LIMIT: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    In,
    Out,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::In => "in",
            State::Out => "out",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    pub id: i64,
    pub side: Side,
    pub state: State,
    pub at_ms: i64,
    /// The paired device that made it.
    pub device: String,
}

/// Creates the table. Called from `Store::open`.
pub(crate) fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS labels (
           id INTEGER PRIMARY KEY AUTOINCREMENT,
           side INTEGER NOT NULL,
           state INTEGER NOT NULL,
           at_ms INTEGER NOT NULL,
           device TEXT NOT NULL,
           created_ms INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS labels_at ON labels (at_ms);",
    )
}

fn label(r: &rusqlite::Row<'_>) -> rusqlite::Result<Label> {
    Ok(Label {
        id: r.get(0)?,
        side: if r.get::<_, i64>(1)? == 0 { Side::Left } else { Side::Right },
        state: if r.get::<_, i64>(2)? == 1 { State::In } else { State::Out },
        at_ms: r.get(3)?,
        device: r.get(4)?,
    })
}

const COLUMNS: &str = "id, side, state, at_ms, device";

impl Store {
    pub fn add_label(&self, side: Side, state: State, at_ms: i64, device: &str, now_ms: i64) -> rusqlite::Result<Label> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO labels (side, state, at_ms, device, created_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![side.index() as i64, i64::from(state == State::In), at_ms, device, now_ms],
        )?;
        Ok(Label { id: conn.last_insert_rowid(), side, state, at_ms, device: device.to_owned() })
    }

    /// Labels with `at_ms >= since_ms`, newest first, at most `limit`.
    pub fn labels(&self, since_ms: i64, limit: usize) -> rusqlite::Result<Vec<Label>> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM labels WHERE at_ms >= ?1 ORDER BY at_ms DESC, id DESC LIMIT ?2"
        ))?;
        let rows = st.query_map(params![since_ms, limit as i64], label)?;
        rows.collect()
    }

    /// Removes one label. Returns it, or None if there was none.
    pub fn remove_label(&self, id: i64) -> rusqlite::Result<Option<Label>> {
        let conn = self.conn();
        let found = conn
            .query_row(&format!("SELECT {COLUMNS} FROM labels WHERE id = ?1"), params![id], label)
            .optional()?;
        if found.is_some() {
            conn.execute("DELETE FROM labels WHERE id = ?1", params![id])?;
        }
        Ok(found)
    }

    /// Every label as `presence-replay --labels` reads it: one
    /// `<unix secs> <side> <in|out>` line each, oldest first.
    pub fn labels_text(&self) -> rusqlite::Result<String> {
        let conn = self.conn();
        let mut st = conn.prepare_cached(&format!("SELECT {COLUMNS} FROM labels ORDER BY at_ms, id"))?;
        let rows = st.query_map([], label)?;
        let mut out = String::from("# bedussi presence labels: <unix secs> <side> <in|out>\n");
        for l in rows {
            let l = l?;
            out.push_str(&format!("{} {} {}\n", l.at_ms.div_euclid(1000), l.side.name(), l.state.name()));
        }
        Ok(out)
    }
}

/// The body of `POST /v1/presence/labels`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewLabel {
    pub side: Side,
    pub state: State,
    /// When it happened. Leave out for now (the hub's clock).
    pub at_ms: Option<i64>,
}

impl NewLabel {
    /// The time to store, or why it is refused.
    pub fn time(&self, now_ms: i64) -> Result<i64, String> {
        let at = self.at_ms.unwrap_or(now_ms);
        if at < now_ms - MAX_AGE_MS || at > now_ms + MAX_AHEAD_MS {
            return Err("atMs must be within the last 30 days".into());
        }
        Ok(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files;

    #[test]
    fn add_list_remove_and_export() {
        let dir = files::test_dir("labels");
        let s = Store::open(&dir).unwrap();
        let a = s.add_label(Side::Left, State::In, 1_765_000_000_400, "dev1", 0).unwrap();
        let b = s.add_label(Side::Right, State::In, 1_765_000_100_000, "dev1", 0).unwrap();
        let c = s.add_label(Side::Left, State::Out, 1_765_028_000_999, "dev2", 0).unwrap();
        assert_eq!(s.labels(0, 10).unwrap(), vec![c.clone(), b.clone(), a.clone()]);
        assert_eq!(s.labels(0, 1).unwrap(), vec![c.clone()]);
        assert_eq!(s.labels(1_765_000_100_000, 10).unwrap(), vec![c.clone(), b.clone()]);
        assert_eq!(
            s.labels_text().unwrap(),
            "# bedussi presence labels: <unix secs> <side> <in|out>\n\
             1765000000 left in\n1765000100 right in\n1765028000 left out\n"
        );
        assert_eq!(s.remove_label(b.id).unwrap(), Some(b.clone()));
        assert_eq!(s.remove_label(b.id).unwrap(), None);
        // Survives reopening, and ids are not reused.
        drop(s);
        let s = Store::open(&dir).unwrap();
        assert_eq!(s.labels(0, 10).unwrap(), vec![c, a]);
        let d = s.add_label(Side::Right, State::Out, 1_765_028_100_000, "dev1", 0).unwrap();
        assert!(d.id > b.id);
    }

    #[test]
    fn times_are_checked() {
        let now = 100 * 86_400_000;
        let new = |at_ms| NewLabel { side: Side::Left, state: State::In, at_ms };
        assert_eq!(new(None).time(now), Ok(now));
        assert_eq!(new(Some(now - 3_600_000)).time(now), Ok(now - 3_600_000));
        assert!(new(Some(now - MAX_AGE_MS - 1)).time(now).is_err());
        assert!(new(Some(now + 2 * MAX_AHEAD_MS)).time(now).is_err());
    }
}
