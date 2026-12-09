//! Nights imported from Eight Sleep's cloud by the app (`docs/IMPORT.md`).
//!
//! The hub never talks to Eight Sleep: the phone signs in, reads the nights
//! and sends them here. They are kept apart from the hub's own metrics, one
//! file per side and day, under `DIR/imports/eight-sleep/<side>/<day>.json`.
//! Sending a day again replaces it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::files;

/// Most nights in one request.
pub const MAX_NIGHTS: usize = 60;
/// Most points in one series, and most stages, in one night.
const MAX_POINTS: usize = 4000;
/// Most nights a listing returns.
pub const MAX_LIST: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "left" => Some(Side::Left),
            "right" => Some(Side::Right),
            _ => None,
        }
    }

    fn dir_name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// One stage, in order from the start of the session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Stage {
    pub stage: String,
    pub seconds: f64,
}

/// `[unix ms, value]` points.
pub type Series = Vec<(i64, f64)>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct NightSeries {
    pub heart_rate: Series,
    pub hrv: Series,
    pub breathing_rate: Series,
    pub bed_temp_c: Series,
    pub room_temp_c: Series,
}

/// One night as Eight Sleep reported it. Durations in seconds, times in Unix
/// milliseconds. Every figure is Eight Sleep's, not the hub's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Night {
    /// Eight Sleep's day, `YYYY-MM-DD`, in the time zone the app asked for.
    pub day: String,
    pub side: Side,
    #[serde(default)]
    pub session_id: Option<String>,
    pub presence_start_ms: i64,
    pub presence_end_ms: i64,
    #[serde(default)]
    pub sleep_start_ms: Option<i64>,
    #[serde(default)]
    pub sleep_end_ms: Option<i64>,
    #[serde(default)]
    pub time_zone: Option<String>,
    #[serde(default)]
    pub presence_seconds: Option<f64>,
    #[serde(default)]
    pub sleep_seconds: Option<f64>,
    #[serde(default)]
    pub deep_seconds: Option<f64>,
    #[serde(default)]
    pub rem_seconds: Option<f64>,
    #[serde(default)]
    pub light_seconds: Option<f64>,
    #[serde(default)]
    pub awake_seconds: Option<f64>,
    #[serde(default)]
    pub waso_seconds: Option<f64>,
    #[serde(default)]
    pub score: Option<f64>,
    #[serde(default)]
    pub heart_rate: Option<f64>,
    #[serde(default)]
    pub hrv: Option<f64>,
    #[serde(default)]
    pub breathing_rate: Option<f64>,
    #[serde(default)]
    pub toss_and_turns: Option<f64>,
    #[serde(default)]
    pub snore_seconds: Option<f64>,
    #[serde(default)]
    pub stages: Vec<Stage>,
    #[serde(default)]
    pub series: NightSeries,
}

impl Night {
    /// Rejects what can't be stored safely or makes no sense.
    pub fn validate(&self) -> Result<(), String> {
        if !is_day(&self.day) {
            return Err(format!("bad day {:?}: expected YYYY-MM-DD", self.day));
        }
        if self.presence_end_ms < self.presence_start_ms {
            return Err(format!("{}: presence ends before it starts", self.day));
        }
        let s = &self.series;
        let too_long = [&s.heart_rate, &s.hrv, &s.breathing_rate, &s.bed_temp_c, &s.room_temp_c]
            .iter()
            .any(|v| v.len() > MAX_POINTS);
        if too_long || self.stages.len() > MAX_POINTS {
            return Err(format!("{}: more than {MAX_POINTS} points", self.day));
        }
        if self.stages.iter().any(|st| st.stage.is_empty() || st.stage.len() > 32 || st.seconds < 0.0) {
            return Err(format!("{}: bad stage", self.day));
        }
        if self.session_id.as_ref().is_some_and(|id| id.len() > 128)
            || self.time_zone.as_ref().is_some_and(|z| z.len() > 64)
        {
            return Err(format!("{}: field too long", self.day));
        }
        Ok(())
    }
}

/// `YYYY-MM-DD` with digits in the right places; also keeps paths safe.
fn is_day(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    pub nights: Vec<Night>,
}

/// How many nights a side holds, and the first and last day.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SideSummary {
    pub nights: usize,
    pub first: Option<String>,
    pub last: Option<String>,
}

fn side_dir(dir: &Path, side: Side) -> PathBuf {
    dir.join("imports").join("eight-sleep").join(side.dir_name())
}

/// The stored days of a side, oldest first.
fn days(dir: &Path, side: Side) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    match fs::read_dir(side_dir(dir, side)) {
        Ok(entries) => {
            for e in entries {
                let name = e?.file_name();
                if let Some(day) = name.to_str().and_then(|n| n.strip_suffix(".json")).filter(|d| is_day(d)) {
                    out.push(day.to_owned());
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    out.sort();
    Ok(out)
}

/// Checks every night first, then stores them all. Returns how many.
pub fn save(dir: &Path, upload: &Upload) -> Result<usize, (u16, String)> {
    if upload.nights.len() > MAX_NIGHTS {
        return Err((400, format!("at most {MAX_NIGHTS} nights per request")));
    }
    for n in &upload.nights {
        n.validate().map_err(|e| (400, e))?;
    }
    for n in &upload.nights {
        let bytes = serde_json::to_vec(n).map_err(|e| (500, e.to_string()))?;
        let path = side_dir(dir, n.side).join(format!("{}.json", n.day));
        files::write_private(&path, &bytes).map_err(|e| (500, e.to_string()))?;
    }
    Ok(upload.nights.len())
}

pub fn summary(dir: &Path, side: Side) -> io::Result<SideSummary> {
    let d = days(dir, side)?;
    Ok(SideSummary { nights: d.len(), first: d.first().cloned(), last: d.last().cloned() })
}

/// The latest `limit` nights of a side, most recent first, optionally only
/// days before `before` (for paging back).
pub fn list(dir: &Path, side: Side, limit: usize, before: Option<&str>) -> io::Result<Vec<Night>> {
    let mut out = Vec::new();
    for day in days(dir, side)?.iter().rev().filter(|d| before.is_none_or(|b| d.as_str() < b)) {
        if out.len() >= limit.min(MAX_LIST) {
            break;
        }
        let path = side_dir(dir, side).join(format!("{day}.json"));
        // A file that no longer parses is skipped, not fatal.
        if let Ok(night) = serde_json::from_slice::<Night>(&fs::read(path)?) {
            out.push(night);
        }
    }
    Ok(out)
}

/// Removes every imported night of a side. Returns how many.
pub fn remove(dir: &Path, side: Side) -> io::Result<usize> {
    let n = days(dir, side)?.len();
    match fs::remove_dir_all(side_dir(dir, side)) {
        Ok(()) => Ok(n),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn night(day: &str, side: &str) -> String {
        format!(
            r#"{{"day":"{day}","side":"{side}","sessionId":"s1","presenceStartMs":1000,"presenceEndMs":9000,
            "sleepSeconds":30270,"heartRate":70,"hrv":42.5,"breathingRate":13.2,
            "stages":[{{"stage":"awake","seconds":1410}},{{"stage":"deep","seconds":1530}}],
            "series":{{"heartRate":[[1000,82],[2000,81.5]],"bedTempC":[[1000,26.6]]}}}}"#
        )
    }

    fn upload(nights: &[String]) -> Upload {
        serde_json::from_str(&format!(r#"{{"nights":[{}]}}"#, nights.join(","))).unwrap()
    }

    #[test]
    fn save_list_replace_remove() {
        let d = files::test_dir("imports");
        let u = upload(&[night("2026-12-07", "left"), night("2026-12-08", "left"), night("2026-12-08", "right")]);
        assert_eq!(save(&d, &u), Ok(3));
        assert_eq!(
            summary(&d, Side::Left).unwrap(),
            SideSummary { nights: 2, first: Some("2026-12-07".into()), last: Some("2026-12-08".into()) }
        );
        let l = list(&d, Side::Left, 10, None).unwrap();
        assert_eq!(l.iter().map(|n| n.day.as_str()).collect::<Vec<_>>(), ["2026-12-08", "2026-12-07"]);
        assert_eq!(l[0].series.heart_rate, vec![(1000, 82.0), (2000, 81.5)]);
        assert_eq!(list(&d, Side::Left, 1, None).unwrap().len(), 1);
        assert_eq!(list(&d, Side::Left, 10, Some("2026-12-08")).unwrap()[0].day, "2026-12-07");

        // The same day again replaces it.
        assert_eq!(save(&d, &upload(&[night("2026-12-08", "left")])), Ok(1));
        assert_eq!(summary(&d, Side::Left).unwrap().nights, 2);

        assert_eq!(remove(&d, Side::Left).unwrap(), 2);
        assert_eq!(summary(&d, Side::Left).unwrap(), SideSummary::default());
        assert_eq!(summary(&d, Side::Right).unwrap().nights, 1);
        assert_eq!(remove(&d, Side::Left).unwrap(), 0);
    }

    #[test]
    fn bad_nights_store_nothing() {
        let d = files::test_dir("imports-bad");
        for bad in ["../etc/x", "2026-1-08", "2026-12-0a"] {
            let u = upload(&[night("2026-12-07", "left"), night(bad, "left")]);
            assert_eq!(save(&d, &u).unwrap_err().0, 400, "{bad}");
        }
        assert_eq!(summary(&d, Side::Left).unwrap().nights, 0);
        let backwards = night("2026-12-07", "left").replace("\"presenceEndMs\":9000", "\"presenceEndMs\":10");
        assert_eq!(save(&d, &upload(&[backwards])).unwrap_err().0, 400);
        assert!(serde_json::from_str::<Upload>(&format!(r#"{{"nights":[{}]}}"#, night("2026-12-07", "middle"))).is_err());
        assert!(serde_json::from_str::<Upload>(r#"{"nights":[],"extra":1}"#).is_err());
        let many = vec![night("2026-12-07", "left"); MAX_NIGHTS + 1];
        assert_eq!(save(&d, &upload(&many)).unwrap_err().0, 400);
    }
}
