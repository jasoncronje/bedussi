//! Alarm tones people add from their phone (docs/API.md, Custom tones).
//!
//! An upload is any audio ffmpeg reads (MP3, M4A/AAC, ALAC, WAV, FLAC, Ogg,
//! Opus, CAF). The hub keeps the first [`MAX_SECONDS`] of it as mono 44.1 kHz
//! FLAC, its gain set so it is about as loud as the built-in tones, in
//! `<dir>/sounds/custom/<id>.flac`; their names are in `tones.json` there.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::files;

/// Largest upload, in bytes.
pub const MAX_UPLOAD_BYTES: u64 = 25 * 1024 * 1024;
/// At most this many custom tones.
pub const MAX_TONES: usize = 20;
/// Longer recordings are cut here.
pub const MAX_SECONDS: u32 = 180;
const MAX_NAME_CHARS: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tone {
    pub id: String,
    pub name: String,
}

/// A refusal: an HTTP status and a message for the app.
pub type Fail = (u16, String);

pub struct Tones {
    dir: PathBuf,
    list: Mutex<Vec<Tone>>,
    /// One upload at a time: each runs ffmpeg.
    adding: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// 1 to 40 printable characters, trimmed.
fn clean_name(name: &str) -> Result<String, Fail> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err((400, format!("name must be 1 to {MAX_NAME_CHARS} printable characters")));
    }
    Ok(name.to_owned())
}

impl Tones {
    /// `dir` is the hub's `sounds` folder; the tones live in `custom` under it.
    #[must_use]
    pub fn new(sounds: &Path) -> Tones {
        let dir = sounds.join("custom");
        let list: Vec<Tone> = std::fs::read(dir.join("tones.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // A tone whose file is gone is dropped.
        let list = list.into_iter().filter(|t| dir.join(format!("{}.flac", t.id)).exists()).collect();
        Tones { dir, list: Mutex::new(list), adding: Mutex::new(()) }
    }

    #[must_use]
    pub fn list(&self) -> Vec<Tone> {
        lock(&self.list).clone()
    }

    /// The tone's name and file, if it is one of ours.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<(Tone, PathBuf)> {
        let tone = lock(&self.list).iter().find(|t| t.id == id).cloned()?;
        let path = self.path(id);
        Some((tone, path))
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.flac"))
    }

    fn save(&self, list: &[Tone]) -> io::Result<()> {
        let b = serde_json::to_vec_pretty(list).map_err(io::Error::other)?;
        files::write_atomic(&self.dir.join("tones.json"), &b)
    }

    /// Reads `len` bytes of audio from `body` and keeps it as `name`.
    pub fn add<R: Read>(&self, name: &str, body: R, len: u64) -> Result<Tone, Fail> {
        let name = clean_name(name)?;
        if len == 0 {
            return Err((400, "empty upload".into()));
        }
        if len > MAX_UPLOAD_BYTES {
            return Err((413, format!("a tone can be at most {} MB", MAX_UPLOAD_BYTES / 1024 / 1024)));
        }
        let _one = lock(&self.adding);
        if lock(&self.list).len() >= MAX_TONES {
            return Err((409, format!("at most {MAX_TONES} tones; delete one first")));
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| (500, e.to_string()))?;
        let upload = self.dir.join("upload.tmp");
        let result = self.convert(&name, body, len, &upload);
        let _ = std::fs::remove_file(&upload);
        result
    }

    fn convert<R: Read>(&self, name: &str, body: R, len: u64, upload: &Path) -> Result<Tone, Fail> {
        let mut file = std::fs::File::create(upload).map_err(|e| (500, e.to_string()))?;
        let got = io::copy(&mut body.take(len), &mut file).map_err(|e| (400, format!("upload broke off: {e}")))?;
        drop(file);
        if got != len {
            return Err((400, "upload broke off".into()));
        }
        let id = format!("custom-{}", files::hex(&files::random(4).map_err(|e| (500, e.to_string()))?));
        let out = self.path(&id);
        let part = self.dir.join(format!("{id}.part"));
        // Two light passes (the hub runs in 64 MB at 20 % CPU): measure,
        // then write with the gain that levels it.
        let ffmpeg = |args: Vec<String>| {
            Command::new("ffmpeg")
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .output()
                .map_err(|e| (500, format!("ffmpeg: {e}")))
        };
        let refuse = |why: &[u8]| {
            eprintln!("bedussi-hub: tone {name:?} not converted: {}", String::from_utf8_lossy(why).trim());
            Err((400, "that file has no audio the hub can play".to_owned()))
        };
        let measured = ffmpeg(measure_args(upload))?;
        let levels = String::from_utf8_lossy(&measured.stderr);
        let Some(gain) = measured.status.success().then(|| gain_db(&levels)).flatten() else {
            return refuse(&measured.stderr);
        };
        let run = ffmpeg(convert_args(upload, &part, gain))?;
        let seconds = if run.status.success() { duration(&part) } else { None };
        if seconds.is_none_or(|s| s < 0.5) {
            let _ = std::fs::remove_file(&part);
            return refuse(&run.stderr);
        }
        std::fs::rename(&part, &out).map_err(|e| (500, e.to_string()))?;
        let tone = Tone { id, name: name.to_owned() };
        let mut list = lock(&self.list);
        list.push(tone.clone());
        if let Err(e) = self.save(&list) {
            list.pop();
            let _ = std::fs::remove_file(&out);
            return Err((500, e.to_string()));
        }
        eprintln!("bedussi-hub: tone {} added as {:?} ({:.0} s)", tone.id, tone.name, seconds.unwrap_or(0.0));
        Ok(tone)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<Tone, Fail> {
        let name = clean_name(name)?;
        let mut list = lock(&self.list);
        let Some(i) = list.iter().position(|t| t.id == id) else {
            return Err((404, "no such tone".into()));
        };
        let old = std::mem::replace(&mut list[i].name, name);
        if let Err(e) = self.save(&list) {
            list[i].name = old;
            return Err((500, e.to_string()));
        }
        Ok(list[i].clone())
    }

    /// Alarms that play it ring Chimes instead.
    pub fn remove(&self, id: &str) -> Result<(), Fail> {
        let mut list = lock(&self.list);
        let Some(i) = list.iter().position(|t| t.id == id) else {
            return Err((404, "no such tone".into()));
        };
        let tone = list.remove(i);
        if let Err(e) = self.save(&list) {
            list.insert(i, tone);
            return Err((500, e.to_string()));
        }
        let _ = std::fs::remove_file(self.path(id));
        eprintln!("bedussi-hub: tone {id} deleted");
        Ok(())
    }
}

/// The built-in sounds' mean level, in dB.
const TARGET_MEAN_DB: f64 = -20.0;
/// Highest peak after the gain, in dB.
const PEAK_DB: f64 = -1.0;

fn input_args(input: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-hide_banner", "-nostats", "-nostdin", "-y", "-i"].map(String::from).to_vec();
    args.push(input.to_string_lossy().into_owned());
    args.extend(["-map", "0:a:0", "-vn", "-t", &MAX_SECONDS.to_string(), "-ac", "1"].map(String::from));
    args
}

/// ffmpeg arguments that print the first [`MAX_SECONDS`]' mean and peak
/// level (volumedetect) and write nothing.
#[must_use]
pub fn measure_args(input: &Path) -> Vec<String> {
    let mut args = input_args(input);
    args.extend(["-af", "volumedetect", "-f", "null", "-"].map(String::from));
    args
}

/// The gain that brings the mean to [`TARGET_MEAN_DB`] without the peak
/// passing [`PEAK_DB`], from volumedetect's report. None without one
/// (no audio), or for silence.
#[must_use]
pub fn gain_db(report: &str) -> Option<f64> {
    let level = |key: &str| {
        report.lines().find_map(|l| {
            let v = l.split_once(key)?.1.trim().strip_suffix("dB")?.trim();
            v.parse::<f64>().ok()
        })
    };
    let (mean, peak) = (level("mean_volume:")?, level("max_volume:")?);
    if !mean.is_finite() || mean < -90.0 {
        return None;
    }
    // Tenths of a dB are plenty.
    Some(((TARGET_MEAN_DB - mean).min(PEAK_DB - peak).clamp(-30.0, 30.0) * 10.0).round() / 10.0)
}

/// ffmpeg arguments: audio only, the first [`MAX_SECONDS`], mono 44.1 kHz,
/// `gain` dB louder, as FLAC.
#[must_use]
pub fn convert_args(input: &Path, output: &Path, gain: f64) -> Vec<String> {
    let mut args = input_args(input);
    args.splice(2..2, ["-loglevel".to_owned(), "error".to_owned()]);
    args.extend(["-af".to_owned(), format!("volume={gain:.1}dB,aresample=44100"), "-c:a".to_owned(), "flac".to_owned(), "-f".to_owned(), "flac".to_owned()]);
    args.push(output.to_string_lossy().into_owned());
    args
}

/// The file's length in seconds, from ffprobe.
fn duration(path: &Path) -> Option<f64> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_ffmpeg() -> bool {
        Command::new("ffmpeg").arg("-version").output().is_ok() && Command::new("ffprobe").arg("-version").output().is_ok()
    }

    /// A WAV of `seconds` of a 440 Hz tone, made by ffmpeg.
    fn wav(dir: &Path, seconds: u32) -> Vec<u8> {
        let p = dir.join("in.wav");
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", &format!("sine=f=440:d={seconds}"), "-ac", "2", "-ar", "48000"])
            .arg(&p)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        std::fs::read(p).unwrap()
    }

    #[test]
    fn names_are_checked() {
        assert_eq!(clean_name("  Morning  ").unwrap(), "Morning");
        assert!(clean_name("   ").is_err());
        assert!(clean_name("a\nb").is_err());
        assert!(clean_name(&"x".repeat(41)).is_err());
    }

    #[test]
    fn converts_args() {
        let m = measure_args(Path::new("/c/upload.tmp")).join(" ");
        assert!(m.ends_with("-i /c/upload.tmp -map 0:a:0 -vn -t 180 -ac 1 -af volumedetect -f null -"), "{m}");
        let a = convert_args(Path::new("/c/upload.tmp"), Path::new("/c/x.part"), -3.2).join(" ");
        assert!(a.starts_with("-hide_banner -nostats -loglevel error -nostdin"), "{a}");
        assert!(a.ends_with("-t 180 -ac 1 -af volume=-3.2dB,aresample=44100 -c:a flac -f flac /c/x.part"), "{a}");
    }

    #[test]
    fn levels_to_the_built_in_tones() {
        let report = |mean: &str, max: &str| format!("[Parsed_volumedetect_0 @ 0x1] mean_volume: {mean} dB\n[Parsed_volumedetect_0 @ 0x1] max_volume: {max} dB\n");
        // Quiet: raised to the mean.
        assert_eq!(gain_db(&report("-34.8", "-25.0")), Some(14.8));
        // Raising to the mean would clip: the peak stops it.
        assert_eq!(gain_db(&report("-30.0", "-3.0")), Some(2.0));
        // Loud: lowered.
        assert_eq!(gain_db(&report("-12.0", "0.0")), Some(-8.0));
        assert_eq!(gain_db(&report("-inf", "-inf")), None);
        assert_eq!(gain_db("no audio here"), None);
    }

    #[test]
    fn adds_renames_and_removes() {
        if !has_ffmpeg() {
            return;
        }
        let dir = files::test_dir("tones");
        let t = Tones::new(&dir);
        let audio = wav(&dir, 3);
        let tone = t.add("Birds", &audio[..], audio.len() as u64).unwrap();
        assert!(tone.id.starts_with("custom-"));
        let (_, path) = t.get(&tone.id).unwrap();
        let secs = duration(&path).unwrap();
        assert!((2.5..3.5).contains(&secs), "{secs}");
        assert!(!dir.join("custom/upload.tmp").exists());
        // It survives a restart.
        assert_eq!(Tones::new(&dir).list(), vec![tone.clone()]);
        assert_eq!(t.rename(&tone.id, "Birdsong").unwrap().name, "Birdsong");
        assert_eq!(Tones::new(&dir).list()[0].name, "Birdsong");
        assert_eq!(t.rename("nope", "x").unwrap_err().0, 404);
        t.remove(&tone.id).unwrap();
        assert!(!path.exists());
        assert!(Tones::new(&dir).list().is_empty());
        assert_eq!(t.remove(&tone.id).unwrap_err().0, 404);
    }

    #[test]
    fn refuses_what_is_not_audio() {
        let dir = files::test_dir("tones-bad");
        let t = Tones::new(&dir);
        assert_eq!(t.add("x", &b""[..], 0).unwrap_err().0, 400);
        assert_eq!(t.add("x", &b""[..], MAX_UPLOAD_BYTES + 1).unwrap_err().0, 413);
        assert_eq!(t.add("", &b"abc"[..], 3).unwrap_err().0, 400);
        // Fewer bytes than promised.
        assert_eq!(t.add("x", &b"abc"[..], 10).unwrap_err().0, 400);
        if has_ffmpeg() {
            let junk = b"this is not audio at all, just text".repeat(50);
            assert_eq!(t.add("x", &junk[..], junk.len() as u64).unwrap_err().0, 400);
        }
        assert!(t.list().is_empty());
        assert!(std::fs::read_dir(dir.join("custom")).map(|d| d.count()).unwrap_or(0) == 0);
    }

    #[test]
    fn keeps_at_most_twenty() {
        let dir = files::test_dir("tones-full");
        let t = Tones::new(&dir);
        std::fs::create_dir_all(dir.join("custom")).unwrap();
        for i in 0..MAX_TONES {
            let id = format!("custom-{i}");
            std::fs::write(dir.join(format!("custom/{id}.flac")), b"x").unwrap();
            lock(&t.list).push(Tone { id, name: "x".into() });
        }
        assert_eq!(t.add("one more", &b"abc"[..], 3).unwrap_err().0, 409);
    }
}
