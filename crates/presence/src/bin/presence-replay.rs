//! Replays recorded raw sensor data through presence detection.
//!
//! ```text
//! gzcat captures/*/night/*.txt.gz | presence-replay -
//! presence-replay [options] FILE...
//!
//! FILE         a raw capture, lines "HH:MM:SS subject hex" (night recorder)
//!              or "<unix ms> subject hex" (data logger; both read the same,
//!              the time comes from each record), or a .RAW file; use - for
//!              stdin, so gzip files go through gzcat
//! --empty A B  calibrate from Unix seconds A to B (a known empty bed) instead
//!              of searching for the quietest window
//! --labels F   compare against labels: lines "<unix secs> <left|right> <in|out>"
//! --csv        print one row per side per window instead of the summary
//! --utc-offset H   show times at UTC+H (default 0)
//! --set key=value  override a Config field, e.g. --set capZThreshold=30
//! ```

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::process::ExitCode;

use presence::bucket::{Bucket, Bucketer};
use presence::calibrate::{Baseline, baseline_from, find_quiet};
use presence::detect::{Reading, State, classify};
use presence::input::{Sample, samples};
use presence::{Config, Side};
use raw_sensor::{Body, RawReader, decode_record};

/// Debounce for comparing with labels, as in SESSIONS.md rule 1.
const DEBOUNCE_MS: i64 = 60_000;
/// Pass mark from PRESENCE.md.
const PASS_MS: i64 = 5 * 60_000;

struct Args {
    files: Vec<String>,
    empty: Option<(i64, i64)>,
    labels: Option<String>,
    csv: bool,
    offset_ms: i64,
    cfg: Config,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args { files: Vec::new(), empty: None, labels: None, csv: false, offset_ms: 0, cfg: Config::default() };
    let mut it = std::env::args().skip(1);
    let num = |v: Option<String>, what: &str| -> Result<f64, String> {
        v.ok_or(format!("{what} needs a value"))?.parse::<f64>().map_err(|e| format!("{what}: {e}"))
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--empty" => {
                let from = num(it.next(), "--empty")?;
                let to = num(it.next(), "--empty")?;
                a.empty = Some(((from * 1000.0) as i64, (to * 1000.0) as i64));
            }
            "--labels" => a.labels = Some(it.next().ok_or("--labels needs a file")?),
            "--csv" => a.csv = true,
            "--utc-offset" => a.offset_ms = (num(it.next(), "--utc-offset")? * 3_600_000.0) as i64,
            "--set" => {
                let kv = it.next().ok_or("--set needs key=value")?;
                let (k, v) = kv.split_once('=').ok_or("--set needs key=value")?;
                set(&mut a.cfg, k, v)?;
            }
            "-h" | "--help" => return Err(String::new()),
            _ => a.files.push(arg),
        }
    }
    if a.files.is_empty() {
        return Err("no input files".into());
    }
    Ok(a)
}

/// Sets one `Config` field by its camelCase name.
fn set(cfg: &mut Config, key: &str, value: &str) -> Result<(), String> {
    let v: f64 = value.parse().map_err(|e| format!("{key}: {e}"))?;
    let u = v as u32;
    match key {
        "windowSecs" => cfg.window_secs = u,
        "capZThreshold" => cfg.cap_z_threshold = v,
        "piezoRangeThreshold" => cfg.piezo_range_threshold = v,
        "piezoMinSeconds" => cfg.piezo_min_seconds = u,
        "capMinReadings" => cfg.cap_min_readings = u,
        "calibMinutes" => cfg.calib_minutes = u,
        "calibQuietRange" => cfg.calib_quiet_range = v,
        "calibMaxRelStd" => cfg.calib_max_rel_std = v,
        "minStd" => cfg.min_std = v,
        "guardStd" => cfg.guard_std = v,
        "staleDays" => cfg.stale_days = u,
        _ => return Err(format!("unknown setting {key}")),
    }
    Ok(())
}

fn read_samples(path: &str, out: &mut Vec<Sample>) -> io::Result<()> {
    if path.to_ascii_lowercase().ends_with(".raw") {
        for entry in RawReader::new(BufReader::new(File::open(path)?)) {
            match entry {
                Ok(e) => {
                    if let Body::Record(r) = e.body {
                        out.extend(samples(&r));
                    }
                }
                Err(e) => {
                    eprintln!("{path}: {e}");
                    break;
                }
            }
        }
        return Ok(());
    }
    let reader: Box<dyn Read> = if path == "-" { Box::new(io::stdin()) } else { Box::new(File::open(path)?) };
    for line in BufReader::new(reader).lines() {
        // A cut-off gzip stream ends in an error; keep what came before.
        let Ok(line) = line else { break };
        let mut parts = line.split_whitespace();
        let (Some(_time), Some(_subject), Some(hex)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Some(bytes) = unhex(hex) else { continue };
        if let Ok(r) = decode_record(&bytes) {
            out.extend(samples(&r));
        }
    }
    Ok(())
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn clock(ms: i64, offset_ms: i64) -> String {
    let s = (ms + offset_ms).div_euclid(1000);
    let d = s.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", d / 3600, d % 3600 / 60, d % 60)
}

fn date_time(ms: i64, offset_ms: i64) -> String {
    let t = raw_sensor::time::format_unix(((ms + offset_ms) / 1000) as f64);
    t.trim_end_matches('Z').replace('T', " ")
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(v[v.len() / 2])
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn fmt(v: Option<f64>) -> String {
    v.map_or("-".into(), |v| format!("{v:.0}"))
}

/// Debounced transitions: (time, now in bed). A change counts once it has
/// lasted `DEBOUNCE_MS`, timed from when it began. Unknown readings are
/// skipped.
fn transitions(readings: &[Reading]) -> Vec<(i64, bool)> {
    let mut out = Vec::new();
    let mut cur: Option<bool> = None;
    let mut pending: Option<(i64, bool)> = None;
    for r in readings {
        let Some(v) = r.in_bed() else { continue };
        if Some(v) == cur {
            pending = None;
            continue;
        }
        match pending {
            Some((t, p)) if p == v => {
                if r.at - t >= DEBOUNCE_MS {
                    out.push((t, v));
                    cur = Some(v);
                    pending = None;
                }
            }
            _ => pending = Some((r.at, v)),
        }
    }
    out
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("presence-replay: {e}");
            }
            eprintln!("usage: presence-replay [--empty FROM TO] [--labels FILE] [--csv] [--utc-offset H] [--set key=value] FILE...");
            return ExitCode::from(2);
        }
    };
    let cfg = &args.cfg;

    let mut all = Vec::new();
    for f in &args.files {
        if let Err(e) = read_samples(f, &mut all) {
            eprintln!("presence-replay: {f}: {e}");
            return ExitCode::FAILURE;
        }
    }
    all.sort_by_key(Sample::at);
    if all.is_empty() {
        eprintln!("presence-replay: no capSense, piezo, bedTemp or frzWater records found");
        return ExitCode::FAILURE;
    }

    let mut bucketer = Bucketer::new(cfg);
    let mut buckets = Vec::new();
    for s in all {
        bucketer.push(s, &mut buckets);
    }
    bucketer.flush(&mut buckets);
    let mut by_side: BTreeMap<Side, Vec<Bucket>> = BTreeMap::new();
    for b in buckets {
        by_side.entry(b.side).or_default().push(b);
    }
    for v in by_side.values_mut() {
        v.sort_by_key(|b| b.start);
    }

    let mut baselines: BTreeMap<Side, Baseline> = BTreeMap::new();
    let mut readings: BTreeMap<Side, Vec<Reading>> = BTreeMap::new();
    let off = args.offset_ms;
    for (&side, bs) in &by_side {
        let base = match args.empty {
            Some((from, to)) => {
                let win: Vec<Bucket> = bs.iter().filter(|b| b.start >= from && b.start < to).cloned().collect();
                let b = baseline_from(&win, cfg, true);
                if !args.csv {
                    match &b {
                        Some(_) => println!("{:5} baseline from --empty window", side.name()),
                        None => println!("{:5} no capacitance in the --empty window", side.name()),
                    }
                }
                b
            }
            None => {
                let c = find_quiet(bs, cfg, |_| true);
                if !args.csv {
                    match &c {
                        Some(c) => println!(
                            "{:5} baseline from quiet window {} to {} (peak piezo range {:.0})",
                            side.name(),
                            date_time(c.start, off),
                            clock(c.end, off),
                            c.max_piezo_range
                        ),
                        None => println!(
                            "{:5} no quiet {}-minute window: everything is unknown (try --empty FROM TO)",
                            side.name(),
                            cfg.calib_minutes
                        ),
                    }
                }
                c.map(|c| c.baseline)
            }
        };
        if let (Some(b), false) = (&base, args.csv) {
            let ch: Vec<String> = b.channels.iter().map(|c| format!("{:.0}±{:.1}", c.mean, c.std)).collect();
            println!("      out/cen/in {}  bed temp {}", ch.join(" "), fmt(b.bed_temp));
        }
        readings.insert(side, bs.iter().map(|bk| classify(bk, base.as_ref(), cfg)).collect());
        if let Some(b) = base {
            baselines.insert(side, b);
        }
    }

    if args.csv {
        println!("side,start_unix,state,why,cap_z,piezo_range,cap_out,cap_cen,cap_in,piezo_seconds,bed_temp,priming");
        for (side, rs) in &readings {
            for (r, b) in rs.iter().zip(&by_side[side]) {
                let m = b.cap_mean();
                let c = |i: usize| m.map_or(String::new(), |m| format!("{:.1}", m[i]));
                println!(
                    "{},{},{:?},{:?},{},{},{},{},{},{},{},{}",
                    side.name(),
                    r.at / 1000,
                    r.state,
                    r.why,
                    r.cap_z.map_or(String::new(), |v| format!("{v:.1}")),
                    r.piezo_range.map_or(String::new(), |v| format!("{v:.0}")),
                    c(0),
                    c(1),
                    c(2),
                    b.piezo_n,
                    b.bed_temp().map_or(String::new(), |v| format!("{v:.2}")),
                    b.priming
                );
            }
        }
        return ExitCode::SUCCESS;
    }

    // Scale check: where the numbers sit against the thresholds.
    println!();
    for (side, rs) in &readings {
        let z: Vec<f64> = rs.iter().filter_map(|r| r.cap_z).collect();
        let p: Vec<f64> = rs.iter().filter_map(|r| r.piezo_range).collect();
        let q = |v: &[f64]| {
            if v.is_empty() {
                "-".to_string()
            } else {
                format!("p10 {:.0} / p50 {:.0} / p90 {:.0}", pct(v, 0.1), pct(v, 0.5), pct(v, 0.9))
            }
        };
        println!("{:5} cap z   {}   (threshold {:.0})", side.name(), q(&z), cfg.cap_z_threshold);
        println!("{:5} piezo   {}   (threshold {:.0})", side.name(), q(&p), cfg.piezo_range_threshold);
    }

    // Timeline, as runs of the same state and reason.
    println!();
    for (side, rs) in &readings {
        let mut i = 0;
        while i < rs.len() {
            let mut j = i + 1;
            while j < rs.len() && rs[j].state == rs[i].state && rs[j].why == rs[i].why && rs[j].at - rs[j - 1].at <= cfg.window_ms()
            {
                j += 1;
            }
            let run = &rs[i..j];
            let end = run[run.len() - 1].at + cfg.window_ms();
            let state = match run[0].state {
                State::In => "IN",
                State::Out => "out",
                State::Unknown => "?",
            };
            println!(
                "{:5} {} → {}  {:3} {:10} {:>4} win  cap z {:>6}  piezo {:>8}",
                side.name(),
                date_time(run[0].at, off),
                clock(end, off),
                state,
                format!("{:?}", run[0].why),
                run.len(),
                fmt(median(run.iter().filter_map(|r| r.cap_z).collect())),
                fmt(median(run.iter().filter_map(|r| r.piezo_range).collect())),
            );
            i = j;
        }
    }

    // Labels.
    if let Some(path) = &args.labels {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("presence-replay: {path}: {e}");
                return ExitCode::FAILURE;
            }
        };
        println!();
        let mut worst: i64 = 0;
        let mut n = 0;
        let mut missed = 0;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let f: Vec<&str> = line.split_whitespace().collect();
            let (Some(t), Some(side), Some(dir)) = (f.first(), f.get(1), f.get(2)) else { continue };
            let Ok(t) = t.parse::<f64>() else { continue };
            let t = (t * 1000.0) as i64;
            let side = if side.starts_with('l') { Side::Left } else { Side::Right };
            let want = dir.starts_with('i');
            let tr = readings.get(&side).map(|r| transitions(r)).unwrap_or_default();
            let near = tr.iter().filter(|(_, v)| *v == want).min_by_key(|(at, _)| (at - t).abs());
            n += 1;
            match near {
                Some(&(at, _)) if (at - t).abs() <= 30 * 60_000 => {
                    let err = at - t;
                    worst = worst.max(err.abs());
                    println!(
                        "label {:5} {:3} {}  detected {}  {:+} s{}",
                        side.name(),
                        dir,
                        date_time(t, off),
                        clock(at, off),
                        err / 1000,
                        if err.abs() > PASS_MS { "  FAIL" } else { "" }
                    );
                }
                _ => {
                    missed += 1;
                    println!("label {:5} {:3} {}  not detected within 30 min  FAIL", side.name(), dir, date_time(t, off));
                }
            }
        }
        let pass = missed == 0 && worst <= PASS_MS;
        println!(
            "{n} labels, {missed} missed, worst error {} s: {}",
            worst / 1000,
            if pass { "PASS (within 5 min)" } else { "FAIL" }
        );
    }
    ExitCode::SUCCESS
}
