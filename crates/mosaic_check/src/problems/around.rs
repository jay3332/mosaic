//! Goes through the views of a component, and knows what is around each.

use mosaic_abi::{EventId, Interaction, NodeKind, PropId};
use mosaic_ir::visit::{each_code, each_expr};
use mosaic_ir::{
    Attr, BlockId, CompId, CompUse, Component, Expr, ExprKind, Handler, HandlerEvent, Node,
    Program, Rule, StyleCond, View,
};

use super::has_any;
use crate::comps::rules::walk::blocks_of;
use crate::hash::{Map, Set};

/// What gives the texts in a view another font.
const FONTS: [PropId; 2] = [PropId::Font, PropId::Theme];

/// What a view is in.
#[derive(Clone, Copy)]
pub(super) enum Step<'c> {
    Node(&'c Node),
    /// It is given to a component, which does with it what it wants.
    Given(&'c CompUse),
    /// Something else shows it, such as a function.
    Unknown,
}

/// Is told about every view of a component. What is around it begins with the outermost.
pub(super) trait Each {
    fn node(&mut self, node: &Node, around: &[Step<'_>]);
    fn usage(&mut self, usage: &CompUse, around: &[Step<'_>]);
}

/// Calls `each` for every view of a component, once.
pub(super) fn each_view(program: &Program, comp: CompId, each: &mut dyn Each) {
    let of = &program.comps[comp];
    let mut walk = Walk {
        of,
        each,
        seen: Set::default(),
    };
    if let Some(root) = of.blocks.indices().next() {
        walk.block(root, &[]);
    }
    // Views in values, and those that a function makes.
    for block in of.blocks.indices() {
        walk.block(block, &[Step::Unknown]);
    }
    let mut made = Vec::new();
    each_code(of, &mut |_, code| {
        each_expr(&code.expr, &mut |e| {
            if let ExprKind::MakeView(usage) = &e.kind {
                made.push((**usage).clone());
            }
        });
    });
    for usage in &made {
        walk.usage(usage, &[Step::Unknown]);
    }
}

struct Walk<'w> {
    of: &'w Component,
    each: &'w mut dyn Each,
    seen: Set<BlockId>,
}

impl Walk<'_> {
    fn block(&mut self, id: BlockId, around: &[Step<'_>]) {
        if self.seen.insert(id) {
            let of = self.of;
            self.views(&of.blocks[id].views, around);
        }
    }

    fn views(&mut self, views: &[View], around: &[Step<'_>]) {
        for view in views {
            match view {
                View::Node(node) => {
                    self.each.node(node, around);
                    let inside = with(around, Step::Node(node));
                    if let Some(used) = &node.comp {
                        self.given_to(used, &inside);
                    }
                    self.views(&node.children, &inside);
                }
                View::Comp(usage) => self.usage(usage, around),
                // What a value shows here is looked at as if nothing was known around it.
                View::Slot { .. } => {}
                _ => {
                    let mut blocks = Vec::new();
                    blocks_of(view, &mut |block, _| blocks.push(block));
                    for block in blocks {
                        self.block(block, around);
                    }
                }
            }
        }
    }

    fn usage(&mut self, usage: &CompUse, around: &[Step<'_>]) {
        self.each.usage(usage, around);
        self.given_to(usage, &with(around, Step::Given(usage)));
    }

    /// Views among the values that a component is given.
    fn given_to(&mut self, usage: &CompUse, inside: &[Step<'_>]) {
        for (_, value) in &usage.props {
            for block in blocks_in(&value.expr) {
                self.block(block, inside);
            }
        }
    }
}

fn with<'c>(around: &[Step<'c>], step: Step<'c>) -> Vec<Step<'c>> {
    let mut all = Vec::with_capacity(around.len() + 1);
    all.extend_from_slice(around);
    all.push(step);
    all
}

fn blocks_in(value: &Expr) -> Vec<BlockId> {
    let mut found = Vec::new();
    each_expr(value, &mut |e| {
        if let ExprKind::ViewBlock(block) = e.kind {
            found.push(block);
        }
    });
    found
}

/// What is known about whole components.
#[derive(Default)]
pub(super) struct Facts {
    /// What some use of a component gives its outermost view.
    given: Map<CompId, Set<PropId>>,
    /// Pressing somewhere in it does something, besides its controls.
    presses: Set<CompId>,
    /// It is used in a place where that is so.
    in_press: Set<CompId>,
    /// Something in it changes with the focus.
    shows_focus: Set<CompId>,
    /// It is used in a place where that is so.
    in_focus: Set<CompId>,
    /// It has a view in a layer of its own.
    layers: Set<CompId>,
    /// Views in it can have another font than what is around it.
    sets_font: Set<CompId>,
    /// It is used in a place where that is so.
    in_font: Set<CompId>,
}

/// A component in the views of another.
struct Used {
    by: CompId,
    comp: CompId,
    /// It is the outermost view there.
    is_root: bool,
    /// The components that it is given to there.
    given_to: Vec<CompId>,
}

impl Facts {
    pub fn of(program: &Program) -> Self {
        let mut find = Find {
            facts: Self::default(),
            uses: Vec::new(),
            of: CompId(0),
        };
        for comp in program.comps.indices() {
            find.of = comp;
            each_view(program, comp, &mut find);
        }
        let Find {
            mut facts, uses, ..
        } = find;
        // A component passes on what it is given, and what is around it, to the one that is its outermost view.
        loop {
            let mut is_new = false;
            for used in &uses {
                if used.is_root
                    && let Some(more) = facts.given.get(&used.by).cloned()
                {
                    let given = facts.given.entry(used.comp).or_default();
                    let before = given.len();
                    given.extend(more);
                    is_new |= given.len() > before;
                }
                for all in [
                    &mut facts.presses,
                    &mut facts.shows_focus,
                    &mut facts.layers,
                    &mut facts.sets_font,
                ] {
                    is_new |= all.contains(&used.comp) && all.insert(used.by);
                }
                if facts.in_focus.contains(&used.by)
                    || used
                        .given_to
                        .iter()
                        .any(|comp| facts.shows_focus.contains(comp))
                {
                    is_new |= facts.in_focus.insert(used.comp);
                }
                if facts.in_font.contains(&used.by)
                    || used
                        .given_to
                        .iter()
                        .any(|comp| facts.sets_font.contains(comp))
                {
                    is_new |= facts.in_font.insert(used.comp);
                }
                if facts.in_press.contains(&used.by)
                    || used
                        .given_to
                        .iter()
                        .any(|comp| facts.presses.contains(comp))
                {
                    is_new |= facts.in_press.insert(used.comp);
                }
            }
            if !is_new {
                return facts;
            }
        }
    }

    /// Whether one of these properties can come from outside, if a node is the outermost one.
    pub fn is_given(&self, comp: CompId, node: &Node, props: &[PropId]) -> bool {
        let given = self.given.get(&comp).filter(|_| node.is_root);
        given.is_some_and(|given| props.iter().any(|prop| given.contains(prop)))
    }

    /// Whether pressing a view can be pressing something larger around it.
    pub fn is_pressed_around(&self, comp: CompId, around: &[Step<'_>]) -> bool {
        self.in_press.contains(&comp)
            || around.iter().any(|step| match step {
                Step::Node(node) => listens(&node.handlers, EventId::PointerDown),
                Step::Given(usage) => self.presses.contains(&usage.comp),
                Step::Unknown => true,
            })
    }
}

impl Facts {
    /// Whether something in a component changes with the focus.
    pub fn shows_focus(&self, comp: CompId) -> bool {
        self.shows_focus.contains(&comp)
    }

    /// Whether something around a view can show that it has the focus.
    pub fn shows_focus_around(&self, comp: CompId, around: &[Step<'_>]) -> bool {
        self.in_focus.contains(&comp)
            || around.iter().any(|step| match step {
                Step::Node(node) => shows_focus(&node.rules, &node.handlers),
                Step::Given(usage) => self.shows_focus.contains(&usage.comp),
                Step::Unknown => true,
            })
    }

    /// Whether views that a component is given can get another font there.
    pub fn sets_font(&self, comp: CompId) -> bool {
        self.sets_font.contains(&comp)
    }

    /// Whether a component is used where something around it decides the font.
    pub fn is_in_font(&self, comp: CompId) -> bool {
        self.in_font.contains(&comp)
    }

    /// Whether a component puts something into a layer.
    pub fn has_layer(&self, comp: CompId) -> bool {
        self.layers.contains(&comp)
    }
}

/// Whether a view changes with the focus, or a program hears about it.
pub(super) fn shows_focus(rules: &[Rule], handlers: &[Handler]) -> bool {
    fn asks(cond: &StyleCond) -> bool {
        match cond {
            StyleCond::Interaction(what) => {
                matches!(what, Interaction::Focused | Interaction::FocusVisible)
            }
            StyleCond::Not(cond) => asks(cond),
            StyleCond::All(all) | StyleCond::Any(all) => all.iter().any(asks),
            _ => false,
        }
    }
    rules.iter().any(|rule| asks(&rule.cond))
        || listens(handlers, EventId::Focus)
        || listens(handlers, EventId::Blur)
}

/// Whether one of these is for an event of the runtime.
pub(super) fn listens(handlers: &[Handler], event: EventId) -> bool {
    let mut events = handlers.iter().map(|handler| handler.event);
    events.any(|of| of == HandlerEvent::Scene(event))
}

struct Find {
    facts: Facts,
    uses: Vec<Used>,
    of: CompId,
}

impl Find {
    fn handlers(&mut self, handlers: &[Handler], inside: CompId) {
        if listens(handlers, EventId::PointerDown) {
            self.facts.presses.insert(inside);
        }
    }
}

impl Each for Find {
    fn node(&mut self, node: &Node, _: &[Step<'_>]) {
        self.handlers(&node.handlers, self.of);
        if shows_focus(&node.rules, &node.handlers) {
            self.facts.shows_focus.insert(self.of);
        }
        if node.kind == NodeKind::Layer {
            self.facts.layers.insert(self.of);
        }
        if !node.children.is_empty() && has_any(&node.attrs, &node.rules, &FONTS) {
            self.facts.sets_font.insert(self.of);
        }
    }

    fn usage(&mut self, usage: &CompUse, around: &[Step<'_>]) {
        self.handlers(&usage.outer_handlers, usage.comp);
        // Not in the component itself, but in what uses it.
        if shows_focus(&usage.outer_rules, &usage.outer_handlers) {
            self.facts.shows_focus.insert(self.of);
            self.facts.in_focus.insert(usage.comp);
        }
        if has_any(&usage.outer, &usage.outer_rules, &FONTS) {
            self.facts.in_font.insert(usage.comp);
            if usage
                .props
                .iter()
                .any(|(_, value)| !blocks_in(&value.expr).is_empty())
            {
                self.facts.sets_font.insert(self.of);
            }
        }
        let is_in_font = around.iter().any(|step| match step {
            Step::Node(node) => has_any(&node.attrs, &node.rules, &FONTS),
            Step::Given(usage) => has_any(&usage.outer, &usage.outer_rules, &FONTS),
            Step::Unknown => true,
        });
        if is_in_font {
            self.facts.in_font.insert(usage.comp);
        }
        let is_in_focus = around.iter().any(|step| match step {
            Step::Node(node) => shows_focus(&node.rules, &node.handlers),
            Step::Given(_) => false,
            Step::Unknown => true,
        });
        if is_in_focus {
            self.facts.in_focus.insert(usage.comp);
        }
        let given = self.facts.given.entry(usage.comp).or_default();
        given.extend(props(&usage.outer, &usage.outer_rules));
        let is_pressed = around.iter().any(|step| match step {
            Step::Node(node) => listens(&node.handlers, EventId::PointerDown),
            Step::Given(_) => false,
            Step::Unknown => true,
        });
        if is_pressed {
            self.facts.in_press.insert(usage.comp);
        }
        self.uses.push(Used {
            by: self.of,
            comp: usage.comp,
            is_root: around.is_empty(),
            given_to: around
                .iter()
                .filter_map(|step| match step {
                    Step::Given(usage) => Some(usage.comp),
                    _ => None,
                })
                .collect(),
        });
    }
}

fn props<'c>(attrs: &'c [Attr], rules: &'c [Rule]) -> impl Iterator<Item = PropId> + 'c {
    let of_rules = rules.iter().flat_map(|rule| &rule.attrs);
    attrs.iter().chain(of_rules).map(|attr| attr.prop)
}
