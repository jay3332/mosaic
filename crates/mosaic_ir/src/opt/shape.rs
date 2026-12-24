//! Small helpers for taking expressions apart and putting them together.

use mosaic_base::Span;

use crate::{
    Const, Conversion, Expr, ExprKind, Pattern, PatternVar, PlaceStep, Stmt, StmtKind, TyId, TypeTable,
};

/// Leaves nothing behind.
pub(super) fn take(e: &mut Expr) -> Expr {
    let empty = Expr::new(ExprKind::Const(Const::Void), TypeTable::VOID, e.span);
    std::mem::replace(e, empty)
}

pub(super) fn void(span: Span) -> Expr {
    Expr::new(ExprKind::Const(Const::Void), TypeTable::VOID, span)
}

pub(super) fn boolean(value: bool, span: Span) -> Expr {
    Expr::new(ExprKind::Const(Const::Bool(value)), TypeTable::BOOL, span)
}

pub(super) const fn as_bool(e: &Expr) -> Option<bool> {
    match &e.kind {
        ExprKind::Const(Const::Bool(b)) => Some(*b),
        _ => None,
    }
}

/// The value inside of an optional that is known to hold one.
pub(super) fn inside(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Some(v) | ExprKind::Convert(Conversion::Wrap, v) => Some(v),
        _ => None,
    }
}

/// Whether something in this block waits for its end, so that its statements can't become part of another block.
pub(super) fn has_defer(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| matches!(s.kind, StmtKind::Defer(_)))
}

/// Moves the statements of a block to `out`, leaving the value they lead to. A block that never ends or ends without a value stays
/// when its type says that it never ends, and becomes `void` otherwise.
pub(super) fn splice(e: &mut Expr, out: &mut Vec<Stmt>) {
    while let ExprKind::Block(stmts, value) = &mut e.kind {
        if has_defer(stmts) || (value.is_none() && e.ty != TypeTable::VOID) {
            return;
        }
        out.append(stmts);
        *e = match value {
            Some(value) => take(value),
            None => void(e.span),
        };
    }
}

/// A block with these statements and this value, or something simpler that means the same.
pub(super) fn block(mut stmts: Vec<Stmt>, mut value: Option<Expr>, ty: TyId, span: Span) -> Expr {
    if let Some(value) = &mut value {
        splice(value, &mut stmts);
    }
    match value {
        Some(value) if stmts.is_empty() => value,
        Some(value) if value.ty == TypeTable::NEVER => {
            stmts.push(Stmt {
                span: value.span,
                kind: StmtKind::Expr(value),
            });
            Expr::new(ExprKind::Block(stmts, None), TypeTable::NEVER, span)
        }
        Some(value) if ty == TypeTable::VOID => {
            if !matches!(value.kind, ExprKind::Const(_)) {
                stmts.push(Stmt {
                    span: value.span,
                    kind: StmtKind::Expr(value),
                });
            }
            Expr::new(ExprKind::Block(stmts, None), ty, span)
        }
        None if stmts.is_empty() => void(span),
        value => Expr::new(ExprKind::Block(stmts, value.map(Box::new)), ty, span),
    }
}

/// The parts of an expression that are evaluated whenever it is, before anything else in it happens, in order.
pub(super) fn operands(e: &mut Expr) -> Vec<&mut Expr> {
    match &mut e.kind {
        ExprKind::Unary(_, a)
        | ExprKind::Convert(_, a)
        | ExprKind::Field(a, _)
        | ExprKind::Some(a)
        | ExprKind::Try { value: a, .. }
        | ExprKind::Await(a)
        | ExprKind::Spawn(a)
        | ExprKind::Panic(a)
        | ExprKind::Json(_, a)
        | ExprKind::CheckRefined(_, a)
        | ExprKind::Is(a, _)
        | ExprKind::Match(a, _)
        | ExprKind::If(a, ..)
        | ExprKind::And(a, _)
        | ExprKind::Or(a, _) => vec![a],
        ExprKind::Binary(_, a, b) => vec![a, b],
        ExprKind::Struct(parts)
        | ExprKind::Tuple(parts)
        | ExprKind::Variant(_, parts)
        | ExprKind::List(parts)
        | ExprKind::Concat(parts)
        | ExprKind::Emit(_, parts)
        | ExprKind::Call(_, _, parts)
        | ExprKind::CallService(_, _, parts)
        | ExprKind::Closure(_, parts) => parts.iter_mut().collect(),
        ExprKind::Map(entries) => entries.iter_mut().flat_map(|(k, v)| [k, v]).collect(),
        ExprKind::CallValue(callee, args) => {
            std::iter::once(&mut **callee).chain(args).collect()
        }
        ExprKind::CallMut(_, _, place, args) => {
            let indexes = place.path.iter_mut().filter_map(|step| match step {
                PlaceStep::Field(_) => None,
                PlaceStep::Index(e) | PlaceStep::Key(e) => Some(e),
            });
            indexes.chain(args).collect()
        }
        ExprKind::MakeService(_, props) => props.iter_mut().map(|(_, e)| e).collect(),
        _ => Vec::new(),
    }
}

/// Whether everything there is to an expression, besides what the node itself does, is in its [`operands`].
pub(super) const fn has_only_operands(e: &Expr) -> bool {
    !matches!(
        e.kind,
        ExprKind::Match(..)
            | ExprKind::If(..)
            | ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::Block(..)
            | ExprKind::MakeView(_)
            | ExprKind::Render(_)
            | ExprKind::Quantifier(_)
            | ExprKind::CallTrait { .. }
            | ExprKind::SpecCall(..)
            | ExprKind::SpecAttr(..)
            | ExprKind::SpecStateIs(..)
    )
}

/// Whether a pattern matches everything.
pub(super) fn always_fits(p: &Pattern) -> bool {
    match p {
        Pattern::Any | Pattern::Bind(_) => true,
        Pattern::Tuple(parts) => parts.iter().all(always_fits),
        Pattern::Or(parts) => parts.iter().any(always_fits),
        _ => false,
    }
}

/// Whether a pattern gives names to anything.
pub(super) fn binds(p: &Pattern) -> bool {
    match p {
        Pattern::Bind(_) => true,
        Pattern::Some(p) => binds(p),
        Pattern::Variant(_, ps) | Pattern::Tuple(ps) | Pattern::Or(ps) => ps.iter().any(binds),
        _ => false,
    }
}

/// Whether a pattern sets cells.
pub(super) fn binds_cells(p: &Pattern) -> bool {
    match p {
        Pattern::Bind(var) => matches!(var, PatternVar::Cell(_)),
        Pattern::Some(p) => binds_cells(p),
        Pattern::Variant(_, ps) | Pattern::Tuple(ps) | Pattern::Or(ps) => ps.iter().any(binds_cells),
        _ => false,
    }
}
