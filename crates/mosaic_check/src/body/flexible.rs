//! Expressions that take on the type of their place.

use mosaic_syntax::ast;

/// Whether an expression has no type of its own, or takes on another easily.
pub(super) fn is_flexible(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::Number(n) => n.unit.is_none() && matches!(n.value, ast::NumberValue::Int(_)),
        K::None | K::Implied(_) => true,
        K::Paren(a) | K::Unary(ast::UnaryOp::Neg, a) => is_flexible(a),
        K::Binary(op, a, b) => {
            use ast::BinaryOp as O;
            matches!(op, O::Add | O::Sub | O::Mul | O::Div | O::Rem)
                && is_int_arithmetic(a)
                && is_int_arithmetic(b)
        }
        K::Member { object, .. } | K::Index(object, _) => is_chain_flexible(object),
        K::Call(call) => is_chain_flexible(&call.callee),
        K::List(items) | K::Tuple(items) => items.iter().all(is_flexible),
        K::Map(entries) => entries
            .iter()
            .all(|(k, v)| is_flexible(k) && is_flexible(v)),
        K::If(i) => i
            .or_else
            .as_ref()
            .is_some_and(|e| is_block_flexible(e) && is_block_flexible(&i.then)),
        K::Match(m) => m.arms.iter().all(|a| is_block_flexible(&a.body)),
        K::Block(block) => is_block_flexible(block),
        _ => false,
    }
}

/// A whole number without a unit, or arithmetic made only of them.
pub(super) fn is_int_arithmetic(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Number(_) => is_flexible(e),
        ast::ExprKind::Paren(a) | ast::ExprKind::Unary(ast::UnaryOp::Neg, a) => {
            is_int_arithmetic(a)
        }
        ast::ExprKind::Binary(..) => is_flexible(e),
        _ => false,
    }
}

/// `1.5`, `-1.5`, `(1.5)`: a `float32` where everything else is one
pub(super) fn is_float_literal(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Number(n) => {
            n.unit.is_none() && matches!(n.value, ast::NumberValue::Float(_))
        }
        ast::ExprKind::Paren(e) | ast::ExprKind::Unary(ast::UnaryOp::Neg, e) => is_float_literal(e),
        _ => false,
    }
}

/// `.a`, `.a.b`, `.a(x).b`
fn is_chain_flexible(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::Implied(_) => true,
        K::Member { object, .. } | K::Index(object, _) => is_chain_flexible(object),
        K::Call(call) => is_chain_flexible(&call.callee),
        _ => false,
    }
}

fn is_block_flexible(block: &ast::Block) -> bool {
    match block.stmts.last().map(|s| &s.kind) {
        Some(ast::StmtKind::Expr(e)) => is_flexible(e),
        _ => false,
    }
}
