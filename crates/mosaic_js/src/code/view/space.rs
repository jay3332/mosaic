//! Scenes and the things in them. Each is an element, which also says what it is to assistive technology, and the script tells the runtime their values:
//! all numbers in one, as [`mosaic_abi::ValueKind::Numbers`] says. `runtime/src/scene.js` hands them on to the module that paints.

use std::collections::HashMap;

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, ValueKind};
use mosaic_base::Span;
use mosaic_ir::style::{Cond, Layer, Source, Style, StyleValue};
use mosaic_ir::{CompUse, Const, Dim, Expr, ExprKind, Ty, TyId};

use super::attrs::{Asked, Host, given};
use super::element::bare;
use crate::code::{Gen, Helper};
use crate::js::tree::{Binary, StmtKind as Js, Unary};
use crate::js::{self, Stmt};
use crate::runtime::Part;

/// Whether it is a scene, or a thing in one.
pub(super) fn is_in_space(kind: NodeKind) -> bool {
    kind == NodeKind::SceneView || kind.is_thing()
}

/// Whether it is a thing without a box of its own on the page.
pub(super) fn is_boxless(kind: NodeKind) -> bool {
    kind.is_thing() && !matches!(kind, NodeKind::Pin | NodeKind::Backdrop)
}

/// The class of `reset.css` for a scene or a thing.
pub(super) fn class(kind: NodeKind) -> Option<&'static str> {
    match kind {
        NodeKind::SceneView => Some("scene"),
        NodeKind::Pin => Some("pinned"),
        NodeKind::Backdrop => Some("back"),
        kind if kind.is_thing() => Some("thing"),
        _ => None,
    }
}

/// Whether the module that paints is told of a property. All others are about the element.
fn is_told(kind: NodeKind, prop: PropId) -> bool {
    use PropId as P;
    if prop.kind() == ValueKind::Numbers || matches!(prop, P::Follow | P::Animate | P::Picture) {
        return true;
    }
    match kind {
        NodeKind::SceneView | NodeKind::Backdrop => false,
        // The flat views in it come, go and fade as others do.
        NodeKind::Pin => matches!(prop, P::Id | P::Inert),
        _ => matches!(
            prop,
            P::Scale | P::Opacity | P::Enter | P::Exit | P::Id | P::Inert
        ),
    }
}

/// What the style sheet gets to know of a scene or a thing.
pub(super) fn flat(kind: NodeKind, style: &Style) -> Style {
    let stays = |prop: PropId| match kind {
        NodeKind::SceneView | NodeKind::Pin => prop.kind() != ValueKind::Numbers,
        // It has no box of its own, except for assistive technology and the ring. The runtime gives its cursor to the scene.
        _ => matches!(prop, PropId::FocusRing | PropId::Cursor),
    };
    let mut style = style.clone();
    style.base.retain(|(prop, _)| stays(*prop));
    for rule in &mut style.rules {
        rule.values.retain(|(prop, _)| stays(*prop));
    }
    style.rules.retain(|rule| !rule.values.is_empty());
    style
}

/// As what the style sheet sees it.
pub(super) fn flat_kind(kind: NodeKind) -> NodeKind {
    match kind {
        NodeKind::Pin | NodeKind::Backdrop => NodeKind::Layer,
        kind if kind.is_thing() => NodeKind::Box,
        kind => kind,
    }
}

/// Whether a condition asks for something that the runtime finds out about a thing.
fn asks_state(cond: &Cond) -> bool {
    match cond {
        Cond::Interaction(what) => !matches!(what, Interaction::Carried | Interaction::Targeted),
        Cond::Not(inner) => asks_state(inner),
        Cond::All(parts) | Cond::Any(parts) => parts.iter().any(asks_state),
        _ => false,
    }
}

impl<'p> Gen<'p> {
    /// Tells the runtime of a scene or a thing, or what a call adds to one. Of several values of a property, that with the highest `level` counts.
    pub(super) fn in_space(&mut self, style: &Style, layer: &Layer<'p>, host: &Host, level: usize) {
        if !is_in_space(host.kind) {
            return;
        }
        // A scene that nobody can press needs nothing that finds things. `measure` comes from the runtime.
        let mut events = layer.events.iter();
        let rules = style.rules.iter().flat_map(|rule| &rule.values);
        let mut props = style.base.iter().chain(rules).map(|(prop, _)| *prop);
        if host.kind == NodeKind::Backdrop
            || events.any(|event| event != EventId::Measure)
            || is_boxless(host.kind) && props.any(|prop| prop == PropId::Cursor)
        {
            self.uses(Part::HITS);
        }
        let n = self.node_var(&host.outer);
        if level == 0 {
            self.uses(Part::SPACE);
            let kind = js::Expr::int((host.kind as u8).into());
            let made = self.call("thing", vec![n.clone(), kind], Span::default());
            self.once(vec![Stmt::expr(made)]);
        }
        let mut told: Vec<PropId> = Vec::new();
        let rules = style.rules.iter().flat_map(|rule| &rule.values);
        for (prop, _) in style.base.iter().chain(rules) {
            if is_told(host.kind, *prop) && !told.contains(prop) {
                told.push(*prop);
            }
        }
        told.sort_unstable_by_key(|prop| *prop as u8);
        let (mut always, mut asked) = (Vec::new(), Vec::new());
        let mut asked_bits = 0;
        for prop in told {
            let asks = given(style, prop)
                .iter()
                .any(|(cond, _)| cond.is_some_and(asks_state));
            let (mut stmts, value, bits) = self.told(style, layer, prop, &n);
            let what = js::Expr::int((prop as u8).into());
            let mut args = vec![n.clone(), what, value];
            if level > 0 {
                args.push(js::Expr::int(level as i64));
            }
            stmts.push(Stmt::expr(self.call("say", args, Span::default())));
            if asks {
                asked_bits |= bits;
                asked.extend(stmts);
            } else if bits == 0 {
                always.extend(stmts);
            } else {
                self.piece(bits, stmts);
            }
        }
        if !always.is_empty() {
            self.once(always);
        }
        if !asked.is_empty() {
            // The runtime does it once more when the pointer or the focus comes or goes.
            self.uses(Part::HITS);
            let f = self.var("ask");
            let work = js::Func::arrow(Vec::new(), asked);
            self.make(Stmt::constant(f, work.into()));
            let hears = self.call("asksAgain", vec![n.clone(), f.into()], Span::default());
            self.once(vec![Stmt::expr(hears)]);
            let call = js::Expr::call(f.into(), Vec::new(), Span::default());
            self.piece(asked_bits, vec![Stmt::expr(call)]);
        }
    }

    /// Gestures of a scene or a thing have to find what the pointer is over.
    pub(super) fn gestures_in_space(&mut self, gestures: &[CompUse], kind: NodeKind) {
        if !gestures.is_empty() && is_in_space(kind) {
            self.uses(Part::HITS);
        }
    }

    /// The numbers of a property: `null` for none, and `undefined` if no condition around them holds.
    fn told(
        &mut self,
        style: &Style,
        layer: &Layer<'p>,
        prop: PropId,
        n: &js::Expr,
    ) -> (Vec<Stmt>, js::Expr, u32) {
        let (mut all, mut bits, mut stmts) = (js::Expr::Undefined, 0, Vec::new());
        for (cond, value) in given(style, prop) {
            let (value, ty) = match value.expect("only transitions have none") {
                StyleValue::Const(value) => {
                    let value = value.expr();
                    match prop {
                        PropId::Picture => (self.fixed(value), None),
                        _ if matches!(bare(value).kind, ExprKind::None) => (js::Expr::Null, None),
                        _ => {
                            let mut numbers = Vec::new();
                            constants(bare(value), &mut numbers);
                            let numbers = numbers.into_iter().map(js::Expr::Num).collect();
                            let value = self.led(prop, value.ty, numbers);
                            (value, None)
                        }
                    }
                }
                StyleValue::Token(token) => {
                    let (value, more) = self.token_here(*token);
                    bits |= more;
                    (value, Some(self.program.tokens[*token].ty))
                }
                StyleValue::Slot(index) => {
                    let slot = *self.slot(layer, *index).0;
                    let Source::Code { expr, .. } = slot.source else {
                        unreachable!("the size of a component is no value of a thing")
                    };
                    let (before, value, more) = self.slot_value(&slot, |_| HashMap::new());
                    bits |= more;
                    stmts.extend(before);
                    (value, Some(expr.ty))
                }
            };
            let value = match ty {
                Some(ty) if prop != PropId::Picture => {
                    let (more, value) = self.apart(|g| g.numbers_or_none(prop, ty, value));
                    stmts.extend(more);
                    value
                }
                _ => value,
            };
            all = match cond {
                None => value,
                Some(cond) => {
                    let (test, more) = self.condition(layer, cond, Asked::InSpace(n));
                    bits |= more;
                    js::Expr::cond(test, value, all)
                }
            };
        }
        (stmts, all, bits)
    }

    fn numbers_or_none(&mut self, prop: PropId, ty: TyId, value: js::Expr) -> js::Expr {
        let Ty::Optional(inner) = *self.types.get(ty) else {
            let numbers = self.numbers_in(ty, value);
            return self.led(prop, ty, numbers);
        };
        let value = self.stable("v", value);
        let there = self.numbers_in(inner, value.clone());
        let there = self.led(prop, inner, there);
        let is_none = js::Expr::binary(Binary::Eq, value, js::Expr::Undefined);
        js::Expr::cond(is_none, js::Expr::Null, there)
    }

    /// The numbers of a property, with those that say how to read them in front.
    fn led(&mut self, prop: PropId, ty: TyId, mut numbers: Vec<js::Expr>) -> js::Expr {
        let mut all = Vec::new();
        match prop {
            PropId::Animate => {
                let has_parts = matches!(self.types.get(ty), Ty::Struct(..));
                all.push(js::Expr::int(has_parts.into()));
            }
            PropId::Enter | PropId::Exit => {
                let name = if prop == PropId::Exit {
                    "motion.exit"
                } else {
                    "motion.enter"
                };
                let program = self.program;
                let usual = crate::css::named_token(program, name)
                    .and_then(|token| program.themes.raw.first()?.values.get(token));
                let mut usually = Vec::new();
                match usual {
                    Some(usual) => constants(bare(usual), &mut usually),
                    None => usually.push(0.0),
                }
                all.extend(usually.into_iter().map(js::Expr::Num));
            }
            _ => {}
        }
        all.append(&mut numbers);
        js::Expr::Array(all)
    }

    // Numbers

    /// All numbers in a value, as items of a list.
    fn numbers_in(&mut self, ty: TyId, value: js::Expr) -> Vec<js::Expr> {
        let ty = self.types.base(ty);
        match self.types.get(ty) {
            Ty::Bool => vec![js::Expr::Unary(Unary::Plus, Box::new(value))],
            Ty::Int(_) | Ty::Dim(Dim::Bytes) if self.types.is_big(ty) => {
                let number = js::Expr::global("Number");
                vec![js::Expr::call(number, vec![value], Span::default())]
            }
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Char => vec![value],
            Ty::Enum(id, _) if self.types.is_plain(*id) => vec![value],
            Ty::Str => {
                let codes = self.call("chars", vec![value], Span::default());
                vec![js::Expr::Spread(Box::new(codes))]
            }
            // A struct that is made here isn't made at all.
            Ty::Struct(id, _) if matches!(value, js::Expr::Object(_)) => {
                let js::Expr::Object(props) = value else {
                    unreachable!("it was asked")
                };
                let fields = &self.program.structs[*id].fields;
                let is_whole = props.len() == fields.len()
                    && (props.iter()).all(|prop| matches!(prop, js::tree::Prop::Named(..)));
                if !is_whole {
                    return self.spread(ty, js::Expr::Object(props));
                }
                let mut all = Vec::new();
                for (prop, field) in props.into_iter().zip(fields) {
                    if let js::tree::Prop::Named(_, value) = prop {
                        all.extend(self.numbers_in(field.ty, value));
                    }
                }
                all
            }
            _ => self.spread(ty, value),
        }
    }

    fn spread(&mut self, ty: TyId, value: js::Expr) -> Vec<js::Expr> {
        let f = self.helper(Helper::Numbers, ty);
        let list = js::Expr::call(f.into(), vec![value], Span::default());
        vec![js::Expr::Spread(Box::new(list))]
    }

    /// The body of a function that gives a list of all numbers in a value.
    pub(in crate::code) fn numbers_function(&mut self, ty: TyId) -> js::Func {
        let v = self.var("v");
        let value = js::Expr::from(v);
        let list = |all| Stmt::new(Js::Return(Some(js::Expr::Array(all))));
        let mut stmts = Vec::new();
        match self.types.get(ty) {
            Ty::Struct(id, _) => {
                let fields = &self.program.structs[*id].fields;
                let mut all = Vec::new();
                for (i, field) in fields.iter().enumerate() {
                    let part = self.part(value.clone(), ty, i as u32);
                    all.extend(self.numbers_in(field.ty, part));
                }
                stmts.push(list(all));
            }
            Ty::Tuple(parts) => {
                let mut all = Vec::new();
                for (i, part_ty) in parts.iter().enumerate() {
                    let part = self.part(value.clone(), ty, i as u32);
                    all.extend(self.numbers_in(*part_ty, part));
                }
                stmts.push(list(all));
            }
            Ty::Color => {
                let color = self.call("shadesOf", vec![value], Span::default());
                stmts.push(Stmt::new(Js::Return(Some(color))));
            }
            Ty::Optional(inner) => {
                let is_none = js::Expr::binary(Binary::Eq, value.clone(), js::Expr::Undefined);
                stmts.push(Stmt::new(Js::If(
                    is_none,
                    vec![list(vec![js::Expr::int(0)])],
                    Vec::new(),
                )));
                let mut all = vec![js::Expr::int(1)];
                all.extend(self.numbers_in(*inner, value));
                stmts.push(list(all));
            }
            Ty::List(item) => {
                let count = value.clone().member("length");
                let x = self.var("x");
                let each = self.numbers_in(*item, x.into());
                let is_same = matches!(&each[..], [js::Expr::Var(only)] if *only == x);
                let items = if is_same {
                    value
                } else {
                    let each = js::Func::giving(vec![x], js::Expr::Array(each));
                    // Not every list is an array.
                    let all = js::Expr::Array(vec![js::Expr::Spread(Box::new(value))]);
                    js::Expr::method(all, "flatMap", vec![each.into()])
                };
                stmts.push(list(vec![count, js::Expr::Spread(Box::new(items))]));
            }
            Ty::Enum(id, _) => {
                let tag = value.clone().member("_tag");
                let cases = &self.program.enums[*id].cases;
                for (i, case) in cases.iter().enumerate() {
                    if case.payload.is_empty() {
                        continue;
                    }
                    let number = js::Expr::int(i as i64);
                    let mut all = vec![number.clone()];
                    for (i, (_, ty)) in case.payload.iter().enumerate() {
                        let part = value.clone().member(&format!("_{i}"));
                        all.extend(self.numbers_in(*ty, part));
                    }
                    let is_it = js::Expr::binary(Binary::Eq, tag.clone(), number);
                    stmts.push(Stmt::new(Js::If(is_it, vec![list(all)], Vec::new())));
                }
                stmts.push(list(vec![tag]));
            }
            other => unreachable!("{other:?} has no numbers"),
        }
        js::Func::arrow(vec![v], stmts)
    }
}

/// All numbers in a constant.
fn constants(e: &Expr, out: &mut Vec<f64>) {
    // Some types say whether there is something.
    match &e.kind {
        ExprKind::Some(inner) => {
            out.push(1.0);
            return constants(inner, out);
        }
        ExprKind::Convert(_, inner) => return constants(inner, out),
        _ => {}
    }
    match &e.kind {
        ExprKind::None => out.push(0.0),
        ExprKind::Const(Const::Bool(on)) => out.push(f64::from(u8::from(*on))),
        ExprKind::Const(Const::Int(n)) => out.push(*n as f64),
        ExprKind::Const(Const::Float(x)) => out.push(*x),
        ExprKind::Const(Const::Char(c)) => out.push(u32::from(*c).into()),
        ExprKind::Const(Const::Str(text)) => {
            out.extend(text.as_str().chars().map(|c| f64::from(u32::from(c))));
        }
        ExprKind::Const(Const::Color(color)) => {
            // As short as it can be written for 32 bits, which is all that is left of it.
            let part = |part: u8| (f32::from(part) / 255.0).to_string().parse().unwrap_or(0.0);
            out.extend(color.to_be_bytes().map(part));
        }
        ExprKind::Const(Const::Bytes(bytes)) => {
            out.push(bytes.len() as f64);
            out.extend(bytes.iter().map(|byte| f64::from(*byte)));
        }
        ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
            parts.iter().for_each(|part| constants(part, out));
        }
        ExprKind::List(items) => {
            out.push(items.len() as f64);
            items.iter().for_each(|item| constants(item, out));
        }
        ExprKind::Variant(case, parts) => {
            out.push(f64::from(*case));
            parts.iter().for_each(|part| constants(part, out));
        }
        other => unreachable!("{other:?} is no constant with numbers"),
    }
}
