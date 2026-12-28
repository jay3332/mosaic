//! Clocks of other places, such as those in `Europe/Vienna`.
//!
//! Every system knows them all and keeps them up to date, so no table is in a program. Unix has a file for each place, in the form of
//! RFC 9636. Android has all of these files in one, and Windows answers with functions of ICU.

mod table;
#[cfg(windows)]
mod windows;

/// How many milliseconds the clocks of a place are ahead of UTC at a moment, which is in milliseconds since 1970. `None` if the system doesn't know
/// the place, or has no table of them, and for a moment that no calendar has.
pub fn offset(zone: &str, at: f64) -> Option<f64> {
    /// What `Date` of JavaScript can have, so that all targets agree.
    const LAST: f64 = 8.64e15;
    // `is_name` keeps out what would be another file.
    if !is_name(zone) || at.is_nan() || at.abs() > LAST {
        return None;
    }
    found(zone, at)
}

/// Whether a text has the form of a name such as `America/Port-au-Prince` or `Etc/GMT+5`.
fn is_name(zone: &str) -> bool {
    let is_part = |part: &str| {
        part.starts_with(|c: char| c.is_ascii_alphabetic())
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_+-".contains(&c))
    };
    zone.len() <= 64 && zone.split('/').all(is_part)
}

#[cfg(not(windows))]
fn found(zone: &str, at: f64) -> Option<f64> {
    /// Where systems have the files, the usual place first.
    const FOLDERS: [&str; 4] = [
        "/usr/share/zoneinfo",
        "/var/db/timezone/zoneinfo",
        "/usr/lib/zoneinfo",
        "/etc/zoneinfo",
    ];
    /// Those of Android.
    const PACKED: [&str; 3] = [
        "/apex/com.android.tzdata/etc/tz/tzdata",
        "/data/misc/zoneinfo/current/tzdata",
        "/system/usr/share/zoneinfo/tzdata",
    ];
    let seconds = (at / 1000.0).floor() as i64;
    let read = |bytes: &[u8]| Some(table::offset(bytes, seconds)? as f64 * 1000.0);
    let own = FOLDERS
        .iter()
        .filter_map(|folder| std::fs::read(format!("{folder}/{zone}")).ok());
    own.into_iter().find_map(|bytes| read(&bytes)).or_else(|| {
        let mut all = PACKED.iter().filter_map(|path| std::fs::read(path).ok());
        all.find_map(|bytes| read(table::of_packed(&bytes, zone)?))
    })
}

#[cfg(windows)]
fn found(zone: &str, at: f64) -> Option<f64> {
    windows::offset(zone, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-01-15 12:00 UTC, and half a year later.
    const WINTER: f64 = 1_768_478_400_000.0;
    const SUMMER: f64 = 1_784_116_800_000.0;
    const HOUR: f64 = 3_600_000.0;

    #[test]
    fn names_of_places() {
        for name in [
            "UTC",
            "Europe/Vienna",
            "America/Argentina/Ushuaia",
            "Etc/GMT+5",
        ] {
            assert!(is_name(name), "{name}");
        }
        for name in [
            "",
            "/etc/passwd",
            "../a",
            "Europe/",
            "a//b",
            "+01:00",
            "a b",
        ] {
            assert!(!is_name(name), "{name}");
        }
    }

    #[test]
    fn clocks_of_places() {
        // A small system can be without them.
        if offset("Europe/Vienna", WINTER).is_none() {
            return;
        }
        assert_eq!(offset("Europe/Vienna", WINTER), Some(HOUR));
        assert_eq!(offset("Europe/Vienna", SUMMER), Some(2.0 * HOUR));
        assert_eq!(offset("America/New_York", SUMMER), Some(-4.0 * HOUR));
        assert_eq!(offset("Asia/Kolkata", SUMMER), Some(5.5 * HOUR));
        assert_eq!(offset("Australia/Sydney", WINTER), Some(11.0 * HOUR));
        assert_eq!(offset("Europe/Nowhere", WINTER), None);
        assert_eq!(offset("Europe/Vienna", f64::NAN), None);
        assert_eq!(offset("Europe/Vienna", 1e17), None);
    }
}
