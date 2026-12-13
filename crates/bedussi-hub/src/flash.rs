//! How worn the hub's eMMC is, from what the chip reports in /sys.
//!
//! eMMC 5.0+ chips keep two wear gauges (`life_time`: type A and type B
//! blocks, in 10% steps, 0x0B = past rated life) and a spare-block gauge
//! (`pre_eol_info`: 1 normal, 2 warning at 80% used, 3 urgent at 90%). Which
//! gauge covers the main storage varies by maker (on Kingston it is type B),
//! so the worse of the two counts. Eight Sleep's Hub 3/4 "mass bricking" of
//! late 2026 made this worth showing; see docs/notes/storage.md.

use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Flash {
    /// Block device, e.g. `mmcblk0`.
    pub device: String,
    /// The chip's product name, e.g. `PJ3032`.
    pub name: Option<String>,
    /// From the JEDEC manufacturer id, when it is a known one.
    pub maker: Option<String>,
    /// Month of manufacture, `YYYY-MM`.
    pub made: Option<String>,
    pub size_bytes: u64,
    /// Type A gauge: 1..=10 means up to that many tenths of rated life used,
    /// 11 past it. None when the chip doesn't report it.
    pub life_a: Option<u8>,
    pub life_b: Option<u8>,
    /// Spare blocks: 1 normal, 2 warning, 3 urgent.
    pub pre_eol: Option<u8>,
    /// The worse of the two wear gauges, 1..=11.
    pub wear_step: Option<u8>,
    /// `good`, `aging` (over 80% of rated life or spare blocks at warning)
    /// or `worn` (past rated life or spare blocks urgent).
    pub level: &'static str,
    /// Bytes written since the hub booted, and the daily rate that gives.
    pub written_bytes: u64,
    pub uptime_secs: u64,
    pub writes_per_day: Option<u64>,
}

/// Reads the first eMMC that reports wear, under `root` (`/` on the hub).
/// None on a machine without one (an SD card has no wear gauges).
pub fn read(root: &Path) -> Option<Flash> {
    let block = root.join("sys/block");
    let mut names: Vec<String> = std::fs::read_dir(&block)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("mmcblk") && n[6..].chars().all(|c| c.is_ascii_digit()))
        .collect();
    names.sort();
    let uptime = std::fs::read_to_string(root.join("proc/uptime")).ok().and_then(|s| parse_uptime(&s)).unwrap_or(0);
    names.into_iter().find_map(|n| read_one(&block.join(&n), &n, uptime))
}

fn read_one(dir: &Path, device: &str, uptime_secs: u64) -> Option<Flash> {
    let get = |f: &str| std::fs::read_to_string(dir.join(f)).ok().map(|s| s.trim().to_owned());
    let (life_a, life_b) = parse_life(&get("device/life_time")?);
    let pre_eol = get("device/pre_eol_info").and_then(|s| parse_hex(&s)).filter(|v| (1..=3).contains(v));
    let wear_step = life_a.max(life_b);
    let size_bytes = get("size").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0) * 512;
    let written_bytes = get("stat").and_then(|s| parse_written(&s)).unwrap_or(0);
    // Under an hour of uptime says little about a daily rate.
    let writes_per_day = (uptime_secs >= 3600).then(|| written_bytes.saturating_mul(86_400) / uptime_secs);
    Some(Flash {
        device: device.to_owned(),
        name: get("device/name").filter(|s| !s.is_empty()),
        maker: get("device/manfid").and_then(|s| parse_hex(&s)).and_then(maker),
        made: get("device/date").and_then(|s| parse_date(&s)),
        size_bytes,
        life_a,
        life_b,
        pre_eol,
        wear_step,
        level: level(wear_step, pre_eol),
        written_bytes,
        uptime_secs,
        writes_per_day,
    })
}

fn level(wear_step: Option<u8>, pre_eol: Option<u8>) -> &'static str {
    match (wear_step.unwrap_or(0), pre_eol.unwrap_or(1)) {
        (s, e) if s >= 11 || e >= 3 => "worn",
        (s, e) if s >= 9 || e == 2 => "aging",
        _ => "good",
    }
}

/// `0x01 0x0b` → (Some(1), Some(11)). 0 means "not reported".
fn parse_life(s: &str) -> (Option<u8>, Option<u8>) {
    let mut it = s.split_whitespace().map(|p| parse_hex(p).filter(|v| (1..=11).contains(v)));
    (it.next().flatten(), it.next().flatten())
}

fn parse_hex(s: &str) -> Option<u8> {
    u8::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok().or_else(|| {
        // manfid is six hex digits (`0x000070`); only the last byte matters.
        u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok().and_then(|v| u8::try_from(v).ok())
    })
}

/// Field 7 of /sys/block/X/stat is sectors written (512 bytes each).
fn parse_written(s: &str) -> Option<u64> {
    s.split_whitespace().nth(6)?.parse::<u64>().ok().map(|n| n * 512)
}

fn parse_uptime(s: &str) -> Option<u64> {
    s.split_whitespace().next()?.parse::<f64>().ok().map(|f| f as u64)
}

/// `03/2024` → `2024-03`.
fn parse_date(s: &str) -> Option<String> {
    let (m, y) = s.split_once('/')?;
    let m: u8 = m.parse().ok()?;
    let y: u16 = y.parse().ok()?;
    (1..=12).contains(&m).then(|| format!("{y}-{m:02}"))
}

fn maker(id: u8) -> Option<String> {
    let name = match id {
        0x11 => "Kioxia",
        0x13 | 0xfe => "Micron",
        0x15 => "Samsung",
        0x45 => "SanDisk",
        0x70 => "Kingston",
        0x88 => "Foresee",
        0x90 => "SK hynix",
        0x9b => "YMTC",
        _ => return None,
    };
    Some(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(root: &Path, dev: &str, files: &[(&str, &str)]) {
        for (f, v) in files {
            let p = root.join("sys/block").join(dev).join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, v).unwrap();
        }
    }

    #[test]
    fn reads_the_hub_as_seen_on_2026_12_13() {
        let root = std::env::temp_dir().join(format!("bedussi-flash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        // An SD card first in name order would have no wear gauges; skip it.
        fake(&root, "mmcblk1", &[("size", "100\n"), ("device/name", "SD\n")]);
        fake(&root, "mmcblk0", &[
            ("size", "20348928\n"),
            ("stat", " 5888 611 819297 5939 109872 61239 1530152 143874 0 278640 180790 0 0 0 0 53316 30977\n"),
            ("device/name", "PJ3032\n"),
            ("device/manfid", "0x000070\n"),
            ("device/date", "03/2024\n"),
            ("device/life_time", "0x01 0x0b\n"),
            ("device/pre_eol_info", "0x01\n"),
        ]);
        fake(&root, "mmcblk0boot0", &[("device/life_time", "0x01 0x01\n")]);
        std::fs::create_dir_all(root.join("proc")).unwrap();
        std::fs::write(root.join("proc/uptime"), "190987.69 603047.43\n").unwrap();

        let f = read(&root).unwrap();
        assert_eq!(f.device, "mmcblk0");
        assert_eq!(f.maker.as_deref(), Some("Kingston"));
        assert_eq!(f.made.as_deref(), Some("2024-03"));
        assert_eq!((f.life_a, f.life_b, f.pre_eol, f.wear_step), (Some(1), Some(11), Some(1), Some(11)));
        assert_eq!(f.level, "worn");
        assert_eq!(f.size_bytes, 20_348_928 * 512);
        assert_eq!(f.written_bytes, 1_530_152 * 512);
        // About 354 MB a day.
        assert_eq!(f.writes_per_day.unwrap() / 1_000_000, 354);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn levels() {
        assert_eq!(level(Some(1), Some(1)), "good");
        assert_eq!(level(Some(9), Some(1)), "aging");
        assert_eq!(level(Some(2), Some(2)), "aging");
        assert_eq!(level(Some(3), Some(3)), "worn");
        assert_eq!(level(None, None), "good");
        assert_eq!(parse_life("0x00 0x00"), (None, None));
    }

    #[test]
    fn no_emmc_is_none() {
        assert_eq!(read(Path::new("/nonexistent-bedussi")), None);
    }
}
