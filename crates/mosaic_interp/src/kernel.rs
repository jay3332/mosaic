//! Kernels: chapter 17 of the specification.
//!
//! A kernel is defined by its reference, so that is what runs. [`compare`] runs the other implementations too and tells where they differ.
//!
//! # `over`
//!
//! The IR has no expression for `f.over(…)`. It is a call of a function with the body `FuncBody::Intrinsic("kernel.over")`: its first
//! parameter is the kernel, as a function value, and the others are those of the kernel. A parameter with the type that it has in the kernel is
//! one value for all, and otherwise it is a list of them. The result is a list.

use mosaic_ir::{FuncId, IntTy, KernelId, Program, Ty};

use crate::intrinsics::{Intrinsic, Table};
use crate::value::{Callee, identical, room_for};
use crate::{Closure, Code, Cx, List, Trap, Value};

pub(crate) const TABLE: &Table = &[("kernel.over", Intrinsic::Now(over))];

fn over(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let kernel: Closure = (**args[0].as_func()).clone();
    let Callee::Func(func) = kernel.callee else {
        return Err(Trap::new(
            Code::Unsupported,
            "`over` is a function of kernels",
        ));
    };
    let func = &cx.program().funcs[func];
    let kernel_types = func.locals.raw[func.captures as usize..]
        .iter()
        .map(|local| local.ty);
    let is_list: Vec<bool> = kernel_types
        .zip(1..args.len())
        .map(|(ty, i)| cx.param(i) != ty)
        .collect();
    let columns: Vec<Column> = std::iter::zip(&args[1..], is_list)
        .map(|(arg, list)| Column::new(arg, list))
        .collect();
    let count = common_count(&columns)?;
    let is_bytes = matches!(cx.ty(func.ret), Ty::Int(IntTy::U8));
    room_for(count, if is_bytes { 1 } else { size_of::<Value>() })?;

    let mut result = if is_bytes {
        List::new_bytes()
    } else {
        List::new()
    };
    let mut row = Vec::with_capacity(columns.len());
    for i in 0..count {
        row.clear();
        row.extend(columns.iter().map(|column| column.get(i)));
        // The first set of values that stops is the one with the least position.
        result.push(cx.call(&kernel, &mut row)?);
    }
    Ok(result.into())
}

/// The values for one parameter.
enum Column<'a> {
    Same(&'a Value),
    Each(&'a List),
}

impl<'a> Column<'a> {
    fn new(value: &'a Value, is_list: bool) -> Self {
        if is_list {
            Self::Each(value.as_list())
        } else {
            Self::Same(value)
        }
    }

    fn get(&self, i: usize) -> Value {
        match self {
            Self::Same(value) => (*value).clone(),
            Self::Each(list) => list.get(i).expect("the counts were compared"),
        }
    }
}

fn common_count(columns: &[Column<'_>]) -> Result<usize, Trap> {
    let mut counts = columns.iter().filter_map(|column| match column {
        Column::Each(list) => Some(list.len()),
        Column::Same(_) => None,
    });
    let first = counts.next().unwrap_or(0);
    match counts.find(|count| *count != first) {
        Some(other) => Err(Trap::new(
            Code::KernelCounts,
            format!("`over` was given a list with {first} items and one with {other}"),
        )),
        None => Ok(first),
    }
}

/// Numbers of lanes that [`compare`] tries: one, those of real processors for values of 8 to 32 bits, and one that no processor has.
pub const LANES: [usize; 7] = [1, 3, 4, 8, 16, 32, 64];

/// An implementation of a kernel that isn't the same as the reference.
#[derive(Clone, PartialEq, Debug)]
pub struct Difference {
    /// `portable`, `simd`, `avx2`, …
    pub implementation: &'static str,
    /// How many lanes there were, for one that works on lanes.
    pub lanes: Option<usize>,
    /// For which values.
    pub arguments: Vec<Value>,
    /// What the reference gives.
    pub expected: Result<Value, Trap>,
    /// What the implementation gives.
    pub found: Result<Value, Trap>,
}

/// Calls a function of a program, for [`compare`].
pub type Run<'r> = dyn FnMut(FuncId, &mut [Value]) -> Result<Value, Trap> + 'r;

/// Runs every implementation of a kernel for some sets of arguments, those that work on lanes with each number in [`LANES`], and gives the
/// first difference for each implementation and number.
///
/// An implementation matches if its result is identical to that of the reference, or if both stop.
pub fn compare(
    program: &Program,
    kernel: KernelId,
    sets: &[Vec<Value>],
    run: &mut Run<'_>,
) -> Vec<Difference> {
    let kernel = &program.kernels[kernel];
    let expected = on_each(kernel.reference, sets, run);
    let mut differences = Vec::new();
    for (name, func) in &kernel.impls {
        let implementation = name.as_str();
        let mut check = |lanes: Option<usize>, found: Vec<Result<Value, Trap>>| {
            let pairs = expected.iter().zip(found).enumerate();
            let different =
                pairs
                    .into_iter()
                    .find(|(_, (expected, found))| match (expected, found) {
                        (Ok(expected), Ok(found)) => !identical(expected, found),
                        (expected, found) => expected.is_ok() != found.is_ok(),
                    });
            if let Some((i, (expected, found))) = different {
                differences.push(Difference {
                    implementation,
                    lanes,
                    arguments: sets[i].clone(),
                    expected: expected.clone(),
                    found,
                });
            }
        };
        if implementation == "portable" {
            check(None, on_each(*func, sets, run));
        } else {
            for lanes in LANES {
                check(Some(lanes), on_lanes(*func, lanes, sets, run));
            }
        }
    }
    differences
}

/// The results of a function for each set of arguments.
fn on_each(func: FuncId, sets: &[Vec<Value>], run: &mut Run<'_>) -> Vec<Result<Value, Trap>> {
    sets.iter().map(|set| run(func, &mut set.clone())).collect()
}

/// The results of an implementation that works on lanes.
fn on_lanes(
    func: FuncId,
    lanes: usize,
    sets: &[Vec<Value>],
    run: &mut Run<'_>,
) -> Vec<Result<Value, Trap>> {
    let mut results = Vec::with_capacity(sets.len());
    for sets in sets.chunks(lanes) {
        // Lanes that aren't needed get values of other lanes.
        let lane = |parameter: usize| {
            (0..lanes)
                .map(move |i| sets[i % sets.len()][parameter].clone())
                .collect()
        };
        let mut args: Vec<Value> = (0..sets[0].len())
            .map(|parameter| Value::list(lane(parameter)))
            .collect();
        match run(func, &mut args) {
            Ok(result) => {
                let result = result.as_list();
                // `Lanes.all` gives one value for all.
                let value = |i: usize| result.get(if result.len() == 1 { 0 } else { i });
                results
                    .extend((0..sets.len()).map(|i| Ok(value(i).expect("a value for each lane"))));
            }
            Err(stop) => results.extend(sets.iter().map(|_| Err(stop.clone()))),
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use mosaic_base::{Span, Symbol};
    use mosaic_ir::builder::{Body, Builder, if_else, int, lt};
    use mosaic_ir::{Expr, FuncBody, Kernel, Opaque, TyId, Verify};

    use super::*;
    use crate::platform::Memory;
    use crate::{Options, Runtime};

    /// A kernel of two numbers with a portable and a `simd` implementation. The functions are only names here.
    fn program() -> (Program, KernelId, [FuncId; 3]) {
        let mut b = Builder::new();
        let ty = b.ty(Ty::Int(IntTy::I32));
        let [func, reference, portable, simd] = ["mean", "reference", "portable", "simd"]
            .map(|name| b.func(name, &[("a", ty), ("b", ty)], ty, |_| int(0)));
        let kernel = b.program.kernels.push(Kernel {
            func,
            reference,
            impls: vec![
                (Symbol::new("portable"), portable),
                (Symbol::new("simd"), simd),
            ],
            card: None,
            verify: Verify::Exhaustive,
            keep: None,
        });
        assert_eq!(b.program.funcs[func].span, Span::default());
        (b.finish(), kernel, [reference, portable, simd])
    }

    fn sets(count: i64) -> Vec<Vec<Value>> {
        (0..count)
            .map(|i| vec![Value::Int(i), Value::Int(3 * i)])
            .collect()
    }

    fn mean(a: &Value, b: &Value) -> Value {
        Value::Int((a.as_int() + b.as_int()) / 2)
    }

    fn mean_of_lanes(args: &[Value]) -> Value {
        let (a, b) = (args[0].as_list(), args[1].as_list());
        Value::list(a.iter().zip(b.iter()).map(|(a, b)| mean(&a, &b)).collect())
    }

    #[test]
    fn right_implementations() {
        let (program, kernel, [reference, portable, simd]) = program();
        let mut lanes = Vec::new();
        let found = compare(&program, kernel, &sets(70), &mut |func, args| {
            if func == simd {
                lanes.push(args[0].as_list().len());
                return Ok(mean_of_lanes(args));
            }
            assert!(func == reference || func == portable);
            Ok(mean(&args[0], &args[1]))
        });
        assert_eq!(found, []);
        lanes.dedup();
        assert_eq!(lanes, LANES);
    }

    #[test]
    fn one_value_for_all_lanes() {
        let (program, kernel, [.., simd]) = program();
        let found = compare(&program, kernel, &sets(10), &mut |func, _| {
            Ok(if func == simd {
                Value::list(vec![Value::Int(7)])
            } else {
                Value::Int(7)
            })
        });
        assert_eq!(found, []);
    }

    #[test]
    fn wrong_implementations() {
        let (program, kernel, [reference, _, simd]) = program();
        let stop = || Trap::new(Code::Panic, "no");
        let found = compare(&program, kernel, &sets(40), &mut |func, args| {
            if func == simd {
                // Wrong from the 9th lane on.
                let right = mean_of_lanes(args);
                let wrong = |(i, value): (usize, Value)| if i < 8 { value } else { Value::Int(-1) };
                return Ok(Value::list(
                    right.as_list().iter().enumerate().map(wrong).collect(),
                ));
            }
            let is_five = args[0].as_int() == 5;
            if is_five && func != reference {
                Err(stop())
            } else {
                Ok(mean(&args[0], &args[1]))
            }
        });
        let at = |difference: &Difference| {
            (
                difference.implementation,
                difference.lanes,
                difference.arguments[0].as_int(),
            )
        };
        let expected = [
            ("portable", None, 5),
            ("simd", Some(16), 8),
            ("simd", Some(32), 8),
            ("simd", Some(64), 8),
        ];
        assert_eq!(found.iter().map(at).collect::<Vec<_>>(), expected);
        assert_eq!(
            (&found[0].expected, &found[0].found),
            (&Ok(Value::Int(10)), &Err(stop()))
        );
        assert_eq!(
            (&found[1].expected, &found[1].found),
            (&Ok(Value::Int(16)), &Ok(Value::Int(-1)))
        );
    }

    #[test]
    fn stops_match_stops() {
        let (program, kernel, _) = program();
        let mut count = 0;
        let found = compare(&program, kernel, &sets(3), &mut |_, _| {
            count += 1;
            Err(Trap::new(Code::Panic, format!("{count}")))
        });
        assert_eq!(found, []);
    }

    /// `min` with a portable implementation and one on lanes that is called `lanes`, in a program that runs.
    fn min(lanes: &str) -> (Builder, KernelId) {
        let mut b = Builder::new();
        let ty = b.ty(Ty::Int(IntTy::I32));
        let params = [("a", ty), ("b", ty)];
        let reference = b.func("reference", &params, ty, |f| {
            if_else(lt(f.param(0), f.param(1)), f.param(0), f.param(1))
        });
        let portable = b.func("portable", &params, ty, |f| {
            if_else(lt(f.param(1), f.param(0)), f.param(1), f.param(0))
        });
        let of_lanes = b.program.opaques.push(Opaque {
            name: Symbol::new("Lanes<int>"),
            foreign: None,
            close: None,
            cancel: None,
        });
        let of_lanes = b.ty(Ty::Opaque(of_lanes));
        let simd = b.intrinsic(lanes, &[("a", of_lanes), ("b", of_lanes)], of_lanes);
        let func = b.declare("min", &params, ty);
        let kernel = b.program.kernels.push(Kernel {
            func,
            reference,
            impls: vec![
                (Symbol::new("portable"), portable),
                (Symbol::new("simd"), simd),
            ],
            card: None,
            verify: Verify::Exhaustive,
            keep: None,
        });
        b.program.funcs[func].body = FuncBody::Kernel(kernel);
        (b, kernel)
    }

    fn runtime(b: Builder) -> (Rc<Program>, Runtime) {
        let program = Rc::new(b.finish());
        let platform = Box::new(Memory::default());
        (
            program.clone(),
            Runtime::new(program, platform, Options::default()),
        )
    }

    #[test]
    fn implementations_that_run() {
        for (lanes, count) in [("Lanes.min", 0), ("Lanes.max", LANES.len())] {
            let (b, kernel) = min(lanes);
            let (program, mut runtime) = runtime(b);
            let sets: Vec<Vec<Value>> = (0..100)
                .map(|i| vec![Value::Int(i * 37 % 101), Value::Int(i * 53 % 97)])
                .collect();
            let run = &mut |func, args: &mut [Value]| runtime.call(func, args);
            let found = compare(&program, kernel, &sets, run);
            assert_eq!(found.len(), count, "{lanes}: {found:?}");
        }
    }

    #[test]
    fn over_lists() {
        let (mut b, kernel) = min("Lanes.min");
        let ty = b.ty(Ty::Int(IntTy::I32));
        let list = b.list(ty);
        let kernel_ty = b.func_ty(&[ty, ty], ty);
        let func = b.program.kernels[kernel].func;
        let (f, x) = (("f", kernel_ty), |ty| ("x", ty));
        let one = b.intrinsic("kernel.over", &[f, x(list), x(ty)], list);
        let each = b.intrinsic("kernel.over", &[f, x(list), x(list)], list);
        let mut main = |over, second: fn(&mut Body<'_>, TyId) -> Expr| {
            b.func("main", &[], list, |body| {
                let min = body.closure(func, Vec::new());
                let first = body.list(ty, vec![int(5), int(1), int(9)]);
                let second = second(body, ty);
                body.call(over, vec![min, first, second])
            })
        };
        let same = main(one, |_, _| int(4));
        let lists = main(each, |b, ty| b.list(ty, vec![int(7), int(0), int(8)]));
        let counts = main(each, |b, ty| b.list(ty, vec![int(7)]));
        let (_, mut runtime) = runtime(b);
        let ints = |values: [i64; 3]| Ok(Value::list(values.map(Value::Int).to_vec()));
        assert_eq!(runtime.call(same, &mut []), ints([4, 1, 4]));
        assert_eq!(runtime.call(lists, &mut []), ints([5, 0, 8]));
        let stop = runtime.call(counts, &mut []).unwrap_err();
        assert_eq!(stop.code(), Code::KernelCounts);
        assert_eq!(
            runtime.call(func, &mut [Value::Int(3), Value::Int(2)]),
            Ok(Value::Int(2))
        );
    }
}
