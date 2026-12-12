//! Which optional hardware this bed has: the adjustable Base and its
//! speaker. Not every bed has them, so the hub remembers the first time it
//! heard from each, in `DIR/accessories.json`. Apps show controls for an
//! accessory the hub has seen, marked offline while it is away, and hide
//! them for one it has never seen.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::files;

const FILE: &str = "accessories.json";

/// Unix ms each accessory was first heard from. Null: never seen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    #[serde(default)]
    pub base_ms: Option<u64>,
    #[serde(default)]
    pub speaker_ms: Option<u64>,
}

/// [`Seen`] and the file it is kept in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Accessories {
    file: Option<PathBuf>,
}

impl Accessories {
    /// Reads `DIR/accessories.json`. A missing or unreadable file is
    /// nothing seen yet.
    #[must_use]
    pub fn load(dir: &Path) -> (Accessories, Seen) {
        let file = dir.join(FILE);
        let seen = fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        (Accessories { file: Some(file) }, seen)
    }

    /// Marks what is connected now as seen. Returns whether `seen` changed;
    /// it is saved when it does.
    pub fn mark(&self, seen: &mut Seen, base: bool, speaker: bool, now_ms: u64) -> bool {
        let mut changed = false;
        if base && seen.base_ms.is_none() {
            seen.base_ms = Some(now_ms);
            changed = true;
        }
        if speaker && seen.speaker_ms.is_none() {
            seen.speaker_ms = Some(now_ms);
            changed = true;
        }
        if changed {
            self.save(seen);
        }
        changed
    }

    fn save(&self, seen: &Seen) {
        let Some(file) = &self.file else { return };
        let bytes = serde_json::to_vec_pretty(seen).unwrap_or_default();
        if let Err(e) = files::write_atomic(file, &bytes) {
            eprintln!("bedussi-hub: accessories: saving {} failed: {e}", file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seen_accessories_are_remembered() {
        let dir = files::test_dir("accessories");
        let (acc, mut seen) = Accessories::load(&dir);
        assert_eq!(seen, Seen::default());

        assert!(!acc.mark(&mut seen, false, false, 1));
        assert!(acc.mark(&mut seen, true, false, 5));
        assert!(!acc.mark(&mut seen, true, false, 9), "the first sighting stays");
        assert_eq!(seen.base_ms, Some(5));
        assert_eq!(seen.speaker_ms, None);

        let (_, again) = Accessories::load(&dir);
        assert_eq!(again, seen, "kept across a restart");
    }
}
