//! Where the device is.

use core::fmt;

/// Where the device was at a moment. It is about a person, so nothing prints it.
#[derive(Clone, Copy, PartialEq)]
pub struct Place {
    /// Degrees to the north, WGS 84.
    pub latitude: f64,
    /// Degrees to the east.
    pub longitude: f64,
    /// The radius of a circle around it in which the device most likely is, in meters.
    pub accuracy: f64,
    /// When it was measured, in milliseconds since 1970.
    pub at: f64,
}

impl fmt::Debug for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Place(•••)")
    }
}

impl Place {
    /// None for numbers that aren't a place. What isn't known about it is the worst that can be.
    pub fn checked(latitude: f64, longitude: f64, accuracy: f64, at: f64) -> Option<Self> {
        let is_place = latitude.abs() <= 90.0 && longitude.abs() <= 180.0 && at.is_finite();
        let is_known = accuracy >= 0.0 && accuracy < HALF_WAY_AROUND;
        is_place.then_some(Self {
            latitude,
            longitude,
            accuracy: if is_known { accuracy } else { HALF_WAY_AROUND },
            at,
        })
    }
}

/// The farthest that two places on earth can be from each other, in meters.
const HALF_WAY_AROUND: f64 = 20_037_508.0;

/// Why nobody says where the device is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoLocation {
    /// The person or the system has said no.
    Refused,
    /// There is nothing here that knows it.
    Unsupported,
    /// It isn't found, or is switched off.
    Unavailable,
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    #[test]
    fn nobody_sees_a_place() {
        let place = Place::checked(59.3, 18.1, 10.0, 1.0);
        assert_eq!(std::format!("{place:?}"), "Some(Place(•••))");
        assert_eq!(Place::checked(91.0, 0.0, 1.0, 1.0), None);
        assert_eq!(Place::checked(f64::NAN, 0.0, 1.0, 1.0), None);
        let unknown = Place::checked(1.0, 1.0, f64::MAX, 1.0).expect("a place");
        assert_eq!(unknown.accuracy, HALF_WAY_AROUND);
    }
}
