//! The expressions directly in an expression, with the lifetime of the program, which visitors don't give.

use mosaic_ir::{Expr, ExprKind, Iter, Place, PlaceStep, Stmt, StmtKind};

/// Adds the expressions that are directly in one, without those in the arguments of components.
pub(super) fn of_expr<'p>(e: &'p Expr, out: &mut Vec<&'p Expr>) {
    use ExprKind as E;
    match &e.kind {
        E::Const(_)
        | E::None
        | E::SpecSelf
        | E::Error
        | E::Local(_)
        | E::Cell(_)
        | E::Known(_)
        | E::Reload(_)
        | E::Global(_)
        | E::Token(_)
        | E::ServiceCell(..)
        | E::ViewBlock(_)
        | E::MakeView(_) => {}
        E::Unary(_, a)
        | E::Convert(_, a)
        | E::Field(a, _)
        | E::Some(a)
        | E::Try { value: a, .. }
        | E::Await(a)
        | E::Spawn(a)
        | E::Panic(a)
        | E::Json(_, a)
        | E::CheckRefined(_, a)
        | E::Is(a, _)
        | E::SpecStateIs(a, ..)
        | E::SpecAttr(a, _) => out.push(a),
        E::Binary(_, a, b) | E::And(a, b) | E::Or(a, b) => out.extend([&**a, &**b]),
        E::Struct(parts)
        | E::Tuple(parts)
        | E::Variant(_, parts)
        | E::List(parts)
        | E::Concat(parts)
        | E::Emit(_, parts)
        | E::Closure(_, parts)
        | E::Background(_, parts)
        | E::Call(_, _, parts)
        | E::CallService(_, _, parts)
        | E::CallTrait { values: parts, .. } => out.extend(parts),
        E::Map(entries) => entries
            .iter()
            .for_each(|(key, value)| out.extend([key, value])),
        E::CallMut(_, _, place, parts) => {
            of_place(place, out);
            out.extend(parts);
        }
        E::CallValue(callee, parts) | E::SpecCall(callee, _, parts) => {
            out.push(callee);
            out.extend(parts);
        }
        E::Block(stmts, value) => {
            stmts.iter().for_each(|stmt| of_stmt(stmt, out));
            out.extend(value.as_deref());
        }
        E::If(cond, then, or_else) => {
            out.extend([&**cond, &**then]);
            out.extend(or_else.as_deref());
        }
        E::Match(value, arms) => {
            out.push(value);
            for arm in arms {
                out.extend(&arm.guard);
                out.push(&arm.body);
            }
        }
        E::MakeService(_, props) => out.extend(props.iter().map(|(_, value)| value)),
        E::Render(render) => {
            out.extend(render.props.iter().map(|(_, value)| value));
            out.extend(render.services.iter().map(|(_, value)| value));
            out.extend(render.contexts.iter().map(|(_, value)| value));
            if let Some((width, height)) = &render.size {
                out.extend([width, height]);
            }
        }
        E::Quantifier(of) => {
            out.push(&of.domain);
            out.extend(&of.filter);
            out.push(&of.body);
        }
    }
}

fn of_stmt<'p>(stmt: &'p Stmt, out: &mut Vec<&'p Expr>) {
    use StmtKind as S;
    match &stmt.kind {
        S::Break | S::Continue => {}
        S::Let(_, e) | S::Expr(e) | S::Defer(e) | S::Expect(e) => out.push(e),
        S::LetPattern(_, e, or_else) => {
            out.push(e);
            out.extend(or_else);
        }
        S::Assign(place, e) | S::AssignOp(_, place, e) => {
            of_place(place, out);
            out.push(e);
        }
        S::Return(e) => out.extend(e),
        S::While(cond, body) => out.extend([cond, body]),
        S::For { iter, body, .. } => {
            match iter {
                Iter::Value(e) => out.push(e),
                Iter::Range { start, end, .. } => out.extend([start, end]),
            }
            out.push(body);
        }
    }
}

fn of_place<'p>(place: &'p Place, out: &mut Vec<&'p Expr>) {
    out.extend(place.path.iter().filter_map(|step| match step {
        PlaceStep::Field(_) => None,
        PlaceStep::Index(e) | PlaceStep::Key(e) => Some(e),
    }));
}
