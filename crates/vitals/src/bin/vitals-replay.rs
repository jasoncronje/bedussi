//! Replays recorded raw sensor data through the vitals engine, the way the
//! hub runs it, and times the work.
//!
//! ```text
//! gzcat captures/*/night/*.txt.gz | vitals-replay -
//! vitals-replay [options] FILE...
//!
//! FILE         a raw capture, lines "HH:MM:SS subject hex" (night recorder)
//!              or "<unix ms> subject hex" (data logger; both read the same,
//!              the time comes from each record), or a .RAW file; use - for
//!              stdin, so gzip files go through gzcat
//! --all        compute every window, not only windows with a pulse
//! --csv        one row per side per window instead of the summary
//! --set key=value  override a vitals Config field, e.g. --set minHrQuality=0.3
//! ```
//!
//! The summary ends with the CPU time the engine used (decoding the capture
//! and the presence buckets are not counted: the hub does those anyway).

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use presence::bucket::{Bucket, Bucketer};
use presence::input::samples;
use presence::{Config as PresenceConfig, Side};
use raw_sensor::{Body, RawReader, Record, decode_record};
use vitals::{Config, Engine, Window};

struct Args {
    files: Vec<String>,
    all: bool,
    csv: bool,
    cfg: Config,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        files: Vec::new(),
        all: false,
        csv: false,
        cfg: Config::default(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--all" => a.all = true,
            "--csv" => a.csv = true,
            "--set" => {
                let kv = it.next().ok_or("--set needs key=value")?;
                let (k, v) = kv.split_once('=').ok_or("--set needs key=value")?;
                let v: f64 = v.parse().map_err(|e| format!("{k}: {e}"))?;
                match k {
                    "hrWindowSecs" => a.cfg.hr_window_secs = v as u32,
                    "brWindowSecs" => a.cfg.br_window_secs = v as u32,
                    "hrvWindowSecs" => a.cfg.hrv_window_secs = v as u32,
                    "minHrQuality" => a.cfg.min_hr_quality = v,
                    "minBrQuality" => a.cfg.min_br_quality = v,
                    "minHrvCoverage" => a.cfg.min_hrv_coverage = v,
                    "minBeatMatch" => a.cfg.min_beat_match = v,
                    "movementRatio" => a.cfg.movement_ratio = v,
                    "leakRatio" => a.cfg.leak_ratio = v,
                    "sameHeartBpm" => a.cfg.same_heart_bpm = v,
                    "twoHeartsQuality" => a.cfg.two_hearts_quality = v,
                    _ => return Err(format!("unknown setting {k}")),
                }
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

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

fn read_records(path: &str, f: &mut impl FnMut(Record)) -> io::Result<()> {
    if path.to_ascii_lowercase().ends_with(".raw") {
        for entry in RawReader::new(BufReader::new(File::open(path)?)) {
            match entry {
                Ok(e) => {
                    if let Body::Record(r) = e.body {
                        f(r);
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
    let reader: Box<dyn Read> = if path == "-" {
        Box::new(io::stdin())
    } else {
        Box::new(File::open(path)?)
    };
    for line in BufReader::new(reader).lines() {
        // A cut-off gzip stream ends in an error; keep what came before.
        let Ok(line) = line else { break };
        let mut parts = line.split_whitespace();
        let (Some(_), Some(_), Some(hex)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if let Some(r) = unhex(hex).and_then(|b| decode_record(&b).ok()) {
            f(r);
        }
    }
    Ok(())
}

fn opt(v: Option<f64>, digits: usize) -> String {
    v.map_or_else(|| "-".into(), |v| format!("{v:.digits$}"))
}

struct Stats {
    windows: usize,
    gated: usize,
    hr: Vec<f64>,
    br: Vec<f64>,
    hrv: Vec<f64>,
}

fn pct(v: &[f64], p: f64) -> String {
    if v.is_empty() {
        return "-".into();
    }
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    format!("{:.1}", v[((v.len() - 1) as f64 * p).round() as usize])
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("vitals-replay: {e}");
            }
            eprintln!("usage: vitals-replay [--all] [--csv] [--set key=value] FILE...");
            return ExitCode::from(2);
        }
    };
    let pcfg = PresenceConfig::default();
    let mut bucketer = Bucketer::new(&pcfg);
    let mut engine = Engine::new(args.cfg.clone());
    let mut busy = Duration::ZERO;
    let mut stats = [0, 1].map(|_| Stats {
        windows: 0,
        gated: 0,
        hr: Vec::new(),
        br: Vec::new(),
        hrv: Vec::new(),
    });
    let (mut first, mut last) = (i64::MAX, i64::MIN);
    if args.csv {
        println!("side,start_ms,piezo_range,hr,hr_q,br,br_q,hrv,hrv_q,movement");
    }
    let window = pcfg.window_ms();
    let pulse = if args.all {
        f64::MIN
    } else {
        pcfg.piezo_range_threshold
    };
    let mut report = |out: &mut Vec<Window>| {
        for w in out.drain(..) {
            let st = &mut stats[w.side.index()];
            st.windows += 1;
            let Some(v) = w.vitals else {
                if args.all && args.csv {
                    println!("{},{},{},-,0.00,-,0.00,-,0.00,-", w.side.name(), w.start, opt(w.range, 0));
                }
                continue;
            };
            st.gated += 1;
            st.hr.extend(v.hr);
            st.br.extend(v.br);
            st.hrv.extend(v.hrv);
            if args.csv {
                println!(
                    "{},{},{},{},{:.2},{},{:.2},{},{:.2},{}",
                    w.side.name(),
                    w.start,
                    opt(w.range, 0),
                    opt(v.hr, 1),
                    v.hr_quality,
                    opt(v.br, 1),
                    v.br_quality,
                    opt(v.hrv, 0),
                    v.hrv_quality,
                    opt(v.movement, 2)
                );
            }
        }
    };
    let mut out = Vec::new();
    let on_closed = |b: Bucket, engine: &mut Engine, busy: &mut Duration, out: &mut Vec<Window>| {
        let t = Instant::now();
        engine.close(b.side, b.start, b.start + window, b.piezo_range(), pulse, out);
        *busy += t.elapsed();
    };
    for path in &args.files {
        let res = read_records(path, &mut |r: Record| {
            let mut done = Vec::new();
            for s in samples(&r) {
                first = first.min(s.at());
                last = last.max(s.at());
                bucketer.push(s, &mut done);
            }
            // Windows close before the record that closed them is fed, as
            // in the hub.
            for b in done {
                on_closed(b, &mut engine, &mut busy, &mut out);
            }
            report(&mut out);
            let t = Instant::now();
            engine.push(&r);
            busy += t.elapsed();
        });
        if let Err(e) = res {
            eprintln!("vitals-replay: {path}: {e}");
            return ExitCode::FAILURE;
        }
    }
    let mut done = Vec::new();
    bucketer.tick(i64::MAX, &mut done);
    for b in done {
        on_closed(b, &mut engine, &mut busy, &mut out);
    }
    engine.flush(pulse, &mut out);
    report(&mut out);
    let span_s = ((last - first).max(0) as f64) / 1000.0;
    eprintln!("data: {span_s:.0} s");
    for side in Side::BOTH {
        let st = &stats[side.index()];
        eprintln!(
            "{:5}: {} windows, {} computed; hr p10/50/90 {}/{}/{} ({} values); br {}/{}/{} ({}); hrv {}/{}/{} ({})",
            side.name(),
            st.windows,
            st.gated,
            pct(&st.hr, 0.1),
            pct(&st.hr, 0.5),
            pct(&st.hr, 0.9),
            st.hr.len(),
            pct(&st.br, 0.1),
            pct(&st.br, 0.5),
            pct(&st.br, 0.9),
            st.br.len(),
            pct(&st.hrv, 0.1),
            pct(&st.hrv, 0.5),
            pct(&st.hrv, 0.9),
            st.hrv.len(),
        );
    }
    let computed: usize = stats.iter().map(|s| s.gated).sum();
    let per_s = if span_s > 0.0 {
        busy.as_secs_f64() / span_s * 100.0
    } else {
        0.0
    };
    eprintln!(
        "engine CPU: {:.3} s for {span_s:.0} s of data = {per_s:.4} % of one core here ({} windows computed)",
        busy.as_secs_f64(),
        computed
    );
    ExitCode::SUCCESS
}
