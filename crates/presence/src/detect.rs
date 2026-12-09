//! One bucket plus a baseline to in, out or unknown.

use serde::{Deserialize, Serialize};

use crate::bucket::Bucket;
use crate::calibrate::Baseline;
use crate::{Config, Side};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    In,
    Out,
    Unknown,
}

/// Why a reading is what it is, for logs and the replay tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// Loaded and a pulse: in.
    Both,
    /// Neither: out.
    Neither,
    /// Load without a pulse (a laptop, laundry): out.
    CapOnly,
    /// A pulse without load (the partner's heartbeat leaking across): out.
    PiezoOnly,
    NoBaseline,
    NoCap,
    NoPiezo,
}

/// One side's presence over one window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub side: Side,
    /// Window start, Unix ms.
    pub at: i64,
    pub state: State,
    pub why: Why,
    /// Summed z-score of the three capacitance channels, when there is a
    /// baseline and readings.
    pub cap_z: Option<f64>,
    /// Range of per-second piezo means, when enough seconds came in.
    pub piezo_range: Option<f64>,
}

impl Reading {
    /// The value SESSIONS.md's engine takes: `None` is unknown, which it
    /// must not be fed (a gap, not an exit).
    pub fn in_bed(&self) -> Option<bool> {
        match self.state {
            State::In => Some(true),
            State::Out => Some(false),
            State::Unknown => None,
        }
    }
}

/// Summed z-score of a bucket's capacitance means against a baseline.
pub fn cap_z(b: &Bucket, base: &Baseline) -> Option<f64> {
    let mean = b.cap_mean()?;
    Some((0..3).map(|i| (mean[i] - base.channels[i].mean) / base.channels[i].std).sum())
}

pub fn classify(b: &Bucket, base: Option<&Baseline>, cfg: &Config) -> Reading {
    let piezo_range = (b.piezo_n >= cfg.piezo_min_seconds).then(|| b.piezo_range()).flatten();
    let cap_ok = b.cap_n >= cfg.cap_min_readings;
    let z = base.filter(|_| cap_ok).and_then(|base| cap_z(b, base));
    let (state, why) = match (base, cap_ok, piezo_range, z) {
        (None, ..) => (State::Unknown, Why::NoBaseline),
        (_, false, ..) => (State::Unknown, Why::NoCap),
        (_, _, None, _) => (State::Unknown, Why::NoPiezo),
        (_, _, Some(r), Some(z)) => {
            let loaded = z > cfg.cap_z_threshold;
            let pulse = r >= cfg.piezo_range_threshold;
            match (loaded, pulse) {
                (true, true) => (State::In, Why::Both),
                (true, false) => (State::Out, Why::CapOnly),
                (false, true) => (State::Out, Why::PiezoOnly),
                (false, false) => (State::Out, Why::Neither),
            }
        }
        (_, _, Some(_), None) => (State::Unknown, Why::NoCap),
    };
    Reading { side: b.side, at: b.start, state, why, cap_z: z, piezo_range }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibrate::Channel;

    fn base() -> Baseline {
        Baseline {
            side: Side::Left,
            channels: [Channel { mean: 1000.0, std: 5.0 }; 3],
            taken_at: 0,
            bed_temp: None,
            manual: false,
        }
    }

    fn bucket(cap: f64, piezo: (f64, f64)) -> Bucket {
        let mut b = Bucket::new(Side::Left, 0, false);
        for _ in 0..5 {
            b.add_cap([cap; 3]);
        }
        for i in 0..10 {
            b.add_piezo(if i % 2 == 0 { piezo.0 } else { piezo.1 });
        }
        b
    }

    #[test]
    fn needs_both_signals() {
        let cfg = Config::default();
        let base = base();
        // 3 channels × (1100 − 1000) / 5 = 60 > 50.
        let loaded = 1100.0;
        let pulse = (0.0, 20_000.0);
        let flat = (0.0, 100.0);
        let r = |cap, p| classify(&bucket(cap, p), Some(&base), &cfg);
        assert_eq!((r(loaded, pulse).state, r(loaded, pulse).why), (State::In, Why::Both));
        assert_eq!(r(loaded, flat).why, Why::CapOnly);
        assert_eq!(r(1000.0, pulse).why, Why::PiezoOnly);
        assert_eq!(r(1000.0, flat).state, State::Out);
        assert_eq!(r(loaded, pulse).cap_z, Some(60.0));
    }

    #[test]
    fn unknown_without_baseline_or_data() {
        let cfg = Config::default();
        let b = bucket(1100.0, (0.0, 20_000.0));
        assert_eq!(classify(&b, None, &cfg).why, Why::NoBaseline);
        let mut thin = Bucket::new(Side::Left, 0, false);
        thin.add_cap([1100.0; 3]);
        thin.add_cap([1100.0; 3]);
        thin.add_cap([1100.0; 3]);
        thin.add_piezo(0.0);
        let r = classify(&thin, Some(&base()), &cfg);
        assert_eq!((r.state, r.why, r.in_bed()), (State::Unknown, Why::NoPiezo, None));
    }
}
