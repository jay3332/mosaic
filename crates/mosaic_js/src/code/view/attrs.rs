//! Nodes: their elements, classes, values of styles, and what they mean for assistive technology, by `runtime/CSS.md`.

use std::collections::HashMap;

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, Role};
use mosaic_base::{Span, Symbol};
use mosaic_ir::style::{Cond, Layer, Slot, Source, Style, StyleValue};
use mosaic_ir::{Expr, ExprKind, Node, Ty};

use super::element::{self, bare, case};
use super::html::{Element, NodeRef, Part};
use super::meaning::camel;
use super::plan::{NodeIx, UseIx, address};
use super::special::Around;
use super::values::End;
use crate::code::{Gen, Want};
use crate::css::{Leaf, Reading, Target, Test, ViewCss, What, each_result};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt, Var, read, scope};

/// Something that a view says about itself.
pub(super) enum Found {
    /// It is always the same.
    Constant(js::Expr),
    /// The program computes it.
    Computed {
        stmts: Vec<Stmt>,
        value: js::Expr,
        bits: u32,
    },
}

/// When the conditions around a value are asked.
#[derive(Clone, Copy)]
pub(super) enum Asked<'a> {
    /// With the value.
    Now,
    /// As this view leaves: what the program computes is as it was at the last update, and `hovered` and its like as they are then.
    Leaving(&'a js::Expr),
    /// With the value, for a thing in space: `hovered` and its like as they are then, too.
    InSpace(&'a js::Expr),
}

/// All that a style says about a property, each with the condition around it. What comes later wins.
pub(super) type Given<'a> = Vec<(Option<&'a Cond>, Option<&'a StyleValue>)>;

pub(super) fn given(style: &Style, prop: PropId) -> Given<'_> {
    let base = style.base.iter().map(|entry| (None, entry));
    let rules = (style.rules.iter()).flat_map(|rule| {
        rule.values
            .iter()
            .map(move |entry| (Some(&rule.cond), entry))
    });
    base.chain(rules)
        .filter(|(_, (p, _))| *p == prop)
        .map(|(cond, (_, value))| (cond, Some(value)))
        .collect()
}

/// The elements of a view that attributes go to.
pub(super) struct Host {
    /// The outermost element.
    pub outer: NodeRef,
    /// The one that has the meaning: the field in a `TextInput`, and otherwise the outermost.
    pub inner: NodeRef,
    /// The one that scrolls.
    pub scroller: NodeRef,
    /// The one with the children, or with what is drawn.
    pub content: NodeRef,
    /// It was made already, so nothing can be written into its HTML.
    pub is_made: bool,
    /// What is shown is over an element that has the size and the name.
    pub is_over: bool,
    /// The element, as the plan decided it.
    pub element: super::element::Element,
    pub kind: NodeKind,
    /// The role, if it is always the same.
    pub role: Option<Role>,
}

impl Host {
    /// Whether the element with the meaning is an `<img>`, which has `alt` for its name.
    pub fn is_img(&self) -> bool {
        self.kind == NodeKind::Image && !self.is_over && !self.element.is_live
    }
}

impl<'p> Gen<'p> {
    /// Generates a node with everything in it.
    pub(super) fn node(&mut self, id: NodeIx) -> Part {
        let plan = self.plan();
        let of = &plan.nodes[id];
        let css = &plan.views[of.view];
        let node: &'p Node = of.node;
        let at = self.views.at.replace(node.span);
        let names = of.element.names_in(node.kind, css.form);
        let mut elements: Vec<Element> = names.iter().map(|name| Element::new(name)).collect();
        for (element, classes) in elements.iter_mut().zip(&css.classes) {
            element.set("class", classes);
        }
        if let Some(class) = super::space::class(node.kind) {
            elements[0].set("class", class);
        }
        if of.element.hears {
            elements[0].set("class", "hears");
        }
        let count = elements.len();
        let inner = if node.kind == NodeKind::TextInput {
            count - 1
        } else {
            0
        };
        let host = Host {
            outer: elements[0].node.clone(),
            inner: elements[inner].node.clone(),
            scroller: elements[css.form.scroller().unwrap_or(0)].node.clone(),
            content: elements[css.form.content()].node.clone(),
            is_made: false,
            is_over: css.form == crate::css::Form::Over,
            element: of.element,
            kind: node.kind,
            role: super::element::constant(&of.style, PropId::Role)
                .and_then(case)
                .and_then(|case| Role::from_u8(case as u8)),
        };
        if let Some(role) = of.element.role {
            elements[inner].set("role", role);
        }
        if node.kind == NodeKind::Layer {
            elements[0].set("popover", "manual");
        }
        if node.kind == NodeKind::Text && self.options.entry == crate::Entry::Tests {
            // Tests look for texts, and have to know whether the program gives one another role.
            let has_role = of.element.role.is_some() || of.element.sets_role;
            elements[inner].set("data-text", if has_role { "role" } else { "" });
        }
        if let Some(level) = of.element.level {
            elements[inner].set("aria-level", &level.to_string());
        }
        if of.element.is_stop {
            elements[inner].set("tabindex", "0");
        }
        if node.kind == NodeKind::Scroll
            && super::special::can_be_sideways(&of.style)
            && element::constant(&of.style, PropId::Focusable).and_then(element::boolean)
                == Some(false)
            && let Some(scroller) = css.form.scroller()
        {
            // Browsers make a stop of what can be scrolled, unless it says this.
            elements[scroller].set("tabindex", "-1");
        }
        let content = css.form.content();
        // `theme:` counts for the view itself too, but its own argument is one of what is around it.
        let around: Around = (self.frame().owner, self.frame().theme_bits);
        self.look_of(css, &of.layer, &host.outer);
        self.meaning(&of.style, &of.layer, &host, Some(&mut elements[inner]));
        if node.kind == NodeKind::Image && host.is_over {
            // The element around it has the name.
            elements[content].set("alt", "");
        }
        self.special(node, &of.style, &of.layer, &host, &mut elements);
        self.in_space(&of.style, &of.layer, &host, 0);
        self.direction_attribute(&node.attrs, &host, elements.first_mut());
        self.theme_of(node, &host, elements.first_mut());
        let mut children = Vec::new();
        if node.kind == NodeKind::Icon {
            let svg = elements.last_mut().expect("an icon has an element");
            children.push(self.icon(&of.style, &of.layer, svg));
        } else {
            if let Some(text) = self.text_inside(&of.style, &of.layer) {
                children.push(text);
            }
            let is_alone = children.is_empty()
                && !(css.has_gradient && content == 0)
                && node.kind != NodeKind::SceneView;
            let is_lazy = super::place::is_lazy(&of.style);
            let parent = elements[content].node.clone();
            let outer = std::mem::replace(&mut self.frame().is_lazy, is_lazy);
            children.extend(self.views_in(&node.children, Some(&parent), is_alone));
            self.frame().is_lazy = outer;
        }
        if of.layer.events.contains(EventId::Drag) {
            elements[inner].set("class", "drag");
        }
        if of.element.can_be_empty {
            elements[content].set("class", "e");
        }
        self.handlers(
            &node.handlers,
            (&host.inner, node.kind),
            of.element.tag == "button",
            &|_| false,
        );
        self.carried(&node.attrs, &of.style, &of.layer, &host);
        self.gestures_in_space(&node.gestures, node.kind);
        self.gestures(&node.gestures, &host.outer);
        self.motions(css, &of.style, &of.layer, &host, id, None);
        self.after_children(node, &of.style, &of.layer, &host);
        self.go_to(around);
        self.views.at = at;

        elements[content].children = children;
        if node.kind == NodeKind::SceneView {
            let picture = Part::Element(Element::new("canvas"));
            elements[0].children.insert(0, picture);
        }
        if css.has_gradient {
            let mut gradient = Element::new("i");
            gradient.set("class", "g");
            elements[0].children.insert(0, Part::Element(gradient));
        }
        let mut whole = elements.pop().expect("a view has an element");
        while let Some(mut around) = elements.pop() {
            around.children.push(Part::Element(whole));
            whole = around;
        }
        if let Some(classes) = &css.around {
            let mut around = Element::new("div");
            around.set("class", classes);
            around.children.push(Part::Element(whole));
            whole = around;
        }
        Part::Element(whole)
    }

    /// What a call adds to the root of a component that is always the same element. `around` is where the call is, without its own theme.
    pub(super) fn outer_of_fixed(&mut self, id: UseIx, c: Var, around: Around) {
        let plan = self.plan();
        let is_loud = self.frame().is_loud();
        let outer = std::mem::replace(&mut self.frame().is_late, is_loud);
        for i in 0..plan.uses[id].views.len() {
            let root = js::Expr::from(c).member("_n");
            self.outer(id, i, root, around);
        }
        self.frame().is_late = outer;
    }

    /// What a call adds to one of the elements that the root of its component can be.
    pub(super) fn outer(&mut self, id: UseIx, i: usize, first: js::Expr, around: Around) {
        let plan = self.plan();
        let usage = &plan.uses[id];
        let Some((layer, style)) = &usage.outer else {
            return;
        };
        let (node, view) = usage.views[i];
        let of = &plan.nodes[node];
        let css = &plan.views[view];
        let own = &plan.views[of.view];
        // The nodes, as they are around each other.
        let mut at = first;
        if own.around.is_some() {
            at = at.member("firstChild");
        }
        let outer = NodeRef::default();
        let found = self.made("n", at.clone());
        outer.set(found);
        let inner = if of.node.kind == NodeKind::TextInput {
            let field = NodeRef::default();
            let found = self.made("n", js::Expr::from(found).member("lastChild"));
            field.set(found);
            field
        } else {
            outer.clone()
        };
        // Classes of all elements of the view.
        let mut steps = js::Expr::from(found);
        for (i, classes) in css.classes.iter().enumerate() {
            if i > 0 {
                steps = steps.member("lastChild");
            }
            if !classes.is_empty() {
                let list = steps.clone().member("classList");
                let names = classes.split(' ').map(js::Expr::str).collect();
                self.once(vec![Stmt::expr(js::Expr::method(list, "add", names))]);
            }
        }
        if let (Some(classes), Some(_)) = (&css.around, &own.around) {
            let list = js::Expr::from(found)
                .member("parentNode")
                .member("classList");
            let names = classes.split(' ').filter(|name| !name.is_empty());
            let names = names.map(js::Expr::str).collect();
            self.once(vec![Stmt::expr(js::Expr::method(list, "add", names))]);
        }
        let host = Host {
            outer: outer.clone(),
            inner: inner.clone(),
            scroller: outer.clone(),
            content: outer.clone(),
            is_made: true,
            is_over: css.form == crate::css::Form::Over,
            element: of.element,
            kind: of.node.kind,
            role: super::element::constant(&of.style, PropId::Role)
                .and_then(case)
                .and_then(|case| Role::from_u8(case as u8)),
        };
        self.look_of(css, layer, &outer);
        self.meaning(style, layer, &host, None);
        let events = of.layer.events;
        let inner_calls = plan.calls_inside(usage.usage.comp, node);
        self.in_space(style, layer, &host, inner_calls.len() + 1);
        let listens = |event: EventId| {
            events.contains(event)
                || inner_calls.iter().any(|call| {
                    let outer = plan.uses[*call].outer.as_ref();
                    outer.is_some_and(|(layer, _)| layer.events.contains(event))
                })
        };
        if layer.events.contains(EventId::Drag) && !super::space::is_boxless(of.node.kind) {
            let list = js::Expr::from(inner.var(&mut self.script.vars)).member("classList");
            let add = js::Expr::method(list, "add", vec![js::Expr::str("drag")]);
            self.once(vec![Stmt::expr(add)]);
        }
        self.handlers(
            &usage.usage.outer_handlers,
            (&inner, of.node.kind),
            of.element.tag == "button",
            &listens,
        );
        self.carried(&usage.usage.outer, style, layer, &host);
        self.gestures_in_space(&usage.usage.outer_gestures, of.node.kind);
        self.gestures(&usage.usage.outer_gestures, &outer);
        self.motions(css, style, layer, &host, node, Some(id));
        let inside = self.go_to(around);
        self.direction_attribute(&usage.usage.outer, &host, None);
        self.go_to(inside);
        self.theme_of_root(&usage.usage.outer, &host, around);
    }

    // Classes and values

    /// What the program sets for the look of an element.
    fn look_of(&mut self, css: &ViewCss, layer: &Layer<'p>, node: &NodeRef) {
        for toggle in &css.toggles {
            let (stmts, test, bits) = match &toggle.what {
                What::Slot(slot, test) => self.tested(layer, *slot, *test, &toggle.leaves),
                What::SelfWidth(widths) => {
                    let (known, width, bits) = self.own_width();
                    let mut test = js::Expr::from(known);
                    if widths.from.is_finite() {
                        let from = js::Expr::Num(f64::from(widths.from));
                        let least = js::Expr::binary(Binary::Ge, width.clone(), from);
                        test = js::Expr::binary(Binary::And, test, least);
                    }
                    if widths.below.is_finite() {
                        let below = js::Expr::Num(f64::from(widths.below));
                        let less = js::Expr::binary(Binary::Lt, width, below);
                        test = js::Expr::binary(Binary::And, test, less);
                    }
                    // `known` is a number.
                    (Vec::new(), test.negated().negated(), bits)
                }
            };
            let n = js::Expr::from(node.var(&mut self.script.vars));
            let list = n.member("classList");
            let name = js::Expr::str(&toggle.class);
            if bits == 0 && matches!(test, js::Expr::Bool(false)) {
                continue;
            }
            self.set_when_new(stmts, test, bits, Some(js::Expr::Bool(false)), |value| {
                js::Expr::method(list, "toggle", vec![name, value])
            });
        }
        for value in &css.values {
            let (stmts, text, bits) = self.written(
                layer,
                value.slot,
                &value.reading,
                &value.leaves,
                value.unset(),
            );
            let n = js::Expr::from(node.var(&mut self.script.vars));
            let style = n.member("style");
            let target = value.target.clone();
            self.set_when_new(stmts, text, bits, None, |value| match target {
                Target::Style(name) => js::Expr::assign(style.member(&camel(&name)), value),
                Target::Variable(name) => {
                    js::Expr::method(style, "setProperty", vec![js::Expr::str(&name), value])
                }
            });
        }
    }

    /// Does something with a value when the views are made, and whenever it is another one after one of these cells has changed.
    pub(super) fn set_when_new(
        &mut self,
        mut stmts: Vec<Stmt>,
        value: js::Expr,
        bits: u32,
        first: Option<js::Expr>,
        set: impl FnOnce(js::Expr) -> js::Expr,
    ) {
        if bits == 0 {
            stmts.push(Stmt::expr(set(value)));
            self.once(stmts);
            return;
        }
        let var = self.changing_var("v");
        self.make(Stmt::variable(var, first));
        let new = js::Expr::assign(var.into(), value);
        let test = js::Expr::binary(Binary::Ne, var.into(), new);
        stmts.push(Stmt::new(Js::If(
            test,
            vec![Stmt::expr(set(var.into()))],
            Vec::new(),
        )));
        self.piece(bits, stmts);
    }

    pub(super) fn slot<'a>(&self, layer: &'a Layer<'p>, index: u8) -> (&'a Slot<'p>, bool) {
        let slot = (layer.slots.iter())
            .find(|slot| slot.index == index || slot.some == Some(index))
            .expect("every number of a style has a slot");
        (slot, slot.index != index)
    }

    /// The value in a slot, whose ends stand for something else.
    pub(super) fn slot_value(
        &mut self,
        slot: &Slot<'p>,
        ends: impl FnOnce(&'p Expr) -> HashMap<usize, End>,
    ) -> (Vec<Stmt>, js::Expr, u32) {
        let Source::Code { code, expr } = slot.source else {
            let (known, width, bits) = self.own_width();
            let Source::SelfWidth(widths) = slot.source else {
                unreachable!("there are two kinds");
            };
            let from = js::Expr::Num(f64::from(widths.from).max(0.0));
            let mut test = js::Expr::binary(Binary::Ge, width.clone(), from);
            if widths.below.is_finite() {
                let below = js::Expr::Num(f64::from(widths.below));
                let less = js::Expr::binary(Binary::Lt, width, below);
                test = js::Expr::binary(Binary::And, test, less);
            }
            let test = js::Expr::cond(known.into(), test, js::Expr::Bool(false));
            return (Vec::new(), test, bits);
        };
        let ends = ends(expr);
        // The names of tokens stay the same whatever the theme is.
        let is_fixed = |e: &Expr| matches!(ends.get(&address(e)), Some(End::Fixed(_)));
        let bits = self.bits_besides(code, &is_fixed);
        let comp = self.body.cells.comp();
        let outer = std::mem::replace(&mut self.views.ends, ends);
        let (stmts, value) = self.apart(|g| g.with_code(comp, code, |g| g.value(expr, Want::Read)));
        self.views.ends = outer;
        (stmts, value, bits)
    }

    /// The value in a slot as the program has it, `undefined` if there is none.
    pub(super) fn slot_with(&mut self, layer: &Layer<'p>, index: u8) -> (Vec<Stmt>, js::Expr, u32) {
        let (slot, _) = self.slot(layer, index);
        self.slot_value(slot, |_| HashMap::new())
    }

    /// A test of the value in a slot.
    fn tested(
        &mut self,
        layer: &Layer<'p>,
        index: u8,
        test: Test,
        leaves: &[Option<bool>],
    ) -> (Vec<Stmt>, js::Expr, u32) {
        let (slot, is_some) = self.slot(layer, index);
        let test = if is_some { Test::Some } else { test };
        let program = self.program;
        self.slot_value(slot, |expr| {
            let mut ends = HashMap::new();
            let mut i = 0;
            each_result(expr, &mut |e| {
                let known = leaves.get(i).copied().flatten();
                i += 1;
                // What can't be `none` is there, and isn't computed only to ask.
                let is_there =
                    test == Test::Some && !matches!(program.types.get(e.ty), Ty::Optional(_));
                let known = known.or(is_there.then_some(true));
                let end = known.map_or(End::Test(test), |known| End::Fixed(js::Expr::Bool(known)));
                ends.insert(address(e), end);
            });
            settle_blocks(expr, &mut ends);
            ends
        })
    }

    /// The value in a slot as text.
    fn written(
        &mut self,
        layer: &Layer<'p>,
        index: u8,
        reading: &Reading,
        leaves: &[Leaf],
        unset: &'static str,
    ) -> (Vec<Stmt>, js::Expr, u32) {
        let (slot, _) = self.slot(layer, index);
        let program = self.program;
        self.slot_value(slot, |expr| {
            let mut ends = HashMap::new();
            let mut i = 0;
            each_result(expr, &mut |e| {
                let end = match leaves.get(i) {
                    Some(Leaf::Text(text)) => End::Fixed(js::Expr::str(text)),
                    Some(Leaf::Unset) => End::Fixed(js::Expr::str(unset)),
                    _ => End::Text {
                        reading: reading.clone(),
                        unset: matches!(program.types.get(e.ty), Ty::Optional(_)).then_some(unset),
                    },
                };
                i += 1;
                ends.insert(address(e), end);
            });
            ends
        })
    }

    /// An expression that is given as text, in which `$` stands for a value, with functions of the runtime.
    pub(super) fn scripted(
        &mut self,
        value: js::Expr,
        write: impl FnOnce(&str, &mut dyn FnMut(&'static str)) -> String,
    ) -> js::Expr {
        const NAME: &str = "value$";
        let mut uses = Vec::new();
        let text = write(NAME, &mut |name| uses.push(name));
        let value = if text.matches(NAME).count() > 1 {
            self.stable("v", value)
        } else {
            value
        };
        let mut e = read::own_expression(&text, &mut self.script.vars)
            .unwrap_or_else(|(_, what)| panic!("{text}: {what}"));
        let placeholder = self.var(NAME);
        let mut top: HashMap<Symbol, Var> = uses
            .into_iter()
            .map(|name| {
                let var = self.runtime.var(&mut self.script.vars, name);
                (Symbol::new(name), var)
            })
            .collect();
        top.insert(Symbol::new(NAME), placeholder);
        scope::resolve(&mut e, &top, &self.script.vars);
        super::replace_var(&mut e, placeholder, &value);
        e
    }

    // Conditions

    /// A condition of a style as an expression, with the cells that it depends on.
    pub(super) fn condition(
        &mut self,
        layer: &Layer<'p>,
        cond: &Cond,
        asked: Asked<'_>,
    ) -> (js::Expr, u32) {
        match cond {
            Cond::Slot(index) => {
                let (slot, is_some) = self.slot(layer, *index);
                let slot = *slot;
                let (stmts, value, bits) = self.slot_value(&slot, |_| HashMap::new());
                let is_now = !matches!(asked, Asked::Leaving(_)) || bits == 0;
                let value = if stmts.is_empty() && is_now {
                    value
                } else {
                    self.computed_early(stmts, value, bits)
                };
                let value = if is_some { is_there(value) } else { value };
                (value, bits)
            }
            Cond::SelfWidth(widths) => {
                let (known, width, bits) = self.own_width();
                let from = js::Expr::Num(f64::from(widths.from).max(0.0));
                let below = js::Expr::Num(f64::from(widths.below));
                let least = js::Expr::binary(Binary::Ge, width.clone(), from);
                let less = js::Expr::binary(Binary::Lt, width, below);
                let both = js::Expr::binary(Binary::And, least, less);
                let value = js::Expr::cond(known.into(), both, js::Expr::Bool(false));
                match asked {
                    Asked::Now | Asked::InSpace(_) => (value, bits),
                    Asked::Leaving(_) => (self.computed_early(Vec::new(), value, bits), bits),
                }
            }
            Cond::Dark | Cond::ReducedMotion | Cond::CanHover | Cond::WindowWidth(_) => {
                let media = match cond {
                    Cond::Dark => "(prefers-color-scheme:dark)".to_owned(),
                    Cond::ReducedMotion => "(prefers-reduced-motion:reduce)".to_owned(),
                    Cond::CanHover => "(hover:hover)".to_owned(),
                    Cond::WindowWidth(widths) => {
                        let below = f64::from(widths.below).min(1e9);
                        let from = f64::from(widths.from).max(0.0);
                        format!("({from}px<=width<{below}px)")
                    }
                    _ => unreachable!("one of the four"),
                };
                // Meaning that depends on the device is read once: it can't be a selector.
                let query = js::Expr::call(
                    js::Expr::global("matchMedia"),
                    vec![js::Expr::str(&media)],
                    Span::default(),
                );
                (query.member("matches"), 0)
            }
            Cond::Interaction(what) => match asked {
                Asked::Now => (js::Expr::Bool(false), 0),
                Asked::Leaving(node) => {
                    let args = vec![js::Expr::str(selector_of(*what))];
                    (js::Expr::method(node.clone(), "matches", args), 0)
                }
                Asked::InSpace(node) => {
                    let args = vec![js::Expr::str(selector_in_space(*what))];
                    (js::Expr::method(node.clone(), "matches", args), 0)
                }
            },
            Cond::Not(inner) => {
                let (value, bits) = self.condition(layer, inner, asked);
                (value.negated(), bits)
            }
            Cond::All(parts) | Cond::Any(parts) => {
                let is_all = matches!(cond, Cond::All(_));
                let op = if is_all { Binary::And } else { Binary::Or };
                let mut all = None;
                let mut bits = 0;
                for part in parts {
                    let (value, more) = self.condition(layer, part, asked);
                    bits |= more;
                    all = Some(match all {
                        Some(all) => js::Expr::binary(op, all, value),
                        None => value,
                    });
                }
                (all.unwrap_or(js::Expr::Bool(is_all)), bits)
            }
        }
    }

    /// A value that needs statements, in a variable that is set whenever one of its cells has changed.
    fn computed_early(&mut self, mut stmts: Vec<Stmt>, value: js::Expr, bits: u32) -> js::Expr {
        let var = self.changing_var("v");
        self.make(Stmt::variable(var, None));
        stmts.push(Stmt::expr(js::Expr::assign(var.into(), value)));
        self.piece(bits, stmts);
        var.into()
    }

    /// What a style says about something that isn't written into the sheet.
    pub(super) fn found(
        &mut self,
        style: &Style,
        layer: &Layer<'p>,
        prop: PropId,
    ) -> Option<Found> {
        if let Some(e) = element::constant(style, prop) {
            return Some(Found::Constant(self.fixed(e)));
        }
        if !element::has(style, prop) {
            return None;
        }
        let given = given(style, prop);
        // What these are without a value, when the only rules that say something don't hold.
        let otherwise = match prop {
            PropId::Input => js::Expr::int(0),
            PropId::Placeholder => js::Expr::str(""),
            _ => js::Expr::Undefined,
        };
        Some(self.found_when(given, layer, otherwise, Asked::Now))
    }

    /// The same for something that has conditions around it, or `otherwise` if none of them holds. A value that isn't there is `undefined`.
    pub(super) fn found_when(
        &mut self,
        given: Given<'_>,
        layer: &Layer<'p>,
        otherwise: js::Expr,
        asked: Asked<'_>,
    ) -> Found {
        let mut all = otherwise;
        let mut bits = 0;
        let mut stmts = Vec::new();
        for (cond, value) in given {
            let value = match value {
                None => js::Expr::Undefined,
                Some(StyleValue::Const(value)) => self.fixed(value.expr()),
                Some(StyleValue::Token(token)) => {
                    let (value, more) = self.token_here(*token);
                    bits |= more;
                    value
                }
                Some(StyleValue::Slot(index)) => {
                    let slot = *self.slot(layer, *index).0;
                    let (mut before, value, more) = self.slot_value(&slot, |_| HashMap::new());
                    bits |= more;
                    stmts.append(&mut before);
                    value
                }
            };
            all = match cond {
                None => value,
                Some(cond) => {
                    let (test, more) = self.condition(layer, cond, asked);
                    bits |= more;
                    js::Expr::cond(test, value, all)
                }
            };
        }
        Found::Computed {
            stmts,
            value: all,
            bits,
        }
    }

    /// A constant.
    pub(super) fn fixed(&mut self, e: &Expr) -> js::Expr {
        let e = bare(e);
        match &e.kind {
            ExprKind::Const(c) => self.constant(c, e.ty),
            ExprKind::None => js::Expr::Undefined,
            ExprKind::Variant(case, parts) => {
                let parts = parts.iter().map(|part| self.fixed(part)).collect();
                self.variant(e.ty, *case, parts)
            }
            ExprKind::Struct(parts) => {
                let parts = parts.iter().map(|part| self.fixed(part)).collect();
                self.struct_of(e.ty, parts)
            }
            ExprKind::Tuple(parts) | ExprKind::List(parts) => {
                js::Expr::Array(parts.iter().map(|part| self.fixed(part)).collect())
            }
            ExprKind::Convert(_, inner) => self.fixed(inner),
            other => unreachable!("{other:?} is no constant of a style"),
        }
    }

    // Text

    /// The text of a `Text` or `Span`.
    fn text_inside(&mut self, style: &Style, layer: &Layer<'p>) -> Option<Part> {
        match self.found(style, layer, PropId::Text)? {
            Found::Constant(js::Expr::Str(text)) if text.as_str().is_empty() => None,
            // HTML can't have a U+0000, but the text of a node can.
            Found::Constant(js::Expr::Str(text)) if !text.as_str().contains('\0') => {
                Some(Part::Text(text.as_str().to_owned()))
            }
            found => {
                let (stmts, value, bits) = found.parts();
                let node = NodeRef::default();
                let t = js::Expr::from(node.var(&mut self.script.vars));
                self.set_when_new(stmts, value, bits, None, |value| {
                    js::Expr::assign(t.member("data"), value)
                });
                Some(Part::Live(node))
            }
        }
    }
}

impl Found {
    /// Statements, the value, and the cells that it depends on.
    pub(super) fn parts(self) -> (Vec<Stmt>, js::Expr, u32) {
        match self {
            Self::Constant(value) => (Vec::new(), value, 0),
            Self::Computed { stmts, value, bits } => (stmts, value, bits),
        }
    }
}

/// Leaves out the statements of blocks whose test has the same answer whatever they do. The optimizer makes such blocks from the
/// functions that a style calls. Gives this answer.
fn settle_blocks(e: &Expr, ends: &mut HashMap<usize, End>) -> Option<bool> {
    if let Some(End::Fixed(js::Expr::Bool(known))) = ends.get(&address(e)) {
        return Some(*known);
    }
    let mut settle = |parts: Vec<&Expr>| {
        // Each of them is looked at, because there can be blocks in all.
        let answers: Vec<_> = parts.iter().map(|e| settle_blocks(e, ends)).collect();
        let first = *answers.first()?;
        first.filter(|_| answers.iter().all(|answer| *answer == first))
    };
    match &e.kind {
        ExprKind::If(_, then, Some(or_else)) => settle(vec![then, or_else]),
        ExprKind::Match(_, arms) => settle(arms.iter().map(|arm| &arm.body).collect()),
        ExprKind::Some(inner)
        | ExprKind::Convert(mosaic_ir::Conversion::Wrap | mosaic_ir::Conversion::Refine, inner) => {
            settle(vec![inner])
        }
        ExprKind::Block(_, Some(value)) => {
            let known = settle(vec![value])?;
            ends.insert(address(e), End::Fixed(js::Expr::Bool(known)));
            Some(known)
        }
        _ => None,
    }
}

/// Whether a value isn't `none`. What is made in this place is there, so its parts aren't computed once more only to ask.
pub(super) fn is_there(value: js::Expr) -> js::Expr {
    match value {
        js::Expr::Object(_) => js::Expr::Bool(true),
        js::Expr::Undefined => js::Expr::Bool(false),
        js::Expr::Cond(parts) => {
            let (test, then, or_else) = *parts;
            js::Expr::cond(test, is_there(then), is_there(or_else))
        }
        value => js::Expr::binary(Binary::Ne, value, js::Expr::Undefined),
    }
}

/// Finds a view that is in this state, whatever kind of view it is.
fn selector_of(what: Interaction) -> &'static str {
    match what {
        Interaction::Hovered => ":hover",
        Interaction::Pressed => ":active",
        Interaction::Focused => ":focus-within",
        Interaction::FocusVisible => ":focus-visible,:has(:focus-visible)",
        Interaction::Disabled => {
            ":disabled,:has(>:disabled),[aria-disabled=true],:disabled *,[aria-disabled=true] *"
        }
        Interaction::Selected => "[aria-selected=true],[aria-current=page],[aria-current=true]",
        Interaction::Checked => "[aria-checked=true],[aria-pressed=true]",
        Interaction::Carried => "[data-carried]",
        Interaction::Targeted => "[data-targeted]",
    }
}

/// The same for a thing in space, which no pointer is over in the page: the runtime says it with attributes.
fn selector_in_space(what: Interaction) -> &'static str {
    match what {
        Interaction::Hovered => "[data-over]",
        Interaction::Pressed => "[data-press]",
        other => selector_of(other),
    }
}
