//! Every operator on every type of number, with the values at which something can go wrong, against what
//! [`mosaic_ir::const_intrinsics`] says.

use std::rc::Rc;

use mosaic_interp::platform::Memory;
use mosaic_interp::{Code, Options, Runtime, Value};
use mosaic_ir::builder::{self, Builder, binary};
use mosaic_ir::const_intrinsics::{Stop, float_op, int_compare, int_negate, int_not, int_op};
use mosaic_ir::{
    BinaryOp, Conversion, Expr, ExprKind, FuncId, IntTy, Ty, TyId, TypeTable as T, UnaryOp,
};
use mosaic_ir::{Const, StmtKind};

use BinaryOp::{Add, BitAnd, BitOr, BitXor, Div, Eq, Ge, Gt, Le, Lt, Mul, Ne, Rem, Shl, Shr, Sub};

const INTEGERS: [IntTy; 8] = [
    IntTy::I8,
    IntTy::I16,
    IntTy::I32,
    IntTy::I64,
    IntTy::U8,
    IntTy::U16,
    IntTy::U32,
    IntTy::U64,
];
const COMPARISONS: [BinaryOp; 6] = [Eq, Ne, Lt, Le, Gt, Ge];
const OPERATORS: [BinaryOp; 10] = [Add, Sub, Mul, Div, Rem, BitAnd, BitOr, BitXor, Shl, Shr];

/// The forms in which an operator can stand.
#[derive(Clone, Copy, Debug)]
enum Form {
    /// `a op b`
    Both,
    /// `a op 5`
    Right,
    /// `5 op b`
    Left,
    /// `var x = a; x op= b`, or for a comparison `if a op b { … }`
    Other,
}

fn number(ty: TyId, value: Const) -> Expr {
    builder::make(ExprKind::Const(value), ty)
}

/// A function with an operator. In all but the forms with a constant, both operands are parameters.
fn function(
    b: &mut Builder,
    op: BinaryOp,
    form: Form,
    (left, right): (TyId, TyId),
    known: &Const,
) -> FuncId {
    let compares = COMPARISONS.contains(&op);
    let ret = if compares { T::BOOL } else { left };
    b.func("f", &[("a", left), ("b", right)], ret, |body| {
        let (a, b) = (body.param(0), body.param(1));
        match form {
            Form::Both => binary(op, a, b),
            Form::Right => binary(op, a, number(right, known.clone())),
            Form::Left => binary(op, number(left, known.clone()), b),
            Form::Other if compares => builder::if_else(
                binary(op, a, b),
                builder::boolean(true),
                builder::boolean(false),
            ),
            Form::Other => {
                let (x, start) = body.var("x", a);
                let place = builder::place(x, left);
                let step = builder::stmt(StmtKind::AssignOp(op, place, b));
                builder::block(vec![start, step], body.get(x))
            }
        }
    })
}

fn runtime(b: Builder) -> Runtime {
    Runtime::new(
        Rc::new(b.finish()),
        Box::new(Memory::default()),
        Options::default(),
    )
}

/// What a call gives, or why it stops.
fn outcome(rt: &mut Runtime, func: FuncId, args: &mut [Value]) -> Result<Value, Code> {
    rt.call(func, args).map_err(|trap| trap.code())
}

fn code(stop: Stop) -> Code {
    match stop {
        Stop::Overflow => Code::IntOverflow,
        Stop::DivisionByZero => Code::IntDivideByZero,
        Stop::ShiftAmount => Code::IntShift,
    }
}

fn integer(ty: IntTy, value: i128) -> Value {
    match ty {
        IntTy::U64 => Value::UInt64(value as u64),
        _ => Value::Int(value as i64),
    }
}

/// The ends of the range, what is next to them and to 0, and where bits carry.
fn edges(ty: IntTy) -> Vec<i128> {
    let (least, greatest) = ty.range();
    let mut all = vec![
        least,
        least + 1,
        least / 2,
        -46341,
        -128,
        -7,
        -2,
        -1,
        0,
        1,
        2,
        3,
        7,
        31,
        32,
        33,
        63,
        64,
        100,
        46340,
        46341,
        65535,
        greatest / 2,
        greatest / 2 + 1,
        greatest - 1,
        greatest,
    ];
    all.retain(|value| (least..=greatest).contains(value));
    all.sort_unstable();
    all.dedup();
    all
}

/// What the interpreter must give for an operator on two integers.
fn wanted(op: BinaryOp, ty: IntTy, a: i128, b: i128) -> Result<Value, Code> {
    if COMPARISONS.contains(&op) {
        return Ok(Value::Bool(int_compare(op, Some(a.cmp(&b)))));
    }
    int_op(op, ty, a, b)
        .map(|value| integer(ty, value))
        .map_err(code)
}

#[test]
fn integers() {
    for ty in INTEGERS {
        let mut b = Builder::new();
        let id = b.ty(Ty::Int(ty));
        let mut cases = Vec::new();
        for op in OPERATORS.into_iter().chain(COMPARISONS) {
            // The amount of a shift is always an `int`.
            let (right, others) = match op {
                Shl | Shr => (T::INT, edges(IntTy::I32)),
                _ => (id, edges(ty)),
            };
            for form in [Form::Both, Form::Other] {
                let func = function(&mut b, op, form, (id, right), &Const::Int(0));
                for left in edges(ty) {
                    for right in &others {
                        cases.push((func, op, form, left, *right));
                    }
                }
            }
            for right_value in &others {
                let known = Const::Int(*right_value);
                let func = function(&mut b, op, Form::Right, (id, right), &known);
                for left in edges(ty) {
                    cases.push((func, op, Form::Right, left, *right_value));
                }
            }
            for left in edges(ty) {
                let func = function(&mut b, op, Form::Left, (id, right), &Const::Int(left));
                for right in &others {
                    cases.push((func, op, Form::Left, left, *right));
                }
            }
        }
        let mut rt = runtime(b);
        for (func, op, form, left, right) in cases {
            let right_ty = if matches!(op, Shl | Shr) {
                IntTy::I32
            } else {
                ty
            };
            let mut args = [integer(ty, left), integer(right_ty, right)];
            let got = outcome(&mut rt, func, &mut args);
            let wanted = wanted(op, ty, left, right);
            assert_eq!(
                format!("{got:?}"),
                format!("{wanted:?}"),
                "{left} {op:?} {right} as {ty:?}, {form:?}"
            );
        }
    }
}

#[test]
fn one_integer() {
    let mut b = Builder::new();
    let mut funcs = Vec::new();
    for ty in INTEGERS {
        let id = b.ty(Ty::Int(ty));
        for op in [UnaryOp::Neg, UnaryOp::Not] {
            let func = b.func("f", &[("a", id)], id, |body| {
                builder::unary(op, body.param(0))
            });
            funcs.push((ty, op, func));
        }
    }
    let mut rt = runtime(b);
    for (ty, op, func) in funcs {
        for value in edges(ty) {
            let wanted = match op {
                UnaryOp::Neg => int_negate(ty, value).map_err(code),
                _ => Ok(int_not(ty, value)),
            };
            let got = outcome(&mut rt, func, &mut [integer(ty, value)]);
            assert_eq!(
                format!("{got:?}"),
                format!("{:?}", wanted.map(|value| integer(ty, value))),
                "{op:?} {value} as {ty:?}"
            );
        }
    }
}

const FLOATS: [f64; 20] = [
    f64::NAN,
    f64::NEG_INFINITY,
    f64::MIN,
    -4_294_967_296.5,
    -1.5,
    -1.0,
    -f64::MIN_POSITIVE,
    -0.0,
    0.0,
    5e-324,
    1e-45,
    0.1,
    0.5,
    1.0,
    3.0,
    16_777_217.0,
    9_007_199_254_740_993.0,
    3.402_823_5e38,
    f64::MAX,
    f64::INFINITY,
];

/// So that `-0.0` and NaN count, and all NaN are the same one.
fn bits(value: Result<Value, Code>) -> String {
    match value {
        Ok(Value::Float(value)) if value.is_nan() => "NaN".to_owned(),
        Ok(Value::Float(value)) => format!("{:x}, {value}", value.to_bits()),
        other => format!("{other:?}"),
    }
}

#[test]
fn floats() {
    for (id, is_narrow) in [(T::FLOAT, false), (T::FLOAT32, true)] {
        let narrow = |value: f64| {
            if is_narrow {
                f64::from(value as f32)
            } else {
                value
            }
        };
        let mut b = Builder::new();
        let mut cases = Vec::new();
        for op in [Add, Sub, Mul, Div, Rem].into_iter().chain(COMPARISONS) {
            for form in [Form::Both, Form::Other] {
                let func = function(&mut b, op, form, (id, id), &Const::Float(0.0));
                for left in FLOATS {
                    cases.extend(FLOATS.map(|right| (func, op, form, narrow(left), narrow(right))));
                }
            }
            for known in FLOATS.map(narrow) {
                let value = Const::Float(known);
                let func = function(&mut b, op, Form::Right, (id, id), &value);
                cases.extend(FLOATS.map(|left| (func, op, Form::Right, narrow(left), known)));
                let func = function(&mut b, op, Form::Left, (id, id), &value);
                cases.extend(FLOATS.map(|right| (func, op, Form::Left, known, narrow(right))));
            }
        }
        let mut rt = runtime(b);
        for (func, op, form, left, right) in cases {
            let wanted = if COMPARISONS.contains(&op) {
                Value::Bool(int_compare(op, left.partial_cmp(&right)))
            } else {
                Value::Float(narrow(float_op(op, left, right)))
            };
            let got = outcome(&mut rt, func, &mut [left.into(), right.into()]);
            assert_eq!(
                bits(got),
                bits(Ok(wanted)),
                "{left} {op:?} {right}, narrow: {is_narrow}, {form:?}"
            );
        }
    }
}

#[test]
fn integers_as_floats() {
    let mut b = Builder::new();
    let mut funcs = Vec::new();
    for ty in INTEGERS {
        let id = b.ty(Ty::Int(ty));
        for (to, is_narrow) in [(T::FLOAT, false), (T::FLOAT32, true)] {
            let func = b.func("f", &[("a", id)], to, |body| {
                builder::convert(Conversion::IntToFloat, body.param(0), to)
            });
            funcs.push((ty, is_narrow, func));
        }
    }
    let mut rt = runtime(b);
    // The last two are halfway between two `float32`, so that rounding twice would show.
    let more = [(1 << 24) + 1, (1 << 53) + 1, (1i128 << 60) + (1 << 36) + 1];
    for (ty, is_narrow, func) in funcs {
        let more = more.into_iter().filter(|value| *value <= ty.range().1);
        for value in edges(ty).into_iter().chain(more) {
            let wanted = if is_narrow {
                f64::from(value as f32)
            } else {
                value as f64
            };
            let got = outcome(&mut rt, func, &mut [integer(ty, value)]);
            assert_eq!(bits(got), bits(Ok(wanted.into())), "{value} as {ty:?}");
        }
    }
}
