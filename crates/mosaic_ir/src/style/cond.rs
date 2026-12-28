//! Conditions of rules, with what programs compute in slots.

use std::hash::{Hash, Hasher};

use mosaic_abi::Interaction;

/// When a rule applies.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Cond {
    /// Something about the node itself.
    Interaction(Interaction),
    /// The theme in use is a dark one.
    Dark,
    /// The person asked for less motion.
    ReducedMotion,
    /// The main pointer can hover: it is no finger.
    CanHover,
    /// The width given to the root node of the component is in this range.
    SelfWidth(Widths),
    /// The width of the window is in this range.
    WindowWidth(Widths),
    /// This slot holds `true`.
    Slot(u8),
    /// Doesn't hold.
    Not(Box<Self>),
    /// All hold. Always true if there are none.
    All(Vec<Self>),
    /// One holds. Never true if there are none.
    Any(Vec<Self>),
}

impl Cond {
    /// Always holds.
    pub const fn always() -> Self {
        Self::All(Vec::new())
    }

    /// Never holds.
    pub const fn never() -> Self {
        Self::Any(Vec::new())
    }

    /// Whether it holds in every case, written as [`Cond::always`]. The functions here leave no other form of it.
    pub fn is_always(&self) -> bool {
        matches!(self, Self::All(parts) if parts.is_empty())
    }

    /// Whether it holds in no case, written as [`Cond::never`]. The functions here leave no other form of it.
    pub fn is_never(&self) -> bool {
        matches!(self, Self::Any(parts) if parts.is_empty())
    }

    /// Holds when this doesn't.
    #[must_use]
    pub fn negated(self) -> Self {
        match self {
            Self::Not(inner) => *inner,
            _ if self.is_always() => Self::never(),
            _ if self.is_never() => Self::always(),
            _ => Self::Not(Box::new(self)),
        }
    }

    /// Holds when all of these do.
    pub fn all(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut all = Vec::new();
        for part in parts {
            match part {
                part if part.is_never() => return part,
                Self::All(inner) => inner.into_iter().for_each(|c| add(&mut all, c)),
                part => add(&mut all, part),
            }
        }
        match all.len() {
            1 => all.remove(0),
            _ => Self::All(all),
        }
    }

    /// Holds when one of these does.
    pub fn any(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut any = Vec::new();
        for part in parts {
            match part {
                part if part.is_always() => return part,
                Self::Any(inner) => inner.into_iter().for_each(|c| add(&mut any, c)),
                part => add(&mut any, part),
            }
        }
        match any.len() {
            1 => any.remove(0),
            _ => Self::Any(any),
        }
    }

    /// Calls `f` for it and every condition inside.
    pub fn each(&self, f: &mut dyn FnMut(&Self)) {
        f(self);
        match self {
            Self::Not(c) => c.each(f),
            Self::All(cs) | Self::Any(cs) => cs.iter().for_each(|c| c.each(f)),
            _ => {}
        }
    }
}

fn add(parts: &mut Vec<Cond>, part: Cond) {
    if !parts.contains(&part) {
        parts.push(part);
    }
}

/// A range of widths in px. The scene has widths as `f32`; the bounds are such that an `f32` is in this range exactly if it is in the one that the
/// program has.
#[derive(Clone, Copy, Debug)]
pub struct Widths {
    /// The least width, `-inf` if there is none.
    pub from: f32,
    /// All widths are less than this, `inf` if there is no such limit.
    pub below: f32,
}

impl Widths {
    /// The range for bounds in a program.
    pub fn new(from: Option<f64>, below: Option<f64>) -> Self {
        // No width is at least NaN, or less.
        if from.is_some_and(f64::is_nan) || below.is_some_and(f64::is_nan) {
            return Self {
                from: f32::INFINITY,
                below: f32::NEG_INFINITY,
            };
        }
        Self {
            from: from.map_or(f32::NEG_INFINITY, up),
            below: below.map_or(f32::INFINITY, up),
        }
    }

    /// Whether a width, which is always finite, is in the range.
    pub fn contains(self, width: f32) -> bool {
        width >= self.from && width < self.below
    }

    /// Whether no width is in the range.
    pub fn is_empty(self) -> bool {
        self.from >= self.below
    }

    fn bits(self) -> (u32, u32) {
        (self.from.to_bits(), self.below.to_bits())
    }
}

impl PartialEq for Widths {
    fn eq(&self, other: &Self) -> bool {
        self.bits() == other.bits()
    }
}

impl Eq for Widths {}

impl Hash for Widths {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.bits().hash(state);
    }
}

/// The least `f32` that isn't less than `x`.
fn up(x: f64) -> f32 {
    let near = x as f32;
    let up = if f64::from(near) < x {
        near.next_up()
    } else {
        near
    };
    // One zero is enough.
    up + 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplifies() {
        let (hovered, slot) = (Cond::Interaction(Interaction::Hovered), Cond::Slot(3));
        let (always, never) = (Cond::always(), Cond::never());
        assert_eq!(Cond::all([hovered.clone(), always.clone()]), hovered);
        assert_eq!(Cond::any([hovered.clone(), never.clone()]), hovered);
        assert!(Cond::all([hovered.clone(), never.clone()]).is_never());
        assert!(Cond::any([hovered.clone(), always.clone()]).is_always());
        assert!(Cond::all([]).is_always());
        assert!(Cond::any([]).is_never());
        assert_eq!(always.negated(), never);
        assert_eq!(hovered.clone().negated().negated(), hovered);
        assert_eq!(
            Cond::all([
                Cond::all([hovered.clone(), slot.clone()]),
                hovered.clone(),
                Cond::Dark
            ]),
            Cond::All(vec![hovered, slot, Cond::Dark])
        );
    }

    #[test]
    fn ranges_agree_with_exact_ones() {
        for bound in [
            600.0,
            600.1,
            0.1,
            0.0,
            -0.0,
            1e9 + 0.5,
            1e300,
            1e-60,
            f64::INFINITY,
        ] {
            let near = bound as f32;
            let widths = [near.next_down(), near, near.next_up(), 0.0, f32::MAX];
            for width in widths.into_iter().filter(|width| width.is_finite()) {
                let exact = f64::from(width);
                let from = Widths::new(Some(bound), None);
                assert_eq!(from.contains(width), exact >= bound, "{width} >= {bound}");
                let below = Widths::new(None, Some(bound));
                assert_eq!(below.contains(width), exact < bound, "{width} < {bound}");
            }
        }
        assert!(Widths::new(Some(f64::NAN), None).is_empty());
        assert!(Widths::new(None, Some(f64::NAN)).is_empty());
        assert!(Widths::new(Some(5.0), Some(5.0)).is_empty());
        assert_eq!(Widths::new(Some(-0.0), None), Widths::new(Some(0.0), None));
    }
}
