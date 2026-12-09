//! Folding samples into one summary per side per window.
//!
//! A bucket keeps sums, not samples, so a day of them (8,640 per side at
//! 10 s) is small enough for the hub to hold for calibration.

use serde::{Deserialize, Serialize};

use crate::input::Sample;
use crate::{Config, Side};

/// One side's sensors over one window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bucket {
    pub side: Side,
    /// Window start, Unix ms, a multiple of the window length.
    pub start: i64,
    pub cap_n: u32,
    pub cap_sum: [f64; 3],
    pub cap_sumsq: [f64; 3],
    /// Per-second piezo means seen, and their extremes.
    pub piezo_n: u32,
    pub piezo_min: f64,
    pub piezo_max: f64,
    pub temp_n: u32,
    pub temp_sum: f64,
    /// The bed was priming at some point in this window.
    pub priming: bool,
}

impl Bucket {
    pub fn new(side: Side, start: i64, priming: bool) -> Self {
        Bucket {
            side,
            start,
            cap_n: 0,
            cap_sum: [0.0; 3],
            cap_sumsq: [0.0; 3],
            piezo_n: 0,
            piezo_min: f64::INFINITY,
            piezo_max: f64::NEG_INFINITY,
            temp_n: 0,
            temp_sum: 0.0,
            priming,
        }
    }

    pub fn add_cap(&mut self, ch: [f64; 3]) {
        self.cap_n += 1;
        for (i, v) in ch.into_iter().enumerate() {
            self.cap_sum[i] += v;
            self.cap_sumsq[i] += v * v;
        }
    }

    pub fn add_piezo(&mut self, mean: f64) {
        self.piezo_n += 1;
        self.piezo_min = self.piezo_min.min(mean);
        self.piezo_max = self.piezo_max.max(mean);
    }

    /// Mean of each capacitance channel, if any readings came in.
    pub fn cap_mean(&self) -> Option<[f64; 3]> {
        (self.cap_n > 0).then(|| self.cap_sum.map(|s| s / f64::from(self.cap_n)))
    }

    /// Range of the per-second piezo means, if any came in.
    pub fn piezo_range(&self) -> Option<f64> {
        (self.piezo_n > 0).then_some(self.piezo_max - self.piezo_min)
    }

    pub fn bed_temp(&self) -> Option<f64> {
        (self.temp_n > 0).then(|| self.temp_sum / f64::from(self.temp_n))
    }
}

/// Streams samples into buckets. Samples must come roughly in time order: a
/// sample older than its side's open bucket, or for a window already closed,
/// is dropped (so a late sample can't reopen a window as a second, partial
/// bucket).
#[derive(Debug, Clone)]
pub struct Bucketer {
    window_ms: i64,
    open: [Option<Bucket>; 2],
    /// Start of the last window closed per side.
    closed: [i64; 2],
    priming: bool,
}

impl Bucketer {
    pub fn new(cfg: &Config) -> Self {
        Bucketer { window_ms: cfg.window_ms(), open: [None, None], closed: [i64::MIN; 2], priming: false }
    }

    fn close(closed: &mut i64, b: Bucket, done: &mut Vec<Bucket>) {
        *closed = b.start;
        done.push(b);
    }

    /// Adds one sample. Buckets that are complete are appended to `done`.
    pub fn push(&mut self, s: Sample, done: &mut Vec<Bucket>) {
        if let Sample::Priming { on, .. } = s {
            self.priming = on;
            if on {
                for b in self.open.iter_mut().flatten() {
                    b.priming = true;
                }
            }
            return;
        }
        let (side, at) = match s {
            Sample::Cap { side, at, .. } | Sample::Piezo { side, at, .. } | Sample::BedTemp { side, at, .. } => (side, at),
            Sample::Priming { .. } => unreachable!(),
        };
        let start = at.div_euclid(self.window_ms) * self.window_ms;
        let closed = &mut self.closed[side.index()];
        if start <= *closed {
            return;
        }
        let slot = &mut self.open[side.index()];
        match slot {
            Some(b) if start < b.start => return,
            Some(b) if start > b.start => {
                Self::close(closed, slot.take().expect("open bucket"), done);
            }
            _ => {}
        }
        let b = slot.get_or_insert_with(|| Bucket::new(side, start, self.priming));
        match s {
            Sample::Cap { ch, .. } => b.add_cap(ch),
            Sample::Piezo { mean, .. } => b.add_piezo(mean),
            Sample::BedTemp { value, .. } => {
                b.temp_n += 1;
                b.temp_sum += value;
            }
            Sample::Priming { .. } => {}
        }
    }

    /// Closes the open buckets whose window ended at or before `now` (Unix ms).
    /// The hub calls this on a timer so a reading appears even when a side
    /// goes quiet.
    pub fn tick(&mut self, now: i64, done: &mut Vec<Bucket>) {
        for (slot, closed) in self.open.iter_mut().zip(&mut self.closed) {
            if slot.as_ref().is_some_and(|b| b.start + self.window_ms <= now) {
                Self::close(closed, slot.take().expect("open bucket"), done);
            }
        }
    }

    /// Closes everything, for the end of a replay.
    pub fn flush(&mut self, done: &mut Vec<Bucket>) {
        for (slot, closed) in self.open.iter_mut().zip(&mut self.closed) {
            if let Some(b) = slot.take() {
                Self::close(closed, b, done);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_by_window_and_side() {
        let cfg = Config::default();
        let mut b = Bucketer::new(&cfg);
        let mut done = Vec::new();
        b.push(Sample::Cap { at: 1_000, side: Side::Left, ch: [1.0, 2.0, 3.0] }, &mut done);
        b.push(Sample::Cap { at: 9_999, side: Side::Left, ch: [3.0, 2.0, 1.0] }, &mut done);
        b.push(Sample::Piezo { at: 2_000, side: Side::Right, mean: 5.0 }, &mut done);
        b.push(Sample::Priming { at: 3_000, on: true }, &mut done);
        assert!(done.is_empty());
        b.push(Sample::Cap { at: 10_000, side: Side::Left, ch: [0.0; 3] }, &mut done);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].cap_mean(), Some([2.0, 2.0, 2.0]));
        assert!(done[0].priming);
        // Late sample for a closed window is dropped.
        b.push(Sample::Cap { at: 5_000, side: Side::Left, ch: [9.0; 3] }, &mut done);
        b.tick(20_000, &mut done);
        assert_eq!(done.len(), 3);
        assert_eq!((done[1].side, done[1].cap_n), (Side::Left, 1));
        assert_eq!((done[2].side, done[2].piezo_range()), (Side::Right, Some(0.0)));
        // A late sample for a window closed by the tick doesn't reopen it.
        b.push(Sample::Piezo { at: 9_000, side: Side::Right, mean: 1.0 }, &mut done);
        b.tick(30_000, &mut done);
        assert_eq!(done.len(), 3);
    }
}
