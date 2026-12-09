//! Converting between `frank` levels (-100 to 100) and water temperature.
//!
//! **Provisional calibration**, from three points measured on a Pod 4 on
//! 2026-12-08 (`captures/2026-12-08/nats/FINDINGS.md`): level 0 → 27.0 °C,
//! +50 → 36.2 °C, −50 → 21.0 °C, and −20 → 24.6 °C from the cutover probe. The scale is not symmetric, so warm and cool
//! levels get their own slope. Levels beyond ±50 are extrapolated.

const ZERO_C: f64 = 27.0;
const WARM_C_PER_LEVEL: f64 = (36.2 - ZERO_C) / 50.0;
const COOL_C_PER_LEVEL: f64 = (ZERO_C - 21.0) / 50.0;

/// Water temperature in °C for a level. Used once the hub sends commands.
#[must_use]
#[allow(dead_code)]
pub fn celsius(level: i32) -> f64 {
    let l = f64::from(level.clamp(-100, 100));
    if l >= 0.0 {
        ZERO_C + l * WARM_C_PER_LEVEL
    } else {
        ZERO_C + l * COOL_C_PER_LEVEL
    }
}

/// The level, -100 to 100, closest to a water temperature in °C.
#[must_use]
pub fn level(celsius: f64) -> i32 {
    let d = celsius - ZERO_C;
    let l = if d >= 0.0 {
        d / WARM_C_PER_LEVEL
    } else {
        d / COOL_C_PER_LEVEL
    };
    // The clamp keeps the cast in range.
    #[allow(clippy::cast_possible_truncation)]
    let l = l.round().clamp(-100.0, 100.0) as i32;
    l
}

/// Like [`level`], rounded to the nearest step of 10: the app's −10 to +10
/// scale. Used for a side's set point, which the app only moves in steps.
#[must_use]
pub fn step_level(celsius: f64) -> i32 {
    (f64::from(level(celsius)) / 10.0).round() as i32 * 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_points() {
        assert_eq!(celsius(0), 27.0);
        assert!((celsius(50) - 36.2).abs() < 1e-9);
        assert!((celsius(-50) - 21.0).abs() < 1e-9);
    }

    #[test]
    fn measured_targets_map_to_app_steps() {
        // frzTherm targets seen for app levels 0, +5 and -5.
        assert_eq!(step_level(27.18), 0);
        assert_eq!(step_level(36.12), 50);
        assert_eq!(step_level(36.24), 50);
        assert_eq!(step_level(21.0), -50);
        // Cutover probe: level -20 set directly over dac.sock.
        assert_eq!(step_level(24.6), -20);
    }

    #[test]
    fn round_trips_and_clamps() {
        for l in -100..=100 {
            assert_eq!(level(celsius(l)), l);
        }
        assert_eq!(level(80.0), 100);
        assert_eq!(level(-5.0), -100);
        assert_eq!(celsius(500), celsius(100));
    }
}
