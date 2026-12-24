//! Versions and the tags that name them.

use std::fmt;

/// The version of a package: `2.1.0`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Version {
    /// Versions with the same one are compatible.
    pub major: u32,
    /// Grows with every addition.
    pub minor: u32,
    /// Grows with every correction.
    pub patch: u32,
}

impl Version {
    /// Makes a version.
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Reads all three numbers, as `version` of a package has them.
    pub fn parse(text: &str) -> Option<Self> {
        (text.split('.').count() == 3)
            .then(|| Self::parse_short(text))
            .flatten()
    }

    /// Reads one, two or three numbers, as in a dependency. Missing ones are 0.
    pub fn parse_short(text: &str) -> Option<Self> {
        let mut numbers = [0; 3];
        let mut parts = text.split('.');
        for (at, number) in numbers.iter_mut().enumerate() {
            let Some(part) = parts.next() else {
                if at == 0 {
                    return None;
                }
                break;
            };
            let is_plain = part.bytes().all(|b| b.is_ascii_digit());
            if !is_plain || part.len() > 1 && part.starts_with('0') {
                return None;
            }
            *number = part.parse().ok()?;
        }
        let [major, minor, patch] = numbers;
        parts
            .next()
            .is_none()
            .then(|| Self::new(major, minor, patch))
    }

    /// The version that a tag names.
    pub fn of_tag(tag: &str) -> Option<Self> {
        Self::parse_short(tag.strip_prefix('v').unwrap_or(tag))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}
