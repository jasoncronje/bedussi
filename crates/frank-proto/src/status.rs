//! The `DEVICE_STATUS` reply: `key = value` lines.
//!
//! Keys and value formats come from free-sleep's `loadDeviceStatus.ts`.
//! free-sleep requires every key except the tap counters; this parser makes
//! all of them optional so a reply from different firmware still parses, and
//! keeps keys it doesn't know in [`DeviceStatus::extra`]. A key that is
//! present with a value in the wrong format is an error.

use std::fmt;

use crate::level::{Side, level_to_fahrenheit};
use crate::payload::{PayloadError, Settings};

/// The separator between key and value on each line.
pub const KEY_VALUE_SEPARATOR: &str = " = ";

/// Splits a status body into `(key, value)` pairs in wire order.
///
/// Splits each line at the first ` = `. Empty lines are skipped. A line
/// without ` = ` is an error.
pub fn parse_lines(body: &[u8]) -> Result<Vec<(String, String)>, StatusError> {
    let text = std::str::from_utf8(body).map_err(|e| StatusError::NotUtf8(e.valid_up_to()))?;
    let mut out = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let (k, v) = line
            .split_once(KEY_VALUE_SEPARATOR)
            .ok_or_else(|| StatusError::BadLine {
                line: i + 1,
                text: line.to_owned(),
            })?;
        out.push((k.to_owned(), v.to_owned()));
    }
    Ok(out)
}

/// One side's part of the status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SideStatus {
    /// `tgHeatLevelL`/`R`: target level. Kept as a plain integer: the range
    /// -100 to 100 is free-sleep's, not checked here.
    pub target_level: Option<i32>,
    /// `heatLevelL`/`R`: current level.
    pub current_level: Option<i32>,
    /// `heatTimeL`/`R`: seconds left on. Above 0 means the side is on.
    pub seconds_remaining: Option<u32>,
}

impl SideStatus {
    pub fn is_on(&self) -> Option<bool> {
        self.seconds_remaining.map(|s| s > 0)
    }

    pub fn target_fahrenheit(&self) -> Option<f64> {
        self.target_level.map(level_to_fahrenheit)
    }

    pub fn current_fahrenheit(&self) -> Option<f64> {
        self.current_level.map(level_to_fahrenheit)
    }
}

/// A tap gesture counter, `{"l":n,"r":n}` in the reply.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TapCounts {
    pub left: i64,
    pub right: i64,
}

impl TapCounts {
    pub fn get(&self, side: Side) -> i64 {
        match side {
            Side::Left => self.left,
            Side::Right => self.right,
        }
    }

    /// The reply's JSON form.
    pub fn to_json(&self) -> String {
        format!("{{\"l\":{},\"r\":{}}}", self.left, self.right)
    }

    /// Parses `{"l":n,"r":n}`: a flat JSON object of integers. Other integer
    /// keys are ignored; `l` and `r` are required.
    pub fn from_json(text: &str) -> Option<TapCounts> {
        let inner = text.trim().strip_prefix('{')?.strip_suffix('}')?.trim();
        let mut left = None;
        let mut right = None;
        if !inner.is_empty() {
            for pair in inner.split(',') {
                let (k, v) = pair.split_once(':')?;
                let k = k.trim().strip_prefix('"')?.strip_suffix('"')?;
                let v: i64 = v.trim().parse().ok()?;
                match k {
                    "l" => left = Some(v),
                    "r" => right = Some(v),
                    _ => {}
                }
            }
        }
        Some(TapCounts {
            left: left?,
            right: right?,
        })
    }
}

/// A parsed `DEVICE_STATUS` reply.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceStatus {
    pub left: SideStatus,
    pub right: SideStatus,
    /// `sensorLabel`: the cover's label. See [`crate::cover_model`].
    pub sensor_label: Option<String>,
    /// `waterLevel`: `true` or `false`. What `false` means (low, or unknown)
    /// is unverified.
    pub water_level: Option<bool>,
    /// `priming`: `true` or `false`.
    pub priming: Option<bool>,
    /// `settings`: quoted hex CBOR settings map.
    pub settings: Option<Settings>,
    /// `doubleTap`, optional.
    pub double_tap: Option<TapCounts>,
    /// `tripleTap`, optional.
    pub triple_tap: Option<TapCounts>,
    /// `quadTap`, optional.
    pub quad_tap: Option<TapCounts>,
    /// `dismissAlarm`, optional, per-side counter. On a Pod 4 a double tap
    /// during a vibration stops it inside frank ("dismissing alarm (2
    /// taps)") and `doubleTap` does not move (2026-12-14); this counter is
    /// taken to be the one that does. Unconfirmed on the bed.
    pub dismiss_alarm: Option<TapCounts>,
    /// Keys this crate doesn't know, in wire order.
    pub extra: Vec<(String, String)>,
}

impl DeviceStatus {
    /// Parses a reply body (frame terminator removed). A repeated key takes
    /// the last value, as in free-sleep.
    pub fn parse(body: &[u8]) -> Result<DeviceStatus, StatusError> {
        let mut s = DeviceStatus::default();
        for (key, value) in parse_lines(body)? {
            let bad = |reason: &'static str| StatusError::BadValue {
                key: key.clone(),
                value: value.clone(),
                reason,
            };
            // For ~25 s after the Pod boots frank reports `heatLevelL/R =
            // null`: unknown, not an error that loses the whole status.
            let int = || match value.as_str() {
                "null" => Ok(None),
                v => v.parse::<i32>().map(Some).map_err(|_| bad("expected an integer")),
            };
            let seconds = || {
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(bad("expected whole seconds"));
                }
                value
                    .parse::<u32>()
                    .map_err(|_| bad("seconds out of range"))
            };
            let boolean = || match value.as_str() {
                "true" => Ok(true),
                "false" => Ok(false),
                _ => Err(bad("expected true or false")),
            };
            let taps =
                || TapCounts::from_json(&value).ok_or_else(|| bad("expected {\"l\":n,\"r\":n}"));
            match key.as_str() {
                "tgHeatLevelL" => s.left.target_level = int()?,
                "tgHeatLevelR" => s.right.target_level = int()?,
                "heatLevelL" => s.left.current_level = int()?,
                "heatLevelR" => s.right.current_level = int()?,
                "heatTimeL" => s.left.seconds_remaining = Some(seconds()?),
                "heatTimeR" => s.right.seconds_remaining = Some(seconds()?),
                "sensorLabel" => s.sensor_label = Some(value.clone()),
                "waterLevel" => s.water_level = Some(boolean()?),
                "priming" => s.priming = Some(boolean()?),
                "settings" => {
                    s.settings =
                        Some(Settings::from_hex(value.as_bytes()).map_err(StatusError::Settings)?)
                }
                "doubleTap" => s.double_tap = Some(taps()?),
                "tripleTap" => s.triple_tap = Some(taps()?),
                "quadTap" => s.quad_tap = Some(taps()?),
                "dismissAlarm" => s.dismiss_alarm = Some(taps()?),
                _ => s.extra.push((key.clone(), value.clone())),
            }
        }
        Ok(s)
    }

    pub fn side(&self, side: Side) -> &SideStatus {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    pub fn side_mut(&mut self, side: Side) -> &mut SideStatus {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    /// The cover model from `sensorLabel`.
    pub fn cover_model(&self) -> Option<crate::PodModel> {
        self.sensor_label.as_deref().and_then(crate::cover_model)
    }

    /// Writes the reply body: known keys present, then `extra`.
    ///
    /// The key order is this crate's choice (free-sleep's schema order); the
    /// real order is unverified. The body has no trailing newline.
    pub fn to_body(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        let mut put = |k: &str, v: Option<String>| {
            if let Some(v) = v {
                lines.push(format!("{k}{KEY_VALUE_SEPARATOR}{v}"));
            }
        };
        put(
            "tgHeatLevelR",
            self.right.target_level.map(|v| v.to_string()),
        );
        put(
            "tgHeatLevelL",
            self.left.target_level.map(|v| v.to_string()),
        );
        put(
            "heatTimeL",
            self.left.seconds_remaining.map(|v| v.to_string()),
        );
        put("heatLevelL", self.left.current_level.map(|v| v.to_string()));
        put(
            "heatTimeR",
            self.right.seconds_remaining.map(|v| v.to_string()),
        );
        put(
            "heatLevelR",
            self.right.current_level.map(|v| v.to_string()),
        );
        put("sensorLabel", self.sensor_label.clone());
        put("waterLevel", self.water_level.map(|v| v.to_string()));
        put("priming", self.priming.map(|v| v.to_string()));
        put(
            "settings",
            self.settings
                .as_ref()
                .map(|s| format!("\"{}\"", s.to_hex())),
        );
        put("doubleTap", self.double_tap.map(|t| t.to_json()));
        put("tripleTap", self.triple_tap.map(|t| t.to_json()));
        put("quadTap", self.quad_tap.map(|t| t.to_json()));
        put("dismissAlarm", self.dismiss_alarm.map(|t| t.to_json()));
        for (k, v) in &self.extra {
            put(k, Some(v.clone()));
        }
        lines.join("\n")
    }
}

/// Why a status reply could not be parsed.
#[derive(Debug, Clone, PartialEq)]
pub enum StatusError {
    /// The body is not UTF-8 after this many bytes.
    NotUtf8(usize),
    /// A line (1-based) has no ` = `.
    BadLine { line: usize, text: String },
    /// A known key has a value in the wrong format.
    BadValue {
        key: String,
        value: String,
        reason: &'static str,
    },
    /// The `settings` value did not decode.
    Settings(PayloadError),
}

impl fmt::Display for StatusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StatusError::NotUtf8(n) => write!(f, "status is not UTF-8 after {n} bytes"),
            StatusError::BadLine { line, text } => {
                write!(f, "status line {line} has no \" = \": {text:?}")
            }
            StatusError::BadValue { key, value, reason } => {
                write!(f, "status {key} = {value:?}: {reason}")
            }
            StatusError::Settings(e) => write!(f, "status settings: {e}"),
        }
    }
}

impl std::error::Error for StatusError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PodModel;

    const SAMPLE: &str = "tgHeatLevelR = 5\n\
tgHeatLevelL = -20\n\
heatTimeL = 1560\n\
heatLevelL = -18\n\
heatTimeR = 0\n\
heatLevelR = 3\n\
sensorLabel = 20500-0001-I00-0000ABCD\n\
waterLevel = true\n\
priming = false\n\
settings = \"a461760c62676c0362677204626c62183c\"\n\
doubleTap = {\"l\":1,\"r\":0}\n\
quadTap = {\"l\": 0, \"r\": 7}\n\
dismissAlarm = {\"l\":2,\"r\":0,\"s\":0}\n\
newKey = some = value";

    #[test]
    fn parses_sample() {
        let s = DeviceStatus::parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(s.left.target_level, Some(-20));
        assert_eq!(s.left.current_level, Some(-18));
        assert_eq!(s.left.seconds_remaining, Some(1560));
        assert_eq!(s.left.is_on(), Some(true));
        assert_eq!(s.right.is_on(), Some(false));
        assert_eq!(s.right.target_fahrenheit(), Some(83.875));
        assert_eq!(s.cover_model(), Some(PodModel::Pod4));
        assert_eq!(s.water_level, Some(true));
        assert_eq!(s.priming, Some(false));
        let settings = s.settings.as_ref().unwrap();
        assert_eq!(settings.version, Some(12));
        assert_eq!(settings.led_brightness, Some(60));
        assert_eq!(s.double_tap, Some(TapCounts { left: 1, right: 0 }));
        assert_eq!(s.triple_tap, None);
        assert_eq!(s.quad_tap.unwrap().get(Side::Right), 7);
        assert_eq!(s.dismiss_alarm, Some(TapCounts { left: 2, right: 0 }));
        // Split at the first " = ": the rest stays in the value.
        assert_eq!(s.extra, vec![("newKey".into(), "some = value".into())]);
    }

    #[test]
    fn body_round_trip() {
        let s = DeviceStatus::parse(SAMPLE.as_bytes()).unwrap();
        let again = DeviceStatus::parse(s.to_body().as_bytes()).unwrap();
        assert_eq!(again, s);
        assert!(!s.to_body().ends_with('\n'));
    }

    #[test]
    fn missing_keys_are_none() {
        let s = DeviceStatus::parse(b"heatTimeL = 5\n\n").unwrap();
        assert_eq!(s.left.seconds_remaining, Some(5));
        assert_eq!(s.right, SideStatus::default());
        assert_eq!(s.settings, None);
        assert_eq!(DeviceStatus::parse(b"").unwrap(), DeviceStatus::default());
    }

    #[test]
    fn a_null_level_at_boot_is_unknown() {
        let s = DeviceStatus::parse(b"tgHeatLevelR = 0\nheatLevelR = null\nheatTimeR = 0\nheatLevelL = -3").unwrap();
        assert_eq!(s.right.current_level, None);
        assert_eq!((s.right.target_level, s.right.seconds_remaining), (Some(0), Some(0)));
        assert_eq!(s.left.current_level, Some(-3));
    }

    #[test]
    fn errors() {
        assert!(matches!(
            DeviceStatus::parse(b"a = 1\nnot a pair"),
            Err(StatusError::BadLine { line: 2, .. })
        ));
        assert!(matches!(
            DeviceStatus::parse(b"key=value"),
            Err(StatusError::BadLine { line: 1, .. })
        ));
        for bad in [
            &b"heatLevelL = warm"[..],
            b"heatTimeL = -1",
            b"heatTimeL = ",
            b"waterLevel = yes",
            b"priming = TRUE",
            b"doubleTap = {\"l\":1}",
            b"doubleTap = [1,2]",
        ] {
            assert!(
                matches!(DeviceStatus::parse(bad), Err(StatusError::BadValue { .. })),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
        assert!(matches!(
            DeviceStatus::parse(b"settings = \"zz\""),
            Err(StatusError::Settings(_))
        ));
        assert_eq!(
            DeviceStatus::parse(b"a = \xff"),
            Err(StatusError::NotUtf8(4))
        );
    }

    #[test]
    fn tap_json() {
        assert_eq!(
            TapCounts::from_json("{\"l\":3,\"r\":4,\"x\":9}"),
            Some(TapCounts { left: 3, right: 4 })
        );
        assert_eq!(TapCounts::from_json("{}"), None);
        assert_eq!(TapCounts::from_json("{\"l\":1.5,\"r\":0}"), None);
        let t = TapCounts { left: -1, right: 2 };
        assert_eq!(TapCounts::from_json(&t.to_json()), Some(t));
    }
}
