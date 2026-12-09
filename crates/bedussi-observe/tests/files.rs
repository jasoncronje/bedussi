//! Recording from RAW files: growing files, rotation, the disk cap, resume
//! after a restart, and a full `record::run` with a clean stop.

mod common;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use bedussi_observe::files::{FileTailer, FilesConfig};
use bedussi_observe::limits::enforce_cap;
use bedussi_observe::output::{OpenFiles, Recorder, Rotation};
use bedussi_observe::record::{self, PREFIXES, Source};
use bedussi_observe::state::State;
use common::*;
use raw_sensor::fixtures::{Model, raw_file};

const MIB: u64 = 1024 * 1024;

fn files_cfg(raw: &Path) -> FilesConfig {
    FilesConfig {
        raw_dir: raw.to_path_buf(),
        exclude: vec!["SEQNO.RAW".into()],
        skip_existing: false,
        budget_per_poll: 64 * MIB,
    }
}

fn open_files() -> OpenFiles {
    Arc::new(Mutex::new(Default::default()))
}

fn rotation(bytes: u64) -> Rotation {
    Rotation {
        max_bytes: bytes,
        max_age: Duration::from_secs(3600),
    }
}

fn append(path: &Path, bytes: &[u8]) {
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(bytes).unwrap();
}

#[test]
fn follows_a_growing_file_without_copying_half_wrappers() {
    let t = TempDir::new("grow");
    let (raw, out) = (t.sub("raw"), t.sub("out"));
    let src = raw_file(Model::Pod4, 1_736_506_822, 30);
    let file = raw.join("1.RAW");
    let mut tailer = FileTailer::new(files_cfg(&raw), &State::default());
    let mut rec = Recorder::new(&out, "files", rotation(64 * MIB), open_files());

    // Write the source in uneven pieces, cutting wrappers in half.
    let mut written = 0;
    for step in [1, 777, 5000, 12_345, 3, 40_000] {
        let end = (written + step).min(src.len());
        append(&file, &src[written..end]);
        written = end;
        tailer.poll(&mut rec).unwrap();
        rec.sync().unwrap();
        let copied = concat(&out);
        // Only whole wrappers, always a prefix of the source.
        assert!(src.starts_with(&copied));
        assert!(written - copied.len() < 9000, "fell behind");
    }
    append(&file, &src[written..]);
    tailer.poll(&mut rec).unwrap();
    rec.close().unwrap();
    assert_eq!(
        concat(&out),
        src,
        "output must equal the source byte for byte"
    );
    let entries = read_all(&outputs(&out)[0]);
    assert_eq!(record_count(&entries), 30 * 2 + 1 + 2); // per second 2, a log line, bedTemp + frzTemp
}

#[test]
fn rotation_splits_on_wrapper_boundaries() {
    let t = TempDir::new("rotate");
    let (raw, out) = (t.sub("raw"), t.sub("out"));
    let src = raw_file(Model::Pod5, 1_736_506_822, 60);
    fs::write(raw.join("a.RAW"), &src).unwrap();
    // Copy in small blocks so rotation gets several chances.
    let mut cfg = files_cfg(&raw);
    cfg.budget_per_poll = 20_000;
    let mut tailer = FileTailer::new(cfg, &State::default());
    let mut rec = Recorder::new(&out, "files", rotation(50_000), open_files());
    for _ in 0..100 {
        tailer.poll(&mut rec).unwrap();
    }
    rec.close().unwrap();
    let files = outputs(&out);
    assert!(
        files.len() >= 4,
        "expected several files, got {}",
        files.len()
    );
    let mut total = 0;
    for f in &files {
        let entries = read_all(f); // every file readable on its own
        total += entries.len();
        assert!(fs::metadata(f).unwrap().len() <= 50_000 + 20_000);
    }
    assert_eq!(concat(&out), src);
    assert_eq!(total, raw_sensor::RawReader::new(&src[..]).count());
}

#[test]
fn skips_excluded_and_other_files() {
    let t = TempDir::new("exclude");
    let (raw, out) = (t.sub("raw"), t.sub("out"));
    let src = raw_file(Model::Pod4, 1_736_506_822, 3);
    fs::write(raw.join("SEQNO.RAW"), &src).unwrap();
    fs::write(raw.join("notes.txt"), b"hello").unwrap();
    fs::create_dir(raw.join("dir.RAW")).unwrap();
    let mut tailer = FileTailer::new(files_cfg(&raw), &State::default());
    let mut rec = Recorder::new(&out, "files", rotation(MIB), open_files());
    let stats = tailer.poll(&mut rec).unwrap();
    rec.close().unwrap();
    assert_eq!(stats.files_seen, 0);
    assert!(outputs(&out).is_empty(), "empty output files are removed");
}

#[test]
fn resumes_after_restart_without_gaps_or_repeats() {
    let t = TempDir::new("resume");
    let (raw, out) = (t.sub("raw"), t.sub("out"));
    let state_path = t.path().join("files.state");
    let src = raw_file(Model::Pod4, 1_736_506_822, 40);
    let half = src.len() / 2 + 17;
    let file = raw.join("x.RAW");
    append(&file, &src[..half]);

    // First run: copy what's there, sync, save, stop.
    {
        let mut tailer = FileTailer::new(files_cfg(&raw), &State::load(&state_path));
        let mut rec = Recorder::new(&out, "files", rotation(64 * MIB), open_files());
        tailer.poll(&mut rec).unwrap();
        rec.sync().unwrap();
        let mut st = State::default();
        tailer.save_into(&mut st);
        st.save(&state_path).unwrap();
        rec.close().unwrap();
    }
    // The hub keeps writing while we're down.
    append(&file, &src[half..]);
    // Second run starts a new output file and continues at the saved offset.
    std::thread::sleep(Duration::from_millis(1100)); // new file name stamp
    {
        let st = State::load(&state_path);
        assert_eq!(st.files.len(), 1);
        let mut tailer = FileTailer::new(files_cfg(&raw), &st);
        let mut rec = Recorder::new(&out, "files", rotation(64 * MIB), open_files());
        tailer.poll(&mut rec).unwrap();
        rec.close().unwrap();
    }
    assert_eq!(outputs(&out).len(), 2);
    assert_eq!(concat(&out), src);
}

#[test]
fn replaced_file_is_copied_from_the_start() {
    let t = TempDir::new("replace");
    let (raw, out) = (t.sub("raw"), t.sub("out"));
    let a = raw_file(Model::Pod4, 1_736_506_822, 5);
    let b = raw_file(Model::Pod4, 1_736_600_000, 2);
    let file = raw.join("r.RAW");
    fs::write(&file, &a).unwrap();
    let mut tailer = FileTailer::new(files_cfg(&raw), &State::default());
    let mut rec = Recorder::new(&out, "files", rotation(64 * MIB), open_files());
    tailer.poll(&mut rec).unwrap();
    // Replace with a new, shorter file under the same name.
    let tmp = raw.join("r.tmp");
    fs::write(&tmp, &b).unwrap();
    fs::rename(&tmp, &file).unwrap();
    tailer.poll(&mut rec).unwrap();
    rec.close().unwrap();
    let mut want = a.clone();
    want.extend_from_slice(&b);
    assert_eq!(concat(&out), want);
}

#[test]
fn skip_existing_starts_at_the_end() {
    let t = TempDir::new("skip");
    let (raw, out) = (t.sub("raw"), t.sub("out"));
    let src = raw_file(Model::Pod4, 1_736_506_822, 10);
    let cut = src.len() - 10; // ends mid-wrapper
    let file = raw.join("s.RAW");
    fs::write(&file, &src[..cut]).unwrap();
    let mut cfg = files_cfg(&raw);
    cfg.skip_existing = true;
    let mut tailer = FileTailer::new(cfg, &State::default());
    let mut rec = Recorder::new(&out, "files", rotation(64 * MIB), open_files());
    tailer.poll(&mut rec).unwrap();
    assert!(concat(&out).is_empty());
    append(&file, &src[cut..]);
    tailer.poll(&mut rec).unwrap();
    rec.close().unwrap();
    // Only the wrapper that was unfinished at startup is copied.
    let got = concat(&out);
    assert!(!got.is_empty() && src.ends_with(&got));
    assert_eq!(read_all(&outputs(&out)[0]).len(), 1);
}

#[test]
fn disk_cap_deletes_oldest_closed_files_only() {
    let t = TempDir::new("cap");
    let out = t.sub("out");
    let open = open_files();
    for (i, name) in [
        "files-a-0.RAW",
        "nats-b-0.RAW",
        "files-c-0.RAW",
        "files-d-0.RAW",
    ]
    .iter()
    .enumerate()
    {
        fs::write(out.join(name), vec![0u8; 1000]).unwrap();
        // Distinct modification times, oldest first.
        let f = fs::File::options()
            .write(true)
            .open(out.join(name))
            .unwrap();
        f.set_modified(std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + i as u64))
            .unwrap();
    }
    fs::write(out.join("other.RAW"), vec![0u8; 5000]).unwrap(); // not ours
    open.lock().unwrap().insert(out.join("files-a-0.RAW")); // oldest, but open

    let r = enforce_cap(&out, &PREFIXES, 2500, &open).unwrap();
    assert_eq!(r.total, 2000);
    assert_eq!(
        r.deleted,
        vec![out.join("nats-b-0.RAW"), out.join("files-c-0.RAW")]
    );
    assert!(out.join("files-a-0.RAW").exists());
    assert!(out.join("other.RAW").exists());
    let r = enforce_cap(&out, &PREFIXES, 5000, &open).unwrap();
    assert!(r.deleted.is_empty());
}

fn run_cfg(t: &TempDir) -> record::RecordConfig {
    let mut c = bedussi_observe::cli::default_record();
    c.out_dir = t.path().join("out");
    c.state_dir = t.path().join("state");
    c.source = Source::Files;
    c.files = files_cfg(&t.sub("raw"));
    c.max_total = 64 * MIB;
    c.min_free = 0;
    c.resume_free = 0;
    c.rotation = rotation(MIB);
    c.poll = Duration::from_millis(50);
    c.sync = Duration::from_millis(100);
    c.limits_every = Duration::from_millis(50);
    c
}

#[test]
fn full_run_records_and_stops_cleanly() {
    let t = TempDir::new("run");
    let cfg = run_cfg(&t);
    let src = raw_file(Model::Pod4, 1_736_506_822, 120);
    let file = t.path().join("raw/n.RAW");
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = {
        let (cfg, s) = (cfg.clone(), shutdown.clone());
        thread::spawn(move || record::run(&cfg, s))
    };
    // The hub writes in chunks while we run; stop mid-wrapper.
    let stop_at = src.len() - 333;
    for chunk in src[..stop_at].chunks(30_000) {
        append(&file, chunk);
        thread::sleep(Duration::from_millis(60));
    }
    let done = wait_for(Duration::from_secs(10), || {
        let got = concat(&cfg.out_dir).len();
        stop_at - got < 9000
    });
    assert!(done, "recorder did not catch up");
    shutdown.store(true, Ordering::Relaxed); // what SIGTERM does
    handle.join().unwrap().unwrap();

    // Every output file reads cleanly to its end, and together they are an
    // exact prefix of the source.
    let mut entries = 0;
    for f in outputs(&cfg.out_dir) {
        entries += read_all(&f).len();
    }
    let got = concat(&cfg.out_dir);
    assert!(src.starts_with(&got));
    assert!(entries > 200);
    // Progress was saved at the stop: a restart copies only the rest.
    append(&file, &src[stop_at..]);
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = {
        let (cfg, s) = (cfg.clone(), shutdown.clone());
        thread::spawn(move || record::run(&cfg, s))
    };
    assert!(wait_for(Duration::from_secs(10), || concat(&cfg.out_dir)
        .len()
        == src.len()));
    shutdown.store(true, Ordering::Relaxed);
    handle.join().unwrap().unwrap();
    assert_eq!(concat(&cfg.out_dir), src);
}

#[test]
fn pauses_below_the_free_space_floor() {
    let t = TempDir::new("floor");
    let mut cfg = run_cfg(&t);
    cfg.min_free = u64::MAX / 2; // no disk has this much free
    cfg.resume_free = u64::MAX / 2;
    fs::write(
        t.path().join("raw/p.RAW"),
        raw_file(Model::Pod4, 1_736_506_822, 5),
    )
    .unwrap();
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = {
        let (cfg, s) = (cfg.clone(), shutdown.clone());
        thread::spawn(move || record::run(&cfg, s))
    };
    thread::sleep(Duration::from_millis(500));
    shutdown.store(true, Ordering::Relaxed);
    handle.join().unwrap().unwrap();
    assert!(concat(&cfg.out_dir).is_empty(), "wrote while paused");
}

#[test]
fn cap_holds_during_a_run() {
    let t = TempDir::new("caprun");
    let mut cfg = run_cfg(&t);
    cfg.rotation = rotation(100_000);
    cfg.max_total = 300_000;
    cfg.files.budget_per_poll = 50_000;
    let src = raw_file(Model::Pod4, 1_736_506_822, 300); // about 2.5 MB
    fs::write(t.path().join("raw/c.RAW"), &src).unwrap();
    let shutdown = Arc::new(AtomicBool::new(false));
    let handle = {
        let (cfg, s) = (cfg.clone(), shutdown.clone());
        thread::spawn(move || record::run(&cfg, s))
    };
    let state = cfg.state_dir.join("files.state");
    let mut max_seen = 0;
    let finished = wait_for(Duration::from_secs(30), || {
        let total: u64 = outputs(&cfg.out_dir)
            .iter()
            .filter_map(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .sum();
        max_seen = max_seen.max(total);
        State::load(&state)
            .files
            .values()
            .any(|p| p.offset == src.len() as u64)
    });
    shutdown.store(true, Ordering::Relaxed);
    handle.join().unwrap().unwrap();
    assert!(finished, "did not finish copying");
    // Cap plus at most one open file and one poll's worth of slack.
    assert!(
        max_seen <= 300_000 + 100_000 + 50_000 + 10_000,
        "{max_seen}"
    );
    for f in outputs(&cfg.out_dir) {
        read_all(&f);
    }
    // The newest data is what's kept.
    assert!(src.ends_with(&concat(&cfg.out_dir)));
}
