//! Synthetic RAW data for tests, so tests never need real recordings.
//!
//! The values are made up to look plausible: the left side has someone lying
//! on it (a pulse and breathing in the piezo signal, higher capacitance), the
//! right side is empty. They are **not** a model of real sensor output and must
//! not be used to tune detection.
//!
//! Both fixtures write one `piezo-dual` and one capacitance record per second,
//! a `bedTemp` and a `frzTemp` every 60 seconds, and a `log` line first. The
//! inner `seq` counts across all record types, as free-sleep's samples suggest;
//! the wrapper `seq` matches it. Both are assumptions.

use std::f64::consts::TAU;

use crate::record::{
    BedTemp, BedTempSide, CapSense, CapSense2, CapSense2Side, CapSenseSide, FrzTemp, Log, Options,
    PiezoDual, Record, RecordKind,
};
use crate::writer::RawWriter;

/// Which firmware's records to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// Pod 4: one piezo sensor per side (`left1`, `right1`) and `capSense`.
    Pod4,
    /// Pod 5 firmware: `capSense2`. One piezo per side is assumed, as on a
    /// Pod 4; unverified.
    Pod5,
}

/// Samples per second in the fixtures, matching the `freq` seen on real hubs.
pub const PIEZO_RATE: usize = 500;

/// Records for `seconds` seconds starting at Unix time `start`.
pub fn records(model: Model, start: i64, seconds: u32) -> Vec<Record> {
    let mut out = Vec::new();
    let mut seq = 1_000_000u64;
    let mut next = |ts: i64, kind: RecordKind| {
        seq += 1;
        Record {
            ts: Some(ts.into()),
            seq: Some(seq),
            kind,
            extra: Vec::new(),
        }
    };
    out.push(next(
        start,
        RecordKind::Log(Log {
            level: Some("info".into()),
            msg: Some(format!("fixture start ({model:?})")),
        }),
    ));
    let mut noise = Lcg(u64::try_from(start).unwrap_or(0) ^ 0x9e37_79b9);
    for s in 0..i64::from(seconds) {
        let ts = start + s;
        out.push(next(ts, RecordKind::PiezoDual(piezo(s, &mut noise))));
        out.push(next(
            ts,
            match model {
                Model::Pod4 => RecordKind::CapSense(cap_sense(&mut noise)),
                Model::Pod5 => RecordKind::CapSense2(cap_sense2(&mut noise)),
            },
        ));
        if s % 60 == 0 {
            out.push(next(ts, RecordKind::BedTemp(bed_temp(&mut noise))));
            out.push(next(ts, RecordKind::FrzTemp(frz_temp(&mut noise))));
        }
    }
    out
}

/// A complete RAW file for `seconds` seconds starting at Unix time `start`.
pub fn raw_file(model: Model, start: i64, seconds: u32) -> Vec<u8> {
    write_raw(&records(model, start, seconds), &Options::default())
}

/// Writes records as a RAW file, with wrapper `seq` equal to each record's
/// own `seq` (or counting up when a record has none).
pub fn write_raw(records: &[Record], opts: &Options) -> Vec<u8> {
    let mut w = RawWriter::new(Vec::new()).with_options(*opts);
    for r in records {
        if let Some(seq) = r.seq {
            w = w.with_next_seq(seq);
        }
        w.write_record(r).expect("writing to a Vec cannot fail");
    }
    w.into_inner()
}

/// A tiny deterministic noise source, so fixtures are the same on every run.
struct Lcg(u64);

impl Lcg {
    /// Uniform in [-1, 1).
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
    }
}

fn piezo(second: i64, noise: &mut Lcg) -> PiezoDual {
    let mut left = Vec::with_capacity(PIEZO_RATE);
    let mut right = Vec::with_capacity(PIEZO_RATE);
    for i in 0..PIEZO_RATE {
        let t = second as f64 + i as f64 / PIEZO_RATE as f64;
        // Breathing at 15 per minute, pulse at 66 per minute.
        let breath = 120_000.0 * (TAU * 0.25 * t).sin();
        let pulse = 25_000.0 * (TAU * 1.1 * t).sin().powi(15);
        left.push((-160_000.0 + breath + pulse + 2_000.0 * noise.next()) as i32);
        right.push((540_000.0 + 1_500.0 * noise.next()) as i32);
    }
    PiezoDual {
        adc: Some(1),
        freq: Some(PIEZO_RATE as i64),
        gain: Some(400),
        left1: Some(left),
        right1: Some(right),
        left2: None,
        right2: None,
    }
}

fn cap_sense(noise: &mut Lcg) -> CapSense {
    let mut side = |base: f64| CapSenseSide {
        out: Some(((base + 5.0 * noise.next()) as i64).into()),
        cen: Some(((base - 6.0 + 5.0 * noise.next()) as i64).into()),
        in_: Some(((base + 120.0 + 5.0 * noise.next()) as i64).into()),
        status: Some("good".into()),
        extra: Vec::new(),
    };
    CapSense {
        left: Some(side(1076.0)),
        right: Some(side(387.0)),
    }
}

fn cap_sense2(noise: &mut Lcg) -> CapSense2 {
    let mut side = |base: f64| {
        let pairs = [base, base + 0.4, base + 2.6, 1.17];
        CapSense2Side {
            values: Some(
                pairs
                    .iter()
                    .flat_map(|p| [p + 0.01 * noise.next(), p + 0.01 * noise.next()])
                    .collect(),
            ),
            status: Some("good".into()),
            extra: Vec::new(),
        }
    };
    CapSense2 {
        version: Some(1),
        left: Some(side(16.6)),
        right: Some(side(12.6)),
    }
}

fn bed_temp(noise: &mut Lcg) -> BedTemp {
    let mut side = |id: i64, base: f64| BedTempSide {
        side: Some(id),
        out: Some(((base + 20.0 * noise.next()) as i64).into()),
        cen: Some(((base + 50.0 + 20.0 * noise.next()) as i64).into()),
        in_: Some(((base + 30.0 + 20.0 * noise.next()) as i64).into()),
        extra: Vec::new(),
    };
    BedTemp {
        amb: Some(2168.into()),
        mcu: Some(3420.into()),
        hu: Some(4850.into()),
        left: Some(side(0, 3150.0)),
        right: Some(side(1, 2400.0)),
    }
}

fn frz_temp(noise: &mut Lcg) -> FrzTemp {
    FrzTemp {
        left: Some(((1975.0 + 10.0 * noise.next()) as i64).into()),
        right: Some(((1981.0 + 10.0 * noise.next()) as i64).into()),
        amb: Some(2168.into()),
        hs: Some(3168.into()),
    }
}
