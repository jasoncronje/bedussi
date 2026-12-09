//! Progress saved between runs, in small text files written atomically
//! (temporary file, fsync, rename).
//!
//! Progress is saved only after the output it covers has been synced, so a
//! crash repeats at most the data written since the last save. It never
//! skips data.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const HEADER: &str = "bedussi-observe state 1";

/// How far each source RAW file has been copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileProgress {
    /// Inode number, to notice a file replaced under the same name.
    pub ino: u64,
    /// Byte offset just past the last copied wrapper.
    pub offset: u64,
}

/// Everything saved between runs.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct State {
    pub files: BTreeMap<PathBuf, FileProgress>,
    /// The wrapper `seq` the next NATS message gets.
    pub nats_next_seq: u64,
}

impl State {
    pub fn to_text(&self) -> String {
        let mut s = format!("{HEADER}\nnats-next-seq {}\n", self.nats_next_seq);
        for (path, p) in &self.files {
            // A path with a newline can't be stored; such a file is simply
            // copied again from the start after a restart.
            if let Some(text) = path.to_str().filter(|t| !t.contains('\n')) {
                s.push_str(&format!("file {} {} {text}\n", p.ino, p.offset));
            }
        }
        s
    }

    /// Parses [`State::to_text`]. Unknown lines are ignored, so an older
    /// program can read a newer file.
    pub fn from_text(text: &str) -> Result<State, String> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err("not a bedussi-observe state file".into());
        }
        let mut st = State::default();
        for line in lines {
            if let Some(v) = line.strip_prefix("nats-next-seq ") {
                st.nats_next_seq = v.parse().map_err(|_| format!("bad line: {line}"))?;
            } else if let Some(rest) = line.strip_prefix("file ") {
                let mut parts = rest.splitn(3, ' ');
                let (Some(ino), Some(offset), Some(path)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    return Err(format!("bad line: {line}"));
                };
                let bad = || format!("bad line: {line}");
                st.files.insert(
                    PathBuf::from(path),
                    FileProgress {
                        ino: ino.parse().map_err(|_| bad())?,
                        offset: offset.parse().map_err(|_| bad())?,
                    },
                );
            }
        }
        Ok(st)
    }

    /// Loads the state, or an empty one if the file doesn't exist. A damaged
    /// file is reported and treated as empty: that repeats data, never skips it.
    pub fn load(path: &Path) -> State {
        match fs::read_to_string(path) {
            Ok(text) => State::from_text(&text).unwrap_or_else(|e| {
                eprintln!("ignoring state file {}: {e}", path.display());
                State::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => State::default(),
            Err(e) => {
                eprintln!("cannot read state file {}: {e}", path.display());
                State::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, self.to_text().as_bytes())
    }
}

/// Writes `data` to `path` so that a crash leaves either the old or the new
/// contents, never a mix.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    {
        let mut f = File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        // Make the rename itself durable. Not every filesystem allows
        // syncing a directory; that only weakens durability, so ignore it.
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut st = State {
            nats_next_seq: 42,
            ..Default::default()
        };
        st.files.insert(
            PathBuf::from("/persistent/a b.RAW"),
            FileProgress { ino: 7, offset: 99 },
        );
        st.files.insert(
            PathBuf::from("/persistent/bad\nname.RAW"),
            FileProgress { ino: 1, offset: 1 },
        );
        let back = State::from_text(&st.to_text()).unwrap();
        assert_eq!(back.nats_next_seq, 42);
        assert_eq!(back.files.len(), 1);
        assert_eq!(
            back.files[Path::new("/persistent/a b.RAW")],
            FileProgress { ino: 7, offset: 99 }
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(State::from_text("hello").is_err());
        assert!(State::from_text(&format!("{HEADER}\nfile 1 x /a\n")).is_err());
        let st = State::from_text(&format!("{HEADER}\nfuture-key 1\n")).unwrap();
        assert_eq!(st, State::default());
    }
}
