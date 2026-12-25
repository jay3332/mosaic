//! Nodes: their elements, classes, values of styles, and what they mean for assistive technology, by `runtime/CSS.md`.

use std::collections::HashMap;

use mosaic_abi::{Address, EventId, NodeKind, PropId, Role};
use mosaic_base::{Span, Symbol};
use mosaic_ir::style::{Cond, Layer, Slot, Source, Style, StyleValue};
use mosaic_ir::{Expr, ExprKind, Node, Ty};

use super::element::{self, bare, case};
use super::html::{Element, NodeRef, Part};
use super::plan::{NodeIx, UseIx, address};
use super::values::End;
use crate::code::{Gen, Want};
use crate::css::{Leaf, Reading, Target, Test, ViewCss, What, each_result};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt, Var, read, scope};
use crate::runtime;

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
    /// The element, as the plan decided it.
    pub element: super::element::Element,
    pub kind: NodeKind,
    /// The role, if it is always the same.
    pub role: Option<Role>,
}

/// An attribute with the property of the DOM that sets it, if it has one.
struct Attribute {
    html: &'static str,
    dom: Option<&'static str>,
}

const fn dom(html: &'static str, dom: &'static str) -> Attribute {
    Attribute {
        html,
        dom: Some(dom),
    }
}

const fn plain(html: &'static str) -> Attribute {
    Attribute { html, dom: None }
}

impl<'p> Gen<'p> {
    /// Generates a node with everything in it.
    pub(super) fn node(&mut self, id: NodeIx) -> Part {
        let plan = self.plan();
        let of = &plan.nodes[id];
        let css = &plan.views[of.view];
        let node: &'p Node = of.node;
        let names = of.element.names_in(node.kind, css.form);
        let mut elements: Vec<Element> = names.iter().map(|name| Element::new(name)).collect();
        for (element, classes) in elements.iter_mut().zip(&css.classes) {
            element.set("class", classes);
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
            // Tests look for texts.
            elements[inner].set("data-text", "");
        }
        if let Some(level) = of.element.level {
            elements[inner].set("aria-level", &level.to_string());
        }
        if of.element.is_stop {
            elements[inner].set("tabindex", "0");
        }
        let content = css.form.content();
        // `theme:` counts for the view itself too, but its own argument is one of what is around it.
        let around = (self.frame().owner, self.frame().theme_bits);
        self.look_of(css, &of.layer, &host.outer);
        self.meaning(&of.style, &of.layer, &host, Some(&mut elements[inner]));
        self.special(node, &of.style, &of.layer, &host, &mut elements);
        self.theme_of(node, &host, elements.first_mut());
        let mut children = Vec::new();
        if node.kind == NodeKind::Icon {
            let svg = elements.last_mut().expect("an icon has an element");
            children.push(self.icon(&of.style, &of.layer, svg));
        } else {
            if let Some(text) = self.text_inside(&of.style, &of.layer) {
                children.push(text);
            }
            let is_alone = children.is_empty() && !(css.has_gradient && content == 0);
            let is_lazy = super::place::is_lazy(&of.style);
            let parent = elements[content].node.clone();
            let outer = std::mem::replace(&mut self.frame().is_lazy, is_lazy);
            children.extend(self.views_in(&node.children, Some(&parent), is_alone));
            self.frame().is_lazy = outer;
        }
        self.handlers(
            &node.handlers,
            &host.inner,
            of.element.tag == "button",
            &|_| false,
        );
        self.gestures(&node.gestures, &host.outer);
        self.motions(css, &of.style, &of.layer, &host);
        self.after_children(node, &of.style, &of.layer, &host);
        (self.frame().owner, self.frame().theme_bits) = around;

        elements[content].children = children;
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

    /// What a call adds to the root of a component that is always the same element.
    pub(super) fn outer_of_fixed(&mut self, id: UseIx, c: Var) {
        let plan = self.plan();
        let is_loud = self.frame().is_loud();
        let outer = std::mem::replace(&mut self.frame().is_late, is_loud);
        for i in 0..plan.uses[id].views.len() {
            let root = js::Expr::from(c).member("_n");
            self.outer(id, i, root);
        }
        self.frame().is_late = outer;
    }

    /// What a call adds to one of the elements that the root of its component can be.
    pub(super) fn outer(&mut self, id: UseIx, i: usize, first: js::Expr) {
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
        let has = |event: EventId| {
            events.contains(event)
                || inner_calls.iter().any(|call| {
                    let outer = plan.uses[*call].outer.as_ref();
                    outer.is_some_and(|(layer, _)| layer.events.contains(event))
                })
        };
        self.handlers(
            &usage.usage.outer_handlers,
            &inner,
            of.element.tag == "button",
            &has,
        );
        self.gestures(&usage.usage.outer_gestures, &outer);
        self.motions(css, style, layer, &host);
        self.theme_attribute(&usage.usage.outer, &host, None);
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

    fn slot<'a>(&self, layer: &'a Layer<'p>, index: u8) -> (&'a Slot<'p>, bool) {
        let slot = (layer.slots.iter())
            .find(|slot| slot.index == index || slot.some == Some(index))
            .expect("every number of a style has a slot");
        (slot, slot.index != index)
    }

    /// The value in a slot, whose ends stand for something else.
    fn slot_value(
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
        let bits = self.bits_of(code);
        let comp = self.body.cells.comp();
        let outer = std::mem::replace(&mut self.views.ends, ends(expr));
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
        self.slot_value(slot, |expr| {
            let mut ends = HashMap::new();
            let mut i = 0;
            each_result(expr, &mut |e| {
                let known = leaves.get(i).copied().flatten();
                i += 1;
                let end = known.map_or(End::Test(test), |known| End::Fixed(js::Expr::Bool(known)));
                ends.insert(address(e), end);
            });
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
        let mut e = read::expression(&text, &mut self.script.vars)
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
    fn condition(&mut self, layer: &Layer<'p>, cond: &Cond) -> (js::Expr, u32) {
        match cond {
            Cond::Slot(index) => {
                let (slot, is_some) = self.slot(layer, *index);
                let slot = *slot;
                let (stmts, value, bits) = self.slot_value(&slot, |_| HashMap::new());
                let value = if stmts.is_empty() {
                    value
                } else {
                    self.computed_early(stmts, value, bits)
                };
                let value = if is_some {
                    js::Expr::binary(Binary::Ne, value, js::Expr::Undefined)
                } else {
                    value
                };
                (value, bits)
            }
            Cond::SelfWidth(widths) => {
                let (known, width, bits) = self.own_width();
                let from = js::Expr::Num(f64::from(widths.from).max(0.0));
                let below = js::Expr::Num(f64::from(widths.below));
                let least = js::Expr::binary(Binary::Ge, width.clone(), from);
                let less = js::Expr::binary(Binary::Lt, width, below);
                let both = js::Expr::binary(Binary::And, least, less);
                (
                    js::Expr::cond(known.into(), both, js::Expr::Bool(false)),
                    bits,
                )
            }
            Cond::Dark | Cond::ReducedMotion | Cond::WindowWidth(_) => {
                let media = match cond {
                    Cond::Dark => "(prefers-color-scheme:dark)".to_owned(),
                    Cond::ReducedMotion => "(prefers-reduced-motion:reduce)".to_owned(),
                    Cond::WindowWidth(widths) => {
                        let below = f64::from(widths.below).min(1e9);
                        let from = f64::from(widths.from).max(0.0);
                        format!("({from}px<=width<{below}px)")
                    }
                    _ => unreachable!("one of the three"),
                };
                // Meaning that depends on the device is read once: it can't be a selector.
                let query = js::Expr::call(
                    js::Expr::global("matchMedia"),
                    vec![js::Expr::str(&media)],
                    Span::default(),
                );
                (query.member("matches"), 0)
            }
            Cond::Interaction(_) => (js::Expr::Bool(false), 0),
            Cond::Not(inner) => {
                let (value, bits) = self.condition(layer, inner);
                (value.negated(), bits)
            }
            Cond::All(parts) | Cond::Any(parts) => {
                let is_all = matches!(cond, Cond::All(_));
                let op = if is_all { Binary::And } else { Binary::Or };
                let mut all = None;
                let mut bits = 0;
                for part in parts {
                    let (value, more) = self.condition(layer, part);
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
        let mut given: Vec<(Option<&Cond>, &StyleValue)> = Vec::new();
        for (p, value) in &style.base {
            if *p == prop {
                given.push((None, value));
            }
        }
        for rule in &style.rules {
            for (p, value) in &rule.values {
                if *p == prop {
                    given.push((Some(&rule.cond), value));
                }
            }
        }
        let mut all = js::Expr::Undefined;
        let mut bits = 0;
        let mut stmts = Vec::new();
        for (cond, value) in given {
            let value = match value {
                StyleValue::Const(value) => self.fixed(value.expr()),
                StyleValue::Token(token) => {
                    let (value, more) = self.token_here(*token);
                    bits |= more;
                    value
                }
                StyleValue::Slot(index) => {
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
                    let (test, more) = self.condition(layer, cond);
                    bits |= more;
                    js::Expr::cond(test, value, all)
                }
            };
        }
        Some(Found::Computed {
            stmts,
            value: all,
            bits,
        })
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

    // Meaning

    /// Attributes, and what the program does with them.
    #[allow(clippy::too_many_lines, reason = "a table")]
    fn meaning(
        &mut self,
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
        mut html: Option<&mut Element>,
    ) {
        use PropId as P;
        let words = |words: &[&str]| -> js::Expr {
            js::Expr::Array(
                (words.iter())
                    .map(|word| match *word {
                        "" => js::Expr::Null,
                        word => js::Expr::str(word),
                    })
                    .collect(),
            )
        };
        const STATES: &[&str] = &["", "false", "true", "mixed"];
        // ARIA knows values only for controls. For others the value is their description, and tests see by the empty attribute that it is one.
        let describes = matches!(host.element.role, Some("img" | "group"))
            && element::has(style, P::ValueText)
            && !element::has(style, P::Hint);
        if describes {
            match &mut html {
                Some(html) => html.set("aria-valuetext", ""),
                None => {
                    let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                    let args = vec![js::Expr::str("aria-valuetext"), js::Expr::str("")];
                    let set = js::Expr::method(n, "setAttribute", args);
                    self.once(vec![Stmt::expr(set)]);
                }
            }
        }
        for prop in [
            P::Id,
            P::Role,
            P::Label,
            P::Hint,
            P::ValueText,
            P::Checked,
            P::Selected,
            P::Expanded,
            P::Disabled,
            P::Live,
            P::Hidden,
            P::Inert,
            P::Level,
            P::Focusable,
            P::TabIndex,
        ] {
            if prop == P::Role && !host.element.sets_role && !(host.is_made && host.role.is_none())
            {
                continue;
            }
            let Some(found) = self.found(style, layer, prop) else {
                continue;
            };
            let ty = self.type_of(style, layer, prop);
            let is_bool = ty.is_some_and(|ty| matches!(self.types.get(ty), Ty::Bool));
            let element = &host.element;
            let attribute = match prop {
                P::Id => dom("id", "id"),
                P::Role => plain("role"),
                P::Label if host.kind == NodeKind::Image => dom("alt", "alt"),
                P::Label => dom("aria-label", "ariaLabel"),
                P::Hint => plain("aria-description"),
                P::ValueText if describes => plain("aria-description"),
                P::ValueText => dom("aria-valuetext", "ariaValueText"),
                P::Checked if element.tag == "button" && element.role.is_none() => {
                    dom("aria-pressed", "ariaPressed")
                }
                P::Checked => dom("aria-checked", "ariaChecked"),
                P::Selected => {
                    let selector = element.selected();
                    if selector == "[aria-selected=true]" {
                        dom("aria-selected", "ariaSelected")
                    } else {
                        dom("aria-current", "ariaCurrent")
                    }
                }
                P::Expanded => dom("aria-expanded", "ariaExpanded"),
                P::Disabled if element.has_disabled || host.kind == NodeKind::TextInput => {
                    dom("disabled", "disabled")
                }
                P::Disabled => dom("aria-disabled", "ariaDisabled"),
                P::Live => dom("aria-live", "ariaLive"),
                P::Hidden => dom("aria-hidden", "ariaHidden"),
                P::Inert => dom("inert", "inert"),
                P::Level => dom("aria-level", "ariaLevel"),
                _ => dom("tabindex", "tabIndex"),
            };
            // What the property of the DOM gets for a value of the program.
            let is_native = matches!(attribute.html, "disabled" | "inert");
            let convert = |g: &mut Self, value: js::Expr| -> js::Expr {
                let or_null = |value: js::Expr, text: &str| {
                    js::Expr::cond(value, js::Expr::str(text), js::Expr::Null)
                };
                match prop {
                    P::Role => {
                        let names = super::element::aria_words();
                        js::Expr::binary(Binary::Else, words(&names).index(value), js::Expr::Null)
                    }
                    P::Label => g.label(value, ty, host.kind == NodeKind::Image),
                    P::Hint | P::ValueText => js::Expr::binary(Binary::Or, value, js::Expr::Null),
                    P::Checked | P::Expanded if !is_bool => {
                        let value = js::Expr::binary(Binary::Else, value, js::Expr::int(0));
                        words(STATES).index(value)
                    }
                    P::Checked | P::Expanded => value,
                    P::Selected if attribute.html == "aria-current" => {
                        let word = if element.tag == "a" { "page" } else { "true" };
                        or_null(value, word)
                    }
                    P::Selected => js::Expr::binary(Binary::Else, value, js::Expr::Bool(false)),
                    _ if is_native => value.negated().negated(),
                    P::Disabled | P::Hidden => or_null(value, "true"),
                    P::Live => {
                        let value = js::Expr::binary(Binary::Else, value, js::Expr::int(0));
                        words(&["", "polite", "assertive"]).index(value)
                    }
                    P::Focusable => js::Expr::cond(value, js::Expr::int(0), js::Expr::int(-1)),
                    _ => value,
                }
            };
            match found {
                Found::Constant(value) => {
                    let Some(text) = self.constant_attribute(prop, &value, is_bool, element.tag)
                    else {
                        continue;
                    };
                    match &mut html {
                        // Its element has it by itself.
                        Some(_) if prop == P::Focusable || prop == P::Level => {}
                        Some(html) if prop == P::Hidden || prop == P::Label && text == "\0" => {
                            html.set("aria-hidden", "true");
                        }
                        Some(html) if text == "\0" => html.set(attribute.html, ""),
                        Some(html) => html.set(attribute.html, &text),
                        None => {
                            let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                            let (name, text) = if text == "\0" && prop == P::Label {
                                ("aria-hidden", "true")
                            } else {
                                (attribute.html, text.trim_matches('\0'))
                            };
                            let args = vec![js::Expr::str(name), js::Expr::str(text)];
                            let set = js::Expr::method(n, "setAttribute", args);
                            self.once(vec![Stmt::expr(set)]);
                        }
                    }
                }
                Found::Computed {
                    mut stmts,
                    value,
                    bits,
                } => {
                    let (more, value) = self.apart(|g| convert(g, value));
                    stmts.extend(more);
                    let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                    // What the element says before the first change.
                    let first = (is_native && html.is_some()).then_some(js::Expr::Bool(false));
                    self.set_when_new(stmts, value, bits, first, |value| match attribute.dom {
                        Some(name) => js::Expr::assign(n.member(name), value),
                        None => {
                            // `null` would be a word.
                            let set = js::Expr::method(
                                n.clone(),
                                "setAttribute",
                                vec![js::Expr::str(attribute.html), value.clone()],
                            );
                            let remove = js::Expr::method(
                                n,
                                "removeAttribute",
                                vec![js::Expr::str(attribute.html)],
                            );
                            js::Expr::cond(value, set, remove)
                        }
                    });
                }
            }
            if prop == P::Id && self.uses_ids() {
                let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                let o = self.owner();
                self.once(vec![Stmt::expr(js::Expr::assign(n.member("_by"), o))]);
            }
        }
        if host.kind == NodeKind::Icon
            && let Some(html) = &mut html
            && !element::has(style, P::Label)
        {
            html.set("aria-hidden", "true");
        } else if host.kind == NodeKind::Icon
            && let Some(html) = &mut html
        {
            html.set("role", "img");
        } else if host.kind == NodeKind::Image
            && let Some(html) = &mut html
            && !element::has(style, P::Label)
        {
            html.set("alt", "");
        }
        self.numbers(style, layer, host, html.as_deref_mut());
        self.focus(style, layer, host);
        self.link(style, layer, host, html);
    }

    /// The type of a computed property.
    fn type_of(&self, style: &Style, layer: &Layer<'p>, prop: PropId) -> Option<mosaic_ir::TyId> {
        let rules = style.rules.iter().flat_map(|rule| &rule.values);
        let mut given = rules.chain(&style.base).filter(|(p, _)| *p == prop);
        given.find_map(|(_, value)| match value {
            StyleValue::Slot(index) => match self.slot(layer, *index).0.source {
                Source::Code { expr, .. } => {
                    let mut ty = expr.ty;
                    if let Ty::Optional(inner) = self.types.get(ty) {
                        ty = *inner;
                    }
                    Some(ty)
                }
                Source::SelfWidth(_) => None,
            },
            StyleValue::Const(value) => Some(bare(value.expr()).ty),
            StyleValue::Token(_) => None,
        })
    }

    /// The text of a `Label`. One that is decorative has none.
    fn label(&mut self, value: js::Expr, ty: Option<mosaic_ir::TyId>, is_image: bool) -> js::Expr {
        let none = || {
            if is_image {
                js::Expr::str("")
            } else {
                js::Expr::Null
            }
        };
        if ty.is_some_and(|ty| matches!(self.types.get(ty), Ty::Enum(..))) {
            let value = self.stable("label", value);
            // `{ _tag: 0, _0: text }`
            let text = js::Expr::Member(Box::new(value), js::Name::new("_0"), true);
            return js::Expr::binary(Binary::Or, text, none());
        }
        js::Expr::binary(Binary::Or, value, none())
    }

    /// The text of an attribute that never changes. `"\0"` is an attribute without a value, and nothing no attribute.
    fn constant_attribute(
        &self,
        prop: PropId,
        value: &js::Expr,
        is_bool: bool,
        tag: &str,
    ) -> Option<String> {
        use PropId as P;
        let number = |value: &js::Expr| match value {
            js::Expr::Num(x) => Some(*x as usize),
            js::Expr::Bool(x) => Some(usize::from(*x)),
            _ => None,
        };
        let yes = matches!(value, js::Expr::Bool(true));
        match prop {
            P::Role => {
                let words = super::element::aria_words();
                let word = words.get(number(value)?)?;
                (!word.is_empty()).then(|| (*word).to_owned())
            }
            P::Label => match value {
                js::Expr::Str(text) => Some(text.as_str().to_owned()),
                js::Expr::Object(props) => match props.get(1) {
                    Some(js::tree::Prop::Named(_, js::Expr::Str(text))) => {
                        Some(text.as_str().to_owned())
                    }
                    _ => Some("\0".to_owned()),
                },
                _ => None,
            },
            P::Checked | P::Expanded if is_bool => Some(yes.to_string()),
            P::Checked | P::Expanded => match number(value)? {
                1 => Some("false".to_owned()),
                2 => Some("true".to_owned()),
                3 => Some("mixed".to_owned()),
                _ => None,
            },
            P::Selected => yes.then(|| if tag == "a" { "page" } else { "true" }.to_owned()),
            P::Disabled | P::Hidden if tag == "button" && prop == P::Disabled => {
                yes.then(|| "\0".to_owned())
            }
            P::Disabled | P::Hidden => yes.then(|| "true".to_owned()),
            P::Inert => yes.then(|| "\0".to_owned()),
            P::Live => match number(value)? {
                1 => Some("polite".to_owned()),
                2 => Some("assertive".to_owned()),
                _ => None,
            },
            P::Focusable => yes.then(|| "0".to_owned()),
            _ => match value {
                js::Expr::Str(text) if text.as_str().is_empty() => None,
                js::Expr::Str(text) => Some(text.as_str().to_owned()),
                js::Expr::Num(x) => Some(x.to_string()),
                _ => None,
            },
        }
    }

    /// `value_now`, `value_min` and `value_max`
    fn numbers(
        &mut self,
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
        html: Option<&mut Element>,
    ) {
        let props = [PropId::ValueNow, PropId::ValueMin, PropId::ValueMax];
        if !props.iter().any(|prop| element::has(style, *prop)) {
            return;
        }
        let mut values = Vec::with_capacity(3);
        let mut bits = 0;
        let mut stmts = Vec::new();
        for prop in props {
            values.push(match self.found(style, layer, prop) {
                None => js::Expr::int(0),
                Some(Found::Constant(value)) => value,
                Some(Found::Computed {
                    stmts: more,
                    value,
                    bits: also,
                }) => {
                    stmts.extend(more);
                    bits |= also;
                    js::Expr::binary(Binary::Else, value, js::Expr::int(0))
                }
            });
        }
        if let (Some(html), [js::Expr::Num(now), js::Expr::Num(min), js::Expr::Num(max)]) =
            (html, &*values)
        {
            if *now != 0.0 || min != max {
                for (name, x) in ["now", "min", "max"].iter().zip([now, min, max]) {
                    html.set(&format!("aria-value{name}"), &x.to_string());
                }
            }
            return;
        }
        let n = js::Expr::from(host.inner.var(&mut self.script.vars));
        let mut args = vec![n];
        args.extend(values);
        let set = self.call("setRange", args, Span::default());
        stmts.push(Stmt::expr(set));
        self.piece(bits, stmts);
    }

    /// `autofocus` and `focus_group`
    fn focus(&mut self, style: &Style, layer: &Layer<'p>, host: &Host) {
        match self.found(style, layer, PropId::Autofocus) {
            None | Some(Found::Constant(js::Expr::Bool(false))) => {}
            Some(found) => {
                self.uses(runtime::Part::FOCUS);
                let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                let focus = Stmt::expr(self.call("autofocus", vec![n], Span::default()));
                let (mut stmts, test) = match found {
                    Found::Constant(value) => (Vec::new(), value),
                    Found::Computed { stmts, value, .. } => (stmts, value),
                };
                if matches!(test, js::Expr::Bool(true)) {
                    stmts.push(focus);
                } else {
                    stmts.push(Stmt::new(Js::If(test, vec![focus], Vec::new())));
                }
                self.once(stmts);
            }
        }
        if let Some(found) = self.found(style, layer, PropId::FocusGroup) {
            self.uses(runtime::Part::GROUP);
            self.views.listeners.insert(super::events::Listener::Key);
            let n = js::Expr::from(host.outer.var(&mut self.script.vars));
            let (stmts, value, bits) = found.parts();
            // The cases of `Axis` are what the runtime counts with, and `none` is no group.
            self.set_when_new(stmts, value, bits, None, |value| {
                let group = match value {
                    js::Expr::Num(_) => value,
                    js::Expr::Null => js::Expr::Undefined,
                    value => js::Expr::binary(Binary::Else, value, js::Expr::Undefined),
                };
                js::Expr::assign(n.member("_group"), group)
            });
        }
    }

    /// `href`
    fn link(&mut self, style: &Style, layer: &Layer<'p>, host: &Host, html: Option<&mut Element>) {
        let Some(found) = self.found(style, layer, PropId::Href) else {
            return;
        };
        self.uses(runtime::Part::LINK);
        self.views.listeners.insert(super::events::Listener::Click);
        let is_anchor = host.element.tag == "a";
        match found {
            Found::Constant(js::Expr::Str(href)) => {
                let Some(place) = Address::read(href.as_str()) else {
                    return;
                };
                let is_inside = matches!(place, Address::Inside(_));
                match html {
                    Some(html) if is_anchor => {
                        let base = self.options.base_path.trim_end_matches('/');
                        let there = href.as_str().trim();
                        let there = if is_inside {
                            format!("{base}{there}")
                        } else {
                            there.to_owned()
                        };
                        html.set("href", &there);
                    }
                    _ => {
                        let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                        let args = vec![n, js::Expr::Str(href)];
                        let set = self.call("setLink", args, Span::default());
                        self.once(vec![Stmt::expr(set)]);
                    }
                }
                if is_inside {
                    self.goes_inside(host);
                }
            }
            found => {
                let (stmts, value, bits) = found.parts();
                let value = js::Expr::binary(Binary::Else, value, js::Expr::str(""));
                let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                let set = self.of_runtime("setLink");
                self.set_when_new(stmts, value, bits, None, |value| {
                    js::Expr::call(set, vec![n, value], Span::default())
                });
                self.goes_inside(host);
            }
        }
    }

    // Text

    /// The text of a `Text` or `Span`.
    fn text_inside(&mut self, style: &Style, layer: &Layer<'p>) -> Option<Part> {
        match self.found(style, layer, PropId::Text)? {
            Found::Constant(js::Expr::Str(text)) if text.as_str().is_empty() => None,
            Found::Constant(js::Expr::Str(text)) => Some(Part::Text(text.as_str().to_owned())),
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

/// `background-color` as `backgroundColor`
fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut is_start = false;
    for c in name.chars() {
        match c {
            '-' => is_start = true,
            c if std::mem::take(&mut is_start) && !out.is_empty() => {
                out.extend(c.to_uppercase());
            }
            c => out.push(c),
        }
    }
    // `-webkit-…` begins with a capital letter there, which the DOM takes in both forms.
    out
}
