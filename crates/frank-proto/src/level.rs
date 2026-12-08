//! Temperature levels, durations and Pod model detection.

use std::fmt;

/// A side's heating or cooling level, -100 to 100. 0 is neutral (82.5 °F).
///
/// From free-sleep: °F = 82.5 + level / 100 × 27.5, so -100 is 55 °F and
/// 100 is 110 °F. The mapping is free-sleep's; whether `frank` itself treats
/// the level as a temperature this way is unverified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Level(i8);

impl Level {
    pub const MIN: Level = Level(-100);
    pub const MAX: Level = Level(100);
    pub const NEUTRAL: Level = Level(0);

    /// `None` outside -100 to 100.
    pub fn new(level: i32) -> Option<Level> {
        (-100..=100).contains(&level).then_some(Level(level as i8))
    }

    /// Clamps into -100 to 100.
    pub fn clamped(level: i32) -> Level {
        Level(level.clamp(-100, 100) as i8)
    }

    pub fn get(self) -> i32 {
        i32::from(self.0)
    }

    /// Exact temperature in °F.
    pub fn fahrenheit(self) -> f64 {
        level_to_fahrenheit(self.get())
    }

    /// Exact temperature in °C.
    pub fn celsius(self) -> f64 {
        fahrenheit_to_celsius(self.fahrenheit())
    }

    /// The level for a temperature in °F, rounded to the nearest level the
    /// way free-sleep's `calculateLevelFromF` does (half rounds up).
    /// `None` when the result is outside -100 to 100 or not finite.
    pub fn from_fahrenheit(f: f64) -> Option<Level> {
        let level = js_round((f - 82.5) / 27.5 * 100.0);
        if !level.is_finite() {
            return None;
        }
        Level::new(level as i32)
    }

    /// The level for a temperature in °C. See [`Level::from_fahrenheit`].
    pub fn from_celsius(c: f64) -> Option<Level> {
        Level::from_fahrenheit(c * 9.0 / 5.0 + 32.0)
    }

    /// The argument string for `TEMP_LEVEL_*`.
    pub fn to_arg(self) -> String {
        self.0.to_string()
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// °F for any level number, without a range check. Status replies are
/// parsed as plain integers, so this works on values outside -100 to 100.
pub fn level_to_fahrenheit(level: i32) -> f64 {
    82.5 + f64::from(level) / 100.0 * 27.5
}

/// °F rounded to a whole degree, as free-sleep shows it (half rounds up,
/// so level 0 shows 83 °F).
pub fn level_to_fahrenheit_rounded(level: i32) -> i32 {
    js_round(level_to_fahrenheit(level)) as i32
}

pub fn fahrenheit_to_celsius(f: f64) -> f64 {
    (f - 32.0) * 5.0 / 9.0
}

/// JavaScript's `Math.round`: halves round towards positive infinity.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// The `*_TEMP_DURATION` argument free-sleep sends to turn a side on: 12 hours.
pub const DURATION_ON_SECONDS: u32 = 43_200;
/// The `*_TEMP_DURATION` argument that turns a side off.
pub const DURATION_OFF_SECONDS: u32 = 0;

/// Which side of the bed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Left, Side::Right];
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Side::Left => "left",
            Side::Right => "right",
        })
    }
}

/// Pod generation, as far as the labels tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PodModel {
    Pod3,
    Pod4,
    /// free-sleep's thresholds for Pod 5 are a guess taken from a Discord
    /// message, so a `Pod5` result is unverified.
    Pod5,
}

impl fmt::Display for PodModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PodModel::Pod3 => "Pod 3",
            PodModel::Pod4 => "Pod 4",
            PodModel::Pod5 => "Pod 5",
        })
    }
}

/// The hardware revision: the third `-`-separated field of a label, trimmed.
pub fn label_revision(label: &str) -> Option<&str> {
    label.trim().split('-').nth(2).map(str::trim)
}

/// The cover's model, from `sensorLabel` in a `DEVICE_STATUS` reply.
///
/// Compares the revision as a string, as free-sleep does: `>= J00` is Pod 5
/// (guessed), `>= I00` Pod 4, `>= H00` Pod 3, anything lower is unknown.
pub fn cover_model(sensor_label: &str) -> Option<PodModel> {
    let rev = label_revision(sensor_label)?;
    if rev >= "J00" {
        Some(PodModel::Pod5)
    } else if rev >= "I00" {
        Some(PodModel::Pod4)
    } else if rev >= "H00" {
        Some(PodModel::Pod3)
    } else {
        None
    }
}

/// The hub's model, from the contents of the `device-label` file
/// (`/persistent/deviceinfo/device-label` on a Pod 4 and later).
///
/// `>= G53` is Pod 5 (guessed), `>= G00` Pod 4. free-sleep calls anything
/// lower a Pod 3 only if the label lives at `/deviceinfo/device-label`; that
/// is a file-path check this crate can't make, so lower revisions give `None`.
pub fn hub_model(device_label: &str) -> Option<PodModel> {
    let rev = label_revision(device_label)?;
    if rev >= "G53" {
        Some(PodModel::Pod5)
    } else if rev >= "G00" {
        Some(PodModel::Pod4)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_range() {
        assert_eq!(Level::new(-100), Some(Level::MIN));
        assert_eq!(Level::new(100), Some(Level::MAX));
        assert_eq!(Level::new(101), None);
        assert_eq!(Level::new(-101), None);
        assert_eq!(Level::clamped(500), Level::MAX);
        assert_eq!(Level::clamped(-500), Level::MIN);
        assert_eq!(Level::new(-42).unwrap().to_arg(), "-42");
    }

    #[test]
    fn fahrenheit_mapping() {
        assert_eq!(Level::MIN.fahrenheit(), 55.0);
        assert_eq!(Level::NEUTRAL.fahrenheit(), 82.5);
        assert_eq!(Level::MAX.fahrenheit(), 110.0);
        assert_eq!(Level::new(50).unwrap().fahrenheit(), 96.25);
        assert!((Level::MIN.celsius() - 12.777_777).abs() < 1e-4);
        assert!((Level::MAX.celsius() - 43.333_333).abs() < 1e-4);
    }

    #[test]
    fn rounding_matches_free_sleep() {
        // free-sleep's calculateTempInF: 0 -> 83, -100 -> 55, 100 -> 110.
        assert_eq!(level_to_fahrenheit_rounded(0), 83);
        assert_eq!(level_to_fahrenheit_rounded(-100), 55);
        assert_eq!(level_to_fahrenheit_rounded(100), 110);
        // -2 -> 81.95 -> 82; 2 -> 83.05 -> 83.
        assert_eq!(level_to_fahrenheit_rounded(-2), 82);
        assert_eq!(level_to_fahrenheit_rounded(2), 83);
    }

    #[test]
    fn from_temperature() {
        assert_eq!(Level::from_fahrenheit(55.0), Some(Level::MIN));
        assert_eq!(Level::from_fahrenheit(110.0), Some(Level::MAX));
        assert_eq!(Level::from_fahrenheit(82.5), Some(Level::NEUTRAL));
        // 86 °F -> 12.727 -> 13, as free-sleep computes it.
        assert_eq!(Level::from_fahrenheit(86.0).unwrap().get(), 13);
        assert_eq!(Level::from_fahrenheit(111.0), None);
        assert_eq!(Level::from_fahrenheit(f64::NAN), None);
        assert_eq!(Level::from_celsius(28.0555).unwrap().get(), 0);
        for l in -100..=100 {
            let level = Level::new(l).unwrap();
            assert_eq!(Level::from_fahrenheit(level.fahrenheit()), Some(level));
            assert_eq!(Level::from_celsius(level.celsius()), Some(level));
        }
    }

    #[test]
    fn cover_detection() {
        assert_eq!(cover_model("20500-0000-H00-00001"), Some(PodModel::Pod3));
        assert_eq!(cover_model("20500-0000-H99-00001"), Some(PodModel::Pod3));
        assert_eq!(cover_model("20500-0000-I00-00001"), Some(PodModel::Pod4));
        assert_eq!(cover_model("20500-0000-I10-00001"), Some(PodModel::Pod4));
        assert_eq!(cover_model("20500-0000-J00-00001"), Some(PodModel::Pod5));
        assert_eq!(cover_model("20500-0000-G99-00001"), None);
        assert_eq!(cover_model("no-dashes"), None);
        assert_eq!(cover_model(""), None);
    }

    #[test]
    fn hub_detection() {
        assert_eq!(hub_model("x-y-G00-z\n"), Some(PodModel::Pod4));
        assert_eq!(hub_model("x-y-G52-z"), Some(PodModel::Pod4));
        assert_eq!(hub_model("x-y-G53-z"), Some(PodModel::Pod5));
        assert_eq!(hub_model("x-y-H00-z"), Some(PodModel::Pod5));
        assert_eq!(hub_model("x-y-F99-z"), None);
        assert_eq!(hub_model("x-y"), None);
        assert_eq!(label_revision(" a-b-G10 \n"), Some("G10"));
    }
}
