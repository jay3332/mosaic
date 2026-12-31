//! Styles prepared for quick lookup.
//!
//! A node has one or more style layers. Each combination of layers in use is a [`Stack`], made once and shared by all
//! nodes that have it: a flat list of entries, grouped by what has to be redone when they change, weakest first.
//! Computed values that depend on nothing but the stack, the theme and which rules hold are kept there and shared too.

use std::rc::Rc;

use mosaic_abi::PropId;
use mosaic_layout::LayoutStyle;

use crate::look::{Inherited, Look};
use crate::node::dirty;
use crate::{Cond, StyleDef, StyleValue, Value};

/// Names a style of a [`crate::Scene`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StyleId(pub(crate) u32);

/// Properties that are computed together. The numbers are those of the bits in [`dirty`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Group {
    /// Fields of [`LayoutStyle`].
    Layout,
    /// Fields of [`Look`].
    Look,
    /// Fields of [`Inherited`].
    Inherited,
    /// What only some kinds of nodes have, such as text.
    Content,
    /// Everything else. Looked up when someone asks.
    Meaning,
}

pub(crate) const GROUPS: usize = 5;

impl Group {
    pub const fn of(prop: PropId) -> Self {
        use PropId as P;
        match prop {
            P::Width | P::Height | P::MinWidth | P::MaxWidth | P::MinHeight | P::MaxHeight => {
                Self::Layout
            }
            P::MinWidthSize | P::MaxWidthSize | P::MinHeightSize | P::MaxHeightSize => Self::Layout,
            P::Fill | P::Aspect | P::AlignSelf | P::ColumnSpan | P::RowSpan | P::Sticky => {
                Self::Layout
            }
            P::PadTop | P::PadEnd | P::PadBottom | P::PadStart | P::Gap | P::LineGap => {
                Self::Layout
            }
            P::Align | P::Justify | P::Columns | P::Rows | P::Axis | P::Clip => Self::Layout,
            P::BorderTop | P::BorderEnd | P::BorderBottom | P::BorderStart => Self::Layout,
            P::OffsetX | P::OffsetY | P::OffsetXPart | P::OffsetYPart => Self::Look,
            P::Z | P::Background | P::Scrim | P::Shadow => Self::Look,
            P::BorderTopColor
            | P::BorderEndColor
            | P::BorderBottomColor
            | P::BorderStartColor
            | P::BorderTopStyle
            | P::BorderEndStyle
            | P::BorderBottomStyle
            | P::BorderStartStyle => Self::Look,
            P::RadiusTopStart
            | P::RadiusTopEnd
            | P::RadiusBottomEnd
            | P::RadiusBottomStart
            | P::Opacity
            | P::Blur
            | P::BackdropBlur => Self::Look,
            P::Blend | P::Scale | P::Rotate | P::TransformOrigin => Self::Look,
            P::Color | P::Font | P::TextAlign | P::FocusRing | P::Theme | P::Direction => {
                Self::Inherited
            }
            P::Lazy | P::StickToEnd | P::Anchor | P::HoverOnly | P::Modal => Self::Content,
            P::ScrollGoal | P::ScrollX | P::ScrollY | P::ScrollName | P::ScrollAlign => {
                Self::Content
            }
            P::Text | P::Overflow | P::MaxLines | P::Underline | P::Strikethrough => Self::Content,
            P::TextDirection | P::Wrap | P::Raise | P::Mirror => Self::Content,
            P::Value | P::Placeholder | P::Multiline | P::Secure => Self::Content,
            P::CaretColor | P::SelectionColor | P::PlaceholderColor => Self::Content,
            P::SelectionStart | P::SelectionEnd | P::CaretFirst | P::EnterSubmits => Self::Content,
            P::Source | P::Fit | P::Data | P::StrokeWidth => Self::Content,
            P::At
            | P::Picture
            | P::Follow
            | P::InFront
            | P::Turn
            | P::Tilt
            | P::Roll
            | P::Origin
            | P::Shape
            | P::Material
            | P::Beam
            | P::Path => Self::Content,
            P::Room | P::Playing | P::Poses | P::Tints | P::Materials | P::Called => Self::Content,
            P::Middle | P::Distance | P::Parallel | P::Environment => Self::Content,
            _ => Self::Meaning,
        }
    }
}

/// Where the value of an entry comes from. Like [`StyleValue`], with slots counted over all layers.
#[derive(Clone, Debug)]
pub(crate) enum Source {
    Const(Value),
    Token(u32),
    Slot(u16),
}

impl Source {
    /// The value now. What was never set is unset.
    pub fn read<'a>(&'a self, slots: &'a [Value], tokens: &'a [Value]) -> &'a Value {
        const UNSET: Value = Value::Unset;
        match self {
            Self::Const(value) => value,
            Self::Token(n) => tokens.get(*n as usize).unwrap_or(&UNSET),
            Self::Slot(n) => slots.get(usize::from(*n)).unwrap_or(&UNSET),
        }
    }
}

/// An entry that always applies.
const ALWAYS: u16 = u16::MAX;

/// One property in one layer or rule.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub prop: PropId,
    rule: u16,
    pub source: Source,
}

impl Entry {
    /// Whether it counts for a node for which these rules hold.
    pub fn applies(&self, holding: &Holding) -> bool {
        self.rule == ALWAYS || holding.has(self.rule)
    }
}

/// A condition, and which groups have entries under it.
#[derive(Clone, Debug)]
pub(crate) struct Rule {
    pub cond: Cond,
    /// Number of the first slot of its layer.
    pub base: u16,
    pub groups: u8,
}

/// Rules that hold are remembered as bits. Those from this one on are looked up every time.
const FAST_RULES: usize = 31;

/// The rules of a stack that hold for a node.
pub(crate) struct Holding {
    bits: u32,
    slow: Vec<bool>,
}

impl Holding {
    fn has(&self, rule: u16) -> bool {
        match usize::from(rule).checked_sub(FAST_RULES) {
            None => self.bits & 1 << rule != 0,
            Some(at) => self.slow.get(at).copied().unwrap_or(false),
        }
    }
}

/// What the conditions of a stack ask about, besides the state of the node itself.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Asks {
    /// Bits of [`mosaic_abi::Interaction`].
    pub state: u16,
    pub dark: bool,
    pub reduced_motion: bool,
    pub can_hover: bool,
    pub self_width: bool,
    pub window_width: bool,
}

/// What shared values depend on: the theme, and which rules hold.
type Key = (u16, u32);

/// Computed values shared by nodes for which the same rules hold.
struct Shared<T>(Vec<(Key, Rc<T>)>);

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// More combinations of rules than this are computed for each node.
const MOST_SHARED: usize = 16;

/// A combination of style layers.
#[derive(Default)]
pub(crate) struct Stack {
    /// The styles, weakest first.
    layers: Vec<u32>,
    /// By group, and in each group weakest first.
    entries: Vec<Entry>,
    /// Where each group starts, and the end.
    starts: [u16; GROUPS + 1],
    pub rules: Vec<Rule>,
    /// Number of the first slot of each layer.
    bases: Vec<u16>,
    pub slots: u16,
    /// Bits of [`dirty`] for each slot: what depends on it.
    feeds: Vec<u8>,
    pub asks: Asks,
    /// Groups with an entry that reads a slot.
    slotted: u8,
    /// Groups that have entries.
    pub groups: u8,
    /// Tokens it uses, and bits of [`dirty`] for what depends on them.
    tokens: Vec<(u32, u8)>,
    /// Stacks with one more layer.
    next: Vec<(u32, u32)>,
    layout: Shared<LayoutStyle>,
    look: Shared<Look>,
    /// The last one computed, and from which parent's.
    pub inherited: Option<(Rc<Inherited>, Key, Rc<Inherited>)>,
}

impl Stack {
    fn new(layers: Vec<u32>, defs: &[StyleDef]) -> Self {
        let mut stack = Self::default();
        let mut entries = Vec::new();
        for &layer in &layers {
            let Some(def) = defs.get(layer as usize) else {
                stack.bases.push(stack.slots);
                continue;
            };
            let base = stack.slots;
            stack.bases.push(base);
            stack.slots = base.saturating_add(def.slots() as u16);
            stack.feeds.resize(usize::from(stack.slots), 0);
            let mut add = |stack: &mut Self, prop, value: &StyleValue, rule| {
                let group = Group::of(prop);
                let group_bit = 1 << group as u8;
                stack.groups |= group_bit;
                let source = match value {
                    StyleValue::Const(value) => Source::Const(value.clone()),
                    StyleValue::Token(n) => {
                        match stack.tokens.iter_mut().find(|(token, _)| token == n) {
                            Some((_, groups)) => *groups |= group_bit,
                            None => stack.tokens.push((*n, group_bit)),
                        }
                        Source::Token(*n)
                    }
                    StyleValue::Slot(n) => {
                        let slot = base + u16::from(*n);
                        stack.feeds[usize::from(slot)] |= group_bit;
                        stack.slotted |= group_bit;
                        Source::Slot(slot)
                    }
                };
                // After others of its group, so that they stay in order of strength.
                let at =
                    entries.partition_point(|e: &Entry| Group::of(e.prop) as u8 <= group as u8);
                entries.insert(at, Entry { prop, rule, source });
                group_bit
            };
            for (prop, value) in &def.base {
                add(&mut stack, *prop, value, ALWAYS);
            }
            for rule in &def.rules {
                let number = stack.rules.len() as u16;
                let mut groups = 0;
                for (prop, value) in &rule.values {
                    groups |= add(&mut stack, *prop, value, number);
                }
                rule.cond.each(&mut |cond| match cond {
                    Cond::Interaction(what) => stack.asks.state |= 1 << *what as u8,
                    Cond::Dark => stack.asks.dark = true,
                    Cond::ReducedMotion => stack.asks.reduced_motion = true,
                    Cond::CanHover => stack.asks.can_hover = true,
                    Cond::SelfWidth(..) => stack.asks.self_width = true,
                    Cond::WindowWidth(..) => stack.asks.window_width = true,
                    Cond::Slot(n) => {
                        stack.feeds[usize::from(base + u16::from(*n))] |= dirty::RULES;
                    }
                    Cond::Not(_) | Cond::All(_) | Cond::Any(_) => {}
                });
                stack.rules.push(Rule {
                    cond: rule.cond.clone(),
                    base,
                    groups,
                });
            }
        }
        for (group, start) in stack.starts.iter_mut().enumerate() {
            *start =
                entries.partition_point(|e| usize::from(Group::of(e.prop) as u8) < group) as u16;
        }
        stack.entries = entries;
        stack.layers = layers;
        stack
    }

    /// Number of a slot of a layer over all layers.
    pub fn slot(&self, layer: u8, slot: u8) -> Option<u16> {
        let base = *self.bases.get(usize::from(layer))?;
        let end = self.bases.get(usize::from(layer) + 1);
        let at = base + u16::from(slot);
        (at < end.copied().unwrap_or(self.slots)).then_some(at)
    }

    /// Bits of [`dirty`] for what depends on a slot.
    pub fn feeds(&self, slot: u16) -> u8 {
        self.feeds.get(usize::from(slot)).copied().unwrap_or(0)
    }

    pub fn entries(&self, group: Group) -> &[Entry] {
        let at = group as usize;
        &self.entries[usize::from(self.starts[at])..usize::from(self.starts[at + 1])]
    }

    /// The entries of a group that apply, weakest first.
    pub fn applying<'a>(
        &'a self,
        group: Group,
        holding: &'a Holding,
    ) -> impl DoubleEndedIterator<Item = &'a Entry> {
        self.entries(group).iter().filter(|e| e.applies(holding))
    }

    /// Completes the bits from [`holding`](Self::holding) with the rules that have none.
    pub fn all_holding(&self, bits: u32, holds: impl Fn(&Rule) -> bool) -> Holding {
        Holding {
            bits,
            // Almost always empty, which doesn't allocate.
            slow: self.rules.iter().skip(FAST_RULES).map(holds).collect(),
        }
    }

    /// Asks about all rules that are remembered as bits.
    pub fn holding(&self, holds: impl Fn(&Rule) -> bool) -> u32 {
        self.rules
            .iter()
            .take(FAST_RULES)
            .enumerate()
            .fold(0, |bits, (n, rule)| bits | u32::from(holds(rule)) << n)
    }

    /// Bits of [`dirty`] for what has to be computed again when the rules that hold change.
    pub fn between(&self, before: u32, after: u32) -> u8 {
        let mut groups = 0;
        for (n, rule) in self.rules.iter().enumerate() {
            if n >= FAST_RULES || (before ^ after) & 1 << n != 0 {
                groups |= rule.groups;
            }
        }
        groups
    }

    /// Whether values of a group are the same for every node for which the same rules hold.
    fn shares(&self, group: Group) -> bool {
        self.slotted & 1 << group as u8 == 0 && self.rules.len() <= FAST_RULES
    }

    /// The bits of the rules that have entries in a group.
    fn mask(&self, group: Group, rules: u32) -> u32 {
        let mut mask = 0;
        for (n, rule) in self.rules.iter().take(FAST_RULES).enumerate() {
            if rule.groups & 1 << group as u8 != 0 {
                mask |= 1 << n;
            }
        }
        rules & mask
    }

    /// The shared layout style for a theme and some rules, made with `make` if it isn't there yet.
    pub fn shared_layout(
        &mut self,
        theme: u16,
        rules: u32,
        make: impl FnOnce(&Self) -> LayoutStyle,
    ) -> Rc<LayoutStyle> {
        if !self.shares(Group::Layout) {
            return Rc::new(make(self));
        }
        let key = (theme, self.mask(Group::Layout, rules));
        if let Some((_, found)) = self.layout.0.iter().find(|(k, _)| *k == key) {
            return found.clone();
        }
        let made = Rc::new(make(self));
        if self.layout.0.len() < MOST_SHARED {
            self.layout.0.push((key, made.clone()));
        }
        made
    }

    /// The same for looks.
    pub fn shared_look(
        &mut self,
        theme: u16,
        rules: u32,
        make: impl FnOnce(&Self) -> Look,
    ) -> Rc<Look> {
        if !self.shares(Group::Look) {
            return Rc::new(make(self));
        }
        let key = (theme, self.mask(Group::Look, rules));
        if let Some((_, found)) = self.look.0.iter().find(|(k, _)| *k == key) {
            return found.clone();
        }
        let made = Rc::new(make(self));
        if self.look.0.len() < MOST_SHARED {
            self.look.0.push((key, made.clone()));
        }
        made
    }

    /// If what a node passes on follows from what its parent does, the theme and the rules that hold: what matters of
    /// that.
    pub fn inherited_key(&self, theme: u16, rules: u32) -> Option<Key> {
        self.shares(Group::Inherited)
            .then(|| (theme, self.mask(Group::Inherited, rules)))
    }

    fn forget(&mut self) {
        self.layout.0.clear();
        self.look.0.clear();
        self.inherited = None;
    }
}

/// All styles and the combinations in use.
pub(crate) struct Sheets {
    defs: Vec<StyleDef>,
    pub stacks: Vec<Stack>,
    /// The stack of each style alone.
    alone: Vec<u32>,
    /// Widths at which something changes: of components, and of the window.
    self_widths: Vec<f32>,
    window_widths: Vec<f32>,
}

impl Default for Sheets {
    fn default() -> Self {
        Self {
            defs: Vec::new(),
            // The first is that of nodes without any style.
            stacks: vec![Stack::default()],
            alone: Vec::new(),
            self_widths: Vec::new(),
            window_widths: Vec::new(),
        }
    }
}

impl Sheets {
    /// Forgets shared values that contain numbers of fonts.
    pub fn fonts_changed(&mut self) {
        for stack in &mut self.stacks {
            stack.inherited = None;
        }
    }

    pub fn define(&mut self, def: StyleDef) -> StyleId {
        for rule in &def.rules {
            rule.cond.each(&mut |cond| match cond {
                Cond::SelfWidth(from, below) => self.self_widths.extend([*from, *below]),
                Cond::WindowWidth(from, below) => self.window_widths.extend([*from, *below]),
                _ => {}
            });
        }
        self.defs.push(def);
        self.alone.push(0);
        StyleId(self.defs.len() as u32 - 1)
    }

    /// The stack that is `stack` with `style` on top.
    pub fn on_top(&mut self, stack: u32, style: StyleId) -> u32 {
        if stack == 0
            && let Some(&alone) = self.alone.get(style.0 as usize)
            && alone != 0
        {
            return alone;
        }
        let below = self.stack(stack);
        if let Some((_, next)) = below.next.iter().find(|(s, _)| *s == style.0) {
            return *next;
        }
        let mut layers = below.layers.clone();
        layers.push(style.0);
        let new = self.stacks.len() as u32;
        self.stacks.push(Stack::new(layers, &self.defs));
        if stack == 0 {
            if let Some(alone) = self.alone.get_mut(style.0 as usize) {
                *alone = new;
            }
        } else {
            self.stack_mut(stack).next.push((style.0, new));
        }
        new
    }

    /// The stack that is `stack` without `style` on top. Nothing if something else is on top.
    pub fn without(&self, stack: u32, style: StyleId) -> Option<u32> {
        let is_it = |below: &Stack| below.next.contains(&(style.0, stack));
        let below = self.stacks.iter().position(is_it)?;
        u32::try_from(below).ok()
    }

    #[inline]
    pub fn stack(&self, number: u32) -> &Stack {
        &self.stacks[number as usize]
    }

    #[inline]
    pub fn stack_mut(&mut self, number: u32) -> &mut Stack {
        &mut self.stacks[number as usize]
    }

    /// Number of layers of a stack.
    pub fn layers(&self, stack: u32) -> usize {
        self.stack(stack).layers.len()
    }

    /// Whether a condition about the width of a component can come out differently.
    pub fn self_width_matters(&self, before: f32, after: f32) -> bool {
        crosses(&self.self_widths, before, after)
    }

    /// The same for the window.
    pub fn window_width_matters(&self, before: f32, after: f32) -> bool {
        crosses(&self.window_widths, before, after)
    }

    /// Forgets values that depend on tokens that changed. Returns bits of [`dirty`] for each stack.
    pub fn tokens_changed(&mut self, changed: impl Fn(u32) -> bool) -> Vec<u8> {
        self.stacks
            .iter_mut()
            .map(|stack| {
                let groups = stack
                    .tokens
                    .iter()
                    .filter(|(token, _)| changed(*token))
                    .fold(0, |all, (_, groups)| all | groups);
                if groups != 0 {
                    stack.forget();
                }
                groups
            })
            .collect()
    }
}

fn crosses(edges: &[f32], before: f32, after: f32) -> bool {
    let (low, high) = (before.min(after), before.max(after));
    edges.iter().any(|&edge| low < edge && edge <= high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StyleRule;
    use mosaic_abi::{Affects, Interaction};

    #[test]
    fn groups_agree_with_what_properties_affect() {
        for &prop in PropId::ALL {
            let group = Group::of(prop);
            let expected = match prop.affects() {
                Affects::Layout => {
                    matches!(group, Group::Layout | Group::Inherited | Group::Content)
                }
                Affects::Paint => matches!(group, Group::Look | Group::Inherited | Group::Content),
                // Some of these are read so often that they are kept.
                Affects::Meaning => matches!(group, Group::Meaning | Group::Content),
            };
            assert!(expected, "{}", prop.name());
            assert_eq!(
                prop.inherited(),
                group == Group::Inherited,
                "{}",
                prop.name()
            );
        }
    }

    fn style(slot: u8) -> StyleDef {
        StyleDef {
            base: vec![
                (PropId::Width, StyleValue::Slot(slot)),
                (PropId::Opacity, StyleValue::Const(Value::F32(0.5))),
            ],
            rules: vec![StyleRule {
                cond: Cond::Interaction(Interaction::Hovered),
                values: vec![(PropId::Opacity, StyleValue::Token(3))],
            }],
        }
    }

    #[test]
    fn stacks_are_shared_and_slots_dont_collide() {
        let mut sheets = Sheets::default();
        let (a, b) = (sheets.define(style(1)), sheets.define(style(0)));
        let one = sheets.on_top(0, a);
        assert_eq!(one, sheets.on_top(0, a));
        let both = sheets.on_top(one, b);
        assert_eq!(both, sheets.on_top(one, b));
        assert_ne!(both, one);
        let stack = sheets.stack(both);
        assert_eq!(stack.slots, 3);
        assert_eq!(stack.slot(0, 1), Some(1));
        assert_eq!(stack.slot(1, 0), Some(2));
        assert_eq!(stack.slot(1, 1), None);
        assert_eq!(stack.slot(0, 2), None);
        assert_eq!(stack.slot(2, 0), None);
        assert_eq!(stack.feeds(2), dirty::LAYOUT);
        assert_eq!(stack.asks.state, 1);
    }

    #[test]
    fn later_layers_and_rules_win() {
        let mut sheets = Sheets::default();
        let (a, b) = (sheets.define(style(0)), sheets.define(style(0)));
        let one = sheets.on_top(0, a);
        let both = sheets.on_top(one, b);
        let stack = sheets.stack(both);
        // Only the rule of the first layer holds: the base of the second is stronger.
        let holding = stack.all_holding(0b01, |_| false);
        let last = stack.applying(Group::Look, &holding).next_back().unwrap();
        assert!(matches!(last.source, Source::Const(Value::F32(0.5))));
        let holding = stack.all_holding(0b10, |_| false);
        let last = stack.applying(Group::Look, &holding).next_back().unwrap();
        assert!(matches!(last.source, Source::Token(3)));
        assert_eq!(stack.between(0b01, 0b11), dirty::LOOK);
    }

    #[test]
    fn widths_that_matter() {
        assert!(crosses(&[600.0], 599.0, 600.0));
        assert!(crosses(&[600.0], 700.0, 100.0));
        assert!(!crosses(&[600.0], 600.0, 700.0));
        assert!(!crosses(&[600.0, f32::INFINITY], 1.0, 599.0));
    }
}
