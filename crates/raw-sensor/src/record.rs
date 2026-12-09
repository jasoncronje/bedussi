//! Typed sensor records: the inner map of a RAW file entry, or the body of a
//! NATS `raw.*` message.
//!
//! Decoding never drops data. A field the crate does not know, or a known field
//! whose value has an unexpected type, is kept in that record's `extra` as raw
//! CBOR, and the typed field is left `None`. A record type the crate does not
//! know decodes as [`RecordKind::Unknown`] with all its fields kept.

use std::fmt::{self, Write as _};

use crate::cbor::{self, CborError, Value};

/// Map entries kept as raw CBOR, in the order they were read.
pub type Fields = Vec<(Value, Value)>;

/// Byte order of the `i32` samples inside a piezo channel's byte string.
///
/// Little-endian, the default. free-sleep decodes the samples with numpy's
/// native order (`np.frombuffer(.., dtype=np.int32)`) on the hub's aarch64
/// CPU, and the 2026-12-09 empty-bed sweep confirms it: decoded samples form
/// a smooth signal (big-endian would look like noise with huge jumps). The
/// Pod writes occasional runs of `i32::MAX` as fill, which decoding keeps;
/// `presence::input` leaves them out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ByteOrder {
    #[default]
    Little,
    Big,
}

/// Settings for decoding and encoding records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    /// See [`ByteOrder`]. Defaults to little-endian.
    pub piezo_byte_order: ByteOrder,
}

/// A CBOR number that may be an integer or a float.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    Int(i64),
    Float(f64),
}

impl Number {
    pub fn as_f64(self) -> f64 {
        match self {
            Number::Int(i) => i as f64,
            Number::Float(f) => f,
        }
    }

    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Integer(_) => v.as_i64().map(Number::Int),
            Value::Float(f) => Some(Number::Float(*f)),
            _ => None,
        }
    }

    fn to_value(self) -> Value {
        match self {
            Number::Int(i) => Value::Integer(i128::from(i)),
            Number::Float(f) => Value::Float(f),
        }
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Number::Int(i) => write!(f, "{i}"),
            Number::Float(x) => write!(f, "{x}"),
        }
    }
}

impl From<i64> for Number {
    fn from(i: i64) -> Self {
        Number::Int(i)
    }
}

impl From<f64> for Number {
    fn from(f: f64) -> Self {
        Number::Float(f)
    }
}

/// One decoded record.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// `ts`: Unix time in seconds. Seen as an integer; a float is kept as one.
    pub ts: Option<Number>,
    /// `seq` inside the record. Not every type carries it (`capSense2` samples
    /// in free-sleep have none). Separate from the RAW wrapper's own `seq`.
    pub seq: Option<u64>,
    /// The type-specific fields.
    pub kind: RecordKind,
    /// Every other top-level field, as raw CBOR.
    pub extra: Fields,
}

/// The type-specific part of a record, chosen by its `type` field.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordKind {
    /// `piezo-dual`
    PiezoDual(PiezoDual),
    /// `capSense` (Pod 3 and Pod 4 firmware)
    CapSense(CapSense),
    /// `capSense2` (Pod 5 firmware)
    CapSense2(CapSense2),
    /// `bedTemp`
    BedTemp(BedTemp),
    /// `frzTemp`
    FrzTemp(FrzTemp),
    /// `frzTherm`
    FrzTherm(FrzTherm),
    /// `frzWater`
    FrzWater(FrzWater),
    /// `log`
    Log(Log),
    /// Any other type, or a map with no text `type`. All its fields other than
    /// `type`, `ts` and `seq` are in [`Record::extra`].
    Unknown {
        /// The `type` text, if there was one.
        type_name: Option<String>,
    },
}

/// `piezo-dual`: pressure samples, one record per second.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PiezoDual {
    /// `adc`. Seen as 1. Meaning unknown.
    pub adc: Option<i64>,
    /// `freq`: samples per second. Seen as 500.
    pub freq: Option<i64>,
    /// `gain`. Seen as 400. Meaning of the unit unknown.
    pub gain: Option<i64>,
    /// `left1`: the first (on a Pod 4, the only) left sensor.
    pub left1: Option<Vec<i32>>,
    /// `right1`: the first (on a Pod 4, the only) right sensor.
    pub right1: Option<Vec<i32>>,
    /// `left2`: second left sensor. A Pod 3 has two per side.
    pub left2: Option<Vec<i32>>,
    /// `right2`: second right sensor.
    pub right2: Option<Vec<i32>>,
}

impl PiezoDual {
    /// The channels present, by field name, in the order left1, right1, left2, right2.
    pub fn channels(&self) -> impl Iterator<Item = (&'static str, &[i32])> {
        [
            ("left1", &self.left1),
            ("right1", &self.right1),
            ("left2", &self.left2),
            ("right2", &self.right2),
        ]
        .into_iter()
        .filter_map(|(name, ch)| ch.as_deref().map(|s| (name, s)))
    }
}

/// `capSense`: capacitive presence sensor, Pod 3 and Pod 4 firmware.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CapSense {
    pub left: Option<CapSenseSide>,
    pub right: Option<CapSenseSide>,
}

/// One side of a `capSense` record: three electrode readings and a status.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CapSenseSide {
    pub out: Option<Number>,
    pub cen: Option<Number>,
    /// The `in` field.
    pub in_: Option<Number>,
    /// Seen as `"good"`.
    pub status: Option<String>,
    pub extra: Fields,
}

/// `capSense2`: capacitive presence sensor, Pod 5 firmware.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CapSense2 {
    /// `version`. free-sleep only accepts 1.
    pub version: Option<i64>,
    pub left: Option<CapSense2Side>,
    pub right: Option<CapSense2Side>,
}

/// One side of a `capSense2` record.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CapSense2Side {
    /// `values`: eight readings, seen as floats around 1 to 16. What each one
    /// measures is not documented. free-sleep averages adjacent pairs into
    /// out, cen and in and ignores the last pair; that is a guess that works,
    /// not a known layout.
    pub values: Option<Vec<f64>>,
    pub status: Option<String>,
    pub extra: Fields,
}

/// `bedTemp`: temperatures in the cover.
///
/// **Unit unverified.** Probably hundredths of a degree Celsius.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BedTemp {
    /// `amb`: ambient.
    pub amb: Option<Number>,
    /// `mcu`: the sensor board's microcontroller.
    pub mcu: Option<Number>,
    /// `hu`: probably humidity. Unverified, including the unit.
    pub hu: Option<Number>,
    pub left: Option<BedTempSide>,
    pub right: Option<BedTempSide>,
}

/// One side of a `bedTemp` record.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BedTempSide {
    /// `side`: an integer side id. Its values are not documented.
    pub side: Option<i64>,
    pub out: Option<Number>,
    pub cen: Option<Number>,
    /// The `in` field.
    pub in_: Option<Number>,
    pub extra: Fields,
}

/// `frzTemp`: temperatures from the thermal unit (the "freezer").
///
/// **Unit unverified.** Probably hundredths of a degree Celsius: free-sleep's
/// sample has `amb` 2168 and `left` 1975.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FrzTemp {
    /// `left`: left water loop.
    pub left: Option<Number>,
    /// `right`: right water loop.
    pub right: Option<Number>,
    /// `amb`: ambient.
    pub amb: Option<Number>,
    /// `hs`: probably the heat sink.
    pub hs: Option<Number>,
}

/// `frzTherm`: what the thermal unit is driving each side to.
///
/// Seen on Pod 4 firmware (2026-12-08), published about every 10 s on NATS
/// `raw.frz.therm`. This is the effective thermal state of each side.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FrzTherm {
    pub version: Option<i64>,
    pub left: Option<FrzThermSide>,
    pub right: Option<FrzThermSide>,
}

/// One side of a [`FrzTherm`] record.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FrzThermSide {
    /// `target`: water target in °C. 27.0 while the side is off.
    pub target: Option<Number>,
    /// `power`: heating (+) or cooling (−) drive, seen from −0.8 to 0.8.
    pub power: Option<Number>,
    pub valid: Option<bool>,
    /// `enabled`: the side is on.
    pub enabled: Option<bool>,
    pub extra: Fields,
}

/// `frzWater`: the water tank.
///
/// Seen on Pod 4 firmware (2026-12-08). The flags are integers 0/1 on the
/// wire, kept as such so a record re-encodes to the same bytes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FrzWater {
    pub version: Option<i64>,
    /// `isPriming`: 1 while priming.
    pub is_priming: Option<i64>,
    /// `hasWater`: 1 when the tank has water.
    pub has_water: Option<i64>,
    /// `capValid`: 1 when `capLevel` is meaningful.
    pub cap_valid: Option<i64>,
    /// `capLevel`: tank level, 0 to 1 (seen 0.81).
    pub cap_level: Option<Number>,
    /// `needsPriming`: 1 when the unit asks for a prime.
    pub needs_priming: Option<i64>,
}

/// `log`: a log line from the firmware.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Log {
    pub level: Option<String>,
    pub msg: Option<String>,
}

/// Why a record could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// The bytes are not one complete, valid CBOR item.
    Cbor(CborError),
    /// The bytes are valid CBOR but not a map.
    NotAMap,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Cbor(e) => e.fmt(f),
            DecodeError::NotAMap => f.write_str("record is not a CBOR map"),
        }
    }
}

impl std::error::Error for DecodeError {}

impl From<CborError> for DecodeError {
    fn from(e: CborError) -> Self {
        DecodeError::Cbor(e)
    }
}

/// Decodes one record from its CBOR bytes, with default [`Options`].
///
/// Use this for a NATS `raw.*` message body, which is the inner map with no
/// RAW wrapper, or for the `data` bytes of a RAW file entry.
pub fn decode_record(bytes: &[u8]) -> Result<Record, DecodeError> {
    decode_record_with(bytes, &Options::default())
}

/// Decodes one record from its CBOR bytes.
pub fn decode_record_with(bytes: &[u8], opts: &Options) -> Result<Record, DecodeError> {
    let value = cbor::decode_exact(bytes)?;
    Record::from_value(value, opts)
}

/// Pulls known fields out of a map, leaving the rest.
struct Taker {
    entries: Vec<Option<(Value, Value)>>,
}

impl Taker {
    fn new(entries: Fields) -> Self {
        Taker {
            entries: entries.into_iter().map(Some).collect(),
        }
    }

    /// Takes the first entry with text key `key` if `convert` accepts its value.
    /// If it does not, the entry stays and ends up in the leftover fields.
    fn take<T>(&mut self, key: &str, convert: impl FnOnce(&Value) -> Option<T>) -> Option<T> {
        let slot = self
            .entries
            .iter_mut()
            .find(|e| matches!(e, Some((k, _)) if k.as_text() == Some(key)))?;
        let (_, v) = slot.as_ref()?;
        let out = convert(v)?;
        *slot = None;
        Some(out)
    }

    /// Like `take`, for a conversion that needs the value by move.
    fn take_owned<T>(
        &mut self,
        key: &str,
        convert: impl FnOnce(Value) -> Result<T, Value>,
    ) -> Option<T> {
        let slot = self
            .entries
            .iter_mut()
            .find(|e| matches!(e, Some((k, _)) if k.as_text() == Some(key)))?;
        let (k, v) = slot.take()?;
        match convert(v) {
            Ok(out) => Some(out),
            Err(v) => {
                *slot = Some((k, v));
                None
            }
        }
    }

    fn rest(self) -> Fields {
        self.entries.into_iter().flatten().collect()
    }
}

fn text(v: &Value) -> Option<String> {
    v.as_text().map(str::to_owned)
}

fn piezo_samples(v: &Value, order: ByteOrder) -> Option<Vec<i32>> {
    let bytes = v.as_bytes()?;
    if bytes.len() % 4 != 0 {
        return None;
    }
    Some(
        bytes
            .chunks_exact(4)
            .map(|c| {
                let b = [c[0], c[1], c[2], c[3]];
                match order {
                    ByteOrder::Little => i32::from_le_bytes(b),
                    ByteOrder::Big => i32::from_be_bytes(b),
                }
            })
            .collect(),
    )
}

fn boolean(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}

fn floats(v: &Value) -> Option<Vec<f64>> {
    v.as_array()?.iter().map(Value::as_f64).collect()
}

/// Converts a map value with `f`; any other value is handed back unchanged.
fn sub_map<T>(f: impl FnOnce(Taker) -> T) -> impl FnOnce(Value) -> Result<T, Value> {
    move |v| match v {
        Value::Map(m) => Ok(f(Taker::new(m))),
        other => Err(other),
    }
}

fn cap_side(mut t: Taker) -> CapSenseSide {
    CapSenseSide {
        out: t.take("out", Number::from_value),
        cen: t.take("cen", Number::from_value),
        in_: t.take("in", Number::from_value),
        status: t.take("status", text),
        extra: t.rest(),
    }
}

fn cap2_side(mut t: Taker) -> CapSense2Side {
    CapSense2Side {
        values: t.take("values", floats),
        status: t.take("status", text),
        extra: t.rest(),
    }
}

fn therm_side(mut t: Taker) -> FrzThermSide {
    FrzThermSide {
        target: t.take("target", Number::from_value),
        power: t.take("power", Number::from_value),
        valid: t.take("valid", boolean),
        enabled: t.take("enabled", boolean),
        extra: t.rest(),
    }
}

fn bed_side(mut t: Taker) -> BedTempSide {
    BedTempSide {
        side: t.take("side", Value::as_i64),
        out: t.take("out", Number::from_value),
        cen: t.take("cen", Number::from_value),
        in_: t.take("in", Number::from_value),
        extra: t.rest(),
    }
}

impl Record {
    /// Builds a record from an already decoded CBOR value.
    pub fn from_value(value: Value, opts: &Options) -> Result<Record, DecodeError> {
        let Value::Map(entries) = value else {
            return Err(DecodeError::NotAMap);
        };
        let mut t = Taker::new(entries);
        let type_name = t.take("type", text);
        let ts = t.take("ts", Number::from_value);
        let seq = t.take("seq", Value::as_u64);
        let order = opts.piezo_byte_order;
        let kind = match type_name.as_deref() {
            Some("piezo-dual") => RecordKind::PiezoDual(PiezoDual {
                adc: t.take("adc", Value::as_i64),
                freq: t.take("freq", Value::as_i64),
                gain: t.take("gain", Value::as_i64),
                left1: t.take("left1", |v| piezo_samples(v, order)),
                right1: t.take("right1", |v| piezo_samples(v, order)),
                left2: t.take("left2", |v| piezo_samples(v, order)),
                right2: t.take("right2", |v| piezo_samples(v, order)),
            }),
            Some("capSense") => RecordKind::CapSense(CapSense {
                left: t.take_owned("left", sub_map(cap_side)),
                right: t.take_owned("right", sub_map(cap_side)),
            }),
            Some("capSense2") => RecordKind::CapSense2(CapSense2 {
                version: t.take("version", Value::as_i64),
                left: t.take_owned("left", sub_map(cap2_side)),
                right: t.take_owned("right", sub_map(cap2_side)),
            }),
            Some("bedTemp") => RecordKind::BedTemp(BedTemp {
                amb: t.take("amb", Number::from_value),
                mcu: t.take("mcu", Number::from_value),
                hu: t.take("hu", Number::from_value),
                left: t.take_owned("left", sub_map(bed_side)),
                right: t.take_owned("right", sub_map(bed_side)),
            }),
            Some("frzTemp") => RecordKind::FrzTemp(FrzTemp {
                left: t.take("left", Number::from_value),
                right: t.take("right", Number::from_value),
                amb: t.take("amb", Number::from_value),
                hs: t.take("hs", Number::from_value),
            }),
            Some("frzTherm") => RecordKind::FrzTherm(FrzTherm {
                version: t.take("version", Value::as_i64),
                left: t.take_owned("left", sub_map(therm_side)),
                right: t.take_owned("right", sub_map(therm_side)),
            }),
            Some("frzWater") => RecordKind::FrzWater(FrzWater {
                version: t.take("version", Value::as_i64),
                is_priming: t.take("isPriming", Value::as_i64),
                has_water: t.take("hasWater", Value::as_i64),
                cap_valid: t.take("capValid", Value::as_i64),
                cap_level: t.take("capLevel", Number::from_value),
                needs_priming: t.take("needsPriming", Value::as_i64),
            }),
            Some("log") => RecordKind::Log(Log {
                level: t.take("level", text),
                msg: t.take("msg", text),
            }),
            _ => RecordKind::Unknown { type_name },
        };
        Ok(Record {
            ts,
            seq,
            kind,
            extra: t.rest(),
        })
    }

    /// The `type` text this record had or will be written with.
    pub fn type_name(&self) -> Option<&str> {
        Some(match &self.kind {
            RecordKind::PiezoDual(_) => "piezo-dual",
            RecordKind::CapSense(_) => "capSense",
            RecordKind::CapSense2(_) => "capSense2",
            RecordKind::BedTemp(_) => "bedTemp",
            RecordKind::FrzTemp(_) => "frzTemp",
            RecordKind::FrzTherm(_) => "frzTherm",
            RecordKind::FrzWater(_) => "frzWater",
            RecordKind::Log(_) => "log",
            RecordKind::Unknown { type_name } => return type_name.as_deref(),
        })
    }

    /// Converts back to a CBOR map: `type`, `ts`, `seq`, the typed fields, then
    /// `extra`. Missing optional fields are left out.
    pub fn to_value(&self, opts: &Options) -> Value {
        let mut m = Map::default();
        if let Some(name) = self.type_name() {
            m.put("type", Some(Value::text(name)));
        }
        m.put("ts", self.ts.map(Number::to_value));
        m.put("seq", self.seq.map(|s| Value::Integer(i128::from(s))));
        let order = opts.piezo_byte_order;
        match &self.kind {
            RecordKind::PiezoDual(p) => {
                m.int("adc", p.adc);
                m.int("freq", p.freq);
                m.int("gain", p.gain);
                for (name, samples) in p.channels() {
                    m.put(name, Some(Value::Bytes(encode_samples(samples, order))));
                }
            }
            RecordKind::CapSense(c) => {
                for (name, side) in [("left", &c.left), ("right", &c.right)] {
                    m.put(
                        name,
                        side.as_ref().map(|s| {
                            let mut sm = Map::default();
                            sm.num("out", s.out);
                            sm.num("cen", s.cen);
                            sm.num("in", s.in_);
                            sm.text("status", &s.status);
                            sm.finish(&s.extra)
                        }),
                    );
                }
            }
            RecordKind::CapSense2(c) => {
                m.int("version", c.version);
                for (name, side) in [("left", &c.left), ("right", &c.right)] {
                    m.put(
                        name,
                        side.as_ref().map(|s| {
                            let mut sm = Map::default();
                            sm.put(
                                "values",
                                s.values.as_ref().map(|v| {
                                    Value::Array(v.iter().map(|f| Value::Float(*f)).collect())
                                }),
                            );
                            sm.text("status", &s.status);
                            sm.finish(&s.extra)
                        }),
                    );
                }
            }
            RecordKind::BedTemp(b) => {
                m.num("amb", b.amb);
                m.num("mcu", b.mcu);
                m.num("hu", b.hu);
                for (name, side) in [("left", &b.left), ("right", &b.right)] {
                    m.put(
                        name,
                        side.as_ref().map(|s| {
                            let mut sm = Map::default();
                            sm.int("side", s.side);
                            sm.num("out", s.out);
                            sm.num("cen", s.cen);
                            sm.num("in", s.in_);
                            sm.finish(&s.extra)
                        }),
                    );
                }
            }
            RecordKind::FrzTemp(z) => {
                m.num("left", z.left);
                m.num("right", z.right);
                m.num("amb", z.amb);
                m.num("hs", z.hs);
            }
            RecordKind::FrzTherm(z) => {
                m.int("version", z.version);
                for (name, side) in [("left", &z.left), ("right", &z.right)] {
                    m.put(
                        name,
                        side.as_ref().map(|s| {
                            let mut sm = Map::default();
                            sm.num("target", s.target);
                            sm.num("power", s.power);
                            sm.put("valid", s.valid.map(Value::Bool));
                            sm.put("enabled", s.enabled.map(Value::Bool));
                            sm.finish(&s.extra)
                        }),
                    );
                }
            }
            RecordKind::FrzWater(w) => {
                m.int("version", w.version);
                m.int("isPriming", w.is_priming);
                m.int("hasWater", w.has_water);
                m.int("capValid", w.cap_valid);
                m.num("capLevel", w.cap_level);
                m.int("needsPriming", w.needs_priming);
            }
            RecordKind::Log(l) => {
                m.text("level", &l.level);
                m.text("msg", &l.msg);
            }
            RecordKind::Unknown { .. } => {}
        }
        m.finish(&self.extra)
    }

    /// Encodes the record as CBOR bytes: what goes in a RAW entry's `data`, or
    /// a NATS message body.
    pub fn encode(&self, opts: &Options) -> Vec<u8> {
        cbor::encode(&self.to_value(opts))
    }

    /// A one-line summary of the type-specific values, for logs and the `dump`
    /// example. Piezo channels show sample count and min/max.
    pub fn summary(&self) -> String {
        let mut s = String::new();
        match &self.kind {
            RecordKind::PiezoDual(p) => {
                let _ = write!(
                    s,
                    "freq={} gain={} adc={}",
                    opt(p.freq),
                    opt(p.gain),
                    opt(p.adc)
                );
                for (name, samples) in p.channels() {
                    let _ = write!(s, " {name}: n={}", samples.len());
                    if let (Some(lo), Some(hi)) = (samples.iter().min(), samples.iter().max()) {
                        let _ = write!(s, " min={lo} max={hi}");
                    }
                }
            }
            RecordKind::CapSense(c) => {
                for (name, side) in [("left", &c.left), ("right", &c.right)] {
                    if let Some(x) = side {
                        let _ = write!(
                            s,
                            "{}{name}: out={} cen={} in={} status={}",
                            sep(&s),
                            opt(x.out),
                            opt(x.cen),
                            opt(x.in_),
                            opt(x.status.as_deref())
                        );
                    }
                }
            }
            RecordKind::CapSense2(c) => {
                let _ = write!(s, "version={}", opt(c.version));
                for (name, side) in [("left", &c.left), ("right", &c.right)] {
                    if let Some(x) = side {
                        let values = x.values.as_ref().map(|v| {
                            v.iter()
                                .map(|f| format!("{f:.3}"))
                                .collect::<Vec<_>>()
                                .join(" ")
                        });
                        let _ = write!(
                            s,
                            " {name}: [{}] status={}",
                            values.as_deref().unwrap_or("-"),
                            opt(x.status.as_deref())
                        );
                    }
                }
            }
            RecordKind::BedTemp(b) => {
                let _ = write!(s, "amb={} mcu={} hu={}", opt(b.amb), opt(b.mcu), opt(b.hu));
                for (name, side) in [("left", &b.left), ("right", &b.right)] {
                    if let Some(x) = side {
                        let _ = write!(
                            s,
                            " {name}: side={} out={} cen={} in={}",
                            opt(x.side),
                            opt(x.out),
                            opt(x.cen),
                            opt(x.in_)
                        );
                    }
                }
            }
            RecordKind::FrzTemp(z) => {
                let _ = write!(
                    s,
                    "left={} right={} amb={} hs={}",
                    opt(z.left),
                    opt(z.right),
                    opt(z.amb),
                    opt(z.hs)
                );
            }
            RecordKind::FrzTherm(z) => {
                let _ = write!(s, "version={}", opt(z.version));
                for (name, side) in [("left", &z.left), ("right", &z.right)] {
                    if let Some(x) = side {
                        let _ = write!(
                            s,
                            " {name}: target={} power={} valid={} enabled={}",
                            opt(x.target),
                            opt(x.power),
                            opt(x.valid),
                            opt(x.enabled)
                        );
                    }
                }
            }
            RecordKind::FrzWater(w) => {
                let _ = write!(
                    s,
                    "hasWater={} isPriming={} needsPriming={} capLevel={} capValid={}",
                    opt(w.has_water),
                    opt(w.is_priming),
                    opt(w.needs_priming),
                    opt(w.cap_level),
                    opt(w.cap_valid)
                );
            }
            RecordKind::Log(l) => {
                let _ = write!(s, "[{}] {}", opt(l.level.as_deref()), opt(l.msg.as_deref()));
            }
            RecordKind::Unknown { .. } => {
                let _ = write!(s, "{} fields", self.extra.len());
            }
        }
        if !self.extra.is_empty() {
            let keys: Vec<String> = self.extra.iter().map(|(k, _)| key_name(k)).collect();
            let _ = write!(s, "{}extra: {}", sep(&s), keys.join(", "));
        }
        s
    }
}

fn sep(s: &str) -> &'static str {
    if s.is_empty() { "" } else { " | " }
}

fn opt<T: fmt::Display>(v: Option<T>) -> String {
    v.map_or_else(|| "-".to_owned(), |x| x.to_string())
}

fn key_name(k: &Value) -> String {
    match k {
        Value::Text(t) => t.clone(),
        other => format!("{other:?}"),
    }
}

fn encode_samples(samples: &[i32], order: ByteOrder) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 4);
    for s in samples {
        out.extend_from_slice(&match order {
            ByteOrder::Little => s.to_le_bytes(),
            ByteOrder::Big => s.to_be_bytes(),
        });
    }
    out
}

/// Builds a CBOR map, skipping absent fields.
#[derive(Default)]
struct Map(Fields);

impl Map {
    fn put(&mut self, key: &str, v: Option<Value>) {
        if let Some(v) = v {
            self.0.push((Value::text(key), v));
        }
    }
    fn int(&mut self, key: &str, v: Option<i64>) {
        self.put(key, v.map(|i| Value::Integer(i128::from(i))));
    }
    fn num(&mut self, key: &str, v: Option<Number>) {
        self.put(key, v.map(Number::to_value));
    }
    fn text(&mut self, key: &str, v: &Option<String>) {
        self.put(key, v.as_deref().map(Value::text));
    }
    fn finish(mut self, extra: &Fields) -> Value {
        self.0.extend(extra.iter().cloned());
        Value::Map(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: Vec<(&str, Value)>) -> Value {
        Value::Map(
            entries
                .into_iter()
                .map(|(k, v)| (Value::text(k), v))
                .collect(),
        )
    }

    fn int(i: i64) -> Value {
        Value::Integer(i128::from(i))
    }

    fn decode(v: &Value) -> Record {
        decode_record(&cbor::encode(v)).unwrap()
    }

    fn samples_le(s: &[i32]) -> Value {
        Value::Bytes(s.iter().flat_map(|x| x.to_le_bytes()).collect())
    }

    #[test]
    fn piezo_dual_decodes_samples() {
        let v = map(vec![
            ("adc", int(1)),
            ("freq", int(500)),
            ("gain", int(400)),
            ("left1", samples_le(&[-160889, -163532, 7])),
            ("right1", samples_le(&[544338, i32::MIN, i32::MAX])),
            ("seq", int(1610681)),
            ("ts", int(1736506822)),
            ("type", Value::text("piezo-dual")),
        ]);
        let r = decode(&v);
        assert_eq!(r.ts, Some(Number::Int(1736506822)));
        assert_eq!(r.seq, Some(1610681));
        assert!(r.extra.is_empty());
        let RecordKind::PiezoDual(p) = &r.kind else {
            panic!("{r:?}")
        };
        assert_eq!(p.freq, Some(500));
        assert_eq!(p.left1.as_deref(), Some(&[-160889, -163532, 7][..]));
        assert_eq!(p.right1.as_deref(), Some(&[544338, i32::MIN, i32::MAX][..]));
        assert_eq!(p.left2, None);
        assert_eq!(p.channels().count(), 2);
        assert_eq!(
            r.summary(),
            "freq=500 gain=400 adc=1 left1: n=3 min=-163532 max=7 right1: n=3 min=-2147483648 max=2147483647"
        );
    }

    #[test]
    fn piezo_byte_order_is_configurable() {
        let v = map(vec![
            ("type", Value::text("piezo-dual")),
            ("left1", Value::Bytes(vec![0, 0, 0, 1])),
        ]);
        let bytes = cbor::encode(&v);
        let le = decode_record(&bytes).unwrap();
        let be = decode_record_with(
            &bytes,
            &Options {
                piezo_byte_order: ByteOrder::Big,
            },
        )
        .unwrap();
        let get = |r: &Record| match &r.kind {
            RecordKind::PiezoDual(p) => p.left1.clone().unwrap(),
            _ => panic!(),
        };
        assert_eq!(get(&le), vec![1 << 24]);
        assert_eq!(get(&be), vec![1]);
    }

    #[test]
    fn odd_length_piezo_channel_is_kept_raw() {
        let v = map(vec![
            ("type", Value::text("piezo-dual")),
            ("left1", Value::Bytes(vec![1, 2, 3])),
        ]);
        let r = decode(&v);
        let RecordKind::PiezoDual(p) = &r.kind else {
            panic!()
        };
        assert_eq!(p.left1, None);
        assert_eq!(
            r.extra,
            vec![(Value::text("left1"), Value::Bytes(vec![1, 2, 3]))]
        );
    }

    #[test]
    fn cap_sense() {
        let side = |o, c, i| {
            map(vec![
                ("out", int(o)),
                ("cen", int(c)),
                ("in", int(i)),
                ("status", Value::text("good")),
            ])
        };
        let r = decode(&map(vec![
            ("type", Value::text("capSense")),
            ("ts", int(1)),
            ("left", side(387, 381, 505)),
            ("right", side(1076, 1075, 1074)),
            ("seq", int(1610679)),
        ]));
        let RecordKind::CapSense(c) = &r.kind else {
            panic!()
        };
        let l = c.left.as_ref().unwrap();
        assert_eq!(
            (l.out, l.cen, l.in_),
            (Some(387.into()), Some(381.into()), Some(505.into()))
        );
        assert_eq!(l.status.as_deref(), Some("good"));
        assert_eq!(
            r.summary(),
            "left: out=387 cen=381 in=505 status=good | right: out=1076 cen=1075 in=1074 status=good"
        );
    }

    #[test]
    fn cap_sense2() {
        let r = decode(&map(vec![
            ("type", Value::text("capSense2")),
            ("version", int(1)),
            ("ts", int(1761860556)),
            (
                "left",
                map(vec![
                    (
                        "values",
                        Value::Array(
                            [12.633, 12.638, 13.074, 13.09, 15.312, 15.294, 1.171, 1.174]
                                .map(Value::Float)
                                .to_vec(),
                        ),
                    ),
                    ("status", Value::text("good")),
                ]),
            ),
            ("right", Value::Null),
        ]));
        assert_eq!(r.seq, None);
        let RecordKind::CapSense2(c) = &r.kind else {
            panic!()
        };
        assert_eq!(c.version, Some(1));
        assert_eq!(c.left.as_ref().unwrap().values.as_ref().unwrap().len(), 8);
        // A side that is not a map stays as raw CBOR.
        assert_eq!(c.right, None);
        assert_eq!(r.extra, vec![(Value::text("right"), Value::Null)]);
    }

    #[test]
    fn bed_temp_and_frz_temp() {
        let side = |s| {
            map(vec![
                ("side", int(s)),
                ("out", int(3100)),
                ("cen", int(3150)),
                ("in", int(3200)),
            ])
        };
        let r = decode(&map(vec![
            ("type", Value::text("bedTemp")),
            ("amb", int(2168)),
            ("mcu", int(3500)),
            ("hu", int(4500)),
            ("left", side(0)),
            ("right", side(1)),
        ]));
        let RecordKind::BedTemp(b) = &r.kind else {
            panic!()
        };
        assert_eq!(b.left.as_ref().unwrap().side, Some(0));
        assert_eq!(b.right.as_ref().unwrap().in_, Some(3200.into()));

        let r = decode(&map(vec![
            ("type", Value::text("frzTemp")),
            ("amb", int(2168)),
            ("hs", Value::Float(31.5)),
            ("left", int(1975)),
            ("right", int(1981)),
        ]));
        assert_eq!(r.summary(), "left=1975 right=1981 amb=2168 hs=31.5");
    }

    /// Real `rawmem.frz.therm` and `rawmem.frz.water` bodies from a Pod 4 hub
    /// (2026-12-08), left side on at level 0.
    const FRZ_THERM_ON: &str = "bf64747970656866727a546865726d6274731a6b18c80e6776657273696f6e01646c656674a466746172676574fa41d970a465706f776572fa3ee6fb826576616c6964f567656e61626c6564f5657269676874a466746172676574fa41d8000065706f776572fa000000006576616c6964f567656e61626c6564f4ff";
    const FRZ_WATER: &str = "bf64747970656866727a57617465726776657273696f6e016274731a6b18c6f66969735072696d696e6700686861735761746572016863617056616c696401686361704c6576656cfa3f50d2e06c6e656564735072696d696e6700ff";

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn frz_therm_from_hub() {
        let r = decode_record(&unhex(FRZ_THERM_ON)).unwrap();
        let RecordKind::FrzTherm(z) = &r.kind else {
            panic!("{:?}", r.kind)
        };
        let left = z.left.as_ref().unwrap();
        assert_eq!(left.enabled, Some(true));
        assert!((left.target.unwrap().as_f64() - 27.18).abs() < 0.01);
        assert!((left.power.unwrap().as_f64() - 0.451).abs() < 0.001);
        let right = z.right.as_ref().unwrap();
        assert_eq!(right.enabled, Some(false));
        assert_eq!(right.target.unwrap().as_f64(), 27.0);
        assert!(r.extra.is_empty());
        assert_eq!(r.type_name(), Some("frzTherm"));
    }

    #[test]
    fn frz_water_from_hub() {
        let r = decode_record(&unhex(FRZ_WATER)).unwrap();
        let RecordKind::FrzWater(w) = &r.kind else {
            panic!("{:?}", r.kind)
        };
        assert_eq!(w.has_water, Some(1));
        assert_eq!(w.is_priming, Some(0));
        assert_eq!(w.needs_priming, Some(0));
        assert!((w.cap_level.unwrap().as_f64() - 0.8157).abs() < 0.001);
        assert!(r.extra.is_empty());
        assert!(r.summary().starts_with("hasWater=1 isPriming=0"));
    }

    #[test]
    fn frz_therm_and_water_reencode() {
        for hex in [FRZ_THERM_ON, FRZ_WATER] {
            let r = decode_record(&unhex(hex)).unwrap();
            let again = decode_record(&r.encode(&Options::default())).unwrap();
            assert_eq!(again, r);
        }
    }

    #[test]
    fn log_record() {
        let r = decode(&map(vec![
            ("type", Value::text("log")),
            ("level", Value::text("info")),
            ("msg", Value::text("hello")),
            ("seq", int(5)),
            ("ts", int(10)),
        ]));
        assert_eq!(r.summary(), "[info] hello");
        assert_eq!(r.seq, Some(5));
    }

    #[test]
    fn unknown_type_keeps_everything() {
        let v = map(vec![
            ("type", Value::text("frzHealth")),
            ("ts", int(10)),
            ("pump", map(vec![("rpm", int(1200))])),
            ("flags", Value::Array(vec![Value::Bool(true)])),
        ]);
        let r = decode(&v);
        assert_eq!(
            r.kind,
            RecordKind::Unknown {
                type_name: Some("frzHealth".into())
            }
        );
        assert_eq!(r.type_name(), Some("frzHealth"));
        assert_eq!(r.extra.len(), 2);
        assert_eq!(r.summary(), "2 fields | extra: pump, flags");
        // Re-encoding gives the same map back.
        assert_eq!(r.to_value(&Options::default()), v);
    }

    #[test]
    fn map_without_type_is_unknown() {
        let r = decode(&map(vec![("x", int(1))]));
        assert_eq!(r.kind, RecordKind::Unknown { type_name: None });
        assert_eq!(r.type_name(), None);
        // A non-text type is kept raw.
        let r = decode(&map(vec![("type", int(3))]));
        assert_eq!(r.kind, RecordKind::Unknown { type_name: None });
        assert_eq!(r.extra, vec![(Value::text("type"), int(3))]);
    }

    #[test]
    fn unknown_fields_and_wrong_types_are_kept() {
        let v = map(vec![
            ("type", Value::text("frzTemp")),
            ("ts", Value::text("yesterday")),
            ("left", int(1)),
            ("new", Value::Bytes(vec![1])),
            (" right", int(2)),
        ]);
        let r = decode(&v);
        assert_eq!(r.ts, None);
        let keys: Vec<_> = r.extra.iter().map(|(k, _)| k.as_text().unwrap()).collect();
        assert_eq!(keys, ["ts", "new", " right"]);
        assert!(r.summary().ends_with("extra: ts, new,  right"));
    }

    #[test]
    fn duplicate_key_keeps_second_in_extra() {
        let r = decode(&map(vec![
            ("type", Value::text("log")),
            ("msg", Value::text("a")),
            ("msg", Value::text("b")),
        ]));
        let RecordKind::Log(l) = &r.kind else {
            panic!()
        };
        assert_eq!(l.msg.as_deref(), Some("a"));
        assert_eq!(r.extra, vec![(Value::text("msg"), Value::text("b"))]);
    }

    #[test]
    fn errors() {
        assert_eq!(
            decode_record(&cbor::encode(&int(1))),
            Err(DecodeError::NotAMap)
        );
        assert_eq!(
            decode_record(&[0xa1]),
            Err(DecodeError::Cbor(CborError::Incomplete))
        );
        assert!(matches!(
            decode_record(&[0xa0, 0x00]),
            Err(DecodeError::Cbor(CborError::Malformed(_)))
        ));
        assert!(matches!(
            decode_record(&[]),
            Err(DecodeError::Cbor(CborError::Incomplete))
        ));
    }

    #[test]
    fn float_timestamp_is_kept() {
        let r = decode(&map(vec![
            ("type", Value::text("log")),
            ("ts", Value::Float(1.5)),
        ]));
        assert_eq!(r.ts, Some(Number::Float(1.5)));
    }
}
