//! Looks again at what the checker has proved.
//!
//! A value of `int` becomes one of `int where self < 10` without a look at the condition if the checker has proved it, and nothing in a
//! program notices when that was wrong. With [`Options::checks_proofs`](crate::Options::checks_proofs) the condition runs nevertheless.

use mosaic_ir::{RefinedId, Ty, TyId};

use crate::value::{Callee, show};
use crate::{Closure, Code, Cx, Fields, Trap, Value};

/// Stops the program if a value or a part of it isn't of its refinement type.
pub(crate) fn look(cx: &mut Cx<'_>, ty: TyId, value: &Value) -> Result<(), Trap> {
    let together = |types: Vec<TyId>, parts: &[Value]| -> Vec<(TyId, Value)> {
        types.into_iter().zip(parts.iter().cloned()).collect()
    };
    let program = cx.program();
    let parts = match (program.types.get(ty), value) {
        (Ty::Refined(id), _) => {
            let id = *id;
            return refined(cx, id, value);
        }
        (Ty::Int(kind), Value::Int(n)) => {
            let (least, greatest) = kind.range();
            if (least..=greatest).contains(&i128::from(*n)) {
                return Ok(());
            }
            return Err(mistake(&format!(
                "the checker has made an `{}` of {n}, which doesn't fit into it",
                kind.name()
            )));
        }
        (Ty::Optional(_), Value::None) => Vec::new(),
        (Ty::Optional(inner), Value::Some(value)) => vec![(*inner, (**value).clone())],
        (Ty::Optional(inner), _) => vec![(*inner, value.clone())],
        (Ty::Tuple(types), Value::Struct(parts)) => together(types.to_vec(), parts),
        (Ty::Struct(id, _), Value::Struct(parts)) => {
            let fields = program.structs[*id].fields.iter();
            together(fields.map(|field| field.ty).collect(), parts)
        }
        (Ty::Enum(id, _), Value::Enum(case, parts)) => {
            let payload = program.enums[*id].cases[*case as usize].payload.iter();
            together(payload.map(|(_, ty)| *ty).collect(), parts)
        }
        (Ty::List(item), Value::List(list)) => list.iter().map(|value| (*item, value)).collect(),
        (Ty::Set(item), Value::Set(set)) => {
            set.iter().map(|value| (*item, value.clone())).collect()
        }
        (Ty::Map(key, item), Value::Map(map)) => map
            .iter()
            .flat_map(|(name, value)| [(*key, name.clone()), (*item, value.clone())])
            .collect(),
        _ => Vec::new(),
    };
    parts
        .iter()
        .try_for_each(|(ty, value)| look(cx, *ty, value))
}

fn refined(cx: &mut Cx<'_>, id: RefinedId, value: &Value) -> Result<(), Trap> {
    let (base, condition) = {
        let refined = &cx.program().refined[id];
        (refined.base, refined.condition)
    };
    look(cx, base, value)?;
    let condition = Closure {
        callee: Callee::Func(condition),
        captures: Fields::default(),
        scope: None,
    };
    let (what, why) = match cx.call(&condition, &mut [value.clone()]) {
        Ok(holds) if holds.as_bool() => return Ok(()),
        Ok(_) => ("doesn't hold", String::new()),
        Err(trap) if matches!(trap.code(), Code::Interrupted | Code::Unsupported) => {
            return Err(trap);
        }
        Err(trap) => ("stops", format!(": {}", trap.message())),
    };
    let program = cx.program();
    let (name, value) = (program.refined[id].name, show(program, base, value));
    Err(mistake(&format!(
        "the checker has proved the condition of `{name}` here, but it {what} for {value}{why}"
    )))
}

fn mistake(what: &str) -> Trap {
    let text = format!("{what}. This is a mistake in the checker, not in the program");
    Trap::new(Code::Unsupported, text)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use mosaic_base::Span;
    use mosaic_ir::builder::{Body, Builder, binary, convert, int, lt, make};
    use mosaic_ir::{BinaryOp, Conversion, Expr, ExprKind, Refined, Ty, TyId, TypeTable as T};

    use crate::platform::Memory;
    use crate::{Code, Options, Runtime, Value};

    /// Declares `type name = base where condition`.
    fn refine(
        b: &mut Builder,
        name: &str,
        base: TyId,
        condition: impl FnOnce(&mut Body<'_>) -> Expr,
    ) -> TyId {
        let condition = b.func(
            &format!("{name}.where"),
            &[("self", base)],
            T::BOOL,
            condition,
        );
        let refined = b.program.refined.push(Refined {
            name: name.into(),
            base,
            condition,
            span: Span::default(),
            count: None,
        });
        b.ty(Ty::Refined(refined))
    }

    /// Calls a function with a number, whose body is made of its parameter as the checker does it when it believes something wrong. `ret`
    /// makes the type of its result from `Small`, which is less than 10, and `Part`, a `Small` for which `100 / self` is more than 0.
    fn call(
        n: i64,
        checks_proofs: bool,
        ret: impl FnOnce(&mut Builder, TyId, TyId) -> TyId,
        body: impl FnOnce(&mut Body<'_>, TyId) -> Expr,
    ) -> Result<Value, String> {
        let mut b = Builder::new();
        let small = refine(&mut b, "Small", T::INT, |f| lt(f.param(0), int(10)));
        let part = refine(&mut b, "Part", small, |f| {
            let this = convert(Conversion::Refine, f.param(0), T::INT);
            lt(int(0), binary(BinaryOp::Div, int(100), this))
        });
        let ret = ret(&mut b, small, part);
        let func = b.func("func", &[("n", T::INT)], ret, |f| body(f, ret));
        let options = Options {
            checks_proofs,
            ..Options::default()
        };
        let platform = Box::new(Memory::default());
        let mut runtime = Runtime::new(Rc::new(b.finish()), platform, options);
        runtime.call(func, &mut [Value::Int(n)]).map_err(|trap| {
            assert_eq!(trap.code(), Code::Unsupported);
            trap.message().to_owned()
        })
    }

    const MISTAKE: &str = "This is a mistake in the checker, not in the program";

    #[test]
    fn a_wrong_proof_stops_the_program() {
        let refine = |n, looks| {
            let body = |f: &mut Body<'_>, ty| convert(Conversion::Refine, f.param(0), ty);
            call(n, looks, |_, small, _| small, body)
        };
        assert_eq!(refine(9, true), Ok(Value::Int(9)));
        assert_eq!(
            refine(12, true),
            Err(format!(
                "the checker has proved the condition of `Small` here, but it doesn't hold for 12. {MISTAKE}"
            ))
        );
        // A normal run doesn't look, and goes on with the wrong value.
        assert_eq!(refine(12, false), Ok(Value::Int(12)));
    }

    #[test]
    fn every_condition_below_a_type_has_to_hold_without_a_stop() {
        let refine = |n| {
            let body = |f: &mut Body<'_>, ty| convert(Conversion::Refine, f.param(0), ty);
            call(n, true, |_, _, part| part, body)
        };
        assert_eq!(refine(9), Ok(Value::Int(9)));
        assert_eq!(
            refine(-1),
            Err(format!(
                "the checker has proved the condition of `Part` here, but it doesn't hold for -1. {MISTAKE}"
            ))
        );
        assert_eq!(
            refine(12),
            Err(format!(
                "the checker has proved the condition of `Small` here, but it doesn't hold for 12. {MISTAKE}"
            ))
        );
        assert_eq!(
            refine(0),
            Err(format!(
                "the checker has proved the condition of `Part` here, but it stops for 0: division by zero. {MISTAKE}"
            ))
        );
    }

    /// The condition may hold for a number that no `int` can be, as where `clamp` goes beyond the last one.
    #[test]
    fn numbers_have_to_fit_into_the_base() {
        let refine = |n| {
            let body = |f: &mut Body<'_>, ty| convert(Conversion::Refine, f.param(0), ty);
            call(n, true, |_, small, _| small, body)
        };
        let least = i64::from(i32::MIN);
        assert_eq!(refine(least), Ok(Value::Int(least)));
        assert_eq!(
            refine(least - 1),
            Err(format!(
                "the checker has made an `int` of -2147483649, which doesn't fit into it. {MISTAKE}"
            ))
        );
    }

    /// A trait function of the base is called for a refinement type too, and what it gives counts as `Self` without a conversion.
    #[test]
    fn results_of_functions_with_another_type_are_looked_at_in_all_parts() {
        let mut b = Builder::new();
        let small = refine(&mut b, "Small", T::INT, |f| lt(f.param(0), int(10)));
        let ints = b.list(T::INT);
        let smalls = b.list(small);
        let (maybe, lists) = (b.optional(smalls), b.optional(ints));
        let grown = b.func("int.grown", &[("self", T::INT)], lists, |f| {
            let next = binary(BinaryOp::Add, f.param(0), int(1));
            let list = f.list(T::INT, vec![int(1), next]);
            f.some(list)
        });
        let func = b.func("func", &[("n", T::INT)], maybe, |f| {
            make(ExprKind::Call(grown, Vec::new(), vec![f.param(0)]), maybe)
        });
        let program = Rc::new(b.finish());
        let run = |n| {
            let options = Options {
                checks_proofs: true,
                ..Options::default()
            };
            let mut runtime = Runtime::new(program.clone(), Box::new(Memory::default()), options);
            runtime
                .call(func, &mut [Value::Int(n)])
                .map(|value| value.as_list().len())
                .map_err(|trap| trap.message().to_owned())
        };
        assert_eq!(run(8), Ok(2));
        assert_eq!(
            run(9),
            Err(format!(
                "the checker has proved the condition of `Small` here, but it doesn't hold for 10. {MISTAKE}"
            ))
        );
    }
}
