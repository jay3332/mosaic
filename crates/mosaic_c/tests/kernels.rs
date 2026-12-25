//! Kernels do on 16 and 32 lanes what the interpreter says about each value. The kernels are random: every operation of `std/core/simd.mos`, on
//! numbers at the ends of their ranges, in lists of all lengths around the number of lanes.

mod common;

use std::fmt::Write;
use std::rc::Rc;

use common::interp::expected;
use common::show::show;
use common::{End, Ran, difference, keep_source, run, setting, ways};
use mosaic_base::{IndexVec, SourceMap, Span};
use mosaic_check::Project;
use mosaic_fuzz::rng::Rng;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Value};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{
    Const, Expr, ExprKind, Func, FuncBody, FuncId, IntTy, Local, LocalId, Optimize, Program, Ty,
    TyId, Verify,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum T {
    U8,
    I16,
    I32,
    F32,
    Bool,
}

impl T {
    const NUMBERS: [Self; 4] = [Self::U8, Self::I16, Self::I32, Self::F32];

    fn name(self) -> &'static str {
        match self {
            Self::U8 => "uint8",
            Self::I16 => "int16",
            Self::I32 => "int",
            Self::F32 => "float32",
            Self::Bool => "bool",
        }
    }
    /// Operations on two values of the type.
    fn pairs(self) -> &'static [&'static str] {
        match self {
            Self::U8 => &[
                "min",
                "max",
                "wrapping_add",
                "wrapping_sub",
                "saturating_add",
                "saturating_sub",
                "average",
                "bit_and",
                "bit_or",
                "bit_xor",
            ],
            Self::I16 => &[
                "min",
                "max",
                "wrapping_add",
                "wrapping_sub",
                "wrapping_mul",
                "saturating_add",
                "saturating_sub",
                "multiply_high",
            ],
            Self::I32 => &[
                "min",
                "max",
                "wrapping_add",
                "wrapping_sub",
                "wrapping_mul",
                "bit_and",
                "bit_or",
                "bit_xor",
            ],
            Self::F32 => &["min", "max", "add", "sub", "mul", "div"],
            Self::Bool => &["and", "or"],
        }
    }
    /// Operations on one value of another type, with that type.
    fn from(self) -> &'static [(&'static str, Self)] {
        match self {
            Self::U8 => &[
                ("to_uint8_clamped", Self::I16),
                ("to_uint8_clamped", Self::I32),
            ],
            Self::I16 => &[("to_int16", Self::U8), ("to_int16_clamped", Self::I32)],
            Self::I32 => &[
                ("to_int", Self::U8),
                ("to_int", Self::I16),
                ("to_int_clamped", Self::F32),
            ],
            Self::F32 => &[
                ("to_float32", Self::I32),
                ("sqrt", Self::F32),
                ("abs", Self::F32),
            ],
            Self::Bool => &[("not", Self::Bool)],
        }
    }
}

struct Make {
    rng: Rng,
    params: Vec<T>,
}

impl Make {
    /// One of the parameters, as lanes of another type if none has this one.
    fn param(&mut self, ty: T) -> String {
        let named: Vec<usize> = (0..self.params.len())
            .filter(|p| self.params[*p] == ty)
            .collect();
        if !named.is_empty() {
            return format!("a{}", self.rng.pick(&named));
        }
        let at = self.rng.below(self.params.len());
        let int = match self.params[at] {
            T::U8 | T::I16 => format!("a{at}.to_int()"),
            T::F32 => format!("a{at}.to_int_clamped()"),
            _ => format!("a{at}"),
        };
        match ty {
            T::U8 => format!("{int}.to_uint8_clamped()"),
            T::I16 => format!("{int}.to_int16_clamped()"),
            T::F32 => format!("{int}.to_float32()"),
            T::Bool => format!("{int}.is_less(.all({}))", self.rng.below(1000)),
            T::I32 => int,
        }
    }

    /// A lane expression as an argument.
    fn other(&mut self, ty: T, depth: u32) -> String {
        match (self.rng.below(5), ty) {
            (0, T::F32) => format!(".all({}.5)", self.rng.below(9)),
            (0, T::U8 | T::I16 | T::I32) => format!(".all({})", self.rng.below(100)),
            _ => self.lanes(ty, depth),
        }
    }

    /// A lane expression.
    fn lanes(&mut self, ty: T, depth: u32) -> String {
        if depth == 0 || self.rng.chance(10) {
            return self.param(ty);
        }
        match self.rng.below(8) {
            0..=3 => {
                let op = *self.rng.pick(ty.pairs());
                format!(
                    "{}.{op}({})",
                    self.lanes(ty, depth - 1),
                    self.other(ty, depth - 1)
                )
            }
            4 => {
                let (op, of) = *self.rng.pick(ty.from());
                format!("{}.{op}()", self.lanes(of, depth - 1))
            }
            5 if ty == T::Bool => {
                let of = *self.rng.pick(&T::NUMBERS);
                format!(
                    "{}.{}({})",
                    self.lanes(of, depth - 1),
                    self.rng.pick(&["is_less", "equals"]),
                    self.other(of, depth - 1)
                )
            }
            5 if matches!(ty, T::I16 | T::I32) => {
                let by = self.rng.below(if ty == T::I16 { 16 } else { 32 });
                format!(
                    "{}.{}({by})",
                    self.lanes(ty, depth - 1),
                    self.rng.pick(&["shift_left", "shift_right"])
                )
            }
            6 if ty != T::Bool => format!(
                "{}.clamp({}, {})",
                self.lanes(ty, depth - 1),
                self.other(ty, 0),
                self.other(ty, 0)
            ),
            _ => format!(
                "{}.select({}, {})",
                self.lanes(T::Bool, depth - 1),
                self.lanes(ty, depth - 1),
                self.other(ty, depth - 1)
            ),
        }
    }

    /// One number, often one where something changes.
    fn number(&mut self, ty: T) -> Const {
        let int = |ty: IntTy, rng: &mut Rng| {
            let (least, greatest) = ty.range();
            match rng.below(4) {
                0 => *rng.pick(&[least, least + 1, greatest, greatest - 1]),
                1 => (rng.range(-3, 3) as i128).max(least),
                2 => i128::from(rng.range(-300, 70_000)).clamp(least, greatest),
                _ => least + i128::from(rng.bits()) % (greatest - least + 1),
            }
        };
        match ty {
            T::U8 => Const::Int(int(IntTy::U8, &mut self.rng)),
            T::I16 => Const::Int(int(IntTy::I16, &mut self.rng)),
            T::I32 => Const::Int(int(IntTy::I32, &mut self.rng)),
            T::F32 => {
                let some = [
                    0.0,
                    -0.0,
                    0.5,
                    1.5,
                    2.5,
                    -2.5,
                    1e30,
                    -1e30,
                    f32::MAX,
                    f32::MIN_POSITIVE,
                    1e-45,
                    f32::NAN,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    2_147_483_500.0,
                    8_388_609.0,
                    -8_388_607.5,
                ];
                let value = if self.rng.chance(50) {
                    *self.rng.pick(&some)
                } else {
                    (self.rng.range(-2_000_000, 2_000_000) as f32) / 256.0
                };
                Const::Float(f64::from(value))
            }
            T::Bool => Const::Bool(self.rng.chance(50)),
        }
    }
}

fn value(number: &Const) -> Value {
    match number {
        Const::Int(n) => Value::Int(*n as i64),
        Const::Float(n) => Value::Float(*n),
        other => panic!("{other:?}"),
    }
}

/// A kernel, and which of its parameters get lists.
struct Kernel {
    params: Vec<T>,
    are_lists: Vec<bool>,
}

fn listed(params: &[T], ty: impl Fn(T) -> String) -> String {
    params
        .iter()
        .enumerate()
        .map(|(p, of)| format!("a{p}: {}", ty(*of)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Functions on lanes, and for each one for single values, which the kernel is defined by here: only the lanes are looked at.
fn source(make: &mut Make, count: usize) -> (String, Vec<Kernel>) {
    let mut out = String::from(
        "func mix(a: Lanes<int>, b: Lanes<int>) -> Lanes<int> {\nlet sum = a.wrapping_add(b)\nreturn sum.bit_xor(a.min(b))\n}\n",
    );
    let mut kernels = Vec::new();
    for i in 0..count {
        make.params = (0..=make.rng.below(3))
            .map(|_| *make.rng.pick(&T::NUMBERS))
            .collect();
        let ret = *make.rng.pick(&T::NUMBERS);
        let body = make.lanes(ret, 3);
        let mut are_lists: Vec<bool> = make.params.iter().map(|_| make.rng.chance(75)).collect();
        are_lists[0] = true;
        let zero = if ret == T::F32 { "0.0" } else { "0" };
        _ = writeln!(
            out,
            "func simd{i}({}) -> Lanes<{}> = {body}",
            listed(&make.params, |ty| format!("Lanes<{}>", ty.name())),
            ret.name()
        );
        _ = writeln!(
            out,
            "func one{i}({}) -> {} = {zero}",
            listed(&make.params, |ty| ty.name().into()),
            ret.name()
        );
        _ = writeln!(out, "func list{i}() -> List<{}> = []", ret.name());
        kernels.push(Kernel {
            params: make.params.clone(),
            are_lists,
        });
    }
    (out, kernels)
}

/// Makes a kernel of functions, and gives the function `over` for some lists. The checker doesn't know the item `kernel` yet.
fn kernel(
    program: &mut Program,
    one: FuncId,
    versions: &[(&str, FuncId)],
    are_lists: &[bool],
) -> (FuncId, FuncId) {
    let func = program.funcs[one].clone();
    let id = program.kernels.next_id();
    let named = |name: &str| format!("{name}_{}", func.name).as_str().into();
    let of = program.funcs.push(Func {
        body: FuncBody::Kernel(id),
        name: named("kernel"),
        ..func.clone()
    });
    let impls = versions
        .iter()
        .map(|(name, f)| ((*name).into(), *f))
        .collect();
    program.kernels.push(mosaic_ir::Kernel {
        func: of,
        reference: one,
        impls,
        verify: Verify::Sampled(1),
        keep: None,
    });
    let params: Vec<TyId> = (0..func.params)
        .map(|p| func.locals[LocalId(p)].ty)
        .collect();
    let local = |ty| Local {
        name: "x".into(),
        ty,
        mutable: false,
        span: Span::default(),
    };
    let mut locals = IndexVec::new();
    let kind = program.types.intern(Ty::Func {
        is_async: false,
        params: params.clone(),
        ret: func.ret,
    });
    locals.push(local(kind));
    for (ty, is_list) in params.iter().zip(are_lists) {
        locals.push(local(if *is_list {
            list_type(program, *ty)
        } else {
            *ty
        }));
    }
    let ret = list_type(program, func.ret);
    let over = program.funcs.push(Func {
        params: 1 + func.params,
        locals,
        ret,
        defaults: Vec::new(),
        name: named("over"),
        body: FuncBody::Intrinsic("kernel.over".into()),
        ..func
    });
    (of, over)
}

fn checked(source: &str) -> Program {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", source);
    let checked = mosaic_check::check(&project);
    let errors: Vec<String> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert!(checked.is_ok(), "{}:\n{errors:#?}", keep_source(source));
    mono_with(
        checked.program,
        &MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        },
    )
    .expect("no endless types")
}

fn list_type(program: &mut Program, item: TyId) -> TyId {
    program.types.intern(Ty::List(item))
}

/// Adds a function without parameters that calls another one.
fn case(program: &mut Program, like: FuncId, func: FuncId, args: Vec<Expr>) -> FuncId {
    let like = program.funcs[like].clone();
    let call = Expr::new(
        ExprKind::Call(func, Vec::new(), args),
        like.ret,
        Span::default(),
    );
    program.funcs.push(Func {
        name: format!("case{}", program.funcs.len()).as_str().into(),
        body: FuncBody::Expr(call),
        ..like
    })
}

/// Compares C with what is right in every way of building.
fn compare(program: Program, source: &str, cases: &[FuncId], right: &[Option<Ran>]) -> usize {
    let mut count = 0;
    for way in ways(8) {
        if way.name == "gcc checked" {
            continue; // the same loops as with -O2, which take long to compile
        }
        let ran = run(&program, &SourceMap::default(), cases, &way)
            .unwrap_or_else(|e| panic!("{}: {e}\n{}", way.name, keep_source(source)));
        for (i, (ran, right)) in ran.into_iter().zip(right).enumerate() {
            let Some(right) = right else { continue };
            let ran = ran.comparable();
            assert!(
                ran == *right,
                "{}: call {i} of {}\n{}",
                way.name,
                keep_source(source),
                difference(&ran, right)
            );
            count += 1;
        }
    }
    count
}

#[test]
fn random_kernels() {
    let rounds = setting("MOSAIC_PROGRAMS", 2);
    let start = setting("MOSAIC_SEED", 1) as u64;
    let mut done = 0;
    for seed in start..start + rounds as u64 {
        let mut make = Make {
            rng: Rng::new(seed),
            params: Vec::new(),
        };
        let (text, kernels) = source(&mut make, 40);
        let mut program = opt(
            checked(&text),
            &OptOptions {
                keep_unused: true,
                ..OptOptions::release(Optimize::Speed)
            },
        );
        let find = |program: &Program, name: String| {
            program
                .funcs
                .iter_enumerated()
                .find(|(_, f)| f.name.as_str() == name)
                .expect("a function")
                .0
        };
        // The interpreter runs the version on lanes for as many of them as there are values.
        let mut lanes = Runtime::new(
            Rc::new(program.clone()),
            Box::new(Memory::default()),
            Options::default(),
        );
        let (mut cases, mut right) = (Vec::new(), Vec::new());
        for (i, Kernel { params, are_lists }) in kernels.iter().enumerate() {
            let [simd, one, like] =
                ["simd", "one", "list"].map(|name| find(&program, format!("{name}{i}")));
            let (of, over) = kernel(&mut program, one, &[("simd", simd)], are_lists);
            let new = |kind, ty| Expr::new(kind, ty, Span::default());
            for count in [0, 1, 15, 16, 33, 32 + make.rng.below(70)] {
                let kind = program.funcs[over].locals[LocalId(0)].ty;
                let (mut args, mut values) = (
                    vec![new(ExprKind::Closure(of, Vec::new()), kind)],
                    Vec::new(),
                );
                for (p, ty) in params.iter().enumerate() {
                    let item = program.funcs[one].locals[LocalId(p as u32)].ty;
                    let numbers: Vec<Const> = (0..if are_lists[p] { count } else { 1 })
                        .map(|_| make.number(*ty))
                        .collect();
                    values.push(Value::list(numbers.iter().map(value).collect()));
                    let items: Vec<Expr> = numbers
                        .into_iter()
                        .map(|n| new(ExprKind::Const(n), item))
                        .collect();
                    args.push(match are_lists[p] {
                        true => new(ExprKind::List(items), list_type(&mut program, item)),
                        false => items[0].clone(),
                    });
                }
                cases.push(case(&mut program, like, over, args));
                let mut result = Value::list(Vec::new());
                if count > 0 {
                    result = lanes.call(simd, &mut values).expect("nothing stops it");
                    // One value stands for all where the result doesn't depend on the lists.
                    if let Some([all]) = result.as_list().as_values() {
                        result = Value::list(vec![all.clone(); count]);
                    }
                }
                right.push(Some(
                    Ran {
                        printed: Vec::new(),
                        end: End::Value(show(&program, program.funcs[like].ret, &result)),
                    }
                    .comparable(),
                ));
            }
        }
        done += compare(program, &text, &cases, &right);
    }
    println!("{done} calls");
}

/// The kernels of `examples/kernels.mos`, as functions.
const EXAMPLES: &str = "
func add_light(a: uint8, b: uint8) -> uint8 = uint8.clamped(int(a) + int(b))
func add_light_simd(a: Lanes<uint8>, b: Lanes<uint8>) -> Lanes<uint8> = a.saturating_add(b)
type Weight = int where self >= 0 && self <= 256
func fade(a: uint8, b: uint8, t: Weight) -> uint8 {
  let sum = int(a) * (256 - t) + int(b) * t
  return uint8.clamped((sum + 128) >> 8)
}
func fade_portable(a: uint8, b: uint8, t: Weight) -> uint8 = uint8.clamped((int(a) * 256 + (int(b) - int(a)) * t + 128) >> 8)
func fade_simd(a: Lanes<uint8>, b: Lanes<uint8>, t: Lanes<int>) -> Lanes<uint8> {
  let from = a.to_int()
  let change = b.to_int().wrapping_sub(from).wrapping_mul(t)
  return from.shift_left(8).wrapping_add(change).wrapping_add(.all(128)).shift_right(8).to_uint8_clamped()
}
func some() -> List<uint8> = []
";

/// Whatever version runs, with lists in every place and of every length: the result is that of the definition. Other counts stop the program.
#[test]
fn kernels_of_the_examples() {
    let mut rng = Rng::new(7);
    let mut program = opt(
        checked(EXAMPLES),
        &OptOptions {
            keep_unused: true,
            ..OptOptions::release(Optimize::Speed)
        },
    );
    let find = |name: &str| {
        program
            .funcs
            .iter_enumerated()
            .find(|(_, f)| f.name.as_str() == name)
            .expect("a function")
            .0
    };
    let [light, light_simd, fade, fade_portable, fade_simd, like] = [
        "add_light",
        "add_light_simd",
        "fade",
        "fade_portable",
        "fade_simd",
        "some",
    ]
    .map(find);
    let versions = [("portable", fade_portable), ("simd", fade_simd)];
    let made = [
        (
            light,
            kernel(&mut program, light, &[("simd", light_simd)], &[true, true]),
            vec![true, true],
        ),
        (
            fade,
            kernel(&mut program, fade, &versions, &[true, true, false]),
            vec![true, true, false],
        ),
        // The same kernel for other lists, and without a version on lanes.
        (
            fade,
            kernel(&mut program, fade, &versions, &[false, true, true]),
            vec![false, true, true],
        ),
        (
            fade,
            kernel(&mut program, fade, &versions[..1], &[true, false, true]),
            vec![true, false, true],
        ),
    ];
    let new = |kind, ty| Expr::new(kind, ty, Span::default());
    let (mut cases, mut right) = (Vec::new(), Vec::new());
    for (one, (of, over), are_lists) in made {
        for count in [0, 1, 15, 16, 17, 31, 47, 100, 200, usize::MAX] {
            let kind = program.funcs[over].locals[LocalId(0)].ty;
            let mut args = vec![new(ExprKind::Closure(of, Vec::new()), kind)];
            let mut each = vec![Vec::new(); if count == usize::MAX { 0 } else { count }];
            for (p, is_list) in are_lists.iter().enumerate() {
                let item = program.funcs[one].locals[LocalId(p as u32)].ty;
                let greatest = if p == 2 { 257 } else { 256 };
                let count = match (count, *is_list) {
                    (_, false) => 1,
                    (usize::MAX, true) => 20 + p,
                    (count, true) => count,
                };
                let items: Vec<Expr> = (0..count)
                    .map(|_| {
                        new(
                            ExprKind::Const(Const::Int(rng.below(greatest) as i128)),
                            item,
                        )
                    })
                    .collect();
                for (i, each) in each.iter_mut().enumerate() {
                    each.push(items[if *is_list { i } else { 0 }].clone());
                }
                args.push(match is_list {
                    true => new(ExprKind::List(items), list_type(&mut program, item)),
                    false => items[0].clone(),
                });
            }
            cases.push(case(&mut program, like, over, args));
            let ret = program.funcs[like].ret;
            let func = Func {
                name: "right".into(),
                ..program.funcs[like].clone()
            };
            let results = each
                .into_iter()
                .map(|args| {
                    new(
                        ExprKind::Call(one, Vec::new(), args),
                        program.funcs[one].ret,
                    )
                })
                .collect();
            right.push(program.funcs.push(Func {
                body: FuncBody::Expr(new(ExprKind::List(results), ret)),
                ..func
            }));
        }
    }
    let mut right = expected(&Rc::new(program.clone()), &right);
    for at in [9, 19, 29, 39] {
        // Which position the program stops at is that of the call, which has none here.
        let stops = expected(&Rc::new(program.clone()), &cases[at..=at]).remove(0);
        assert!(stops.is_some());
        right[at] = stops;
    }
    compare(program, EXAMPLES, &cases, &right);
}
