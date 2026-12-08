//! Formatting Unix timestamps without a date library.

/// Formats Unix seconds as UTC, `YYYY-MM-DDTHH:MM:SSZ`, with milliseconds when
/// the value has a fraction. Non-finite values print as `invalid`.
pub fn format_unix(secs: f64) -> String {
    if !secs.is_finite() || secs.abs() > 1e14 {
        return "invalid".to_owned();
    }
    let whole = secs.floor();
    let millis = ((secs - whole) * 1000.0).round() as i64;
    let (whole, millis) = if millis == 1000 {
        (whole as i64 + 1, 0)
    } else {
        (whole as i64, millis)
    };
    let days = whole.div_euclid(86_400);
    let rem = whole.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let time = format!("{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60);
    if secs.fract() == 0.0 {
        format!("{y:04}-{m:02}-{d:02}T{time}Z")
    } else {
        format!("{y:04}-{m:02}-{d:02}T{time}.{millis:03}Z")
    }
}

/// Days since 1970-01-01 to a proleptic Gregorian date. Howard Hinnant's
/// `civil_from_days` algorithm.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::format_unix;

    #[test]
    fn known_dates() {
        assert_eq!(format_unix(0.0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix(1_736_506_822.0), "2025-01-10T11:00:22Z");
        assert_eq!(format_unix(951_782_400.0), "2000-02-29T00:00:00Z");
        assert_eq!(format_unix(-1.0), "1969-12-31T23:59:59Z");
        assert_eq!(format_unix(1.25), "1970-01-01T00:00:01.250Z");
        assert_eq!(format_unix(1.9999), "1970-01-01T00:00:02.000Z");
        assert_eq!(format_unix(f64::NAN), "invalid");
    }
}
