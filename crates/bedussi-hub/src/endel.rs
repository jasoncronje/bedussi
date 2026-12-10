//! Experimental: Endel's soundscapes on the Base speaker.
//!
//! Off unless turned on (`setEndel`). Endel's web player gets its audio from
//! an unauthenticated HLS playlist, `app.endel.io/api/pacific`, of 60 s ADTS
//! AAC files on `endelcdn.net` (see docs/ENDEL.md). This is not a public or
//! supported API: Endel can change or close it at any time, and using it
//! outside their app may be against their terms, Rainy Outside most of all:
//! it is for Endel subscribers.
//!
//! The Pod's ffmpeg has no TLS, so the hub fetches the playlist and the
//! segments with the Pod's curl. A [`Feed`] downloads up to [`AHEAD`]
//! segments to disk ahead of playback and writes them in order (ADTS frames
//! concatenate cleanly) into ffmpeg's stdin, so a Wi-Fi drop of a few
//! minutes is not heard.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;

use jiff::tz::TimeZone;

const PLAYLIST: &str = "https://app.endel.io/api/pacific";
/// Every segment URL must start with this, so the playlist cannot point
/// curl anywhere else.
const CDN: &str = "https://endelcdn.net/";
/// Without a timer the playlist runs this long (Endel's own default).
pub const FULL_DAY_MINUTES: u32 = 24 * 60;
/// Segments (60 s, about 1 MB each) downloaded ahead of the one playing.
pub const AHEAD: usize = 3;

/// An Endel soundscape, by its sound bank (`mode`).
pub struct Mode {
    pub id: &'static str,
    pub name: &'static str,
    /// SF Symbol for the app.
    pub symbol: &'static str,
    pub bank: &'static str,
}

/// Sleep is free; Rainy Outside is a premium bank in Endel's apps.
pub const MODES: &[Mode] = &[
    Mode { id: "endel-sleep", name: "Endel Sleep", symbol: "moon.stars", bank: "sleep" },
    Mode { id: "endel-rain", name: "Endel Rainy Outside", symbol: "cloud.rain", bank: "sleep_rain" },
];

#[must_use]
pub fn mode(id: &str) -> Option<&'static Mode> {
    MODES.iter().find(|m| m.id == id)
}

/// The local hour, 0 to 23. Endel shapes the sound to the time of day.
#[must_use]
pub fn local_hour(now_ms: u64, tz: &TimeZone) -> u8 {
    i64::try_from(now_ms)
        .ok()
        .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
        .map_or(0, |t| t.to_zoned(tz.clone()).hour().clamp(0, 23) as u8)
}

/// Minutes of audio to ask for: the timer rounded up plus one, so the fade
/// out ends before the audio does, or a full day.
#[must_use]
pub fn minutes_for(seconds: Option<u32>) -> u32 {
    seconds.map_or(FULL_DAY_MINUTES, |s| s.div_ceil(60) + 1)
}

#[must_use]
pub fn playlist_url(bank: &str, hour: u8, minutes: u32) -> String {
    format!("{PLAYLIST}?mode={bank}&hour={hour}&hlsjs=1&duration={minutes}")
}

/// The segment URLs in an m3u8 playlist. Refuses any that is not on
/// Endel's CDN or is not plain printable ASCII.
pub fn segments(m3u8: &str) -> Result<Vec<String>, String> {
    if !m3u8.trim_start().starts_with("#EXTM3U") {
        return Err("Endel did not send a playlist".into());
    }
    let mut urls = Vec::new();
    for line in m3u8.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let safe = line.starts_with(CDN)
            && line.chars().all(|c| c.is_ascii_graphic() && c != '"' && c != '\\');
        if !safe {
            return Err(format!("unexpected segment in Endel's playlist: {line:?}"));
        }
        urls.push(line.to_owned());
    }
    if urls.is_empty() {
        return Err("Endel's playlist is empty".into());
    }
    Ok(urls)
}

/// Common curl flags: quiet but report errors, fail on HTTP errors, retry
/// a flaky segment rather than skip it.
fn curl_base() -> Vec<String> {
    ["-sS", "--fail", "--connect-timeout", "10", "--retry", "5", "--retry-delay", "2", "--retry-all-errors"]
        .map(String::from)
        .to_vec()
}

/// How long one segment is retried before it is skipped: about what the
/// segments ahead cover.
pub const RETRY_S: u32 = 150;

/// Wait between tries at one segment.
const RETRY_DELAY: std::time::Duration = std::time::Duration::from_secs(3);

/// curl arguments for one try at downloading a segment to `out`. Retries
/// are a fresh curl each: curl's own `--retry` keeps the address it first
/// resolved, so it misses the network coming back.
#[must_use]
pub fn segment_args(url: &str, out: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["-sS", "--fail", "--connect-timeout", "10", "--max-time", "60"]
        .map(String::from)
        .to_vec();
    a.extend(["-o".to_owned(), out.to_string_lossy().into_owned(), url.to_owned()]);
    a
}

/// Downloads segments ahead into a spool folder and writes them in order
/// into a sink (ffmpeg's stdin). Stops when told, when the sink closes, or
/// at the end of the playlist; the folder is removed when it is done.
pub struct Feed {
    stop: Arc<AtomicBool>,
}

impl Feed {
    /// Starts the two threads. `spool` is created, and removed at the end.
    /// A segment is retried for `retry_s` seconds ([`RETRY_S`]).
    pub fn start<W: Write + Send + 'static>(urls: Vec<String>, spool: PathBuf, retry_s: u32, mut sink: W) -> std::io::Result<Feed> {
        std::fs::create_dir_all(&spool)?;
        let stop = Arc::new(AtomicBool::new(false));
        // Bounded: the downloader waits once AHEAD segments are ready.
        let (tx, rx) = mpsc::sync_channel::<PathBuf>(AHEAD - 1);
        let halt = stop.clone();
        let dir = spool.clone();
        thread::spawn(move || {
            for (i, url) in urls.iter().enumerate() {
                if halt.load(Ordering::Relaxed) {
                    break;
                }
                let file = dir.join(format!("{i:05}.aac"));
                let started = std::time::Instant::now();
                let ok = loop {
                    let ok = Command::new("curl")
                        .args(segment_args(url, &file))
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status()
                        .is_ok_and(|s| s.success());
                    if ok || halt.load(Ordering::Relaxed) || started.elapsed().as_secs() >= u64::from(retry_s) {
                        break ok;
                    }
                    thread::sleep(RETRY_DELAY);
                };
                if !ok {
                    let _ = std::fs::remove_file(&file);
                    if !halt.load(Ordering::Relaxed) {
                        eprintln!("bedussi-hub: Endel segment {i} could not be downloaded; skipped");
                    }
                    continue;
                }
                if tx.send(file.clone()).is_err() {
                    let _ = std::fs::remove_file(&file);
                    break;
                }
            }
        });
        let halt = stop.clone();
        thread::spawn(move || {
            for file in rx {
                let data = std::fs::read(&file);
                let _ = std::fs::remove_file(&file);
                if halt.load(Ordering::Relaxed) {
                    break;
                }
                match data {
                    Ok(d) if sink.write_all(&d).is_ok() => {}
                    // The sink closed: playback stopped or ended.
                    Ok(_) => break,
                    Err(_) => {}
                }
            }
            halt.store(true, Ordering::Relaxed);
            drop(sink);
            let _ = std::fs::remove_dir_all(&spool);
        });
        Ok(Feed { stop })
    }

    /// Stops downloading and writing. A download under way finishes first.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Fetches the playlist for `bank` and returns its segment URLs.
pub fn fetch(bank: &str, hour: u8, minutes: u32) -> Result<Vec<String>, String> {
    let mut args = curl_base();
    args.extend(["--max-time".into(), "20".into(), playlist_url(bank, hour, minutes)]);
    let out = Command::new("curl")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Endel: curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("Endel: playlist fetch failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    segments(&String::from_utf8_lossy(&out.stdout)).map_err(|e| format!("Endel: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:780\n#EXT-X-MEDIA-SEQUENCE:0\n#EXTINF:60.0,\nhttps://endelcdn.net/v3/soundscapes/sleep/abc/sleep_22_60s_0000.aac\n#EXTINF:60.0,\nhttps://endelcdn.net/v3/soundscapes/sleep/abc/sleep_22_60s_0001.aac\n#EXT-X-ENDLIST\n";

    #[test]
    fn reads_the_playlist() {
        let s = segments(LIST).unwrap();
        assert_eq!(s.len(), 2);
        assert!(s[1].ends_with("_0001.aac"));
        let a = segment_args(&s[0], Path::new("/spool/00000.aac")).join(" ");
        assert!(!a.contains("--retry"), "{a}");
        assert!(a.ends_with("-o /spool/00000.aac https://endelcdn.net/v3/soundscapes/sleep/abc/sleep_22_60s_0000.aac"), "{a}");
    }

    #[test]
    fn refuses_what_is_not_endel() {
        assert!(segments("<html>").is_err());
        assert!(segments("#EXTM3U\n#EXT-X-ENDLIST\n").is_err());
        assert!(segments("#EXTM3U\nhttps://evil.example/x.aac\n").is_err());
        assert!(segments("#EXTM3U\nhttps://endelcdn.net/x.aac\"\noutput = \"/etc/x\n").is_err());
        assert!(segments("#EXTM3U\nhttps://endelcdn.net/a b.aac\n").is_err());
    }

    #[test]
    fn asks_for_enough_audio() {
        assert_eq!(minutes_for(Some(1800)), 31);
        assert_eq!(minutes_for(Some(61)), 3);
        assert_eq!(minutes_for(None), FULL_DAY_MINUTES);
        assert_eq!(
            playlist_url("sleep", 22, 31),
            "https://app.endel.io/api/pacific?mode=sleep&hour=22&hlsjs=1&duration=31"
        );
    }

    /// Downloads ahead with curl (file:// URLs) and writes the segments in
    /// order, skipping one that fails, then removes the spool.
    #[test]
    fn feeds_segments_in_order() {
        let dir = crate::files::test_dir("endel-feed");
        let mut urls = Vec::new();
        for i in 0..5 {
            let f = dir.join(format!("src{i}"));
            std::fs::write(&f, format!("seg{i};")).unwrap();
            urls.push(format!("file://{}", f.display()));
        }
        urls.insert(2, format!("file://{}/missing", dir.display()));
        let spool = dir.join("spool");
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        struct Sink(mpsc::Sender<Vec<u8>>);
        impl Write for Sink {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.send(b.to_vec()).map_err(std::io::Error::other)?;
                Ok(b.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let _feed = Feed::start(urls, spool.clone(), 0, Sink(tx)).unwrap();
        let got: Vec<u8> = rx.iter().flatten().collect();
        assert_eq!(String::from_utf8(got).unwrap(), "seg0;seg1;seg2;seg3;seg4;");
        // The writer removes the spool after dropping the sink.
        for _ in 0..50 {
            if !spool.exists() {
                break;
            }
            thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(!spool.exists());
    }

    #[test]
    fn the_hour_is_local() {
        // 2026-12-10 02:20 UTC.
        let ms = 1_796_869_200_000;
        assert_eq!(local_hour(ms, &TimeZone::UTC), 2);
        let ny = jiff::tz::db().get("America/New_York").unwrap();
        assert_eq!(local_hour(ms, &ny), 21);
    }
}
