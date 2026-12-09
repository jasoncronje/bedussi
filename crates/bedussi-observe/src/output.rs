//! Rotating output files in the RAW format.
//!
//! A [`Recorder`] only ever receives whole wrappers and writes each block
//! with one `write_all`, so between writes every file ends on a wrapper
//! boundary. A file cut short by a crash or power loss ends with part of one
//! wrapper, which `raw_sensor::RawReader` reads as "no more records yet".
//! A restart always opens a new file and never appends to an old one.

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The extension of every file this program writes.
pub const EXTENSION: &str = "RAW";

/// Paths of files still being written. The disk cap never deletes these.
pub type OpenFiles = Arc<Mutex<HashSet<PathBuf>>>;

/// When to start a new file.
#[derive(Debug, Clone, Copy)]
pub struct Rotation {
    /// Start a new file before one would grow past this many bytes.
    pub max_bytes: u64,
    /// Start a new file once the current one is this old.
    pub max_age: Duration,
}

/// Writes whole RAW wrappers into `<dir>/<prefix>-<UTC time>-<nnnn>.RAW` files.
pub struct Recorder {
    dir: PathBuf,
    prefix: String,
    rotation: Rotation,
    open_files: OpenFiles,
    current: Option<Current>,
    /// Bytes written since this recorder started.
    written: u64,
    /// Files opened so far; part of the name, so names sort in creation order
    /// even when several files start within one second.
    opened: u64,
}

struct Current {
    file: File,
    path: PathBuf,
    bytes: u64,
    opened: Instant,
    dirty: bool,
}

impl Recorder {
    pub fn new(dir: &Path, prefix: &str, rotation: Rotation, open_files: OpenFiles) -> Recorder {
        Recorder {
            dir: dir.to_path_buf(),
            prefix: prefix.to_owned(),
            rotation,
            open_files,
            current: None,
            written: 0,
            opened: 0,
        }
    }

    /// Total bytes written by this recorder.
    pub fn written(&self) -> u64 {
        self.written
    }

    /// The file being written, if one is open.
    pub fn current_path(&self) -> Option<&Path> {
        self.current.as_ref().map(|c| c.path.as_path())
    }

    /// Writes one block of complete wrappers. On error the block may be
    /// partly written; the file is closed so the next block starts a new one.
    pub fn write_block(&mut self, block: &[u8]) -> io::Result<()> {
        if block.is_empty() {
            return Ok(());
        }
        let len = block.len() as u64;
        if let Some(c) = &self.current {
            let too_big = c.bytes > 0 && c.bytes + len > self.rotation.max_bytes;
            let too_old = c.opened.elapsed() >= self.rotation.max_age;
            if too_big || too_old {
                self.close()?;
            }
        }
        if self.current.is_none() {
            self.open()?;
        }
        let c = self.current.as_mut().expect("opened above");
        if let Err(e) = c.file.write_all(block) {
            let _ = self.close();
            return Err(e);
        }
        c.bytes += len;
        c.dirty = true;
        self.written += len;
        Ok(())
    }

    /// Flushes written data to disk, and closes the file if it is due for
    /// rotation or was deleted from under us (for example by `pull.sh`).
    pub fn sync(&mut self) -> io::Result<()> {
        let Some(c) = self.current.as_mut() else {
            return Ok(());
        };
        if c.dirty {
            c.file.sync_data()?;
            c.dirty = false;
        }
        let unlinked = c.file.metadata().map(|m| m.nlink() == 0).unwrap_or(false);
        if unlinked {
            eprintln!(
                "output file {} was deleted while open; starting a new one",
                c.path.display()
            );
        }
        if unlinked || c.opened.elapsed() >= self.rotation.max_age {
            self.close()?;
        }
        Ok(())
    }

    /// Syncs and closes the current file.
    pub fn close(&mut self) -> io::Result<()> {
        let Some(c) = self.current.take() else {
            return Ok(());
        };
        self.open_files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&c.path);
        let result = if c.dirty { c.file.sync_data() } else { Ok(()) };
        if c.bytes == 0 {
            let _ = std::fs::remove_file(&c.path);
        }
        result
    }

    fn open(&mut self) -> io::Result<()> {
        // Recreate the directory if someone removed it while we ran.
        std::fs::create_dir_all(&self.dir)?;
        let stamp = file_stamp(SystemTime::now());
        for _ in 0..1000 {
            let n = self.opened;
            self.opened += 1;
            let path = self
                .dir
                .join(format!("{}-{stamp}-{n:04}.{EXTENSION}", self.prefix));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    self.open_files
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(path.clone());
                    self.current = Some(Current {
                        file,
                        path,
                        bytes: 0,
                        opened: Instant::now(),
                        dirty: false,
                    });
                    return Ok(());
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("could not find a free output file name"))
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// `YYYYMMDDTHHMMSSZ` for file names, from the shared UTC formatter.
pub fn file_stamp(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    raw_sensor::time::format_unix(secs as f64)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Whether `name` is a file this program writes with one of `prefixes`.
/// The disk cap only ever deletes such files.
pub fn is_own_file(name: &str, prefixes: &[&str]) -> bool {
    name.ends_with(&format!(".{EXTENSION}"))
        && prefixes
            .iter()
            .any(|p| name.strip_prefix(p).is_some_and(|r| r.starts_with('-')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamp_format() {
        let t = UNIX_EPOCH + Duration::from_secs(1_736_506_822);
        assert_eq!(file_stamp(t), "20250110T110022Z");
    }

    #[test]
    fn own_files() {
        let p = ["nats", "files"];
        assert!(is_own_file("nats-20250110T110022Z-0.RAW", &p));
        assert!(is_own_file("files-x.RAW", &p));
        assert!(!is_own_file("natsx-1.RAW", &p));
        assert!(!is_own_file("nats-1.raw", &p));
        assert!(!is_own_file("other-1.RAW", &p));
        assert!(!is_own_file("state", &p));
    }
}
