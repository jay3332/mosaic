//! Optionals of optionals, such as what `get` gives for a map whose values can be `none`.
//!
//! Few people write them, and mistakes with them hide others: one shows in every tenth program. So only programs of a kind of their own have them.

use crate::ast::*;
use crate::walk::Visit;

/// Whether an optional of an optional is somewhere in a type.
fn is_nested(ty: &Type) -> bool {
    match ty {
        Type::Optional(of) => matches!(**of, Type::Optional(_)) || is_nested(of),
        Type::List(of) | Type::Set(of) => is_nested(of),
        Type::Map(key, value) => is_nested(key) || is_nested(value),
        Type::Tuple(parts) | Type::Named(_, parts) => parts.iter().any(is_nested),
        Type::Func(params, result) => params.iter().any(is_nested) || is_nested(result),
        _ => false,
    }
}

/// Whether anything in a program has such a type.
pub fn has_nested(program: &Program) -> bool {
    struct Find(bool);
    impl Visit for Find {
        fn expr(&mut self, e: &Expr) {
            self.0 = self.0 || is_nested(&e.ty);
        }
    }
    let of_func = |func: &Func| {
        is_nested(&func.result) || func.params.iter().any(|param| is_nested(&param.ty))
    };
    let mut find = Find(program.funcs.iter().any(of_func));
    find.walk_program(program);
    find.0
}
