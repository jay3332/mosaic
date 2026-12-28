//! `fits(self)` for components that don't say it: for `mosaic check --strict`, and as a warning about lines that overflow.

use mosaic_abi::Overflow;
use mosaic_base::{IndexVec, Span, Symbol};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BinaryOp, Code, CompId, Component, Const, Dim, Expr, ExprKind, Local, LocalId, Program,
    Quantifier, Ty, TyId, TypeTable, UnaryOp, View,
};

use crate::spec::{IN_LINE, IS_AT};

/// What is asked of a component.
pub(super) struct Asked {
    /// Nothing sticks out of its container.
    pub inside: Code,
    /// The same only for the children of a `Row`, `Column` or `Flow`.
    pub in_line: Code,
    /// No text is cut without a sign, unless whoever uses the component asks for that with one of its properties.
    pub whole: Code,
}

struct Maker {
    px: TyId,
    overflow: TyId,
    span: Span,
}

impl Maker {
    fn expr(&self, kind: ExprKind, ty: TyId) -> Expr {
        Expr::new(kind, ty, self.span)
    }

    fn attr(&self, of: Expr, name: &str, ty: TyId) -> Expr {
        self.expr(ExprKind::SpecAttr(Box::new(of), Symbol::new(name)), ty)
    }

    fn itself(&self) -> Expr {
        self.expr(ExprKind::SpecSelf, TypeTable::VIEW_REF)
    }

    fn compared(&self, op: BinaryOp, a: Expr, b: Expr) -> Expr {
        let kind = ExprKind::Binary(op, Box::new(a), Box::new(b));
        self.expr(kind, TypeTable::BOOL)
    }

    /// `forall v in self.what { … }`
    fn forall(&self, what: &str, body: impl FnOnce(&Self, Expr) -> Expr) -> Code {
        let name = Symbol::new("v");
        let mut locals: IndexVec<LocalId, Local> = IndexVec::new();
        let id = locals.push(Local {
            name,
            ty: TypeTable::VIEW_REF,
            mutable: false,
            span: self.span,
        });
        let view = self.expr(ExprKind::Local(id), TypeTable::VIEW_REF);
        let quantifier = Quantifier {
            exists: false,
            names: vec![id],
            domain: self.attr(self.itself(), what, TypeTable::VIEW_REF),
            filter: None,
            body: body(self, view),
        };
        let kind = ExprKind::Quantifier(Box::new(quantifier));
        let mut code = Code::constant(self.expr(kind, TypeTable::BOOL));
        code.locals = locals;
        code
    }
}

impl Asked {
    /// `None` if the component says itself for which widths it is made, or has no views.
    pub(super) fn of(program: &Program, comp: CompId) -> Option<Self> {
        let this = &program.comps[comp];
        // Conditions and loops around nothing show nothing.
        let is_shown = |view: &View| {
            !matches!(
                view,
                View::If { .. } | View::Match { .. } | View::For { .. }
            )
        };
        let has_views = (this.blocks.iter()).any(|block| block.views.iter().any(is_shown));
        if !has_views || says_width(this) {
            return None;
        }
        let find = |is: &dyn Fn(&Ty) -> bool| program.types.iter().find(|(_, ty)| is(ty));
        let overflow = |ty: &Ty| match ty {
            Ty::Enum(id, _) => program.enums[*id].name == "Overflow",
            _ => false,
        };
        let make = Maker {
            // A program that has no lengths, or no texts that overflow, doesn't care.
            px: find(&|ty| *ty == Ty::Dim(Dim::Px)).map_or(TypeTable::FLOAT, |(id, _)| id),
            overflow: find(&overflow).map_or(TypeTable::ERROR, |(id, _)| id),
            span: this.span,
        };
        let inside = |relation: &str| {
            make.forall("descendants", |make, view| {
                let parent = make.attr(view.clone(), "parent", TypeTable::VIEW_REF);
                let relation = Symbol::new(relation);
                let kind = ExprKind::SpecCall(Box::new(view), relation, vec![parent]);
                make.expr(kind, TypeTable::BOOL)
            })
        };
        Some(Self {
            inside: inside("inside"),
            in_line: inside(IN_LINE),
            whole: make.forall("texts", |make, view| {
                let width = make.attr(view.clone(), "width", make.px);
                let natural = make.attr(view.clone(), "natural_width", make.px);
                let is_whole = make.compared(BinaryOp::Ge, width, natural);
                let clip = ExprKind::Variant(Overflow::Clip as u32, Vec::new());
                let clip = make.expr(clip, make.overflow);
                let how = make.attr(view, "overflow", make.overflow);
                let has_sign = make.compared(BinaryOp::Ne, how, clip.clone());
                let either = |a: Expr, b: Expr| {
                    make.expr(ExprKind::Or(Box::new(a), Box::new(b)), TypeTable::BOOL)
                };
                // Where a property is given as `.clip`, the component that gives it is asked about the text.
                let given = this.props.iter().map(|prop| prop.cell);
                let given = given.filter(|cell| this.cells[*cell].ty == make.overflow);
                given.fold(either(is_whole, has_sign), |all, cell| {
                    let given = make.expr(ExprKind::Cell(cell), make.overflow);
                    either(all, make.compared(BinaryOp::Eq, given, clip.clone()))
                })
            }),
        })
    }
}

/// The same statement about each `v`, but not those in views with these names, see [`crate::spec::place_name`].
pub(super) fn without(statement: &Code, places: &[String]) -> Code {
    let mut code = statement.clone();
    let ExprKind::Quantifier(q) = &mut code.expr.kind else {
        unreachable!("made by `Maker::forall`")
    };
    let span = code.expr.span;
    let make = |kind: ExprKind, ty: TyId| Expr::new(kind, ty, span);
    for place in places {
        let view = make(ExprKind::Local(q.names[0]), TypeTable::VIEW_REF);
        let parent = ExprKind::SpecAttr(Box::new(view), Symbol::new("parent"));
        let parent = Box::new(make(parent, TypeTable::VIEW_REF));
        let place = make(
            ExprKind::Const(Const::Str(place.as_str().into())),
            TypeTable::STR,
        );
        let is_there = ExprKind::SpecCall(parent, Symbol::new(IS_AT), vec![place]);
        let is_there = Box::new(make(is_there, TypeTable::BOOL));
        let other = make(ExprKind::Unary(UnaryOp::Not, is_there), TypeTable::BOOL);
        q.filter = Some(match q.filter.take() {
            Some(before) => make(
                ExprKind::And(Box::new(before), Box::new(other)),
                TypeTable::BOOL,
            ),
            None => other,
        });
    }
    code
}

/// Whether a `given` of the component is about its own width.
fn says_width(comp: &Component) -> bool {
    struct Width(bool);
    impl Visitor for Width {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::SpecAttr(of, name) = &e.kind {
                self.0 |= matches!(of.kind, ExprKind::SpecSelf) && *name == "width";
            }
            read::walk_expr(self, e);
        }
    }
    let mut width = Width(false);
    for given in comp.specs.iter().flat_map(|spec| &spec.givens) {
        width.expr(&given.expr);
    }
    width.0
}
