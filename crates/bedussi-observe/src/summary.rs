//! Summarising a directory of recorded RAW files: per record type, how many,
//! over what time, with which gaps, and how many bytes per hour.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use raw_sensor::time::format_unix;
use raw_sensor::{Body, RawReader};

/// A stretch with no record of one type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gap {
    pub from: f64,
    pub to: f64,
}

/// Totals for one record type.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypeStats {
    pub count: u64,
    /// Bytes on disk, wrappers included.
    pub bytes: u64,
    /// Records without a usable `ts`.
    pub untimed: u64,
    pub first: Option<f64>,
    pub last: Option<f64>,
    pub gaps: Vec<Gap>,
}

impl TypeStats {
    pub fn span_secs(&self) -> Option<f64> {
        Some(self.last? - self.first?)
    }
}

/// Totals for a set of files.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub files: usize,
    pub file_bytes: u64,
    pub entries: u64,
    /// Placeholder wrappers (no `data`).
    pub placeholders: u64,
    /// `data` that did not decode, or a wrapper that isn't one.
    pub bad: u64,
    /// Files that end in an unfinished wrapper or stop at bad bytes.
    pub problems: Vec<String>,
    /// Keyed by record type; `(none)` for a record without a `type`.
    pub types: BTreeMap<String, TypeStats>,
}

impl Summary {
    /// Earliest and latest `ts` of any type.
    pub fn range(&self) -> Option<(f64, f64)> {
        let first = self
            .types
            .values()
            .filter_map(|t| t.first)
            .reduce(f64::min)?;
        let last = self
            .types
            .values()
            .filter_map(|t| t.last)
            .reduce(f64::max)?;
        Some((first, last))
    }
}

/// The `.RAW` files in `dir` (or `dir` itself if it is a file), by name.
pub fn raw_files(path: &Path) -> io::Result<Vec<PathBuf>> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    let mut files: Vec<PathBuf> = fs::read_dir(path)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "RAW"))
        .collect();
    files.sort();
    Ok(files)
}

/// Reads every file and builds the summary. `gap_secs`: report a gap when
/// consecutive records of one type are further apart than this.
pub fn summarize(files: &[PathBuf], gap_secs: f64) -> io::Result<Summary> {
    let mut sum = Summary::default();
    let mut times: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for path in files {
        let file = File::open(path)?;
        sum.files += 1;
        sum.file_bytes += file.metadata()?.len();
        let mut reader = RawReader::new(io::BufReader::new(file));
        loop {
            let entry = match reader.next_entry() {
                Ok(Some(e)) => e,
                Ok(None) => {
                    if reader.pending_len() > 0 {
                        sum.problems.push(format!(
                            "{}: ends with {} bytes of an unfinished wrapper",
                            path.display(),
                            reader.pending_len()
                        ));
                    }
                    break;
                }
                Err(e) => {
                    sum.problems.push(format!("{}: {e}", path.display()));
                    break;
                }
            };
            sum.entries += 1;
            match entry.body {
                Body::Record(r) => {
                    let name = r.type_name().unwrap_or("(none)").to_owned();
                    let t = sum.types.entry(name.clone()).or_default();
                    t.count += 1;
                    t.bytes += entry.len as u64;
                    match r.ts.map(|n| n.as_f64()).filter(|v| v.is_finite()) {
                        Some(ts) => times.entry(name).or_default().push(ts),
                        None => t.untimed += 1,
                    }
                }
                Body::Empty => sum.placeholders += 1,
                Body::BadRecord { .. } | Body::BadWrapper(_) => sum.bad += 1,
            }
        }
    }
    for (name, mut ts) in times {
        ts.sort_by(f64::total_cmp);
        let t = sum.types.get_mut(&name).expect("inserted with the time");
        t.first = ts.first().copied();
        t.last = ts.last().copied();
        t.gaps = ts
            .windows(2)
            .filter(|w| w[1] - w[0] > gap_secs)
            .map(|w| Gap {
                from: w[0],
                to: w[1],
            })
            .collect();
    }
    Ok(sum)
}

const MIB: f64 = 1024.0 * 1024.0;

fn per_hour(bytes: u64, secs: Option<f64>) -> String {
    match secs {
        Some(s) if s >= 1.0 => format!("{:.2} MiB/h", bytes as f64 / MIB / (s / 3600.0)),
        _ => "n/a".into(),
    }
}

/// Formats the summary for people. `max_gaps` limits the gaps listed per
/// type (`None` lists all).
pub fn render(sum: &Summary, gap_secs: f64, max_gaps: Option<usize>) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "{} files, {:.2} MiB, {} entries ({} placeholders, {} undecodable)",
        sum.files,
        sum.file_bytes as f64 / MIB,
        sum.entries,
        sum.placeholders,
        sum.bad
    );
    match sum.range() {
        Some((a, b)) => {
            let span = b - a;
            let _ = writeln!(
                s,
                "time range {} .. {} ({:.2} h)",
                format_unix(a),
                format_unix(b),
                span / 3600.0
            );
            if span >= 1.0 {
                let rate = sum.file_bytes as f64 / (span / 3600.0);
                let _ = writeln!(
                    s,
                    "overall {} ; an 8-hour night would take about {:.0} MiB",
                    per_hour(sum.file_bytes, Some(span)),
                    rate * 8.0 / MIB
                );
            }
        }
        None => {
            let _ = writeln!(s, "no timestamped records");
        }
    }
    let _ = writeln!(s);
    let _ = writeln!(
        s,
        "{:<12} {:>8} {:>8} {:<24} {:<24} {:>9} {:>10} {:>12}",
        "type", "count", "untimed", "first", "last", "gaps", "MiB", "rate"
    );
    for (name, t) in &sum.types {
        let _ = writeln!(
            s,
            "{:<12} {:>8} {:>8} {:<24} {:<24} {:>9} {:>10.2} {:>12}",
            name,
            t.count,
            t.untimed,
            t.first.map(format_unix).unwrap_or_else(|| "-".into()),
            t.last.map(format_unix).unwrap_or_else(|| "-".into()),
            t.gaps.len(),
            t.bytes as f64 / MIB,
            per_hour(t.bytes, t.span_secs()),
        );
    }
    let any_gaps = sum.types.values().any(|t| !t.gaps.is_empty());
    if any_gaps {
        let _ = writeln!(s, "\ngaps longer than {gap_secs} s:");
        for (name, t) in &sum.types {
            let limit = max_gaps.unwrap_or(usize::MAX);
            for g in t.gaps.iter().take(limit) {
                let _ = writeln!(
                    s,
                    "  {name}: {} -> {} ({:.1} s)",
                    format_unix(g.from),
                    format_unix(g.to),
                    g.to - g.from
                );
            }
            if t.gaps.len() > limit {
                let _ = writeln!(
                    s,
                    "  {name}: {} more (use --all-gaps)",
                    t.gaps.len() - limit
                );
            }
        }
    }
    if !sum.problems.is_empty() {
        let _ = writeln!(s, "\nfile problems:");
        for p in &sum.problems {
            let _ = writeln!(s, "  {p}");
        }
    }
    s
}
