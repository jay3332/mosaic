//! Kernels do on 16 and 32 lanes what the interpreter says about each value. The kernels are random: every operation of `std/core/simd.mos`, on
//! numbers at the ends of their ranges, in lists of all lengths around the number of lanes.

mod common;

use std::fmt::Write;
use std::rc::Rc;

use common::interp::expected;
use common::show::show;
use common::{End, Ran, difference, keep_source, run, setting, ways};
use mosaic_base::{SourceMap, Span};
use mosaic_check::Project;
use mosaic_fuzz::rng::Rng;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Value};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{
    Const, Expr, ExprKind, Func, FuncBody, FuncId, IntTy, Optimize, Program, Ty, TyId,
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

fn listed(params: &[T], name: impl Fn(usize, &'static str) -> String) -> String {
    params
        .iter()
        .enumerate()
        .map(|(p, of)| name(p, of.name()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Kernels, for each one the function with its version on lanes, and a call on lists. The definitions are wrong: only the lanes are looked at.
fn source(make: &mut Make, count: usize) -> (String, Vec<Kernel>) {
    let mut out = String::from(
        "func mix(a: Lanes<int>, b: Lanes<int>) -> Lanes<int> {\nlet sum = a.wrapping_add(b)\nreturn sum.bit_xor(a.min(b))\n}\nimport std.num.{Lanes}\n",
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
        let params = &make.params;
        let (lanes, heads, args) = (
            listed(params, |p, ty| format!("a{p}: Lanes<{ty}>")),
            listed(params, |p, ty| format!("a{p}: {ty}")),
            listed(params, |p, _| format!("a{p}")),
        );
        let given = listed(params, |p, _| if are_lists[p] { "[]" } else { "0" }.into());
        let name = ret.name();
        _ = write!(
            out,
            "func simd{i}({lanes}) -> Lanes<{name}> = {body}\n\
             kernel k{i}({heads}) -> {name} {{\n  reference = 0\n  impl simd = simd{i}({args})\n  verify sampled(1)\n}}\n\
             func over{i}() -> List<{name}> = k{i}.over({given})\n"
        );
        kernels.push(Kernel {
            params: make.params.clone(),
            are_lists,
        });
    }
    (out, kernels)
}

fn find(program: &Program, name: &str) -> FuncId {
    let mut all = program.funcs.iter_enumerated();
    all.find(|(_, f)| f.name.as_str() == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .0
}

/// A function that calls `over` of a kernel.
struct Over {
    /// The function.
    like: FuncId,
    /// The one that it calls.
    func: FuncId,
    args: Vec<Expr>,
}

impl Over {
    fn of(program: &Program, name: &str) -> Self {
        let like = find(program, name);
        let FuncBody::Expr(body) = &program.funcs[like].body else {
            panic!("{name} has no code");
        };
        let ExprKind::Call(func, _, args) = &body.kind else {
            panic!("{name} calls nothing");
        };
        let of = &program.funcs[*func].body;
        assert!(matches!(of, FuncBody::Intrinsic(name) if *name == "kernel.over"));
        Self {
            like,
            func: *func,
            args: args.clone(),
        }
    }

    /// The function that defines the kernel.
    fn reference(&self, program: &Program) -> FuncId {
        let ExprKind::Closure(kernel, _) = self.args[0].kind else {
            panic!("no kernel is given");
        };
        let FuncBody::Kernel(id) = program.funcs[kernel].body else {
            panic!("this isn't a kernel");
        };
        program.kernels[id].reference
    }

    /// The type of the values that a parameter gets one after the other, and whether it gets a list.
    fn item(&self, program: &Program, param: usize) -> (TyId, bool) {
        let ty = self.args[1 + param].ty;
        match program.types.get(ty) {
            Ty::List(item) => (*item, true),
            _ => (ty, false),
        }
    }

    /// Adds a function with the same call for other values: a list of them for each parameter, which has one where all share it.
    fn case(&self, program: &mut Program, numbers: &[Vec<Const>]) -> FuncId {
        let mut args = vec![self.args[0].clone()];
        for (p, numbers) in numbers.iter().enumerate() {
            let (item, is_list) = self.item(program, p);
            let mut items = numbers.iter().map(|n| constant(n, item));
            args.push(match is_list {
                true => new(ExprKind::List(items.collect()), self.args[1 + p].ty),
                false => items.next().expect("one value"),
            });
        }
        let ret = program.funcs[self.like].ret;
        self.like_this(
            program,
            new(ExprKind::Call(self.func, Vec::new(), args), ret),
        )
    }

    /// Adds a function without parameters that gives a list of such results.
    fn like_this(&self, program: &mut Program, body: Expr) -> FuncId {
        let like = program.funcs[self.like].clone();
        program.funcs.push(Func {
            name: format!("case{}", program.funcs.len()).as_str().into(),
            body: FuncBody::Expr(body),
            ..like
        })
    }
}

fn constant(number: &Const, ty: TyId) -> Expr {
    new(ExprKind::Const(number.clone()), ty)
}

fn new(kind: ExprKind, ty: TyId) -> Expr {
    Expr::new(kind, ty, Span::default())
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

/// Compares C with what is right in every way of building.
fn compare(program: Program, source: &str, cases: &[FuncId], right: &[Option<Ran>]) -> usize {
    let mut count = 0;
    for way in ways(9) {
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
        // The interpreter runs the version on lanes for as many of them as there are values.
        let mut lanes = Runtime::new(
            Rc::new(program.clone()),
            Box::new(Memory::default()),
            Options::default(),
        );
        let (mut cases, mut right) = (Vec::new(), Vec::new());
        for (i, Kernel { params, are_lists }) in kernels.iter().enumerate() {
            let simd = find(&program, &format!("simd{i}"));
            let over = Over::of(&program, &format!("over{i}"));
            for count in [0, 1, 15, 16, 33, 32 + make.rng.below(70)] {
                let numbers: Vec<Vec<Const>> = (params.iter().zip(are_lists))
                    .map(|(ty, is_list)| {
                        let count = if *is_list { count } else { 1 };
                        (0..count).map(|_| make.number(*ty)).collect()
                    })
                    .collect();
                let mut values: Vec<Value> = (numbers.iter())
                    .map(|numbers| Value::list(numbers.iter().map(value).collect()))
                    .collect();
                cases.push(over.case(&mut program, &numbers));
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
                        end: End::Value(show(&program, program.funcs[over.like].ret, &result)),
                    }
                    .comparable(),
                ));
            }
        }
        done += compare(program, &text, &cases, &right);
    }
    println!("{done} calls");
}

/// Calls of the kernels of `examples/kernels.mos` with lists in different places, and one of a kernel without a version on lanes.
const CALLS: &str = "
kernel plain(a: uint8, b: uint8, t: Weight) -> uint8 {
  reference = uint8.clamped((int(a) * (256 - t) + int(b) * t + 128) >> 8)
  impl portable = uint8.clamped((int(a) * 256 + (int(b) - int(a)) * t + 128) >> 8)
  verify sampled(1000)
}
func over0() -> List<uint8> = add_light.over([], [])
func over1() -> List<uint8> = fade.over([], [], 128)
func over2() -> List<uint8> = fade.over(0, [], [])
func over3() -> List<uint8> = plain.over([], 0, [])
";

/// Whatever version runs, with lists in every place and of every length: the result is that of the definition. Other counts stop the program.
#[test]
fn kernels_of_the_examples() {
    let text = include_str!("../../../examples/kernels.mos").to_owned() + CALLS;
    let mut rng = Rng::new(7);
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::release(Optimize::Speed)
    };
    let mut program = opt(checked(&text), &options);
    let (mut cases, mut right) = (Vec::new(), Vec::new());
    for i in 0..4 {
        let over = Over::of(&program, &format!("over{i}"));
        let one = over.reference(&program);
        // The last time, the lists have different lengths.
        for count in [0, 1, 15, 16, 17, 31, 47, 100, 200, usize::MAX] {
            let numbers: Vec<Vec<Const>> = (0..over.args.len() - 1)
                .map(|p| {
                    let count = match (count, over.item(&program, p).1) {
                        (_, false) => 1,
                        (usize::MAX, true) => 20 + p,
                        (count, true) => count,
                    };
                    let greatest = if p == 2 { 257 } else { 256 };
                    (0..count)
                        .map(|_| Const::Int(rng.below(greatest) as i128))
                        .collect()
                })
                .collect();
            let call = |i: usize| {
                let args = numbers.iter().enumerate().map(|(p, numbers)| {
                    let (item, is_list) = over.item(&program, p);
                    constant(&numbers[if is_list { i } else { 0 }], item)
                });
                let ret = program.funcs[one].ret;
                new(ExprKind::Call(one, Vec::new(), args.collect()), ret)
            };
            let count = if count == usize::MAX { 0 } else { count };
            let results = new(
                ExprKind::List((0..count).map(call).collect()),
                program.funcs[over.like].ret,
            );
            right.push(over.like_this(&mut program, results));
            cases.push(over.case(&mut program, &numbers));
        }
    }
    let mut right = expected(&Rc::new(program.clone()), &right);
    for at in [9, 19, 29, 39] {
        // Which position the program stops at is that of the call, which has none here.
        let stops = expected(&Rc::new(program.clone()), &cases[at..=at]).remove(0);
        assert!(stops.is_some());
        right[at] = stops;
    }
    compare(program, &text, &cases, &right);
}
