//! Library functions, called without a program around them. What they give is compared with what the compiler computes for constants.

mod collections;
mod drawing;
mod json;
mod lanes;
mod services;
mod speed;

use mosaic_base::Span;
use mosaic_ir::builder::{Builder, make};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{
    Const, Dim, Expr, ExprKind, FuncBody, FuncId, IntTy, Optimize, Program, Test, Ty, TyId,
};

use super::*;
use crate::context::Outside;
use crate::platform::Memory;
use crate::random::Random;
use crate::{Code, Fields, Map, Runtime, Set};

#[test]
fn names() {
    let mut names: Vec<_> = TABLES
        .iter()
        .copied()
        .flatten()
        .map(|(name, _)| *name)
        .collect();
    assert!(names.iter().all(|name| normalized(name) == *name));
    names.sort_unstable();
    assert!(names.windows(2).all(|w| w[0] != w[1]), "one is there twice");
    assert!(find("List.at").is_some() && find("nothing").is_none());
}

/// What the compiler has its own instructions for, and the functions of the library that it puts a constant in place of.
const BUILT_IN: &[&str] = &[
    "first_of",
    "in_background",
    "list.map_async",
    mosaic_ir::locale::CURRENT,
    mosaic_ir::locale::FONTS,
    mosaic_ir::locale::STORAGE_PROBLEM,
    mosaic_ir::locale::TYPING,
    mosaic_ir::shape::SHAPE_OF,
    mosaic_ir::json::FIELD_NAMES,
    "bytes",
    "files",
    "found",
    "names",
    "text",
    "value",
];

/// Every `intrinsic func` and `intrinsic computed` of the standard library has an implementation, and there are no others.
#[test]
fn everything_in_the_library_is_there() {
    let std = concat!(env!("CARGO_MANIFEST_DIR"), "/../../std");
    let files = ["core", "ui"].map(|part| std::fs::read_dir(format!("{std}/{part}")).unwrap());
    let mut declared = Vec::new();
    for entry in files.into_iter().flatten() {
        let source = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        // The type or service around a declaration, with a `.`.
        let mut owner = String::new();
        for line in source.lines() {
            let word = |text: &str| -> String {
                text.trim_start()
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect()
            };
            if line == "}" {
                owner.clear();
            }
            let declaration = line.strip_prefix("export ").unwrap_or(line);
            if let Some(rest) = declaration
                .strip_prefix("extend")
                .or_else(|| declaration.strip_prefix("service "))
                .or_else(|| declaration.strip_prefix("struct "))
            {
                let rest = match rest.strip_prefix('<') {
                    Some(generics) => generics.split_once("> ").map_or(generics, |(_, rest)| rest),
                    None => rest,
                };
                owner = word(rest) + ".";
            }
            let after = line
                .split_once("intrinsic func ")
                .or_else(|| line.split_once("intrinsic computed "));
            if let Some((_, rest)) = after {
                declared.push(normalized(&format!("{owner}{}", word(rest))));
            }
        }
    }
    assert!(
        declared.len() > 150,
        "only {} functions found",
        declared.len()
    );
    let missing: Vec<_> = declared
        .iter()
        .filter(|name| find(name).is_none())
        .filter(|name| !BUILT_IN.contains(&&***name))
        .collect();
    assert!(missing.is_empty(), "without an implementation: {missing:?}");

    // `list.at`, `map.get`, `kernel.over` and `router.view` are made by the checker, and `func.once` for what a work takes along;
    // `json.…` are other names.
    let extra = [
        "func.once",
        "list.at",
        "map.get",
        "kernel.over",
        "router.view",
        "json.encode",
        "json.decode",
    ];
    let mut unknown: Vec<_> = TABLES
        .iter()
        .copied()
        .flatten()
        .map(|(name, _)| *name)
        .collect();
    unknown.retain(|name| !extra.contains(name) && !declared.iter().any(|known| known == name));
    assert!(unknown.is_empty(), "not in the library: {unknown:?}");
}

/// Types in short: `i` is `int`, `l` `int64`, `w` `uint64`, `b` `uint8`, `h` `int16`, `n` `int8`, `t` `uint16`, `u` `uint32`, `f` `float`,
/// `s` `string`, `c` `char`, `o` `Color`, `B` `bool`, `v` `void`, `?x` an optional, `[x` a list, `{x` a set and `<xy` a map.
fn parse_type(builder: &mut Builder, text: &mut std::str::Chars<'_>) -> TyId {
    let ty = match text.next().expect("a type") {
        'i' => Ty::Int(IntTy::I32),
        'l' => Ty::Int(IntTy::I64),
        'w' => Ty::Int(IntTy::U64),
        'b' => Ty::Int(IntTy::U8),
        'h' => Ty::Int(IntTy::I16),
        'n' => Ty::Int(IntTy::I8),
        't' => Ty::Int(IntTy::U16),
        'u' => Ty::Int(IntTy::U32),
        'f' => Ty::Float,
        'F' => Ty::Float32,
        's' => Ty::Str,
        'c' => Ty::Char,
        'o' => Ty::Color,
        'B' => Ty::Bool,
        'v' => Ty::Void,
        'd' => Ty::Dim(Dim::Bytes),
        '?' => Ty::Optional(parse_type(builder, text)),
        '[' => Ty::List(parse_type(builder, text)),
        '{' => Ty::Set(parse_type(builder, text)),
        '<' => Ty::Map(parse_type(builder, text), parse_type(builder, text)),
        other => panic!("no type is called {other}"),
    };
    builder.ty(ty)
}

/// Declares a library function with a signature such as `s,i>?s`. One that starts with `!` changes its first parameter.
fn declare(builder: &mut Builder, name: &str, signature: &str) -> FuncId {
    let (mutating, signature) = match signature.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, signature),
    };
    let (params, ret) = signature.split_once('>').expect("a result");
    let params: Vec<TyId> = params
        .split(',')
        .map(|ty| parse_type(builder, &mut ty.chars()))
        .collect();
    let params: Vec<(&str, TyId)> = params.into_iter().map(|ty| ("x", ty)).collect();
    let ret = parse_type(builder, &mut ret.chars());
    let func = builder.intrinsic(name, &params, ret);
    builder.program.funcs[func].inout_self = mutating;
    func
}

/// A program with some functions.
pub(super) struct Library {
    runtime: Runtime,
}

impl Library {
    fn new(program: Program) -> Self {
        Self {
            runtime: Runtime::bare(program, Memory::default()),
        }
    }

    /// Calls a function and gives its result.
    fn call(&mut self, func: FuncId, args: &mut [Value]) -> Result<Value, Trap> {
        let FuncBody::Intrinsic(name) = &self.runtime.program().funcs[func].body else {
            panic!("not a library function");
        };
        let Some(Intrinsic::Now(run)) = find(name.as_str()) else {
            panic!("no function {name} that gives its result at once");
        };
        let mut cx = Cx {
            runtime: &mut self.runtime,
            outside: Outside::Nothing,
            scope: None,
            func,
            span: Span::default(),
        };
        run(&mut cx, args)
    }
}

/// The code of the stop.
fn stop(result: Result<Value, Trap>) -> Code {
    match result {
        Ok(value) => panic!("{value:?} instead of a stop"),
        Err(trap) => trap.code(),
    }
}

fn ints(values: &[i64]) -> Value {
    values
        .iter()
        .map(|v| Value::Int(*v))
        .collect::<Vec<_>>()
        .into()
}

fn strs(values: &[&str]) -> Value {
    values
        .iter()
        .map(|v| Value::str(v))
        .collect::<Vec<_>>()
        .into()
}

/// Calls one function.
fn call(name: &str, signature: &str, args: &mut [Value]) -> Result<Value, Trap> {
    let mut builder = Builder::new();
    let func = declare(&mut builder, name, signature);
    Library::new(builder.finish()).call(func, args)
}

/// The functions that the compiler computes too, with their signatures.
const PURE: &[(&str, &str)] = &[
    ("char.code", "c>i"),
    ("char.from_code", "i>?c"),
    ("char.is_letter", "c>B"),
    ("char.is_space", "c>B"),
    ("color.alpha", "o>i"),
    ("color.blue", "o>i"),
    ("color.chroma", "o>f"),
    ("color.contrast", "o,o>f"),
    ("color.covered", "o,o>o"),
    ("color.from_channels", "i,i,i,i>o"),
    ("color.green", "o>i"),
    ("color.hex", "o>s"),
    ("color.hue", "o>f"),
    ("color.lightness", "o>f"),
    ("color.mix", "o,o,f>o"),
    ("color.parse", "s>?o"),
    ("color.red", "o>i"),
    ("float.ceil", "f>i"),
    ("float.fixed", "f,i>s"),
    ("float.floor", "f>i"),
    ("float.floored", "f>f"),
    ("float.from_bits", "w>f"),
    ("float.parse", "s>?f"),
    ("float.round", "f>i"),
    ("float.sqrt", "f>f"),
    ("float.to_bits", "f>w"),
    ("float.to_float32", "f>F"),
    ("float.truncate", "f>i"),
    ("float32.from_bits", "u>F"),
    ("float32.to_bits", "F>u"),
    ("int.from", "f>?i"),
    ("int.parse", "s>?i"),
    ("int16.from", "l>?h"),
    ("int64.from", "f>?l"),
    ("int64.parse", "s>?l"),
    ("int64.to_float", "l>f"),
    ("int64.to_int", "l>?i"),
    ("int8.from", "l>?n"),
    ("list.at", "[s,i>s"),
    ("list.concat", "[s,[s>[s"),
    ("list.concat", "[b,[b>[b"),
    ("list.count", "[f>i"),
    ("list.filled", "i,s>[s"),
    ("list.filled", "i,b>[b"),
    ("list.get", "[i,i>?i"),
    ("list.get", "[?i,i>??i"),
    ("list.join", "[s,s>s"),
    ("list.slice", "[s,i,i>[s"),
    ("list.slice", "[b,i,i>[b"),
    ("map.count", "<si>i"),
    ("map.get", "<si,s>?i"),
    ("map.get", "<i?i,i>??i"),
    ("map.keys", "<if>[i"),
    ("map.values", "<sf>[f"),
    ("oklch", "f,f,f,f>o"),
    ("saturating_add", "i,i>i"),
    ("saturating_sub", "i,i>i"),
    ("set.contains", "{s,s>B"),
    ("set.count", "{i>i"),
    ("set.from", "[i>{i"),
    ("set.from", "[f>{f"),
    ("set.to_list", "{s>[s"),
    ("string.chars", "s>[c"),
    ("string.count", "s>i"),
    ("string.from_chars", "[c>s"),
    ("string.index_of", "s,s,i>?i"),
    ("string.lower", "s>s"),
    ("string.replace", "s,s,s>s"),
    ("string.slice", "s,i,i>s"),
    ("string.split", "s,s>[s"),
    ("string.trim", "s>s"),
    ("string.upper", "s>s"),
    ("uint16.from", "l>?t"),
    ("uint32.from", "l>?u"),
    ("uint64.from", "l>?w"),
    ("uint64.to_int64", "w>?l"),
    ("uint8.clamped", "i>b"),
    ("uint8.from", "l>?b"),
    ("wrapping_add", "i,i>i"),
    ("wrapping_mul", "i,i>i"),
    ("wrapping_sub", "i,i>i"),
    ("saturating_add", "l,l>l"),
    ("saturating_sub", "l,l>l"),
    ("wrapping_add", "l,l>l"),
    ("wrapping_mul", "l,l>l"),
    ("wrapping_sub", "l,l>l"),
    ("saturating_add", "w,w>w"),
    ("saturating_sub", "w,w>w"),
    ("wrapping_add", "w,w>w"),
    ("wrapping_mul", "w,w>w"),
    ("wrapping_sub", "w,w>w"),
    ("saturating_add", "b,b>b"),
    ("saturating_sub", "b,b>b"),
    ("wrapping_add", "b,b>b"),
    ("wrapping_mul", "b,b>b"),
    ("wrapping_sub", "b,b>b"),
    ("saturating_add", "h,h>h"),
    ("saturating_sub", "h,h>h"),
    ("wrapping_add", "h,h>h"),
    ("wrapping_mul", "h,h>h"),
    ("wrapping_sub", "h,h>h"),
    ("saturating_add", "n,n>n"),
    ("saturating_sub", "n,n>n"),
    ("wrapping_add", "n,n>n"),
    ("wrapping_mul", "n,n>n"),
    ("wrapping_sub", "n,n>n"),
    ("saturating_add", "t,t>t"),
    ("saturating_sub", "t,t>t"),
    ("wrapping_add", "t,t>t"),
    ("wrapping_mul", "t,t>t"),
    ("wrapping_sub", "t,t>t"),
    ("saturating_add", "u,u>u"),
    ("saturating_sub", "u,u>u"),
    ("wrapping_add", "u,u>u"),
    ("wrapping_mul", "u,u>u"),
    ("wrapping_sub", "u,u>u"),
];

/// A random constant with its value.
struct Maker {
    random: Random,
}

impl Maker {
    fn below(&mut self, end: usize) -> usize {
        (self.random.bits() % end as u64) as usize
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())].clone()
    }

    fn int(&mut self, ty: IntTy) -> i128 {
        let (least, greatest) = ty.range();
        let small = self.random.bits() as i128 % 12 - 3;
        let any = least + (u128::from(self.random.bits()) % (greatest - least + 1) as u128) as i128;
        let edge = self.pick(&[
            least,
            least + 1,
            greatest - 1,
            greatest,
            127,
            128,
            255,
            256,
            32_768,
            65_536,
            0xd800,
            0x1_f600,
        ]);
        let value = self.pick(&[small, small, small, any, edge]);
        value.clamp(least, greatest)
    }

    fn float(&mut self) -> f64 {
        let any = f64::from_bits(self.random.bits());
        let small = (self.random.float() - 0.5) * 20.0;
        let edges = [
            0.0,
            -0.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            2_147_483_647.5,
            -2_147_483_648.5,
            0.5,
            1.5,
            2.5,
            1e21,
            1e-7,
        ];
        let edge = self.pick(&edges);
        let half = (small * 2.0).round() / 2.0;
        self.pick(&[any, small, small, half, half, edge])
    }

    fn char(&mut self) -> char {
        self.pick(&[
            'a',
            'Z',
            '0',
            ' ',
            ',',
            '-',
            '\n',
            'é',
            'ß',
            '\u{a0}',
            '\u{301}',
            '\u{1f600}',
            '\u{200d}',
            '한',
        ])
    }

    fn text(&mut self) -> String {
        const WHOLE: [&str; 14] = [
            "",
            "12",
            "-7",
            "+3",
            "2147483648",
            "-9223372036854775808",
            "1.5e3",
            " 1",
            "#ff8000",
            "#1234",
            "#abcd1234",
            "#FFF",
            "a,b,,c",
            "1e999",
        ];
        if self.below(3) == 0 {
            return self.pick(&WHOLE).to_owned();
        }
        (0..self.below(7)).map(|_| self.char()).collect()
    }

    fn make(&mut self, program: &Program, ty: TyId) -> (Expr, Value) {
        let leaf = |constant, value| (make(ExprKind::Const(constant), ty), value);
        let count = self.below(5);
        match *program.types.get(ty) {
            Ty::Int(int) => {
                let i = self.int(int);
                let value = if int == IntTy::U64 {
                    Value::UInt64(i as u64)
                } else {
                    Value::Int(i as i64)
                };
                leaf(Const::Int(i), value)
            }
            Ty::Float => {
                let f = self.float();
                leaf(Const::Float(f), f.into())
            }
            Ty::Float32 => {
                let f = f64::from(self.float() as f32);
                leaf(Const::Float(f), f.into())
            }
            Ty::Bool => {
                let b = self.below(2) == 0;
                leaf(Const::Bool(b), b.into())
            }
            Ty::Char => {
                let c = self.char();
                leaf(Const::Char(c), c.into())
            }
            Ty::Color => {
                let any = self.random.bits() as u32;
                let color = self.pick(&[any, any | 255, any & !255, 0x8080_80ff, 0, 0xffff_ffff]);
                leaf(Const::Color(color), Value::Color(color))
            }
            Ty::Str => {
                let text = self.text();
                leaf(Const::Str(mosaic_base::Symbol::new(&text)), text.into())
            }
            Ty::Optional(inner) => {
                if self.below(3) == 0 {
                    return (make(ExprKind::None, ty), Value::None);
                }
                let (e, v) = self.make(program, inner);
                (make(ExprKind::Some(Box::new(e)), ty), Value::some(v))
            }
            Ty::List(item) => {
                let (exprs, values): (Vec<_>, Vec<_>) =
                    (0..count).map(|_| self.make(program, item)).unzip();
                let value = if matches!(program.types.get(item), Ty::Int(IntTy::U8)) {
                    Value::bytes(values.iter().map(|v| v.as_int() as u8).collect())
                } else {
                    Value::list(values)
                };
                (make(ExprKind::List(exprs), ty), value)
            }
            Ty::Set(item) => {
                let (exprs, values): (Vec<_>, Vec<_>) =
                    (0..count).map(|_| self.make(program, item)).unzip();
                (
                    make(ExprKind::List(exprs), ty),
                    values.into_iter().collect::<Set>().into(),
                )
            }
            Ty::Map(key, item) => {
                let mut map = Map::default();
                let mut entries = Vec::new();
                for _ in 0..count {
                    let ((key, key_value), (item, item_value)) =
                        (self.make(program, key), self.make(program, item));
                    map.insert(key_value, item_value);
                    entries.push((key, item));
                }
                (make(ExprKind::Map(entries), ty), map.into())
            }
            ref other => panic!("no constants of {other:?}"),
        }
    }
}

/// The value of an expression that only has constants in it, if that is so.
fn value_of(program: &Program, e: &Expr) -> Option<Value> {
    let all = |parts: &[Expr]| {
        parts
            .iter()
            .map(|part| value_of(program, part))
            .collect::<Option<Vec<_>>>()
    };
    Some(match &e.kind {
        ExprKind::Const(constant) => match constant {
            Const::Int(i) if matches!(program.types.get(e.ty), Ty::Int(IntTy::U64)) => {
                Value::UInt64(*i as u64)
            }
            Const::Int(i) => Value::Int(*i as i64),
            Const::Float(f) => (*f).into(),
            Const::Bool(b) => (*b).into(),
            Const::Char(c) => (*c).into(),
            Const::Color(c) => Value::Color(*c),
            Const::Str(s) => s.as_str().into(),
            Const::Void => Value::Void,
            Const::Bytes(bytes) => Value::bytes(bytes.to_vec()),
        },
        ExprKind::None => Value::None,
        ExprKind::Some(inner) => Value::some(value_of(program, inner)?),
        ExprKind::List(parts) => {
            let items = all(parts)?;
            match program.types.get(e.ty) {
                Ty::Set(_) => items.into_iter().collect::<Set>().into(),
                _ => items.into(),
            }
        }
        ExprKind::Map(entries) => {
            let mut map = Map::default();
            for (key, value) in entries {
                map.insert(value_of(program, key)?, value_of(program, value)?);
            }
            map.into()
        }
        _ => return None,
    })
}

#[test]
fn the_same_as_constants() {
    const TIMES: usize = 400;
    let mut maker = Maker {
        random: Random::new(7),
    };
    for (name, signature) in PURE {
        let mut builder = Builder::new();
        let func = declare(&mut builder, name, signature);
        let ret = builder.program.funcs[func].ret;
        let params: Vec<TyId> = builder.program.funcs[func]
            .locals
            .iter()
            .map(|local| local.ty)
            .collect();
        let mut calls = Vec::new();
        for i in 0..TIMES {
            let (exprs, values): (Vec<_>, Vec<_>) = params
                .iter()
                .map(|ty| maker.make(&builder.program, *ty))
                .unzip();
            if *name == "list.filled" && values[0].as_int() > 100_000 {
                continue; // Takes long.
            }
            let value = make(ExprKind::Call(func, Vec::new(), exprs), ret);
            // A test keeps the function that has the call.
            let around = builder.func(&format!("f{i}"), &[], ret, |_| value);
            builder.program.tests.push(Test {
                name: String::new(),
                func: around,
                services: Vec::new(),
                contexts: Vec::new(),
                span: Span::default(),
            });
            calls.push(values);
        }
        let program = builder.finish();
        let folded = opt(program.clone(), &OptOptions::release(Optimize::Speed));
        let mut library = Library::new(program);
        let mut known = 0;
        for (args, test) in calls.into_iter().zip(&folded.tests) {
            let shown = format!("{name}{args:?}");
            let found = library.call(func, &mut args.clone());
            // Calls that stop, or whose result isn't the same on every backend, are left as they are.
            let FuncBody::Expr(body) = &folded.funcs[test.func].body else {
                panic!("{shown} has no body")
            };
            let Some(expected) = value_of(&folded, body) else {
                continue;
            };
            known += 1;
            assert_eq!(found, Ok(expected), "{shown}");
        }
        assert!(
            known > TIMES / 20,
            "the compiler computed only {known} calls of {name}"
        );
    }
}
