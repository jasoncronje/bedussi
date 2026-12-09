#![allow(dead_code, reason = "each test file uses a different part")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use raw_sensor::{Body, RawReader};

/// A directory under the system temp dir, removed on drop.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> TempDir {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "bedussi-observe-test-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn sub(&self, name: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::create_dir_all(&p).unwrap();
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Our output files in `dir`, sorted by name (which sorts by creation).
pub fn outputs(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new(); // not created yet
    };
    let mut v: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "RAW"))
        .collect();
    v.sort();
    v
}

/// All output bytes concatenated, in file order.
pub fn concat(dir: &Path) -> Vec<u8> {
    outputs(dir)
        .iter()
        .flat_map(|p| fs::read(p).unwrap_or_default())
        .collect()
}

/// Reads a file fully; asserts every wrapper is complete and readable.
pub fn read_all(path: &Path) -> Vec<raw_sensor::RawEntry> {
    let mut r = RawReader::new(fs::File::open(path).unwrap());
    let mut out = Vec::new();
    while let Some(e) = r.next_entry().unwrap() {
        out.push(e);
    }
    assert_eq!(r.pending_len(), 0, "{} ends mid-wrapper", path.display());
    out
}

pub fn record_count(entries: &[raw_sensor::RawEntry]) -> usize {
    entries
        .iter()
        .filter(|e| matches!(e.body, Body::Record(_)))
        .count()
}

/// Polls `f` until it is true or `timeout` passes.
pub fn wait_for(timeout: Duration, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    f()
}
