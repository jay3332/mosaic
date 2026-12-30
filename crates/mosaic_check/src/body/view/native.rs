//! What the checker knows of components without a body around it: conditions of rules that a platform can test itself, and
//! defaults that callers can compute.

use std::sync::Arc;

use mosaic_abi::NodeKind;
use mosaic_base::{IndexVec, Symbol};
use mosaic_ir::{
    BinaryOp, CellKind, Code, CompId, Component, Const, Expr, ExprKind, Local, LocalId, StyleCond,
    Ty, TyId, TypeTable, UnaryOp, ViewKind,
};
use mosaic_syntax::ast::{ItemKind, MemberKind};

use super::super::Body;
use super::sheet::alone;
use crate::checker::Checker;
use crate::comps::{ViewSig, ViewTarget};
use crate::decl::{OtherId, Sig, TypeParams};
use crate::index::DefinitionId;
use crate::members::Env;

impl Checker<'_> {
    /// What every view of a kind takes.
    pub(crate) fn every(&self, kind: ViewKind) -> Arc<ViewSig> {
        let found = self.lang.every[kind as usize].and_then(|id| self.view_sig(id));
        found.unwrap_or_else(nothing)
    }

    /// What something takes besides what it declares: for a gesture, that is nothing.
    pub(crate) fn every_of(&self, sig: &ViewSig) -> Arc<ViewSig> {
        match sig.target {
            ViewTarget::Gesture(_) => nothing(),
            ViewTarget::Comp(comp) if self.is_only_placed(comp) => {
                let names = ["at", "animate", "enter", "exit", "id"];
                only(&self.every(ViewKind::Thing), &names)
            }
            ViewTarget::Node(NodeKind::Pin) => {
                let names = [
                    "at", "opacity", "animate", "enter", "exit", "id", "hidden", "inert",
                ];
                only(&self.every(ViewKind::Thing), &names)
            }
            _ => self.every(sig.shows()),
        }
    }

    /// Whether a component is `Light` or `Line` of `scene3d`. These are things without a size and a front, so most of what things take says nothing about
    /// them.
    fn is_only_placed(&self, comp: CompId) -> bool {
        let of = &self.program.comps[comp];
        matches!(of.name.as_str(), "Light" | "Line") && self.project.is_std(of.span.file)
    }

    /// The default of a property of a built-in view, which has no component to ask.
    pub(super) fn built_in_default(&mut self, on: OtherId, name: Symbol, ty: TyId) -> Option<Code> {
        let ItemKind::Component(ast) = &self.others[on].item.kind else {
            return None;
        };
        let default = ast.members.iter().find_map(|member| match &member.kind {
            MemberKind::Property(param) if param.name.name == name => param.default.as_ref(),
            _ => None,
        })?;
        let before = self.before();
        let env = Env::module(self.others[on].module);
        let mut body = Body::new(self, env, TypeParams::from([]), None);
        let code = body.code(|b| b.check(default, ty));
        self.take_back(before, default.span);
        Some(code)
    }

    /// An enum of the library without payloads, by its name.
    pub(super) fn style_enum(&mut self, name: &str) -> Option<TyId> {
        let id = *self.lang.enums.get(&Symbol::new(name))?;
        Some(self.ty(Ty::Enum(id, Vec::new())))
    }

    /// The condition of a rule in the form that a platform can test itself, as far as there is one.
    pub(super) fn native(&self, comp: CompId, code: Code) -> StyleCond {
        native(&self.program.comps[comp], &code.expr).unwrap_or_else(|| self.split(comp, code))
    }

    /// Takes apart `a && b`, if the order of evaluation doesn't matter, so that at least a part is native.
    fn split(&self, comp: CompId, code: Code) -> StyleCond {
        let of = &self.program.comps[comp];
        match has_native(of, &code.expr) && is_harmless(&code.expr) {
            true => split(of, &code.locals, &code.expr),
            false => StyleCond::Code(code),
        }
    }
}

/// A signature with only some of its properties.
fn only(of: &ViewSig, names: &[&str]) -> Arc<ViewSig> {
    let is_kept = |name: Symbol| names.contains(&name.as_str());
    let places = of.sig.params.iter().map(|param| is_kept(param.name));
    let places: Vec<bool> = places.collect();
    fn kept<T: Clone>(all: &[T], places: &[bool]) -> Vec<T> {
        let kept = all.iter().zip(places).filter(|(_, is)| **is);
        kept.map(|(one, _)| one.clone()).collect()
    }
    Arc::new(ViewSig {
        sig: Arc::new(Sig {
            params: kept(&of.sig.params, &places),
            ..(*of.sig).clone()
        }),
        prop_defs: kept(&of.prop_defs, &places),
        cells: kept(&of.cells, &places),
        events: Vec::new(),
        def: of.def,
        target: ViewTarget::Every,
    })
}

/// A signature without anything.
fn nothing() -> Arc<ViewSig> {
    Arc::new(ViewSig {
        sig: Arc::new(Sig {
            name: Symbol::new("View"),
            generics: Vec::new(),
            params: Vec::new(),
            this: None,
            ret: TypeTable::VIEW,
            is_async: false,
        }),
        prop_defs: Vec::new(),
        cells: Vec::new(),
        events: Vec::new(),
        def: DefinitionId(0),
        target: ViewTarget::Every,
    })
}

/// Whether a part of a condition is one that a platform can test.
fn has_native(comp: &Component, e: &Expr) -> bool {
    match &e.kind {
        ExprKind::And(a, b) | ExprKind::Or(a, b) => has_native(comp, a) || has_native(comp, b),
        _ => native(comp, e).is_some(),
    }
}

/// Whether nothing happens if this is evaluated although it doesn't matter.
fn is_harmless(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Cell(_) | ExprKind::Const(_) | ExprKind::Token(_) | ExprKind::None => true,
        ExprKind::Unary(UnaryOp::Not, e) | ExprKind::Field(e, _) | ExprKind::Some(e) => {
            is_harmless(e)
        }
        ExprKind::Variant(_, parts) => parts.iter().all(is_harmless),
        ExprKind::And(a, b)
        | ExprKind::Or(a, b)
        | ExprKind::Binary(
            BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge,
            a,
            b,
        ) => is_harmless(a) && is_harmless(b),
        _ => false,
    }
}

fn split(comp: &Component, locals: &IndexVec<LocalId, Local>, e: &Expr) -> StyleCond {
    if let Some(cond) = native(comp, e) {
        return cond;
    }
    if has_native(comp, e) {
        let mut parts = Vec::new();
        match &e.kind {
            ExprKind::And(a, b) => {
                for part in [a, b] {
                    match split(comp, locals, part) {
                        StyleCond::All(inner) => parts.extend(inner),
                        other => parts.push(other),
                    }
                }
                return StyleCond::All(parts);
            }
            ExprKind::Or(a, b) => {
                for part in [a, b] {
                    match split(comp, locals, part) {
                        StyleCond::Any(inner) => parts.extend(inner),
                        other => parts.push(other),
                    }
                }
                return StyleCond::Any(parts);
            }
            _ => {}
        }
    }
    StyleCond::Code(alone(locals, e.clone()))
}

fn native(comp: &Component, e: &Expr) -> Option<StyleCond> {
    match &e.kind {
        ExprKind::Cell(cell) => match comp.cells.get(*cell)?.kind {
            CellKind::Environment(name) if name == "dark" => Some(StyleCond::Dark),
            CellKind::Environment(name) if name == "reduced_motion" => {
                Some(StyleCond::ReducedMotion)
            }
            CellKind::Environment(name) if name == "can_hover" => Some(StyleCond::CanHover),
            _ => None,
        },
        ExprKind::Unary(UnaryOp::Not, e) => Some(StyleCond::Not(Box::new(native(comp, e)?))),
        ExprKind::And(a, b) => Some(StyleCond::All(vec![native(comp, a)?, native(comp, b)?])),
        ExprKind::Or(a, b) => Some(StyleCond::Any(vec![native(comp, a)?, native(comp, b)?])),
        ExprKind::Binary(op, a, b) => {
            let limit = |e: &Expr| match e.kind {
                ExprKind::Const(Const::Float(limit)) if limit.is_finite() => Some(limit),
                _ => None,
            };
            let (size, limit, is_flipped) = match (limit(a), limit(b)) {
                (None, Some(limit)) => (a, limit, false),
                (Some(limit), None) => (b, limit, true),
                _ => return None,
            };
            let (from, below) = match (op, is_flipped) {
                (BinaryOp::Ge, false) | (BinaryOp::Le, true) => (Some(limit), None),
                (BinaryOp::Lt, false) | (BinaryOp::Gt, true) => (None, Some(limit)),
                _ => return None,
            };
            let ExprKind::Cell(cell) = size.kind else {
                return None;
            };
            match comp.cells.get(cell)?.kind {
                CellKind::SelfWidth => Some(StyleCond::SelfWidth(from, below)),
                CellKind::Environment(name) if name == "window.width" => {
                    Some(StyleCond::WindowWidth(from, below))
                }
                _ => None,
            }
        }
        _ => None,
    }
}
