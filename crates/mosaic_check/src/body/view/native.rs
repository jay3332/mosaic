//! What the checker knows of components without a body around it: conditions of rules that a platform can test itself, and
//! defaults that callers can compute.

use std::rc::Rc;

use mosaic_base::Symbol;
use mosaic_ir::visit::{VisitorMut, each_expr};
use mosaic_ir::{
    BinaryOp, CellKind, Code, CompId, Component, Const, Expr, ExprKind, StyleCond, Ty, TyId,
    TypeTable, UnaryOp,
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
    /// What every view takes.
    pub(crate) fn every_view(&self) -> Rc<ViewSig> {
        let found = self.lang.every_view.and_then(|id| self.view_sig(id));
        found.unwrap_or_else(nothing)
    }

    /// What something takes besides what it declares: for a gesture, that is nothing.
    pub(super) fn every_of(&self, sig: &ViewSig) -> Rc<ViewSig> {
        match sig.target {
            ViewTarget::Gesture(_) => nothing(),
            _ => self.every_view(),
        }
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
        let (parts, is_and) = match &code.expr.kind {
            ExprKind::And(a, b) => ([a, b], true),
            ExprKind::Or(a, b) => ([a, b], false),
            _ => return StyleCond::Code(code),
        };
        let is_simple = |e: &Expr| {
            native(of, e).is_some()
                || matches!(&e.kind, ExprKind::Cell(_))
                || matches!(&e.kind, ExprKind::Unary(UnaryOp::Not, e) if matches!(e.kind, ExprKind::Cell(_)))
        };
        let has_native = parts.iter().any(|e| native(of, e).is_some());
        if !has_native || !parts.iter().all(|e| is_simple(e)) {
            return StyleCond::Code(code);
        }
        let parts = parts.map(|e| match native(of, e) {
            Some(cond) => cond,
            None => StyleCond::Code(alone(&code.locals, (**e).clone())),
        });
        match is_and {
            true => StyleCond::All(parts.into()),
            false => StyleCond::Any(parts.into()),
        }
    }

    /// Whether the default of a property is the same wherever it is computed.
    pub(super) fn is_movable(&self, code: &Code) -> bool {
        let mut is_movable = true;
        each_expr(&code.expr, &mut |e| {
            is_movable &= !matches!(
                e.kind,
                ExprKind::Cell(_)
                    | ExprKind::ViewBlock(_)
                    | ExprKind::Closure(..)
                    | ExprKind::Emit(..)
                    | ExprKind::Reload(_)
            );
        });
        is_movable
    }

    /// Puts type arguments into code of something with type parameters.
    pub(super) fn fill_params(&mut self, code: &mut Code, args: &[TyId]) {
        let mut filler = Filler { c: self, args };
        for local in &mut code.locals.raw {
            local.ty = filler.c.subst(local.ty, args, None);
        }
        filler.expr(&mut code.expr);
    }
}

/// A signature without anything.
fn nothing() -> Rc<ViewSig> {
    Rc::new(ViewSig {
        sig: Rc::new(Sig {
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

struct Filler<'f, 'a> {
    c: &'f mut Checker<'a>,
    args: &'f [TyId],
}

impl VisitorMut for Filler<'_, '_> {
    fn ty(&mut self, id: &mut TyId) {
        *id = self.c.subst(*id, self.args, None);
    }
}

fn native(comp: &Component, e: &Expr) -> Option<StyleCond> {
    match &e.kind {
        ExprKind::Cell(cell) => match comp.cells[*cell].kind {
            CellKind::Environment(name) if name == "dark" => Some(StyleCond::Dark),
            CellKind::Environment(name) if name == "reduced_motion" => {
                Some(StyleCond::ReducedMotion)
            }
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
            match comp.cells[cell].kind {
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
