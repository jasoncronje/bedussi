//! The `record` command: runs the sources, the limits and the clean stop.
//!
//! Three threads: one tails RAW files, one reads NATS, and the main thread
//! checks the limits and waits for SIGTERM. Each source writes its own
//! rotating files (`files-*.RAW`, `nats-*.RAW`) and its own progress file.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::files::{FileTailer, FilesConfig};
use crate::limits::{Gate, enforce_cap, free_bytes};
use crate::nats::{NatsConfig, SessionEnd, run_session};
use crate::output::{OpenFiles, Recorder, Rotation};
use crate::state::State;

/// File name prefixes, one per source. The disk cap only touches these.
pub const PREFIXES: [&str; 2] = ["files", "nats"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Watch both: RAW files whenever any exist, NATS whenever it answers.
    Auto,
    Files,
    Nats,
}

#[derive(Debug, Clone)]
pub struct RecordConfig {
    pub out_dir: PathBuf,
    pub state_dir: PathBuf,
    pub source: Source,
    pub files: FilesConfig,
    pub nats: NatsConfig,
    /// Cap on the total size of our files in `out_dir`.
    pub max_total: u64,
    /// Pause below this much free space on the output filesystem.
    pub min_free: u64,
    /// Resume once free space is back above this.
    pub resume_free: u64,
    pub rotation: Rotation,
    /// How often to look at the RAW files.
    pub poll: Duration,
    /// How often to fsync output and save progress.
    pub sync: Duration,
    /// How often to check free space and the cap.
    pub limits_every: Duration,
    /// How often to log a status line.
    pub status_every: Duration,
}

impl RecordConfig {
    /// Checks settings that would make the limits meaningless.
    pub fn validate(&self) -> Result<(), String> {
        if self.max_total < 2 * self.rotation.max_bytes {
            return Err(format!(
                "--max-total ({} MiB) must be at least twice --rotate-size ({} MiB), or the cap can't be kept",
                self.max_total >> 20,
                self.rotation.max_bytes >> 20
            ));
        }
        if self.rotation.max_bytes == 0 || self.poll.is_zero() || self.sync.is_zero() {
            return Err("sizes and intervals must be above zero".into());
        }
        if !self.nats.addr.ip().is_loopback() {
            return Err(format!(
                "--nats {} is not a loopback address; only the local server is allowed",
                self.nats.addr
            ));
        }
        let same = |a: &Path, b: &Path| match (fs::canonicalize(a), fs::canonicalize(b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => a == b,
        };
        if self.source != Source::Nats && same(&self.out_dir, &self.files.raw_dir) {
            return Err("--out must not be the RAW directory itself; use a subdirectory".into());
        }
        Ok(())
    }
}

/// Counters the main thread logs.
#[derive(Debug, Default)]
pub struct Counters {
    pub files_bytes: AtomicU64,
    pub nats_bytes: AtomicU64,
    pub nats_msgs: AtomicU64,
    /// NATS messages not written because recording was paused or a write failed.
    pub nats_dropped: AtomicU64,
}

struct Shared {
    shutdown: Arc<AtomicBool>,
    gate: Arc<Gate>,
    open: OpenFiles,
    counters: Arc<Counters>,
}

/// Logs an error unless the same one was logged in the last ten minutes.
struct ErrorLog {
    last: Option<(String, Instant)>,
}

impl ErrorLog {
    fn new() -> ErrorLog {
        ErrorLog { last: None }
    }

    fn log(&mut self, what: &str, e: &dyn std::fmt::Display) {
        let msg = format!("{what}: {e}");
        let repeat = self
            .last
            .as_ref()
            .is_some_and(|(m, t)| *m == msg && t.elapsed() < Duration::from_secs(600));
        if !repeat {
            eprintln!("{msg}");
            self.last = Some((msg, Instant::now()));
        }
    }
}

/// Sleeps up to `d`, waking early on shutdown.
fn nap(d: Duration, shutdown: &AtomicBool) {
    let end = Instant::now() + d;
    while !shutdown.load(Ordering::Relaxed) {
        let now = Instant::now();
        if now >= end {
            return;
        }
        thread::sleep((end - now).min(Duration::from_millis(100)));
    }
}

/// Runs until `shutdown` is set. Returns after every file is synced and
/// closed and progress is saved.
pub fn run(cfg: &RecordConfig, shutdown: Arc<AtomicBool>) -> io::Result<()> {
    cfg.validate().map_err(io::Error::other)?;
    fs::create_dir_all(&cfg.out_dir)?;
    fs::create_dir_all(&cfg.state_dir)?;
    let shared = Arc::new(Shared {
        shutdown,
        gate: Arc::new(Gate::new(cfg.min_free, cfg.resume_free)),
        open: Arc::new(Mutex::new(Default::default())),
        counters: Arc::new(Counters::default()),
    });
    eprintln!(
        "recording to {} (cap {} MiB, pause below {} MiB free, source {:?})",
        cfg.out_dir.display(),
        cfg.max_total >> 20,
        cfg.min_free >> 20,
        cfg.source
    );
    check_limits(cfg, &shared);

    let mut threads = Vec::new();
    if cfg.source != Source::Nats {
        let (c, s) = (cfg.clone(), shared.clone());
        threads.push(
            thread::Builder::new()
                .name("files".into())
                .spawn(move || files_loop(&c, &s))?,
        );
    }
    if cfg.source != Source::Files {
        let (c, s) = (cfg.clone(), shared.clone());
        threads.push(
            thread::Builder::new()
                .name("nats".into())
                .spawn(move || nats_loop(&c, &s))?,
        );
    }

    let mut last_limits = Instant::now();
    let mut last_status = Instant::now();
    while !shared.shutdown.load(Ordering::Relaxed) {
        if last_limits.elapsed() >= cfg.limits_every {
            check_limits(cfg, &shared);
            last_limits = Instant::now();
        }
        if last_status.elapsed() >= cfg.status_every {
            log_status(&shared);
            last_status = Instant::now();
        }
        nap(Duration::from_millis(250), &shared.shutdown);
    }
    eprintln!("stopping");
    for t in threads {
        if t.join().is_err() {
            eprintln!("a recorder thread panicked");
        }
    }
    log_status(&shared);
    Ok(())
}

fn check_limits(cfg: &RecordConfig, shared: &Shared) {
    match free_bytes(&cfg.out_dir) {
        Ok(free) => match shared.gate.update(free) {
            Some(true) => eprintln!(
                "pausing: {} MiB free on the output filesystem, floor is {} MiB",
                free >> 20,
                cfg.min_free >> 20
            ),
            Some(false) => eprintln!("resuming: {} MiB free", free >> 20),
            None => {}
        },
        Err(e) => {
            if shared.gate.force_pause() {
                eprintln!("pausing: cannot read free space: {e}");
            }
        }
    }
    match enforce_cap(&cfg.out_dir, &PREFIXES, cfg.max_total, &shared.open) {
        Ok(r) => {
            for p in &r.deleted {
                eprintln!("disk cap: deleted {}", p.display());
            }
        }
        Err(e) => eprintln!("disk cap check failed: {e}"),
    }
}

fn log_status(shared: &Shared) {
    let c = &shared.counters;
    eprintln!(
        "status: files {} MiB; nats {} msgs, {} MiB, {} dropped; {}",
        c.files_bytes.load(Ordering::Relaxed) >> 20,
        c.nats_msgs.load(Ordering::Relaxed),
        c.nats_bytes.load(Ordering::Relaxed) >> 20,
        c.nats_dropped.load(Ordering::Relaxed),
        if shared.gate.is_paused() {
            "paused"
        } else {
            "recording"
        }
    );
}

/// Syncs the output, then saves progress if it changed. Progress is never
/// saved ahead of synced data.
fn sync_and_save(rec: &mut Recorder, state: &State, saved: &mut State, path: &Path) {
    if let Err(e) = rec.sync() {
        eprintln!("sync failed, progress not saved: {e}");
        return;
    }
    if state != saved {
        match state.save(path) {
            Ok(()) => *saved = state.clone(),
            Err(e) => eprintln!("cannot save {}: {e}", path.display()),
        }
    }
}

fn files_loop(cfg: &RecordConfig, shared: &Shared) {
    let state_path = cfg.state_dir.join("files.state");
    let mut saved = State::load(&state_path);
    let mut tailer = FileTailer::new(cfg.files.clone(), &saved);
    let mut rec = Recorder::new(&cfg.out_dir, "files", cfg.rotation, shared.open.clone());
    let mut errors = ErrorLog::new();
    let mut seen_any = false;
    let mut last_sync = Instant::now();
    let mut state = saved.clone();
    while !shared.shutdown.load(Ordering::Relaxed) {
        let mut more = false;
        if !shared.gate.is_paused() {
            let before = rec.written();
            match tailer.poll(&mut rec) {
                Ok(stats) => {
                    if stats.files_seen > 0 && !seen_any {
                        eprintln!(
                            "found {} RAW file(s) in {}; copying",
                            stats.files_seen,
                            cfg.files.raw_dir.display()
                        );
                        seen_any = true;
                    }
                    more = stats.more_pending;
                }
                Err(e) => errors.log("reading RAW files", &e),
            }
            shared
                .counters
                .files_bytes
                .fetch_add(rec.written() - before, Ordering::Relaxed);
        }
        if last_sync.elapsed() >= cfg.sync {
            tailer.save_into(&mut state);
            sync_and_save(&mut rec, &state, &mut saved, &state_path);
            last_sync = Instant::now();
        }
        // A backlog is copied in budget-sized steps a second apart.
        let wait = if more {
            Duration::from_secs(1).min(cfg.poll)
        } else {
            cfg.poll
        };
        nap(wait, &shared.shutdown);
    }
    tailer.save_into(&mut state);
    sync_and_save(&mut rec, &state, &mut saved, &state_path);
    if let Err(e) = rec.close() {
        eprintln!("closing output: {e}");
    }
}

fn nats_loop(cfg: &RecordConfig, shared: &Shared) {
    let state_path = cfg.state_dir.join("nats.state");
    let mut saved = State::load(&state_path);
    let mut state = saved.clone();
    let mut rec = Recorder::new(&cfg.out_dir, "nats", cfg.rotation, shared.open.clone());
    let mut errors = ErrorLog::new();
    let mut backoff = Duration::from_secs(2);
    let mut last_sync = Instant::now();
    while !shared.shutdown.load(Ordering::Relaxed) {
        let mut connected = false;
        let end = run_session(
            &cfg.nats,
            &shared.shutdown,
            &mut |_info| {
                eprintln!(
                    "connected to NATS at {}, subscribed to {}",
                    cfg.nats.addr, cfg.nats.subject
                );
                connected = true;
            },
            &mut |_subject, payload| {
                let c = &shared.counters;
                if shared.gate.is_paused() {
                    c.nats_dropped.fetch_add(1, Ordering::Relaxed);
                    return;
                }
                let block = raw_sensor::encode_wrapper(state.nats_next_seq, payload);
                match rec.write_block(&block) {
                    Ok(()) => {
                        state.nats_next_seq += 1;
                        c.nats_msgs.fetch_add(1, Ordering::Relaxed);
                        c.nats_bytes
                            .fetch_add(block.len() as u64, Ordering::Relaxed);
                    }
                    Err(e) => {
                        c.nats_dropped.fetch_add(1, Ordering::Relaxed);
                        errors.log("writing NATS data", &e);
                    }
                }
                if last_sync.elapsed() >= cfg.sync {
                    sync_and_save(&mut rec, &state, &mut saved, &state_path);
                    last_sync = Instant::now();
                }
            },
        );
        sync_and_save(&mut rec, &state, &mut saved, &state_path);
        if connected {
            backoff = Duration::from_secs(2);
        }
        match end {
            SessionEnd::Shutdown => break,
            SessionEnd::Failed(e) => {
                errors.log(&format!("NATS at {}", cfg.nats.addr), &e);
                nap(backoff, &shared.shutdown);
                backoff = (backoff * 2).min(Duration::from_secs(60));
            }
            SessionEnd::Unsupported(msg) => {
                errors.log("NATS", &msg);
                nap(Duration::from_secs(600), &shared.shutdown);
            }
        }
    }
    if let Err(e) = rec.close() {
        eprintln!("closing output: {e}");
    }
}
