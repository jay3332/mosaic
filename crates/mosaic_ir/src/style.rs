//! Splits what is written on a view into a static [`Style`], which many nodes share, and the codes whose results go into its slots.
//!
//! [`Styles::node`] makes the style of a node itself, and [`Styles::outer`] the one that a call adds on top of the root node of a component.
//! Every backend starts from these, so all of them split attributes in the same way.
//!
//! # What a style means
//!
//! A node has its own style and those of the calls around it, from the inside out: its *layers*. The value of a property is what the strongest
//! entry for it gives: an entry of a later layer wins over those of earlier ones, in a layer an entry of a rule that holds wins over the
//! base, and one of a later rule over one of an earlier rule. A property without an entry has its default, or the value around it if it is inherited.
//! So does one whose strongest entry is a slot or token that is *unset*, which is how `none` arrives there.
//!
//! In a program, an optional value that is `none` instead leaves the property to weaker entries. Where there can be some, the entry becomes a rule
//! of its own, whose condition is a slot that says whether there is a value ([`Slot::some`]).
//!
//! # Conditions
//!
//! What the scene (or CSS) knows stays in the condition: the state of the node, the theme, widths. Each code in it becomes a slot with a `bool`.
//!
//! # Evaluation
//!
//! [`Layer::slots`] is in the order in which the source has the codes, and every one is evaluated, whether its rule holds or not and even if nothing
//! uses its result: it could stop the program.
//!
//! A value that could stop the program and stands behind a condition of the program asks for that condition itself: [`crate::mono`] writes
//! `if all != 0 { 100 / all } else { none }` for the value in `when all != 0 { … 100 / all … }`.

mod cond;
mod constant;
mod passed;
mod show;
mod width;

use std::collections::HashMap;

use mosaic_abi::{EventId, PropId, ValueKind};
use mosaic_base::{Idx, IndexVec, Span, define_index};

use crate::{
    Attr, Code, CompUse, Conversion, Expr, ExprKind, Handler, HandlerEvent, Node, Program, Rule,
    StyleCond, TokenId, Ty,
};

pub use cond::{Cond, Widths};
pub use constant::Constant;
use passed::Passed;

define_index! {
    /// A style in [`Styles`].
    StyleId;
}

/// Most slots of a layer.
pub const MAX_SLOTS: usize = 256;

/// What nodes have in common: constants, tokens, and places for what the program computes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    /// Values that always apply, sorted by property, each property once.
    pub base: Vec<(PropId, StyleValue)>,
    /// Values that apply under a condition, the strongest rule last.
    pub rules: Vec<StyleRule>,
}

/// Values under a condition.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct StyleRule {
    /// When they apply.
    pub cond: Cond,
    /// Sorted by property, each property once, never empty.
    pub values: Vec<(PropId, StyleValue)>,
}

/// Where a value in a style comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum StyleValue {
    /// Always this.
    Const(Constant),
    /// This token of the theme in use. If its type is optional, `none` is unset.
    Token(TokenId),
    /// The result of the code with this slot in [`Layer::slots`].
    Slot(u8),
}

/// The style of a node, or of a call, and what goes with it.
#[derive(Clone, Debug)]
pub struct Layer<'p> {
    /// The style.
    pub style: StyleId,
    /// What the program computes, in the order it is evaluated.
    pub slots: Vec<Slot<'p>>,
    /// Built-in events that have a handler, in the view itself or in any phase of its gestures.
    pub events: Events,
}

/// Something the program computes for a node.
#[derive(Clone, Copy, Debug)]
pub struct Slot<'p> {
    /// Where the result goes.
    pub index: u8,
    /// What is computed.
    pub source: Source<'p>,
    /// How the result is encoded: as for [`PropId::kind`], and `Bool` for conditions.
    pub kind: ValueKind,
    /// If the source is optional, the slot that says as a `bool` whether there is a value. Without one, `none` makes [`Slot::index`] unset.
    pub some: Option<u8>,
}

/// What a [`Slot`] is computed from.
#[derive(Clone, Copy, Debug)]
pub enum Source<'p> {
    /// The value of an expression.
    Code {
        /// Has the locals and dependencies.
        code: &'p Code,
        /// The part of [`Code::expr`] to evaluate, which leaves out an optional around a value that is always there.
        expr: &'p Expr,
    },
    /// Whether the width last given to the component that the code belongs to is in this range. Used for a rule about `self.width` where the scene
    /// would take another width: of a node that is given to a component with a width of its own, and of a call of such a component.
    SelfWidth(Widths),
}

/// A set of built-in events.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Events(u32);

impl Events {
    /// Adds an event.
    pub const fn insert(&mut self, event: EventId) {
        self.0 |= 1 << event as u32;
    }

    /// Whether an event is in the set.
    pub const fn contains(self, event: EventId) -> bool {
        self.0 >> event as u32 & 1 == 1
    }

    /// Whether there is none.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Every event, in the order of their numbers.
    pub fn iter(self) -> impl Iterator<Item = EventId> {
        EventId::ALL
            .iter()
            .copied()
            .filter(move |e| self.contains(*e))
    }
}

impl std::fmt::Debug for Events {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

/// A view with more computed values and conditions than a layer has slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManySlots {
    /// The view.
    pub span: Span,
}

impl std::fmt::Display for TooManySlots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a view has more than {MAX_SLOTS} computed values and conditions"
        )
    }
}

impl std::error::Error for TooManySlots {}

/// Every style of a program. Equal ones are there once.
#[derive(Debug)]
pub struct Styles {
    list: IndexVec<StyleId, Style>,
    ids: HashMap<Style, StyleId>,
    widths: width::Facts,
    passed: Passed,
}

impl Styles {
    /// No styles yet, for a program after [`crate::mono`](mod@crate::mono), and for a scene, where [`Cond::SelfWidth`] is about the nearest node
    /// outward whose size is watched.
    ///
    /// The program has to stay as it is. A node that wasn't in it is taken for one that the scene can't know the width of.
    pub fn new(program: &Program) -> Self {
        let widths = width::Facts::new(program);
        let passed = Passed::new(program, &widths);
        Self::with(widths, passed)
    }

    /// The same for a backend that can say in a condition of a node whose width it means, as a container query with a name does:
    /// [`Cond::SelfWidth`] in [`Styles::node`] is then about the nearest root node of the component in which the node is written. Only where that can
    /// be the one of another instance, the condition becomes a slot. A node that isn't in the program is taken for one where it can't.
    pub fn for_queries(program: &Program) -> Self {
        Self::with(width::Facts::new(program), Passed::for_queries(program))
    }

    fn with(widths: width::Facts, passed: Passed) -> Self {
        Self {
            list: IndexVec::new(),
            ids: HashMap::new(),
            widths,
            passed,
        }
    }

    /// The styles made so far.
    pub const fn list(&self) -> &IndexVec<StyleId, Style> {
        &self.list
    }

    /// Whether instances of a component use their size: in code, or in a condition that the scene checks. If so, the scene has to watch the size of
    /// the root node.
    pub fn uses_size(&self, comp: crate::CompId) -> bool {
        self.uses_width(comp) || self.uses_height(comp)
    }

    /// Whether they use the width. If they don't, one with another width has no new size.
    pub fn uses_width(&self, comp: crate::CompId) -> bool {
        self.widths.uses_width(comp)
    }

    /// The same for the height.
    pub fn uses_height(&self, comp: crate::CompId) -> bool {
        self.widths.uses_height(comp)
    }

    /// The style that a node has by itself.
    pub fn node<'p>(
        &mut self,
        program: &'p Program,
        node: &'p Node,
    ) -> Result<Layer<'p>, TooManySlots> {
        let other_width = !self.passed.node_is_known(node);
        let mut split = Split::new(program, true, other_width);
        split.attrs(&node.attrs);
        split.rules(&node.rules);
        split.handlers(&node.handlers);
        split.gestures(&node.gestures);
        self.finish(split, node.span)
    }

    /// The style that the arguments of a call add on top of the root node of the component. `None` if there is nothing to add.
    pub fn outer<'p>(
        &mut self,
        program: &'p Program,
        usage: &'p CompUse,
    ) -> Result<Option<Layer<'p>>, TooManySlots> {
        let nothing = usage.outer.is_empty()
            && usage.outer_rules.is_empty()
            && usage.outer_handlers.is_empty()
            && usage.outer_gestures.is_empty();
        if nothing {
            return Ok(None);
        }
        let other_width =
            self.widths.root_uses_size(usage.comp) || !self.passed.use_is_known(usage);
        let mut split = Split::new(program, false, other_width);
        split.attrs(&usage.outer);
        split.rules(&usage.outer_rules);
        split.handlers(&usage.outer_handlers);
        split.gestures(&usage.outer_gestures);
        self.finish(split, usage.span).map(Some)
    }

    fn finish<'p>(&mut self, split: Split<'p>, span: Span) -> Result<Layer<'p>, TooManySlots> {
        if split.next > MAX_SLOTS {
            return Err(TooManySlots { span });
        }
        let Split {
            mut style,
            slots,
            events,
            ..
        } = split;
        style.base.sort_unstable_by_key(|(prop, _)| *prop);
        for rule in &mut style.rules {
            rule.values.sort_unstable_by_key(|(prop, _)| *prop);
        }
        let style = match self.ids.get(&style) {
            Some(id) => *id,
            None => {
                let id = self.list.push(style.clone());
                self.ids.insert(style, id);
                id
            }
        };
        Ok(Layer {
            style,
            slots,
            events,
        })
    }
}

impl std::ops::Index<StyleId> for Styles {
    type Output = Style;
    fn index(&self, id: StyleId) -> &Style {
        &self.list[id]
    }
}

/// A style while it is made.
struct Split<'p> {
    program: &'p Program,
    style: Style,
    slots: Vec<Slot<'p>>,
    events: Events,
    /// Number of slots given out, which can be more than there may be.
    next: usize,
    /// Nothing is below this layer but defaults.
    lowest: bool,
    /// The scene would take another width for `self.width` than the one that is meant.
    other_width: bool,
}

/// What an attribute gives a property.
enum Given {
    /// Always `none`: nothing.
    Nothing,
    Value(StyleValue),
    /// A value if this slot holds.
    Maybe(u8, StyleValue),
}

impl<'p> Split<'p> {
    fn new(program: &'p Program, lowest: bool, other_width: bool) -> Self {
        Self {
            program,
            style: Style::default(),
            slots: Vec::new(),
            events: Events::default(),
            next: 0,
            lowest,
            other_width,
        }
    }

    fn attrs(&mut self, attrs: &'p [Attr]) {
        // The theme isn't part of a style: a backend sets it for the node, and what is in it. What a view carries isn't
        // either: only the program knows it.
        let is_apart = |attr: &&Attr| matches!(attr.prop, PropId::Theme | PropId::Carry);
        for attr in attrs.iter().filter(|attr| !is_apart(attr)) {
            match self.given(attr, self.lowest) {
                Given::Nothing => {}
                Given::Value(value) => self.style.base.push((attr.prop, value)),
                Given::Maybe(some, value) => self.style.rules.push(StyleRule {
                    cond: Cond::Slot(some),
                    values: vec![(attr.prop, value)],
                }),
            }
        }
    }

    fn rules(&mut self, rules: &'p [Rule]) {
        for rule in rules {
            let cond = self.cond(&rule.cond);
            let mut values = Vec::with_capacity(rule.attrs.len());
            let mut maybe = Vec::new();
            for attr in &rule.attrs {
                match self.given(attr, false) {
                    Given::Nothing => {}
                    Given::Value(value) => values.push((attr.prop, value)),
                    Given::Maybe(some, value) => maybe.push((some, (attr.prop, value))),
                }
            }
            if cond.is_never() {
                continue;
            }
            // Properties are different within a rule, so the order of its parts doesn't matter.
            if !values.is_empty() {
                self.rule(cond.clone(), values);
            }
            for (some, value) in maybe {
                self.rule(Cond::all([cond.clone(), Cond::Slot(some)]), vec![value]);
            }
        }
    }

    fn rule(&mut self, cond: Cond, values: Vec<(PropId, StyleValue)>) {
        if !cond.is_always() || !self.style.rules.is_empty() {
            self.style.rules.push(StyleRule { cond, values });
            return;
        }
        // It is just above the base.
        for (prop, value) in values {
            match self.style.base.iter_mut().find(|(p, _)| *p == prop) {
                Some((_, old)) => *old = value,
                None => self.style.base.push((prop, value)),
            }
        }
    }

    /// `replaces` says that nothing weaker has a value, so that `none` may be written as an unset one.
    fn given(&mut self, attr: &'p Attr, replaces: bool) -> Given {
        let code = &attr.value;
        let mut expr = &code.expr;
        while let ExprKind::Some(inner)
        | ExprKind::Convert(Conversion::Wrap | Conversion::Refine, inner) = &expr.kind
        {
            expr = inner;
        }
        if matches!(expr.kind, ExprKind::None) {
            return Given::Nothing;
        }
        if let Some(constant) = Constant::new(expr) {
            return Given::Value(StyleValue::Const(constant));
        }
        let optional = matches!(self.program.types.get(expr.ty), Ty::Optional(_));
        let may_miss = optional && !replaces;
        // A scene has one value for each token, by its type. Numbers are made from values of any type, so they get a slot.
        if let ExprKind::Token(id) = expr.kind
            && !may_miss
            && attr.prop.kind() != ValueKind::Numbers
        {
            return Given::Value(StyleValue::Token(id));
        }
        let source = Source::Code { code, expr };
        let slot = self.slot(source, attr.prop.kind(), may_miss);
        let value = StyleValue::Slot(slot.index);
        match slot.some {
            Some(some) => Given::Maybe(some, value),
            None => Given::Value(value),
        }
    }

    /// The slot for a result, which is an earlier one if that always has the same.
    fn slot(&mut self, source: Source<'p>, kind: ValueKind, may_miss: bool) -> Slot<'p> {
        // Without a motion of its own, the same transition has another one for `enter` than for `exit`.
        let is_shared = kind != ValueKind::Transition;
        let known = self.slots.iter().find(|slot| {
            slot.kind == kind && slot.some.is_some() == may_miss && slot.source.repeats(&source)
        });
        if let Some(slot) = known.filter(|_| is_shared) {
            return *slot;
        }
        let index = self.next_index();
        let some = may_miss.then(|| self.next_index());
        let slot = Slot {
            index,
            source,
            kind,
            some,
        };
        self.slots.push(slot);
        slot
    }

    /// The next free slot. Goes round when there are too many, which [`Styles::finish`] finds out.
    const fn next_index(&mut self) -> u8 {
        let index = self.next % MAX_SLOTS;
        self.next += 1;
        index as u8
    }

    fn cond(&mut self, cond: &'p StyleCond) -> Cond {
        match cond {
            StyleCond::Interaction(what) => Cond::Interaction(*what),
            StyleCond::Dark => Cond::Dark,
            StyleCond::ReducedMotion => Cond::ReducedMotion,
            StyleCond::CanHover => Cond::CanHover,
            StyleCond::SelfWidth(from, below) => match Widths::new(*from, *below) {
                widths if widths.is_empty() => Cond::never(),
                widths if self.other_width => {
                    let slot = self.slot(Source::SelfWidth(widths), ValueKind::Bool, false);
                    Cond::Slot(slot.index)
                }
                widths => Cond::SelfWidth(widths),
            },
            StyleCond::WindowWidth(from, below) => match Widths::new(*from, *below) {
                widths if widths.is_empty() => Cond::never(),
                widths => Cond::WindowWidth(widths),
            },
            StyleCond::Code(code) => match &code.expr.kind {
                ExprKind::Const(crate::Const::Bool(true)) => Cond::always(),
                ExprKind::Const(crate::Const::Bool(false)) => Cond::never(),
                _ => {
                    let source = Source::Code {
                        code,
                        expr: &code.expr,
                    };
                    Cond::Slot(self.slot(source, ValueKind::Bool, false).index)
                }
            },
            StyleCond::Not(inner) => self.cond(inner).negated(),
            StyleCond::All(parts) => {
                let parts: Vec<Cond> = parts.iter().map(|c| self.cond(c)).collect();
                Cond::all(parts)
            }
            StyleCond::Any(parts) => {
                let parts: Vec<Cond> = parts.iter().map(|c| self.cond(c)).collect();
                Cond::any(parts)
            }
        }
    }

    fn handlers(&mut self, handlers: &[Handler]) {
        for handler in handlers {
            if let HandlerEvent::Scene(event) = handler.event
                && !self.program.is_for_carried(handler)
            {
                self.events.insert(event);
            }
        }
    }

    fn gestures(&mut self, gestures: &[CompUse]) {
        for gesture in gestures {
            if let crate::CompKind::Gesture { phases, .. } = &self.program.comps[gesture.comp].kind
            {
                for handlers in phases {
                    self.handlers(handlers);
                }
            }
        }
    }
}

impl Source<'_> {
    /// Whether this has the same result as `other` whenever they are evaluated one after the other, and nothing else happens.
    fn repeats(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Code { expr: a, .. }, Self::Code { expr: b, .. }) => constant::repeats(a, b),
            (Self::SelfWidth(a), Self::SelfWidth(b)) => a == b,
            _ => false,
        }
    }
}

impl Style {
    /// How many slots nodes with this style have.
    pub fn slots(&self) -> usize {
        let mut count = 0;
        let mut note = |index: u8| count = count.max(usize::from(index) + 1);
        let values = self.rules.iter().flat_map(|r| &r.values);
        for (_, value) in self.base.iter().chain(values) {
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

    /// Every token it uses, each once.
    pub fn tokens(&self) -> Vec<TokenId> {
        let values = self.rules.iter().flat_map(|r| &r.values);
        let mut tokens: Vec<TokenId> = (self.base.iter().chain(values))
            .filter_map(|(_, value)| match value {
                StyleValue::Token(id) => Some(*id),
                _ => None,
            })
            .collect();
        tokens.sort_unstable_by_key(|id| id.index());
        tokens.dedup();
        tokens
    }
}
