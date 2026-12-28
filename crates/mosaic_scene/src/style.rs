//! Styles: what a node looks like, as data that many nodes share.

use mosaic_abi::{Interaction, PropId};

use crate::Value;

/// A style of a node, or one that a call site adds to the root node of a component.
///
/// Rules win over the base, and later rules over earlier ones.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct StyleDef {
    /// Values that always apply, sorted by property, each at most once.
    pub base: Vec<(PropId, StyleValue)>,
    /// Values that apply under a condition.
    pub rules: Vec<StyleRule>,
}

/// `when c { … }`
#[derive(Clone, Debug, PartialEq)]
pub struct StyleRule {
    /// When it applies.
    pub cond: Cond,
    /// Sorted by property, each at most once.
    pub values: Vec<(PropId, StyleValue)>,
}

/// Where a value in a style comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum StyleValue {
    /// Always this.
    Const(Value),
    /// This entry of the current theme.
    Token(u32),
    /// What the program last gave this node with [`crate::Scene::set`].
    Slot(u8),
}

/// A condition of a rule.
#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    /// Something about the node itself.
    Interaction(Interaction),
    /// The theme in use is the dark one.
    Dark,
    /// The person asked for less motion.
    ReducedMotion,
    /// The main pointer can hover.
    CanHover,
    /// The width of the node's component is in this range: at least, below. The component's root is the nearest node
    /// from here outward that was created with [`crate::Scene::watch_size`], or else the window.
    SelfWidth(f32, f32),
    /// The same for the window.
    WindowWidth(f32, f32),
    /// A `bool` that the program computes.
    Slot(u8),
    /// Doesn't hold.
    Not(Box<Cond>),
    /// All hold.
    All(Vec<Cond>),
    /// One holds.
    Any(Vec<Cond>),
}

/// What a condition can ask about.
pub trait Facts {
    /// Something about the node itself.
    fn interaction(&self, what: Interaction) -> bool;
    /// Dark theme.
    fn dark(&self) -> bool;
    /// Less motion.
    fn reduced_motion(&self) -> bool;
    /// A pointer that can hover.
    fn can_hover(&self) -> bool;
    /// Width of the node's component.
    fn self_width(&self) -> f32;
    /// Width of the window.
    fn window_width(&self) -> f32;
    /// A slot that holds a `bool`; false until it is set.
    fn slot(&self, index: u8) -> bool;
}

impl Cond {
    /// Whether it holds.
    pub fn holds(&self, facts: &impl Facts) -> bool {
        match self {
            Self::Interaction(what) => facts.interaction(*what),
            Self::Dark => facts.dark(),
            Self::ReducedMotion => facts.reduced_motion(),
            Self::CanHover => facts.can_hover(),
            Self::SelfWidth(from, below) => (*from..*below).contains(&facts.self_width()),
            Self::WindowWidth(from, below) => (*from..*below).contains(&facts.window_width()),
            Self::Slot(index) => facts.slot(*index),
            Self::Not(c) => !c.holds(facts),
            Self::All(cs) => cs.iter().all(|c| c.holds(facts)),
            Self::Any(cs) => cs.iter().any(|c| c.holds(facts)),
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

impl StyleDef {
    /// How many slots nodes with this style have.
    pub fn slots(&self) -> usize {
        let mut count = 0;
        let mut note = |index: u8| count = count.max(usize::from(index) + 1);
        for (_, value) in self
            .base
            .iter()
            .chain(self.rules.iter().flat_map(|r| &r.values))
        {
            if let StyleValue::Slot(index) = value {
                note(*index);
            }
        }
        for rule in &self.rules {
            rule.cond.each(&mut |c| {
                if let Cond::Slot(index) = c {
                    note(*index);
                }
            });
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Hovered(bool);
    impl Facts for Hovered {
        fn interaction(&self, what: Interaction) -> bool {
            self.0 && what == Interaction::Hovered
        }
        fn dark(&self) -> bool {
            false
        }
        fn reduced_motion(&self) -> bool {
            false
        }
        fn can_hover(&self) -> bool {
            true
        }
        fn self_width(&self) -> f32 {
            600.0
        }
        fn window_width(&self) -> f32 {
            1200.0
        }
        fn slot(&self, index: u8) -> bool {
            index == 1
        }
    }

    #[test]
    fn conditions() {
        let hovered = || Cond::Interaction(Interaction::Hovered);
        assert!(hovered().holds(&Hovered(true)) && !hovered().holds(&Hovered(false)));
        assert!(Cond::SelfWidth(600.0, 601.0).holds(&Hovered(false)));
        assert!(!Cond::SelfWidth(0.0, 600.0).holds(&Hovered(false)));
        assert!(Cond::WindowWidth(0.0, f32::INFINITY).holds(&Hovered(false)));
        assert!(
            Cond::All(vec![Cond::Slot(1), Cond::Not(Box::new(Cond::Dark))]).holds(&Hovered(false))
        );
        assert!(
            Cond::All(vec![]).holds(&Hovered(false)) && !Cond::Any(vec![]).holds(&Hovered(true))
        );
    }

    #[test]
    fn slot_count_includes_conditions() {
        let def = StyleDef {
            base: vec![(PropId::Width, StyleValue::Slot(2))],
            rules: vec![StyleRule {
                cond: Cond::Not(Box::new(Cond::Slot(4))),
                values: vec![(PropId::Opacity, StyleValue::Slot(3))],
            }],
        };
        assert_eq!(def.slots(), 5);
        assert_eq!(StyleDef::default().slots(), 0);
    }
}
