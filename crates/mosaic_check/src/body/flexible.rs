//! Expressions that take on the type of their place.

use mosaic_syntax::ast;

/// Whether an expression has no type of its own, or takes on another easily.
pub(super) fn is_flexible(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::Number(n) => n.unit.is_none() && matches!(n.value, ast::NumberValue::Int(_)),
        K::None | K::Implied(_) => true,
        K::Paren(a) | K::Unary(ast::UnaryOp::Neg, a) => is_flexible(a),
        K::Unary(ast::UnaryOp::Not, a) => is_int_arithmetic(a),
        K::Binary(op, a, b) => {
            use ast::BinaryOp as O;
            match op {
                O::Add | O::Sub | O::Mul | O::Div | O::Rem | O::BitAnd | O::BitOr | O::BitXor => {
                    is_int_arithmetic(a) && is_int_arithmetic(b)
                }
                // They have the type of their left side.
                O::Shl | O::Shr => is_int_arithmetic(a),
                _ => false,
            }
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
        ast::ExprKind::Paren(a) | ast::ExprKind::Unary(_, a) => is_int_arithmetic(a),
        ast::ExprKind::Binary(..) => is_flexible(e),
        _ => false,
    }
}

/// Whether arithmetic of whole numbers has an operator that only integers have, so that it can't become a `float`.
pub(super) fn has_bits(e: &ast::Expr) -> bool {
    use ast::BinaryOp as O;
    match &e.kind {
        ast::ExprKind::Paren(a) | ast::ExprKind::Unary(ast::UnaryOp::Neg, a) => has_bits(a),
        ast::ExprKind::Unary(ast::UnaryOp::Not, _) => true,
        ast::ExprKind::Binary(O::BitAnd | O::BitOr | O::BitXor | O::Shl | O::Shr, ..) => true,
        ast::ExprKind::Binary(_, a, b) => has_bits(a) || has_bits(b),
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

/// A list, a map or a tuple that is written out, whose parts can take on the type that is on the other side.
pub(super) fn is_written(e: &ast::Expr) -> bool {
    match &e.kind {
        ast::ExprKind::Paren(e) => is_written(e),
        ast::ExprKind::List(_) | ast::ExprKind::Map(_) | ast::ExprKind::Tuple(_) => true,
        _ => false,
    }
}

/// What is written out and can take on another type than the one it has by itself: `1.5`, `[1.5]`, and an `if` with such branches.
pub(super) fn is_adaptable(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    let in_block = |block: &ast::Block| value_of(block).is_some_and(is_adaptable);
    match &e.kind {
        K::Paren(a) => is_adaptable(a),
        K::If(i) => in_block(&i.then) || i.or_else.as_ref().is_some_and(in_block),
        K::Match(m) => m.arms.iter().any(|a| in_block(&a.body)),
        K::Block(block) => in_block(block),
        _ => is_written(e) || is_float_literal(e) || is_flexible(e),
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

/// Whether the type of an expression depends on something in it that has none: `[]`, `run(() => none)`, but not `[1, 2]`.
pub(super) fn needs_type(e: &ast::Expr) -> bool {
    use ast::ExprKind as K;
    match &e.kind {
        K::Paren(a) => needs_type(a),
        K::List(items) => items.iter().all(needs_type),
        K::Map(entries) => entries.iter().all(|(k, v)| needs_type(k) || needs_type(v)),
        K::Tuple(parts) => parts.iter().any(needs_type),
        K::Call(call) if !is_flexible(e) => call.args.iter().flatten().any(|arg| {
            let ast::ArgKind::Value { value, .. } = &arg.kind else {
                return false;
            };
            match &value.kind {
                K::Lambda(lambda) => match &lambda.body.kind {
                    K::Block(block) => value_of(block).is_some_and(is_flexible),
                    _ => is_flexible(&lambda.body),
                },
                _ => needs_type(value),
            }
        }),
        K::If(i) => {
            let other = i.or_else.as_ref();
            other.is_some_and(|other| block_needs_type(other) && block_needs_type(&i.then))
        }
        K::Match(m) => m.arms.iter().all(|a| block_needs_type(&a.body)),
        K::Block(block) => block_needs_type(block),
        K::Number(_) | K::Unary(..) | K::Binary(..) => false,
        _ => is_flexible(e),
    }
}

fn block_needs_type(block: &ast::Block) -> bool {
    value_of(block).is_some_and(needs_type)
}

/// The value of a block, or what it returns in the end.
fn value_of(block: &ast::Block) -> Option<&ast::Expr> {
    match &block.stmts.last()?.kind {
        ast::StmtKind::Expr(e) | ast::StmtKind::Return(Some(e)) => Some(e),
        _ => None,
    }
}
