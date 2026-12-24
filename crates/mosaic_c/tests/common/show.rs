//! Writes values of the interpreter in the same way as `show.rs` of the generator, and makes random ones.

use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Value};
use mosaic_ir::const_intrinsics::float_to_string;
use mosaic_ir::{Const, Dim, Expr, ExprKind, IntTy, Program, RefinedId, Ty, TyId, TypeTable};

/// The text of a value, with everything that a program could see.
pub fn show(program: &Program, ty: TyId, value: &Value) -> String {
    let mut out = String::new();
    put(program, ty, value, &mut out);
    out
}

fn number(x: f64, out: &mut String) {
    if x == 0.0 && x.is_sign_negative() {
        out.push_str("-0")
    } else {
        out.push_str(&float_to_string(x))
    }
}

fn put(program: &Program, ty: TyId, value: &Value, out: &mut String) {
    match (program.types.get(ty), value) {
        (Ty::Refined(id), _) => put(program, program.refined[*id].base, value, out),
        (Ty::Optional(of), _) => match value.clone().into_option() {
            Some(value) => {
                out.push('!');
                put(program, *of, &value, out);
            }
            None => out.push('~'),
        },
        (_, Value::Void | Value::None) => out.push('_'),
        (_, Value::Bool(x)) => _ = write!(out, "{x}"),
        (_, Value::Int(x)) => _ = write!(out, "{x}"),
        (_, Value::UInt64(x)) => _ = write!(out, "{x}"),
        // `float32` is written as the `float` that it is.
        (_, Value::Float(x)) => number(*x, out),
        (_, Value::Char(x)) => _ = write!(out, "#{}", u32::from(*x)),
        (_, Value::Color(x)) => _ = write!(out, "#{x}"),
        (_, Value::Str(x)) => _ = write!(out, "\"{}\"", x.as_str()),
        (Ty::List(of), Value::List(items)) => {
            out.push('[');
            items
                .iter()
                .for_each(|item| (put(program, *of, &item, out), out.push(',')).1);
            out.push(']');
        }
        (Ty::Set(of), Value::Set(items)) => {
            out.push('{');
            items
                .iter()
                .for_each(|item| (put(program, *of, item, out), out.push(',')).1);
            out.push('}');
        }
        (Ty::Map(k, v), Value::Map(items)) => {
            out.push('{');
            for (key, value) in items.iter() {
                put(program, *k, key, out);
                out.push(':');
                put(program, *v, value, out);
                out.push(',');
            }
            out.push('}');
        }
        (Ty::Tuple(parts), Value::Struct(values)) => {
            out.push('(');
            for (ty, value) in parts.iter().zip(values.as_slice()) {
                put(program, *ty, value, out);
                out.push(',');
            }
            out.push(')');
        }
        (Ty::Struct(id, _), Value::Struct(values)) => {
            out.push('(');
            for (field, value) in program.structs[*id].fields.iter().zip(values.as_slice()) {
                put(program, field.ty, value, out);
                out.push(',');
            }
            out.push(')');
        }
        (Ty::Enum(id, _), Value::Enum(case, values)) => {
            let cases = &program.enums[*id].cases;
            if cases.iter().any(|c| !c.payload.is_empty()) {
                out.push('.');
            }
            _ = write!(out, "{case}");
            for ((_, ty), value) in cases[*case as usize].payload.iter().zip(values.as_slice()) {
                out.push('(');
                put(program, *ty, value, out);
                out.push(')');
            }
        }
        _ => out.push('?'),
    }
}

/// Random numbers that are the same everywhere.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (((self.next() >> 32) * n as u64) >> 32) as usize
    }
    pub fn pick<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }
}

const TEXTS: &[&str] = &[
    "",
    "a",
    "A b",
    "  spaces\t\n ",
    "héllo wörld",
    "ß Σς",
    "12",
    "-7",
    "3.5",
    "1e3",
    "2024-02-29",
    "12:30",
    "#ff8800",
    "日本語テキスト",
    "👩‍👩‍👧 ok",
    "true",
    "a,b,,c",
    "a long text that doesn't fit into anything small, with 123 and \"quotes\"",
    "null",
    "{\"a\": [1, 2]}",
    "0x10",
    "Straße",
    "é",
    "\u{0}",
    "zebra",
    "apple",
];

/// Values of refinement types that their conditions accept.
#[derive(Default)]
pub struct Refined(HashMap<RefinedId, Vec<Expr>>);

impl Refined {
    pub fn new(program: &Rc<Program>, rng: &mut Rng) -> Self {
        let mut all = Self::default();
        for (id, refined) in program.refined.iter_enumerated() {
            let some = (0..400).filter_map(|_| random(rng, program, &all, refined.base, 0));
            let good = some.filter(|e| {
                let value = match &e.kind {
                    ExprKind::Const(Const::Int(x)) => Value::Int(*x as i64),
                    ExprKind::Const(Const::Float(x)) => Value::Float(*x),
                    ExprKind::Const(Const::Str(x)) => Value::str(x.as_str()),
                    _ => return false,
                };
                let mut runtime = Runtime::new(
                    Rc::clone(program),
                    Box::new(Memory::default()),
                    Options::default(),
                );
                matches!(
                    runtime.call(refined.condition, &mut [value]),
                    Ok(Value::Bool(true))
                )
            });
            all.0.insert(
                id,
                good.map(|e| Expr {
                    ty: refined_type(program, id),
                    ..e
                })
                .collect(),
            );
        }
        all
    }
}

fn refined_type(program: &Program, id: RefinedId) -> TyId {
    program
        .types
        .iter()
        .find(|(_, ty)| **ty == Ty::Refined(id))
        .map_or(TypeTable::VOID, |(ty, _)| ty)
}

/// A random value as a constant expression. `None` when there are no values that can be written.
pub fn random(
    rng: &mut Rng,
    program: &Program,
    refined: &Refined,
    ty: TyId,
    depth: u32,
) -> Option<Expr> {
    if let Ty::Refined(id) = program.types.get(ty) {
        let good = refined.0.get(id).filter(|good| !good.is_empty())?;
        return Some(rng.pick(good).clone());
    }
    let few = |rng: &mut Rng| {
        if depth > 3 {
            0
        } else {
            *rng.pick(&[0, 1, 1, 2, 3, 5, 8])
        }
    };
    let all = |rng: &mut Rng, types: &mut dyn Iterator<Item = TyId>| {
        types
            .map(|ty| random(rng, program, refined, ty, depth + 1))
            .collect::<Option<Vec<_>>>()
    };
    let kind = match program.types.get(ty) {
        Ty::Void => ExprKind::Const(Const::Void),
        Ty::Bool => ExprKind::Const(Const::Bool(rng.below(2) == 1)),
        Ty::Dim(Dim::Bytes) => ExprKind::Const(Const::Int(*rng.pick(&[0, 1, 1000, 1 << 40, -5]))),
        Ty::Int(IntTy::U64) => ExprKind::Const(Const::Int(i128::from(*rng.pick(&[
            0,
            1,
            77,
            u64::MAX,
            1 << 63,
            1 << 32,
        ])))),
        Ty::Int(int) => {
            let (least, most) = int.range();
            let small = rng.below(200) as i128 - 60;
            let any = (rng.next() as i64 as i128).rem_euclid(most - least + 1) + least;
            let x = *rng.pick(&[
                small,
                small,
                small,
                small.clamp(0, 12),
                any,
                least,
                most,
                most - 1,
                0,
            ]);
            ExprKind::Const(Const::Int(x.clamp(least, most)))
        }
        Ty::Float32 => ExprKind::Const(Const::Float(f64::from(float(rng) as f32))),
        Ty::Float | Ty::Dim(_) => ExprKind::Const(Const::Float(float(rng))),
        Ty::Char => ExprKind::Const(Const::Char(*rng.pick(&[
            'a',
            'Z',
            '7',
            ' ',
            '\n',
            'é',
            'Σ',
            '日',
            '👍',
            '\0',
            '\u{10FFFF}',
        ]))),
        Ty::Color => ExprKind::Const(Const::Color(*rng.pick(&[
            0,
            0xFF,
            0xFFFF_FFFF,
            0x1234_5678,
            0xFF88_00FF,
        ]))),
        Ty::Str => ExprKind::Const(Const::Str((*rng.pick(TEXTS)).into())),
        Ty::Optional(_) if rng.below(4) == 0 || depth > 4 => ExprKind::None,
        Ty::Optional(of) => {
            ExprKind::Some(Box::new(random(rng, program, refined, *of, depth + 1)?))
        }
        Ty::List(of) => {
            let count = few(rng);
            ExprKind::List(all(rng, &mut std::iter::repeat_n(*of, count))?)
        }
        Ty::Map(k, v) => {
            let count = few(rng);
            let entries = (0..count).map(|_| {
                Some((
                    random(rng, program, refined, *k, depth + 1)?,
                    random(rng, program, refined, *v, depth + 1)?,
                ))
            });
            ExprKind::Map(entries.collect::<Option<Vec<_>>>()?)
        }
        Ty::Tuple(parts) => ExprKind::Tuple(all(rng, &mut parts.iter().copied())?),
        Ty::Struct(id, _) => ExprKind::Struct(all(
            rng,
            &mut program.structs[*id].fields.iter().map(|f| f.ty),
        )?),
        Ty::Enum(id, _) => {
            let cases = &program.enums[*id].cases;
            let simple: Vec<usize> = (0..cases.len())
                .filter(|c| depth < 4 || cases[*c].payload.is_empty())
                .collect();
            let case = if simple.is_empty() {
                return None;
            } else {
                *rng.pick(&simple)
            };
            ExprKind::Variant(
                case as u32,
                all(rng, &mut cases[case].payload.iter().map(|p| p.1))?,
            )
        }
        _ => return None,
    };
    Some(Expr::new(kind, ty, mosaic_base::Span::default()))
}

fn float(rng: &mut Rng) -> f64 {
    let any = f64::from_bits(rng.next());
    let small = (rng.below(4001) as f64 - 2000.0) / 8.0;
    let near = *rng.pick(&[
        2_147_483_647.0,
        2_147_483_647.5,
        -2_147_483_648.0,
        -2_147_483_649.0,
        0.5,
        1.5,
        2.5,
        -0.5,
        4_503_599_627_370_497.5,
        1e15,
        1e21,
        0.1,
        1e-7,
    ]);
    *rng.pick(&[
        small,
        small,
        small,
        small.trunc(),
        small.trunc(),
        any,
        near,
        near,
        0.0,
        -0.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ])
}
