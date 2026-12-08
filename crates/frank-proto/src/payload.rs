//! The CBOR payloads: alarm (`ALARM_LEFT`/`ALARM_RIGHT`) and settings
//! (`SET_SETTINGS`, and `settings` in a `DEVICE_STATUS` reply). On the wire
//! both are hex of the CBOR bytes.

use std::fmt;

use crate::cbor::{self, CborError, Value};
use crate::hex::{self, HexError};

/// Why a payload could not be decoded.
#[derive(Debug, Clone, PartialEq)]
pub enum PayloadError {
    Hex(HexError),
    Cbor(CborError),
    /// The top-level item is not a map.
    NotAMap,
    /// A known key holds a value of the wrong type or range.
    BadField {
        key: &'static str,
        value: Value,
    },
    /// A required key is missing.
    MissingField(&'static str),
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PayloadError::Hex(e) => write!(f, "payload hex: {e}"),
            PayloadError::Cbor(e) => write!(f, "payload CBOR: {e}"),
            PayloadError::NotAMap => write!(f, "payload is not a CBOR map"),
            PayloadError::BadField { key, value } => {
                write!(f, "payload field {key:?} has unexpected value {value:?}")
            }
            PayloadError::MissingField(key) => write!(f, "payload field {key:?} is missing"),
        }
    }
}

impl std::error::Error for PayloadError {}

impl From<HexError> for PayloadError {
    fn from(e: HexError) -> Self {
        PayloadError::Hex(e)
    }
}

impl From<CborError> for PayloadError {
    fn from(e: CborError) -> Self {
        PayloadError::Cbor(e)
    }
}

fn decode_map(hex_text: &[u8]) -> Result<Vec<(Value, Value)>, PayloadError> {
    match cbor::decode(&hex::decode(hex_text)?)? {
        Value::Map(entries) => Ok(entries),
        _ => Err(PayloadError::NotAMap),
    }
}

fn int_field(key: &'static str, value: &Value) -> Result<i64, PayloadError> {
    value.as_i64().ok_or_else(|| PayloadError::BadField {
        key,
        value: value.clone(),
    })
}

/// Alarm vibration pattern (`pi`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VibrationPattern {
    Double,
    Rise,
    /// Any other string. free-sleep only knows the two above; others are
    /// kept so captures from the real hub decode.
    Other(String),
}

impl VibrationPattern {
    pub fn as_str(&self) -> &str {
        match self {
            VibrationPattern::Double => "double",
            VibrationPattern::Rise => "rise",
            VibrationPattern::Other(s) => s,
        }
    }

    pub fn parse(s: &str) -> VibrationPattern {
        match s {
            "double" => VibrationPattern::Double,
            "rise" => VibrationPattern::Rise,
            other => VibrationPattern::Other(other.to_owned()),
        }
    }
}

/// The argument of `ALARM_LEFT` / `ALARM_RIGHT`: CBOR
/// `{pl: intensity, du: seconds, pi: pattern, tt: epoch seconds}`.
///
/// Known from free-sleep, which sends `pl` 1-100, `du` at least 10 (its own
/// clamp; whether `frank` needs it is unverified), and `tt` set to the
/// current time when it wants the alarm to start now. Whether `frank` waits
/// for a future `tt`, and what the stock hub sends, is unverified.
#[derive(Debug, Clone, PartialEq)]
pub struct AlarmPayload {
    /// `pl`: vibration intensity, 1-100 in free-sleep.
    pub intensity: i64,
    /// `du`: duration in seconds.
    pub duration_seconds: i64,
    /// `pi`: vibration pattern.
    pub pattern: VibrationPattern,
    /// `tt`: trigger time, Unix epoch seconds.
    pub trigger_time: i64,
    /// Keys this crate doesn't know, in wire order.
    pub extra: Vec<(Value, Value)>,
}

impl AlarmPayload {
    pub fn new(
        intensity: i64,
        duration_seconds: i64,
        pattern: VibrationPattern,
        trigger_time: i64,
    ) -> AlarmPayload {
        AlarmPayload {
            intensity,
            duration_seconds,
            pattern,
            trigger_time,
            extra: Vec::new(),
        }
    }

    /// The CBOR map, keys in free-sleep's order `pl`, `du`, `pi`, `tt`.
    pub fn to_cbor(&self) -> Value {
        let mut entries = vec![
            (Value::text("pl"), Value::int(self.intensity)),
            (Value::text("du"), Value::int(self.duration_seconds)),
            (Value::text("pi"), Value::text(self.pattern.as_str())),
            (Value::text("tt"), Value::int(self.trigger_time)),
        ];
        entries.extend(self.extra.iter().cloned());
        Value::Map(entries)
    }

    /// Lowercase hex of the CBOR, the command argument.
    pub fn to_hex(&self) -> String {
        hex::encode(&cbor::encode(&self.to_cbor()))
    }

    /// Decodes the command argument. All four known keys are required.
    pub fn from_hex(hex_text: &[u8]) -> Result<AlarmPayload, PayloadError> {
        let mut intensity = None;
        let mut duration = None;
        let mut pattern = None;
        let mut trigger = None;
        let mut extra = Vec::new();
        for (k, v) in decode_map(hex_text)? {
            match k.as_text() {
                Some("pl") => intensity = Some(int_field("pl", &v)?),
                Some("du") => duration = Some(int_field("du", &v)?),
                Some("tt") => trigger = Some(int_field("tt", &v)?),
                Some("pi") => {
                    let s = v.as_text().ok_or_else(|| PayloadError::BadField {
                        key: "pi",
                        value: v.clone(),
                    })?;
                    pattern = Some(VibrationPattern::parse(s));
                }
                _ => extra.push((k, v)),
            }
        }
        Ok(AlarmPayload {
            intensity: intensity.ok_or(PayloadError::MissingField("pl"))?,
            duration_seconds: duration.ok_or(PayloadError::MissingField("du"))?,
            pattern: pattern.ok_or(PayloadError::MissingField("pi"))?,
            trigger_time: trigger.ok_or(PayloadError::MissingField("tt"))?,
            extra,
        })
    }
}

/// The settings map: `SET_SETTINGS` argument and `settings` in status.
///
/// free-sleep knows `v` (seen in status, meaning unknown, probably a format
/// version), `gl` and `gr` (gain left and right) and `lb` (LED brightness).
/// Every key is optional because free-sleep sends partial maps with
/// `SET_SETTINGS`. Value ranges are unknown. Integers are expected; any other
/// type in a known key is an error.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// `v`. Not in RESEARCH.md; free-sleep's schema and mock data have it.
    pub version: Option<i64>,
    /// `gl`.
    pub gain_left: Option<i64>,
    /// `gr`.
    pub gain_right: Option<i64>,
    /// `lb`.
    pub led_brightness: Option<i64>,
    /// Keys this crate doesn't know, in wire order.
    pub extra: Vec<(Value, Value)>,
}

impl Settings {
    /// The CBOR map: `v`, `gl`, `gr`, `lb` (those present), then `extra`.
    pub fn to_cbor(&self) -> Value {
        let mut entries = Vec::new();
        for (key, value) in [
            ("v", self.version),
            ("gl", self.gain_left),
            ("gr", self.gain_right),
            ("lb", self.led_brightness),
        ] {
            if let Some(v) = value {
                entries.push((Value::text(key), Value::int(v)));
            }
        }
        entries.extend(self.extra.iter().cloned());
        Value::Map(entries)
    }

    pub fn to_hex(&self) -> String {
        hex::encode(&cbor::encode(&self.to_cbor()))
    }

    pub fn from_cbor_map(entries: Vec<(Value, Value)>) -> Result<Settings, PayloadError> {
        let mut s = Settings::default();
        for (k, v) in entries {
            match k.as_text() {
                Some("v") => s.version = Some(int_field("v", &v)?),
                Some("gl") => s.gain_left = Some(int_field("gl", &v)?),
                Some("gr") => s.gain_right = Some(int_field("gr", &v)?),
                Some("lb") => s.led_brightness = Some(int_field("lb", &v)?),
                _ => s.extra.push((k, v)),
            }
        }
        Ok(s)
    }

    /// Decodes hex. Surrounding double quotes, as in a status reply, are allowed.
    pub fn from_hex(hex_text: &[u8]) -> Result<Settings, PayloadError> {
        let t = match hex_text {
            [b'"', inner @ .., b'"'] => inner,
            other => other,
        };
        Settings::from_cbor_map(decode_map(t)?)
    }

    /// Applies the keys present in `update` on top of `self`, the way the
    /// fake `frank` treats a partial `SET_SETTINGS`. Whether real `frank`
    /// merges or replaces is unverified.
    pub fn merge(&mut self, update: &Settings) {
        if update.version.is_some() {
            self.version = update.version;
        }
        if update.gain_left.is_some() {
            self.gain_left = update.gain_left;
        }
        if update.gain_right.is_some() {
            self.gain_right = update.gain_right;
        }
        if update.led_brightness.is_some() {
            self.led_brightness = update.led_brightness;
        }
        for (k, v) in &update.extra {
            match self.extra.iter_mut().find(|(ek, _)| ek == k) {
                Some(entry) => entry.1 = v.clone(),
                None => self.extra.push((k.clone(), v.clone())),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alarm_bytes_match_node_cbor() {
        // What free-sleep's `cbor.encode({pl: 100, du: 600, pi: 'rise', tt: 1733650000})`
        // produces, written out by hand from RFC 8949.
        let alarm = AlarmPayload::new(100, 600, VibrationPattern::Rise, 1_733_650_000);
        let expected = concat!(
            "a4", // map(4)
            "62706c",
            "1864", // "pl": 100
            "626475",
            "190258", // "du": 600
            "627069",
            "6472697365", // "pi": "rise"
            "627474",
            "1a67556650", // "tt": 1733650000
        );
        assert_eq!(alarm.to_hex(), expected);
        assert_eq!(0x6755_6650, 1_733_650_000);
        assert_eq!(AlarmPayload::from_hex(expected.as_bytes()).unwrap(), alarm);
    }

    #[test]
    fn alarm_any_key_order_and_extras() {
        let v = Value::Map(vec![
            (Value::text("tt"), Value::int(5)),
            (Value::text("xx"), Value::Bool(true)),
            (Value::text("pi"), Value::text("buzz")),
            (Value::text("du"), Value::int(10)),
            (Value::text("pl"), Value::int(1)),
        ]);
        let hex_text = hex::encode(&cbor::encode(&v));
        let a = AlarmPayload::from_hex(hex_text.as_bytes()).unwrap();
        assert_eq!(a.pattern, VibrationPattern::Other("buzz".into()));
        assert_eq!(a.trigger_time, 5);
        assert_eq!(a.extra, vec![(Value::text("xx"), Value::Bool(true))]);
        // Re-encoding keeps everything, in the crate's key order.
        assert_eq!(AlarmPayload::from_hex(a.to_hex().as_bytes()).unwrap(), a);
    }

    #[test]
    fn alarm_errors() {
        let missing = hex::encode(&cbor::encode(&Value::Map(vec![(
            Value::text("pl"),
            Value::int(1),
        )])));
        assert_eq!(
            AlarmPayload::from_hex(missing.as_bytes()),
            Err(PayloadError::MissingField("du"))
        );
        let bad = hex::encode(&cbor::encode(&Value::Map(vec![(
            Value::text("pl"),
            Value::text("loud"),
        )])));
        assert!(matches!(
            AlarmPayload::from_hex(bad.as_bytes()),
            Err(PayloadError::BadField { key: "pl", .. })
        ));
        assert_eq!(AlarmPayload::from_hex(b"01"), Err(PayloadError::NotAMap));
        assert!(matches!(
            AlarmPayload::from_hex(b"zz"),
            Err(PayloadError::Hex(_))
        ));
        assert!(matches!(
            AlarmPayload::from_hex(b"a1"),
            Err(PayloadError::Cbor(_))
        ));
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings {
            version: Some(12),
            gain_left: Some(3),
            gain_right: Some(4),
            led_brightness: Some(60),
            extra: vec![],
        };
        // a4 6176 0c 62676c 03 626772 04 626c62 183c
        assert_eq!(s.to_hex(), "a461760c62676c0362677204626c62183c");
        assert_eq!(Settings::from_hex(s.to_hex().as_bytes()).unwrap(), s);
        let quoted = format!("\"{}\"", s.to_hex());
        assert_eq!(Settings::from_hex(quoted.as_bytes()).unwrap(), s);
    }

    #[test]
    fn settings_partial_and_merge() {
        let update = Settings {
            led_brightness: Some(0),
            extra: vec![(Value::text("zz"), Value::int(1))],
            ..Settings::default()
        };
        assert_eq!(update.to_hex(), "a2626c6200627a7a01");
        let mut current = Settings {
            version: Some(1),
            gain_left: Some(2),
            gain_right: Some(3),
            led_brightness: Some(50),
            extra: vec![(Value::text("zz"), Value::int(0))],
        };
        current.merge(&update);
        assert_eq!(current.led_brightness, Some(0));
        assert_eq!(current.gain_left, Some(2));
        assert_eq!(current.extra, vec![(Value::text("zz"), Value::int(1))]);
    }

    #[test]
    fn settings_errors() {
        let bad = hex::encode(&cbor::encode(&Value::Map(vec![(
            Value::text("gl"),
            Value::Float(1.5),
        )])));
        assert!(matches!(
            Settings::from_hex(bad.as_bytes()),
            Err(PayloadError::BadField { key: "gl", .. })
        ));
        assert_eq!(Settings::from_hex(b"80"), Err(PayloadError::NotAMap));
    }
}
