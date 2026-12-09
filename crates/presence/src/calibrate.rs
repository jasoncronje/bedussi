//! Empty-bed baselines: finding them, and deciding whether to keep them.
//!
//! A person always shows a pulse on the piezo, so a window where the piezo is
//! flat is an empty side, even if a laptop is lying on it. The hub runs
//! [`find_quiet`] over the last day's buckets once a day; the replay tool
//! runs it over a whole recording.

use serde::{Deserialize, Serialize};

use crate::bucket::Bucket;
use crate::{Config, Side};

/// One capacitance channel's empty-bed level.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub mean: f64,
    /// Never below [`Config::min_std`].
    pub std: f64,
}

/// A side's empty-bed capacitance, channels in `out`, `cen`, `in` order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Baseline {
    pub side: Side,
    pub channels: [Channel; 3],
    /// End of the window it came from, Unix ms.
    pub taken_at: i64,
    /// Mean bed temperature over the window, if reported. Kept so baselines
    /// can be banded by temperature if the empty-bed sweep shows drift.
    pub bed_temp: Option<f64>,
    /// From the app's "Bed is empty, calibrate now" button.
    pub manual: bool,
}

/// A quiet window [`find_quiet`] chose.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub baseline: Baseline,
    /// Window start and end, Unix ms.
    pub start: i64,
    pub end: i64,
    /// Largest piezo range in the window. Lower is quieter.
    pub max_piezo_range: f64,
    pub preferred: bool,
}

/// Pools a run of buckets into a baseline. `None` if no capacitance came in.
/// Does not check that the bed was empty: callers do.
pub fn baseline_from(buckets: &[Bucket], cfg: &Config, manual: bool) -> Option<Baseline> {
    let first = buckets.first()?;
    let n: u32 = buckets.iter().map(|b| b.cap_n).sum();
    if n == 0 {
        return None;
    }
    let n = f64::from(n);
    let mut channels = [Channel { mean: 0.0, std: 0.0 }; 3];
    for (i, c) in channels.iter_mut().enumerate() {
        let sum: f64 = buckets.iter().map(|b| b.cap_sum[i]).sum();
        let sumsq: f64 = buckets.iter().map(|b| b.cap_sumsq[i]).sum();
        let mean = sum / n;
        let var = (sumsq / n - mean * mean).max(0.0);
        *c = Channel { mean, std: var.sqrt().max(cfg.min_std) };
    }
    let (tn, ts) = buckets.iter().fold((0u32, 0.0), |(n, s), b| (n + b.temp_n, s + b.temp_sum));
    let last = buckets.last().expect("non-empty");
    Some(Baseline {
        side: first.side,
        channels,
        taken_at: last.start + cfg.window_ms(),
        bed_temp: (tn > 0).then(|| ts / f64::from(tn)),
        manual,
    })
}

/// A bucket that could be part of an empty-bed window.
fn quiet(b: &Bucket, cfg: &Config) -> bool {
    !b.priming
        && b.cap_n > 0
        && b.piezo_n >= cfg.piezo_min_seconds
        && b.piezo_range().is_some_and(|r| r < cfg.calib_quiet_range)
}

/// The quietest empty-bed window in one side's buckets (sorted by start).
///
/// A window is `calib_minutes` long, at least 80% covered by buckets, with
/// every bucket quiet (no priming, piezo range under `calib_quiet_range`) and
/// every capacitance channel steady (std at most `calib_max_rel_std` of its
/// raw mean, before the `min_std` floor). Windows whose start `prefer`
/// accepts (daytime, say) beat all others; among equals the lowest peak piezo
/// range wins, then the latest.
pub fn find_quiet(buckets: &[Bucket], cfg: &Config, prefer: impl Fn(i64) -> bool) -> Option<Candidate> {
    let want = cfg.calib_buckets();
    let need = (want * 4).div_ceil(5);
    let span = i64::try_from(want).unwrap_or(i64::MAX).saturating_mul(cfg.window_ms());
    let mut best: Option<Candidate> = None;
    let mut j = 0;
    for i in 0..buckets.len() {
        let start = buckets[i].start;
        j = j.max(i);
        while j < buckets.len() && buckets[j].start < start + span {
            j += 1;
        }
        let win = &buckets[i..j];
        if win.len() < need || !win.iter().all(|b| quiet(b, cfg)) {
            continue;
        }
        let Some(base) = baseline_from(win, cfg, false) else { continue };
        if !steady(win, &base, cfg) {
            continue;
        }
        let peak = win.iter().filter_map(Bucket::piezo_range).fold(0.0, f64::max);
        let cand = Candidate { preferred: prefer(start), baseline: base, start, end: start + span, max_piezo_range: peak };
        let better = match &best {
            None => true,
            Some(b) => (cand.preferred, -cand.max_piezo_range) >= (b.preferred, -b.max_piezo_range),
        };
        if better {
            best = Some(cand);
        }
    }
    best
}

/// Each channel's raw std (before the floor) is within `calib_max_rel_std`
/// of its mean.
fn steady(win: &[Bucket], base: &Baseline, cfg: &Config) -> bool {
    let n: f64 = win.iter().map(|b| f64::from(b.cap_n)).sum();
    (0..3).all(|i| {
        let sumsq: f64 = win.iter().map(|b| b.cap_sumsq[i]).sum();
        let mean = base.channels[i].mean;
        let std = (sumsq / n - mean * mean).max(0.0).sqrt();
        mean == 0.0 || std <= cfg.calib_max_rel_std * mean.abs()
    })
}

/// Why an automatic baseline was turned down.
#[derive(Debug, Clone, PartialEq)]
pub struct Rejected {
    /// 0 `out`, 1 `cen`, 2 `in`.
    pub channel: usize,
    /// How far its mean moved, in the old baseline's std.
    pub moved_std: f64,
}

/// The sanity guard: a new automatic baseline replaces `old` only if every
/// channel's mean moved by less than `guard_std` of the old std. A manual
/// baseline, or the first one, is always accepted.
pub fn accept(old: Option<&Baseline>, new: &Baseline, cfg: &Config) -> Result<(), Rejected> {
    let Some(old) = old else { return Ok(()) };
    if new.manual {
        return Ok(());
    }
    for i in 0..3 {
        let moved_std = (new.channels[i].mean - old.channels[i].mean).abs() / old.channels[i].std;
        if moved_std >= cfg.guard_std {
            return Err(Rejected { channel: i, moved_std });
        }
    }
    Ok(())
}

/// Older than `stale_days`. A stale baseline is still used; the app and HA
/// show a warning.
pub fn is_stale(b: &Baseline, now_ms: i64, cfg: &Config) -> bool {
    now_ms - b.taken_at > i64::from(cfg.stale_days) * 86_400_000
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One bucket per 10 s from `from` to `to` (seconds), capacitance `cap`
    /// on every channel with a little noise, piezo range `piezo`.
    fn run(from: i64, to: i64, cap: f64, piezo: f64) -> Vec<Bucket> {
        (from / 10..to / 10)
            .map(|k| {
                let mut b = Bucket::new(Side::Left, k * 10_000, false);
                for d in [-2.0, 0.0, 2.0] {
                    b.add_cap([cap + d; 3]);
                }
                for i in 0..10 {
                    b.add_piezo(if i == 0 { piezo } else { 0.0 });
                }
                b
            })
            .collect()
    }

    #[test]
    fn finds_the_quiet_stretch() {
        let cfg = Config::default();
        let mut b = run(0, 600, 1500.0, 50_000.0); // someone in bed
        b.extend(run(600, 1200, 1000.0, 3_000.0)); // empty, a bit noisy
        b.extend(run(1200, 1600, 1000.0, 500.0)); // empty, quietest
        let c = find_quiet(&b, &cfg, |_| false).unwrap();
        assert_eq!(c.max_piezo_range, 500.0);
        assert!(c.start >= 1_200_000);
        assert!((c.baseline.channels[0].mean - 1000.0).abs() < 1e-9);
        assert_eq!(c.baseline.channels[0].std, cfg.min_std);
    }

    #[test]
    fn prefers_preferred_windows() {
        let cfg = Config::default();
        let mut b = run(0, 400, 1000.0, 3_000.0);
        b.extend(run(400, 800, 1000.0, 500.0));
        let c = find_quiet(&b, &cfg, |t| t < 100_000).unwrap();
        assert!(c.preferred);
        assert_eq!(c.max_piezo_range, 3_000.0);
    }

    #[test]
    fn nothing_when_never_empty_or_priming() {
        let cfg = Config::default();
        assert!(find_quiet(&run(0, 3600, 1500.0, 50_000.0), &cfg, |_| true).is_none());
        let mut p = run(0, 600, 1000.0, 0.0);
        for b in &mut p {
            b.priming = true;
        }
        assert!(find_quiet(&p, &cfg, |_| true).is_none());
        // Too short.
        assert!(find_quiet(&run(0, 200, 1000.0, 0.0), &cfg, |_| true).is_none());
    }

    #[test]
    fn guard_and_staleness() {
        let cfg = Config::default();
        let old = baseline_from(&run(0, 300, 1000.0, 0.0), &cfg, false).unwrap();
        let near = baseline_from(&run(0, 300, 1020.0, 0.0), &cfg, false).unwrap();
        let far = baseline_from(&run(0, 300, 1100.0, 0.0), &cfg, false).unwrap();
        assert!(accept(Some(&old), &near, &cfg).is_ok());
        assert_eq!(accept(Some(&old), &far, &cfg).unwrap_err().channel, 0);
        let manual = Baseline { manual: true, ..far.clone() };
        assert!(accept(Some(&old), &manual, &cfg).is_ok());
        assert!(accept(None, &far, &cfg).is_ok());
        assert!(!is_stale(&old, old.taken_at + 6 * 86_400_000, &cfg));
        assert!(is_stale(&old, old.taken_at + 8 * 86_400_000, &cfg));
    }
}
