//! Limits that protect the hub: a cap on the output directory's size and a
//! free-space floor below which recording pauses.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::output::{OpenFiles, is_own_file};

/// Free bytes available to an unprivileged writer on the filesystem holding
/// `path` (`f_bavail * f_frsize`). Root may use the reserved blocks beyond
/// this, but the stock software must keep them, so they don't count.
pub fn free_bytes(path: &Path) -> io::Result<u64> {
    let s = rustix::fs::statvfs(path).map_err(io::Error::from)?;
    Ok(s.f_bavail.saturating_mul(s.f_frsize))
}

/// Pause and resume with a margin, so recording doesn't flap around the floor.
#[derive(Debug)]
pub struct Gate {
    floor: u64,
    resume_at: u64,
    paused: AtomicBool,
}

impl Gate {
    /// Pauses when free space drops below `floor`, resumes once it is back
    /// above `resume_at` (which is raised to `floor` if lower).
    pub fn new(floor: u64, resume_at: u64) -> Gate {
        Gate {
            floor,
            resume_at: resume_at.max(floor),
            paused: AtomicBool::new(false),
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// Updates from a fresh free-space reading. Returns `Some(paused)` when
    /// the state changed.
    pub fn update(&self, free: u64) -> Option<bool> {
        let was = self.is_paused();
        let now = if was {
            free < self.resume_at
        } else {
            free < self.floor
        };
        self.paused.store(now, Ordering::Relaxed);
        (now != was).then_some(now)
    }

    /// Pauses unconditionally, for when free space can't be read.
    pub fn force_pause(&self) -> bool {
        !self.paused.swap(true, Ordering::Relaxed)
    }
}

/// One of our output files.
#[derive(Debug, Clone)]
pub struct OwnFile {
    pub path: PathBuf,
    pub size: u64,
    pub modified: SystemTime,
}

/// Lists the files in `dir` that this program wrote, oldest first.
pub fn own_files(dir: &Path, prefixes: &[&str]) -> io::Result<Vec<OwnFile>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !is_own_file(name, prefixes) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        out.push(OwnFile {
            path: entry.path(),
            size: meta.len(),
            modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        });
    }
    out.sort_by(|a, b| a.modified.cmp(&b.modified).then(a.path.cmp(&b.path)));
    Ok(out)
}

/// What [`enforce_cap`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CapResult {
    /// Bytes of our files after deleting.
    pub total: u64,
    pub deleted: Vec<PathBuf>,
}

/// Deletes our oldest closed files until their total is at most `cap`.
/// Files still being written are never deleted, so the total can stay above
/// the cap by at most the size of the open files.
pub fn enforce_cap(
    dir: &Path,
    prefixes: &[&str],
    cap: u64,
    open: &OpenFiles,
) -> io::Result<CapResult> {
    let files = own_files(dir, prefixes)?;
    let mut total: u64 = files.iter().map(|f| f.size).sum();
    let mut deleted = Vec::new();
    if total <= cap {
        return Ok(CapResult { total, deleted });
    }
    let open = open.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for f in files {
        if total <= cap {
            break;
        }
        if open.contains(&f.path) {
            continue;
        }
        match fs::remove_file(&f.path) {
            Ok(()) => {
                total -= f.size;
                deleted.push(f.path);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => total -= f.size,
            Err(e) => return Err(e),
        }
    }
    Ok(CapResult { total, deleted })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_hysteresis() {
        let g = Gate::new(100, 150);
        assert_eq!(g.update(200), None);
        assert_eq!(g.update(99), Some(true));
        assert!(g.is_paused());
        assert_eq!(g.update(120), None);
        assert!(g.is_paused());
        assert_eq!(g.update(150), Some(false));
        assert_eq!(g.update(100), None);
        assert!(g.force_pause());
        assert!(!g.force_pause());
    }

    #[test]
    fn resume_never_below_floor() {
        let g = Gate::new(100, 10);
        assert_eq!(g.update(50), Some(true));
        assert_eq!(g.update(99), None);
        assert_eq!(g.update(100), Some(false));
    }

    #[test]
    fn free_space_reads() {
        assert!(free_bytes(Path::new("/")).unwrap() > 0);
    }
}
