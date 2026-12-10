//! Experimental: Endel's soundscapes on the Base speaker.
//!
//! Off unless turned on (`setEndel`). Endel's web player gets its audio from
//! an unauthenticated HLS playlist, `app.endel.io/api/pacific`, of 60 s ADTS
//! AAC files on `endelcdn.net` (see docs/ENDEL.md). This is not a public or
//! supported API: Endel can change or close it at any time, and using it
//! outside their app may be against their terms, Rainy Outside most of all:
//! it is for Endel subscribers.
//!
//! The Pod's ffmpeg has no TLS, so the hub fetches the playlist with the
//! Pod's curl, and a second curl streams the segments one after another
//! (ADTS frames concatenate cleanly) into ffmpeg's stdin.

use std::path::Path;
use std::process::{Command, Stdio};

use jiff::tz::TimeZone;

const PLAYLIST: &str = "https://app.endel.io/api/pacific";
/// Every segment URL must start with this, so the playlist cannot point
/// curl anywhere else.
const CDN: &str = "https://endelcdn.net/";
/// Without a timer the playlist runs this long (Endel's own default).
pub const FULL_DAY_MINUTES: u32 = 24 * 60;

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
/// Endel's CDN or would not be safe inside a quoted curl config line.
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

/// A curl config that fetches `urls` in order to stdout.
#[must_use]
pub fn curl_config(urls: &[String]) -> String {
    let mut out = String::with_capacity(urls.len() * 110);
    for u in urls {
        out.push_str("url = \"");
        out.push_str(u);
        out.push_str("\"\n");
    }
    out
}

/// Common curl flags: quiet but report errors, fail on HTTP errors, retry
/// a flaky segment rather than skip it.
fn curl_base() -> Vec<String> {
    ["-sS", "--fail", "--connect-timeout", "10", "--retry", "5", "--retry-delay", "2", "--retry-all-errors"]
        .map(String::from)
        .to_vec()
}

/// curl arguments that stream the segments listed in `config`.
#[must_use]
pub fn stream_args(config: &Path) -> Vec<String> {
    let mut a = curl_base();
    a.extend(["--speed-limit".into(), "1000".into(), "--speed-time".into(), "30".into()]);
    a.push("-K".into());
    a.push(config.to_string_lossy().into_owned());
    a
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
        let c = curl_config(&s);
        assert!(c.starts_with("url = \"https://endelcdn.net/v3/"), "{c}");
        assert_eq!(c.lines().count(), 2);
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

    #[test]
    fn the_hour_is_local() {
        // 2026-12-10 02:20 UTC.
        let ms = 1_796_869_200_000;
        assert_eq!(local_hour(ms, &TimeZone::UTC), 2);
        let ny = jiff::tz::db().get("America/New_York").unwrap();
        assert_eq!(local_hour(ms, &ny), 21);
    }
}
