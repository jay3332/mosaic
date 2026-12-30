//! `min_width`, `max_width`, `min_height` and `max_height`.

use crate::{
    UNLIMITED,
    tree::{at_most, length},
};

/// A least or greatest size.
///
/// It is one number, because a style that is larger than 128 bytes is copied by a call. What has the sign of a negative number isn't a length.
#[derive(Clone, Copy)]
pub struct Limit(f32);

impl Limit {
    /// There is none.
    pub const NONE: Self = Self(f32::NAN);
    /// As large as the content where there is room for it.
    pub const HUG: Self = Self(f32::NEG_INFINITY);

    /// A length. One below 0 counts as 0, and NaN is no limit.
    #[inline]
    #[must_use]
    pub fn px(v: f32) -> Self {
        if v.is_nan() {
            Self::NONE
        } else {
            Self(length(v))
        }
    }

    /// A part of what a size in percent is a part of, 1 for all of it.
    #[inline]
    #[must_use]
    pub fn part(p: f32) -> Self {
        // Also for 0, which has a sign.
        Self(-length(p))
    }

    /// Whether there is one.
    #[inline]
    #[must_use]
    pub fn is_set(self) -> bool {
        !self.0.is_nan()
    }

    /// Whether it is [`Limit::HUG`].
    #[inline]
    #[must_use]
    pub fn is_hug(self) -> bool {
        self.0 == f32::NEG_INFINITY
    }

    /// The length, or NaN if it is none or not a length.
    #[inline]
    #[must_use]
    pub fn length(self) -> f32 {
        if self.0.is_sign_negative() {
            f32::NAN
        } else {
            self.0
        }
    }

    /// The part that it is, unless it is something else.
    #[inline]
    #[must_use]
    pub fn as_part(self) -> Option<f32> {
        (self.0.is_sign_negative() && self.0.is_finite()).then_some(-self.0)
    }

    /// The length that it stands for, or NaN for none. `space` is what it can be a part of, or NaN, and `content` how large the content is.
    #[inline]
    pub(crate) fn resolve(self, space: f32, content: impl FnOnce() -> f32) -> f32 {
        if !self.0.is_sign_negative() {
            self.0
        } else if self.is_hug() {
            content()
        } else {
            at_most(-self.0 * space, UNLIMITED)
        }
    }
}

impl Default for Limit {
    fn default() -> Self {
        Self::NONE
    }
}

impl From<f32> for Limit {
    fn from(v: f32) -> Self {
        Self::px(v)
    }
}

/// Two that aren't set are the same.
impl PartialEq for Limit {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits() || (self.0.is_nan() && other.0.is_nan())
    }
}

impl std::fmt::Debug for Limit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.is_set() {
            f.write_str("none")
        } else if self.is_hug() {
            f.write_str("hug")
        } else if let Some(part) = self.as_part() {
            write!(f, "{}%", part * 100.0)
        } else {
            write!(f, "{}px", self.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_stays_what_it_is() {
        let in_200 = |limit: Limit| limit.resolve(200.0, || 70.0);
        assert_eq!(in_200(Limit::px(40.0)), 40.0);
        assert_eq!(in_200(Limit::px(-40.0)), 0.0);
        assert_eq!(in_200(Limit::px(-0.0)), 0.0);
        assert_eq!(in_200(Limit::part(0.25)), 50.0);
        assert_eq!(in_200(Limit::part(0.0)), 0.0);
        assert_eq!(in_200(Limit::HUG), 70.0);
        assert!(in_200(Limit::NONE).is_nan());
        assert!(in_200(Limit::px(f32::NAN)).is_nan());
        assert!(Limit::part(0.25).resolve(f32::NAN, || 0.0).is_nan());
        assert!(Limit::part(0.0).resolve(f32::NAN, || 0.0).is_nan());
    }

    #[test]
    fn only_a_length_has_a_length() {
        assert_eq!(Limit::px(40.0).length(), 40.0);
        assert_eq!(Limit::px(0.0).length(), 0.0);
        for limit in [Limit::NONE, Limit::HUG, Limit::part(0.0), Limit::part(2.0)] {
            assert!(limit.length().is_nan(), "{limit:?}");
        }
        assert_eq!(Limit::part(0.0).as_part(), Some(0.0));
        assert_eq!(Limit::HUG.as_part(), None);
    }

    #[test]
    fn the_same_is_equal() {
        let all = [
            Limit::NONE,
            Limit::HUG,
            Limit::px(0.0),
            Limit::part(0.0),
            Limit::px(1.0),
            Limit::part(1.0),
        ];
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                assert_eq!(a == b, i == j, "{a:?} and {b:?}");
            }
        }
        assert!(
            all.iter()
                .all(|limit| limit.is_set() != (*limit == Limit::NONE))
        );
    }
}
