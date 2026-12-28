//! Every function of `Lanes` against what chapter 17 of the specification says about one lane.

use super::*;

const COUNT: usize = 16;

/// The parts of a program that has one function on lanes of a type.
fn call_on(name: &str, inner: IntTy, mut args: Vec<Value>) -> Result<Value, Trap> {
    let mut builder = Builder::new();
    let id = builder.program.opaques.push(mosaic_ir::Opaque {
        name: mosaic_base::Symbol::new(&format!("Lanes<{}>", inner.name())),
        foreign: None,
        close: None,
        cancel: None,
    });
    let ty = builder.ty(Ty::Opaque(id));
    let params: Vec<(&str, TyId)> = args.iter().map(|_| ("x", ty)).collect();
    let func = builder.intrinsic(name, &params, ty);
    Library::new(builder.finish()).call(func, &mut args)
}

fn clamp(ty: IntTy, x: i64) -> i64 {
    let (least, greatest) = ty.range();
    i128::from(x).clamp(least, greatest) as i64
}

/// The number of the type that differs by a multiple of 2 to the number of bits.
fn wrap(ty: IntTy, x: i64) -> i64 {
    let (least, _) = ty.range();
    let size = 1_i128 << ty.bits();
    ((i128::from(x) - least).rem_euclid(size) + least) as i64
}

type Binary = fn(IntTy, i64, i64) -> i64;

#[test]
fn integers() {
    use IntTy::{I16, I32, U8};
    let functions: &[(&str, &[IntTy], Binary)] = &[
        ("lanes.min", &[U8, I16, I32], |_, x, y| x.min(y)),
        ("lanes.max", &[U8, I16, I32], |_, x, y| x.max(y)),
        ("lanes.wrapping_add", &[U8, I16, I32], |ty, x, y| {
            wrap(ty, x + y)
        }),
        ("lanes.wrapping_sub", &[U8, I16, I32], |ty, x, y| {
            wrap(ty, x - y)
        }),
        ("lanes.wrapping_mul", &[I16, I32], |ty, x, y| {
            wrap(ty, x * y)
        }),
        ("lanes.saturating_add", &[U8, I16], |ty, x, y| {
            clamp(ty, x + y)
        }),
        ("lanes.saturating_sub", &[U8, I16], |ty, x, y| {
            clamp(ty, x - y)
        }),
        ("lanes.average", &[U8], |_, x, y| (x + y + 1).div_euclid(2)),
        ("lanes.multiply_high", &[I16], |_, x, y| {
            (x * y).div_euclid(65_536)
        }),
        ("lanes.bit_and", &[U8, I32], |_, x, y| x & y),
        ("lanes.bit_or", &[U8, I32], |_, x, y| x | y),
        ("lanes.bit_xor", &[U8, I32], |_, x, y| x ^ y),
        ("lanes.to_uint8_clamped", &[I16, I32], |_, x, _| {
            x.clamp(0, 255)
        }),
        ("lanes.to_int16_clamped", &[I32], |_, x, _| {
            x.clamp(-32_768, 32_767)
        }),
        ("lanes.to_int16", &[U8], |_, x, _| x),
        ("lanes.to_int", &[U8, I16], |_, x, _| x),
    ];
    let mut maker = Maker {
        random: Random::new(3),
    };
    for (name, types, one) in functions {
        for ty in *types {
            for _ in 0..200 {
                let mut some =
                    || -> Vec<i64> { (0..COUNT).map(|_| maker.int(*ty) as i64).collect() };
                let (a, b) = (some(), some());
                let expected: Vec<i64> = a.iter().zip(&b).map(|(x, y)| one(*ty, *x, *y)).collect();
                assert_eq!(
                    call_on(name, *ty, vec![ints(&a), ints(&b)]),
                    Ok(ints(&expected)),
                    "{name} {a:?} {b:?}"
                );
                // One value for all, as `Lanes.all` gives it.
                let expected: Vec<i64> = a.iter().map(|x| one(*ty, *x, b[0])).collect();
                assert_eq!(
                    call_on(name, *ty, vec![ints(&a), ints(&b[..1])]),
                    Ok(ints(&expected)),
                    "{name} {a:?} {}",
                    b[0]
                );
            }
        }
    }
}

#[test]
fn shifts() {
    for ty in [IntTy::I16, IntTy::I32] {
        let values: Vec<i64> = vec![1, -1, 3, -32_768, 32_767, 0x1234];
        for by in 0..i64::from(ty.bits()) {
            let left: Vec<i64> = values.iter().map(|x| wrap(ty, x << by)).collect();
            let right: Vec<i64> = values.iter().map(|x| x >> by).collect();
            let call = |name| call_on(name, ty, vec![ints(&values), Value::Int(by)]);
            assert_eq!(call("lanes.shift_left"), Ok(ints(&left)));
            assert_eq!(call("lanes.shift_right"), Ok(ints(&right)));
        }
        for by in [-1, i64::from(ty.bits())] {
            for name in ["lanes.shift_left", "lanes.shift_right"] {
                assert_eq!(
                    stop(call_on(name, ty, vec![ints(&values), Value::Int(by)])),
                    Code::IntShift
                );
            }
        }
    }
}

fn floats(values: &[f32]) -> Value {
    values
        .iter()
        .map(|v| Value::Float(f64::from(*v)))
        .collect::<Vec<_>>()
        .into()
}

#[test]
fn floats_are_computed_with_32_bits() {
    type Case = (&'static str, fn(f32, f32) -> f32);
    let functions: &[Case] = &[
        ("lanes.add", |x, y| x + y),
        ("lanes.sub", |x, y| x - y),
        ("lanes.mul", |x, y| x * y),
        ("lanes.div", |x, y| x / y),
        ("lanes.sqrt", |x, _| x.sqrt()),
        ("lanes.abs", |x, _| x.abs()),
        ("lanes.min", |x, y| if y < x { y } else { x }),
        ("lanes.max", |x, y| if x < y { y } else { x }),
    ];
    let mut random = Random::new(5);
    let edges = [
        0.0,
        -0.0,
        f32::NAN,
        f32::INFINITY,
        f32::MIN_POSITIVE,
        f32::MAX,
        1.0,
        0.1,
    ];
    let mut some = || -> Vec<f32> {
        (0..COUNT)
            .map(|_| match random.bits() {
                bits if bits % 4 == 0 => edges[(bits >> 8) as usize % edges.len()],
                bits if bits % 4 == 1 => f32::from_bits((bits >> 8) as u32),
                bits => ((bits >> 8) as i32 as f32) / 1e6,
            })
            .collect()
    };
    for (name, one) in functions {
        for _ in 0..500 {
            let (a, b) = (some(), some());
            let expected: Vec<f32> = a.iter().zip(&b).map(|(x, y)| one(*x, *y)).collect();
            assert_eq!(
                call_on(name, IntTy::I32, vec![floats(&a), floats(&b)]),
                Ok(floats(&expected)),
                "{name} {a:?} {b:?}"
            );
        }
    }
}

#[test]
fn between_floats_and_integers() {
    let from = [2.5, 3.5, -2.5, -0.4, 1e10, -1e10, f32::NAN, f32::INFINITY];
    let to = [2, 4, -2, 0, i32::MAX, i32::MIN, 0, i32::MAX].map(i64::from);
    assert_eq!(
        call_on("lanes.to_int_clamped", IntTy::I32, vec![floats(&from)]),
        Ok(ints(&to))
    );
    let from = [0, 16_777_217, i32::MAX, i32::MIN];
    let to = from.map(|x| x as f32);
    assert_eq!(
        call_on(
            "lanes.to_float32",
            IntTy::I32,
            vec![ints(&from.map(i64::from))]
        ),
        Ok(floats(&to))
    );
}

fn bools(values: &[bool]) -> Value {
    values
        .iter()
        .map(|v| Value::Bool(*v))
        .collect::<Vec<_>>()
        .into()
}

#[test]
fn choosing() {
    let (a, b) = ([true, true, false, false], [true, false, true, false]);
    let on = |name, args: &[&[bool]]| {
        call_on(
            name,
            IntTy::I32,
            args.iter().map(|arg| bools(arg)).collect(),
        )
    };
    assert_eq!(
        on("lanes.and", &[&a, &b]),
        Ok(bools(&[true, false, false, false]))
    );
    assert_eq!(
        on("lanes.or", &[&a, &b]),
        Ok(bools(&[true, true, true, false]))
    );
    assert_eq!(
        on("lanes.not", &[&a]),
        Ok(bools(&[false, false, true, true]))
    );
    assert_eq!(
        on("lanes.equals", &[&a, &b]),
        Ok(bools(&[true, false, false, true]))
    );
    assert_eq!(
        on("lanes.is_less", &[&a, &b]),
        Ok(bools(&[false, false, true, false]))
    );
    let chosen = call_on(
        "lanes.select",
        IntTy::I32,
        vec![bools(&a), ints(&[1, 2, 3, 4]), ints(&[9])],
    );
    assert_eq!(chosen, Ok(ints(&[1, 2, 9, 9])));
    let nan = floats(&[f32::NAN, 0.0]);
    assert_eq!(
        call_on(
            "lanes.equals",
            IntTy::I32,
            vec![nan.clone(), floats(&[f32::NAN, -0.0])]
        ),
        Ok(bools(&[false, true]))
    );
    assert_eq!(
        call_on("lanes.all", IntTy::I32, vec![Value::Int(4)]),
        Ok(ints(&[4]))
    );
}
