//! Tailing the hub's own RAW files.
//!
//! Each poll lists the RAW directory, and for every file that has grown
//! reads the new complete wrappers with `raw_sensor::RawReader` (resuming at
//! the saved offset), then copies exactly those bytes, unchanged, into the
//! output. A wrapper the hub is still writing is left for the next poll.
//!
//! The source files are only opened for reading. Nothing on the hub's side
//! is renamed, locked or deleted.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use raw_sensor::{RawReader, ReadError};

use crate::output::Recorder;
use crate::state::{FileProgress, State};

/// Copy at most this much per write, so memory stays small.
const BLOCK: u64 = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct FilesConfig {
    /// Directory holding the hub's RAW files (`/persistent`). Not recursive.
    pub raw_dir: PathBuf,
    /// File names to skip (`SEQNO.RAW`).
    pub exclude: Vec<String>,
    /// Skip data already present the first time a file is seen at startup.
    pub skip_existing: bool,
    /// Most bytes to copy in one poll. Keeps a large backlog from hogging
    /// the disk and lets the limits catch up between polls.
    pub budget_per_poll: u64,
}

/// What one poll did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PollStats {
    pub files_seen: usize,
    pub bytes_copied: u64,
    /// True if the budget ran out before every file was caught up.
    pub more_pending: bool,
}

pub struct FileTailer {
    cfg: FilesConfig,
    pub progress: BTreeMap<PathBuf, FileProgress>,
    /// Files that hold bytes which can never be a wrapper, by (path, inode).
    /// Copying stops at the bad spot; they are reported once.
    broken: HashSet<(PathBuf, u64)>,
    first_scan: bool,
}

impl FileTailer {
    pub fn new(cfg: FilesConfig, state: &State) -> FileTailer {
        FileTailer {
            cfg,
            progress: state.files.clone(),
            broken: HashSet::new(),
            first_scan: true,
        }
    }

    /// Lists candidate source files, oldest first.
    fn list(&self) -> io::Result<Vec<(PathBuf, fs::Metadata)>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(&self.cfg.raw_dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if !name.ends_with(".RAW") || self.cfg.exclude.iter().any(|x| x == name) {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            found.push((path, meta));
        }
        found.sort_by(|a, b| {
            let ma = a.1.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let mb = b.1.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            ma.cmp(&mb).then(a.0.cmp(&b.0))
        });
        Ok(found)
    }

    /// Copies new data from every source file into `rec`.
    pub fn poll(&mut self, rec: &mut Recorder) -> io::Result<PollStats> {
        let list = match self.list() {
            Ok(l) => l,
            // No RAW directory: nothing to do on this firmware.
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let mut stats = PollStats {
            files_seen: list.len(),
            ..Default::default()
        };
        let present: HashSet<PathBuf> = list.iter().map(|(p, _)| p.clone()).collect();
        self.progress.retain(|p, _| present.contains(p));
        self.broken.retain(|(p, _)| present.contains(p));

        let mut budget = self.cfg.budget_per_poll;
        let first_scan = std::mem::replace(&mut self.first_scan, false);
        for (path, meta) in list {
            let ino = meta.ino();
            let size = meta.len();
            let start = match self.progress.get(&path) {
                Some(p) if p.ino == ino && p.offset <= size => p.offset,
                Some(p) => {
                    eprintln!(
                        "{} was replaced or truncated (inode {} -> {ino}, offset {} vs size {size}); copying it from the start",
                        path.display(),
                        p.ino,
                        p.offset
                    );
                    0
                }
                None if first_scan && self.cfg.skip_existing => {
                    let end = boundary_at_end(&path)?;
                    self.progress
                        .insert(path.clone(), FileProgress { ino, offset: end });
                    continue;
                }
                None => 0,
            };
            self.progress
                .insert(path.clone(), FileProgress { ino, offset: start });
            if start == size || self.broken.contains(&(path.clone(), ino)) {
                continue;
            }
            if budget == 0 {
                stats.more_pending = true;
                break;
            }
            let (end, copied, outcome) = copy_new(&path, start, budget, rec)?;
            self.progress
                .insert(path.clone(), FileProgress { ino, offset: end });
            budget -= copied.min(budget);
            stats.bytes_copied += copied;
            match outcome {
                Outcome::CaughtUp => {}
                Outcome::OutOfBudget => stats.more_pending = true,
                Outcome::Broken(e) => {
                    eprintln!(
                        "{}: {e}; not copying past byte {end} of this file",
                        path.display()
                    );
                    self.broken.insert((path, ino));
                }
            }
        }
        Ok(stats)
    }

    pub fn save_into(&self, state: &mut State) {
        state.files = self.progress.clone();
    }
}

enum Outcome {
    CaughtUp,
    OutOfBudget,
    Broken(ReadError),
}

/// Copies the complete wrappers of `path` from `start` on, up to about
/// `budget` bytes. Returns the new offset, the bytes copied and why it
/// stopped. An I/O error writing the output leaves the offset where the
/// last successful block ended.
fn copy_new(
    path: &Path,
    start: u64,
    budget: u64,
    rec: &mut Recorder,
) -> io::Result<(u64, u64, Outcome)> {
    let file = File::open(path)?;
    let mut reader = RawReader::resume(&file, start)?;
    let mut done = start; // end of the bytes already handed to `rec`
    let outcome = loop {
        match reader.next_entry() {
            Ok(Some(_)) => {
                let end = reader.offset();
                if end - done >= BLOCK {
                    copy_range(&file, done, end, rec)?;
                    done = end;
                }
                if end - start >= budget {
                    break Outcome::OutOfBudget;
                }
            }
            Ok(None) => break Outcome::CaughtUp,
            Err(ReadError::Io(e)) => return Err(e),
            Err(e) => break Outcome::Broken(e),
        }
    };
    let end = reader.offset();
    copy_range(&file, done, end, rec)?;
    Ok((end, end - start, outcome))
}

fn copy_range(file: &File, from: u64, to: u64, rec: &mut Recorder) -> io::Result<()> {
    if to <= from {
        return Ok(());
    }
    let mut buf = vec![0; (to - from) as usize];
    file.read_exact_at(&mut buf, from)?;
    rec.write_block(&buf)
}

/// The offset just past the last complete wrapper in `path`.
fn boundary_at_end(path: &Path) -> io::Result<u64> {
    let mut reader = RawReader::new(File::open(path)?);
    loop {
        match reader.next_entry() {
            Ok(Some(_)) => {}
            Ok(None) => return Ok(reader.offset()),
            Err(ReadError::Io(e)) => return Err(e),
            Err(_) => return Ok(reader.offset()),
        }
    }
}
