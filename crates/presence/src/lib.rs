//! Bed presence: is someone on this side of the bed?
//!
//! The rules are in `docs/PRESENCE.md`; the approach comes from free-sleep
//! (MIT, `biometrics/sleep_detection`). In short, per side and every 10 s:
//!
//! - **Capacitance** is loaded when the sum of the three channels' z-scores
//!   against an empty-bed baseline is above a threshold.
//! - **Piezo** shows a pulse or movement when the range of its per-second
//!   means over the window is above a threshold.
//! - The side is **in** only when both hold. No baseline or missing data is
//!   **unknown**, never out.
//!
//! The pipeline is split so the hub, the nightly re-run and the replay tool
//! share it:
//!
//! 1. [`input::samples`] turns raw-sensor records into [`input::Sample`]s.
//! 2. [`bucket::Bucketer`] folds samples into one [`bucket::Bucket`] per side
//!    per window.
//! 3. [`detect::classify`] turns a bucket plus a baseline into a
//!    [`detect::Reading`].
//! 4. [`calibrate`] finds empty-bed windows in a run of buckets and decides
//!    whether a new baseline replaces the old one.
//!
//! Every threshold is in [`Config`]. The defaults are free-sleep's numbers,
//! unvalidated on Bedussi's bed (see "Before building" in PRESENCE.md).

use serde::{Deserialize, Serialize};

pub mod bucket;
pub mod calibrate;
pub mod detect;
pub mod input;

/// A side of the bed, as the hub's sensors see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Left, Side::Right];

    pub fn index(self) -> usize {
        match self {
            Side::Left => 0,
            Side::Right => 1,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// Every tunable number. Defaults are free-sleep's, labelled where they come
/// from. Change them here (or in the hub's config file), not in code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Length of one reading, seconds. PRESENCE.md: 10 s.
    pub window_secs: u32,
    /// Capacitance is loaded when the summed z-score of `out`, `cen` and `in`
    /// is above this. free-sleep `detect_presence_cap`: 50.
    pub cap_z_threshold: f64,
    /// Piezo shows a pulse when the range (max − min) of its per-second means
    /// over the window is at least this. free-sleep `detect_presence_piezo`:
    /// 10,000. Its vitals code uses 200,000 over raw samples, so check the
    /// scale on our data first.
    pub piezo_range_threshold: f64,
    /// Fewest per-second piezo means a window needs to say anything; fewer
    /// makes the reading unknown.
    pub piezo_min_seconds: u32,
    /// Fewest capacitance readings a window needs; fewer makes it unknown.
    pub cap_min_readings: u32,
    /// Length of an empty-bed calibration window, minutes. PRESENCE.md: 5.
    pub calib_minutes: u32,
    /// Piezo range at or above this anywhere in a candidate window rules the
    /// window out. free-sleep `identify_baseline_period`: 10,000.
    pub calib_quiet_range: f64,
    /// Each capacitance channel's std must be at most this fraction of its
    /// mean over the window. free-sleep: 0.05.
    pub calib_max_rel_std: f64,
    /// Floor for a channel's std, so a dead-still channel can't make every
    /// later reading look loaded. free-sleep legacy `capSense`: 5.0.
    pub min_std: f64,
    /// An automatic baseline replaces the old one only if every channel's
    /// mean moved by less than this many of the old std. The empty-bed sweep
    /// (PRESENCE.md, 2026-12-09) moved one channel 5.5 std with nobody on
    /// the bed, so 5 would reject good baselines: 8.
    pub guard_std: f64,
    /// A baseline older than this is stale (still used, with a warning).
    /// PRESENCE.md: 7.
    pub stale_days: u32,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            window_secs: 10,
            cap_z_threshold: 50.0,
            piezo_range_threshold: 10_000.0,
            piezo_min_seconds: 5,
            cap_min_readings: 3,
            calib_minutes: 5,
            calib_quiet_range: 10_000.0,
            calib_max_rel_std: 0.05,
            min_std: 5.0,
            guard_std: 8.0,
            stale_days: 7,
        }
    }
}

impl Config {
    pub fn window_ms(&self) -> i64 {
        i64::from(self.window_secs.max(1)) * 1000
    }

    /// Buckets in one calibration window.
    pub fn calib_buckets(&self) -> usize {
        ((u64::from(self.calib_minutes) * 60).div_ceil(u64::from(self.window_secs.max(1)))).max(1) as usize
    }
}
