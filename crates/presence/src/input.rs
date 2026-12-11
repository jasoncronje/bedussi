//! Raw-sensor records to the few numbers presence needs.

use raw_sensor::{Record, RecordKind};

use crate::Side;

/// One input to presence. Times are Unix milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sample {
    /// A `capSense` reading: `out`, `cen`, `in`.
    Cap { at: i64, side: Side, ch: [f64; 3] },
    /// One second of piezo: the mean of that second's samples on the side's
    /// first channel (free-sleep's `{side}1_avg`), fill values left out (see
    /// [`is_fill`]).
    Piezo { at: i64, side: Side, mean: f64 },
    /// Bed temperature on a side, °C: the mean of its `out`, `cen` and `in`.
    /// The sensor reports hundredths of a degree (2600 is 26.00 °C), the
    /// same scale the hub's `/v1/state` `bedC` uses.
    BedTemp { at: i64, side: Side, value: f64 },
    /// `frzWater.isPriming`, for the whole bed.
    Priming { at: i64, on: bool },
}

impl Sample {
    pub fn at(&self) -> i64 {
        match *self {
            Sample::Cap { at, .. } | Sample::Piezo { at, .. } | Sample::BedTemp { at, .. } | Sample::Priming { at, .. } => at,
        }
    }
}

/// A piezo sample that is not a reading. The Pod 4 now and then writes a run
/// of up to 26 samples of `i32::MAX` into both channels at the same index
/// (about 1 record in 240 on the 2026-12-09 sweep), sometimes split across two
/// records. The samples around the run are smooth, so it is a fill value, not
/// a byte-order fault. Kept in, one such run moved a second's mean by about
/// 111 million. `i32::MIN` is treated the same way.
pub fn is_fill(v: i32) -> bool {
    v == i32::MAX || v == i32::MIN
}

/// The samples in one record. Records without a timestamp give none.
/// `capSense2` (Pod 5) is not handled: Bedussi targets the Pod 4 hub.
pub fn samples(rec: &Record) -> Vec<Sample> {
    let Some(ts) = rec.ts else { return Vec::new() };
    let ts = ts.as_f64();
    if !ts.is_finite() {
        return Vec::new();
    }
    let at = (ts * 1000.0).round() as i64;
    let mut out = Vec::new();
    match &rec.kind {
        RecordKind::CapSense(c) => {
            for (side, s) in [(Side::Left, &c.left), (Side::Right, &c.right)] {
                let Some(s) = s else { continue };
                if let (Some(o), Some(c), Some(i)) = (s.out, s.cen, s.in_) {
                    let ch = [o.as_f64(), c.as_f64(), i.as_f64()];
                    if ch.iter().all(|v| v.is_finite()) {
                        out.push(Sample::Cap { at, side, ch });
                    }
                }
            }
        }
        RecordKind::PiezoDual(p) => {
            for (side, ch) in [(Side::Left, &p.left1), (Side::Right, &p.right1)] {
                let Some(ch) = ch else { continue };
                let (n, sum) = ch
                    .iter()
                    .filter(|&&v| !is_fill(v))
                    .fold((0usize, 0.0), |(n, s), &v| (n + 1, s + f64::from(v)));
                // A second that is mostly fill says nothing.
                if n == 0 || n * 2 < ch.len() {
                    continue;
                }
                out.push(Sample::Piezo { at, side, mean: sum / n as f64 });
            }
        }
        RecordKind::BedTemp(b) => {
            for (side, s) in [(Side::Left, &b.left), (Side::Right, &b.right)] {
                let Some(s) = s else { continue };
                let vals: Vec<f64> =
                    [s.out, s.cen, s.in_].into_iter().flatten().map(|n| n.as_f64()).filter(|v| v.is_finite()).collect();
                if !vals.is_empty() {
                    out.push(Sample::BedTemp { at, side, value: vals.iter().sum::<f64>() / vals.len() as f64 / 100.0 });
                }
            }
        }
        RecordKind::FrzWater(w) => {
            if let Some(p) = w.is_priming {
                out.push(Sample::Priming { at, on: p != 0 });
            }
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_sensor::{BedTemp, BedTempSide, CapSense, CapSenseSide, Number, PiezoDual};

    fn rec(kind: RecordKind) -> Record {
        Record { ts: Some(Number::from(100_i64)), seq: None, kind, extra: Vec::new() }
    }

    #[test]
    fn capsense_and_piezo() {
        let side = |o: i64| CapSenseSide {
            out: Some(o.into()),
            cen: Some(2_i64.into()),
            in_: Some(3_i64.into()),
            status: None,
            extra: Vec::new(),
        };
        let got = samples(&rec(RecordKind::CapSense(CapSense { left: Some(side(1)), right: None })));
        assert_eq!(got, vec![Sample::Cap { at: 100_000, side: Side::Left, ch: [1.0, 2.0, 3.0] }]);

        let p = PiezoDual { right1: Some(vec![10, 20, 30]), ..Default::default() };
        let got = samples(&rec(RecordKind::PiezoDual(p)));
        assert_eq!(got, vec![Sample::Piezo { at: 100_000, side: Side::Right, mean: 20.0 }]);
    }

    #[test]
    fn bed_temp_is_celsius() {
        let side = BedTempSide { out: Some(2600_i64.into()), cen: Some(2620_i64.into()), in_: Some(2640_i64.into()), ..Default::default() };
        let b = BedTemp { amb: None, mcu: None, hu: None, left: Some(side), right: None };
        let got = samples(&rec(RecordKind::BedTemp(b)));
        let [Sample::BedTemp { side: Side::Left, value, .. }] = got[..] else { panic!("{got:?}") };
        assert!((value - 26.2).abs() < 1e-9, "{value}");
    }

    #[test]
    fn fill_values_are_left_out() {
        let p = PiezoDual { left1: Some(vec![10, i32::MAX, 30, i32::MIN]), right1: Some(vec![i32::MAX; 4]), ..Default::default() };
        let got = samples(&rec(RecordKind::PiezoDual(p)));
        assert_eq!(got, vec![Sample::Piezo { at: 100_000, side: Side::Left, mean: 20.0 }]);
    }

    /// A real `piezo-dual` record from the 2026-12-09 empty-bed sweep with a
    /// run of 26 `i32::MAX` samples in both channels. With them in, both
    /// means came out near 111 million.
    #[test]
    fn real_glitch_record() {
        let hex = include_str!("../tests/data/piezo-glitch.hex").trim();
        let bytes: Vec<u8> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
        let rec = raw_sensor::decode_record(&bytes).unwrap();
        let RecordKind::PiezoDual(p) = &rec.kind else { panic!("not piezo") };
        let left = p.left1.as_deref().unwrap();
        assert_eq!(left.iter().filter(|&&v| is_fill(v)).count(), 26);
        let got = samples(&rec);
        assert_eq!(got.len(), 2);
        for s in got {
            let Sample::Piezo { mean, .. } = s else { panic!("not piezo") };
            assert!(mean.abs() < 2_000_000.0, "mean {mean}");
        }
    }
}
