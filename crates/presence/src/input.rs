//! Raw-sensor records to the few numbers presence needs.

use raw_sensor::{Record, RecordKind};

use crate::Side;

/// One input to presence. Times are Unix milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sample {
    /// A `capSense` reading: `out`, `cen`, `in`.
    Cap { at: i64, side: Side, ch: [f64; 3] },
    /// One second of piezo: the mean of that second's samples on the side's
    /// first channel (free-sleep's `{side}1_avg`).
    Piezo { at: i64, side: Side, mean: f64 },
    /// Bed temperature on a side: the mean of its `out`, `cen` and `in`
    /// (units unverified, see RESEARCH.md).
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
                if ch.is_empty() {
                    continue;
                }
                let mean = ch.iter().map(|&v| f64::from(v)).sum::<f64>() / ch.len() as f64;
                out.push(Sample::Piezo { at, side, mean });
            }
        }
        RecordKind::BedTemp(b) => {
            for (side, s) in [(Side::Left, &b.left), (Side::Right, &b.right)] {
                let Some(s) = s else { continue };
                let vals: Vec<f64> =
                    [s.out, s.cen, s.in_].into_iter().flatten().map(|n| n.as_f64()).filter(|v| v.is_finite()).collect();
                if !vals.is_empty() {
                    out.push(Sample::BedTemp { at, side, value: vals.iter().sum::<f64>() / vals.len() as f64 });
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
    use raw_sensor::{CapSense, CapSenseSide, Number, PiezoDual};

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
}
