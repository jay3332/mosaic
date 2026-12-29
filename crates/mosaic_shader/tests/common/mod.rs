//! Functions with arguments, and what the interpreter gives for them.
#![allow(dead_code)]

#[cfg(not(target_arch = "wasm32"))]
pub mod chrome;
#[cfg(target_os = "linux")]
pub mod cuda;
pub mod effect;
pub mod entries;
pub mod kernels;
pub mod pictures;
pub mod random;
pub mod rounds;

use std::rc::Rc;

use mosaic_base::Span;
use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Value};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncBody, FuncId, IntTy, Kernel, Optimize, Program, Verify};
use mosaic_shader::{
    Language, MOST_ROUNDS, Module, Stop, Stopped, Type, is_exact_with_cuda, translate,
};

/// xorshift64*
pub struct Rng {
    state: u64,
    /// The last number with a point, for others that are close to it.
    float: f32,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            float: 1000.1,
        }
    }
    pub fn next(&mut self) -> u32 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        (self.state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as u32
    }
    pub fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
    pub fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len())]
    }
}

/// What a source has, ready to be translated.
pub fn compile(source: &str) -> Program {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", source);
    let checked = mosaic_check::check(&project);
    let text = |span: Span| &source[span.start as usize..(span.end as usize).min(source.len())];
    let errors: Vec<_> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| format!("{}: {} at `{}`", d.code, d.message, text(d.span)))
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let all = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &all).expect("no endless types");
    let kept = OptOptions {
        keep_unused: true,
        ..OptOptions::default()
    };
    opt(program, &kept)
}

pub fn find(program: &Program, name: &str) -> FuncId {
    let found = program
        .funcs
        .iter_enumerated()
        .filter(|(_, f)| f.name.as_str() == name)
        // The library can have one of this name, too, and its files come first.
        .max_by_key(|(_, f)| f.span.file.0);
    found.unwrap_or_else(|| panic!("there is no {name}")).0
}

/// How alike results have to be.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Alike {
    Exactly,
    /// Parts of the value that `float` may be off by. NaN and infinities have to be the same.
    Near,
    /// Channels may be off by one.
    Color,
}

/// What a run gives.
#[derive(Clone, PartialEq, Debug)]
pub enum End {
    Words(Vec<u32>),
    Stop(&'static str, Span),
}

impl End {
    /// Whether a shader has stopped like this. Which loop had the last round isn't noted.
    pub fn stops_like(&self, stopped: Option<&Stopped>) -> bool {
        match (self, stopped) {
            (Self::Stop(code, span), Some(stopped)) => {
                stopped.reason.name() == *code
                    && (stopped.reason == Stop::TooLong || stopped.span == *span)
            }
            _ => false,
        }
    }
}

pub struct Case {
    pub name: String,
    pub func: FuncId,
    pub alike: Alike,
    /// Whether CUDA promises the same bits as on the processor.
    pub exact_with_cuda: bool,
    /// The type of each word of the arguments.
    pub kinds: Vec<Type>,
    /// Words of each set of arguments.
    pub inputs: Vec<Vec<u32>>,
    pub expected: Vec<End>,
    /// After how many rounds of its loops it stops in a shader.
    pub most: u32,
}

/// The same text with another limit for the rounds of loops, so that short runs get there too.
pub fn limited(text: &str, most: u32) -> String {
    const LIMIT: &str = "run.rounds >";
    let mut parts = text.split(LIMIT);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let is_digit = |c: char| c.is_ascii_digit();
        let (before, after) = part.split_at(part.find(is_digit).expect("a number"));
        out += &format!(
            "{LIMIT}{before}{most}{}",
            after.trim_start_matches(is_digit)
        );
    }
    out
}

/// The same for a kernel, in every language.
pub fn limit(kernel: &mut mosaic_shader::Kernel, most: u32) {
    for text in [
        &mut kernel.metal,
        &mut kernel.compute,
        &mut kernel.wgsl,
        &mut kernel.pixels,
        &mut kernel.hlsl,
        &mut kernel.cuda,
    ] {
        *text = limited(text, most);
    }
}

/// Some functions in a language. All have the same limit.
pub fn translated(program: &Program, cases: &[Case], language: Language) -> Module {
    let funcs: Vec<_> = cases.iter().map(|case| case.func).collect();
    let mut module = translate(program, &funcs, language).expect("every one could be");
    module.text = limited(&module.text, cases[0].most);
    module
}

/// How many words the arguments take.
pub fn size_of_arguments(case: &Case) -> usize {
    case.kinds.len()
}

/// How many words a value takes.
pub fn size(ty: &Type) -> usize {
    match ty {
        Type::Void => 0,
        Type::Struct { fields, .. } => fields.iter().map(|(_, ty)| size(ty)).sum(),
        Type::List { item, count, .. } => size(item) * *count as usize,
        _ => 1,
    }
}

fn random_int(rng: &mut Rng, ty: IntTy) -> i64 {
    let (least, most) = ty.range();
    let (least, most) = (least as i64, most as i64);
    let value = match rng.below(8) {
        0 => least,
        1 => most,
        2 => rng.pick(&[least + 1, most - 1, most / 2, most / 2 + 1, least / 2]),
        3 => rng.pick(&[0, 1, -1, 2, -2, 3, 7, 8, 15, 16, 31, 32]),
        4 => rng.pick(&[46340, 46341, -46341, 65535, 65536, -65536, 32768]),
        5 => rng.below(40) as i64 - 8,
        6 => i64::from(rng.next() as i32) >> rng.below(32),
        _ => i64::from(rng.next()),
    };
    if (least..=most).contains(&value) {
        value
    } else {
        least + value.rem_euclid(most - least + 1)
    }
}

fn random_float(rng: &mut Rng) -> f32 {
    let value = match rng.below(10) {
        0 => rng.pick(&[0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 1.5, 2.5, -2.5, 2.0, 3.0]),
        1 => rng.pick(&[
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MAX,
            f32::MIN,
        ]),
        8 => f32::NAN,
        // The same, or the same with 16 bits.
        9 => rng.float * rng.pick(&[1.0, 1.0002, 0.9999]),
        2 => rng.pick(&[
            2147483648.0,
            -2147483648.0,
            2147483520.0,
            -2147483904.0,
            3e9,
        ]),
        3 => rng.pick(&[
            90.0, 180.0, -270.0, 360.0, 1e-30, 1e-10, 8388607.5, 16777216.0,
        ]),
        4 => f32::from_bits(rng.next()),
        5 => rng.next() as f32 / u32::MAX as f32,
        _ => (rng.next() as f32 / u32::MAX as f32 - 0.5) * 20.0,
    };
    // Graphics cards may take them for zero.
    rng.float = if value.is_subnormal() { 0.0 } else { value };
    rng.float
}

/// A random value of a type, for the interpreter, and its words for shaders.
pub fn random(rng: &mut Rng, ty: &Type, small: bool, words: &mut Vec<u32>) -> Value {
    match ty {
        Type::Void => Value::Void,
        Type::Bool => {
            let value = rng.below(2) == 1;
            words.push(value.into());
            Value::Bool(value)
        }
        Type::Int(ty) => {
            let value = random_int(rng, *ty);
            words.push(value as u32);
            Value::Int(value)
        }
        Type::Float => {
            let mut value = random_float(rng);
            if small && value.is_finite() {
                value %= 1000.0;
                if value.abs() < 1e-6 {
                    value = 0.0;
                }
            }
            if value.is_subnormal() {
                value = 0.0;
            }
            words.push(value.to_bits());
            Value::Float(value.into())
        }
        Type::Color => {
            let gray = rng.below(256) as u32 * 0x0101_0100;
            let value = match rng.below(5) {
                0 => rng.pick(&[0, 0xffff_ffff, 0xff, 0xff80_00ff, 0x0000_ffff, 0xff00_0080]),
                1 => gray | 255,
                2 => rng.next() & 0xffff_ff00,
                _ => rng.next(),
            };
            words.push(value);
            Value::Color(value)
        }
        Type::Struct { fields, .. } => {
            let parts: Vec<_> = fields
                .iter()
                .map(|(_, ty)| random(rng, ty, small, words))
                .collect();
            Value::Struct(parts.into())
        }
        Type::Case | Type::Layer | Type::Picture | Type::Buffer { .. } | Type::List { .. } => {
            panic!("no arguments of this type")
        }
    }
}

/// Words at the edges of a type: where numbers end or change their kind, and where functions take another way.
fn edges(ty: &Type, small: bool) -> Vec<u32> {
    match ty {
        Type::Bool => vec![0, 1],
        Type::Int(ty) => {
            let (least, most) = ty.range();
            let around = |x: i64| [x - 1, x, x + 1];
            let mut all = vec![
                2,
                3,
                7,
                10,
                30,
                46340,
                46341,
                -46341,
                1 << 24,
                (1 << 24) + 1,
            ];
            for x in [0, 8, 16, 32, 255, 1 << 15, 1 << 16, -(1 << 15), -(1 << 16)] {
                all.extend(around(x));
            }
            for x in [least as i64, most as i64, most as i64 / 2] {
                all.extend(around(x));
            }
            all.retain(|x| (least as i64..=most as i64).contains(x));
            all.sort_unstable();
            all.dedup();
            all.into_iter().map(|x| x as u32).collect()
        }
        Type::Float => {
            // Zero, the ends of what is near zero, one, halves, numbers without digits after the point, the ends of integers, infinity, NaN.
            let mut all = vec![
                0,
                1,
                2,
                0x0040_0000,
                0x007f_ffff,
                0x0080_0000,
                0x0080_0001,
                0x00ff_ffff,
            ];
            all.extend([
                0x3eff_ffff,
                0x3f00_0000,
                0x3f00_0001,
                0x3f7f_ffff,
                0x3f80_0000,
                0x3f80_0001,
            ]);
            all.extend(
                [
                    1.5f32, 2.0, 2.5, 3.0, 0.1, 10.0, 88.72283, 88.72284, 104.0, 1e-20, 1e20,
                ]
                .map(f32::to_bits),
            );
            for power in [22, 23, 24, 31, 32, 63, 64, 126, 127] {
                let at = 2f32.powi(power).to_bits();
                all.extend([at - 1, at, at + 1]);
            }
            all.extend([
                0x7f7f_ffff,
                0x7f80_0000,
                0x7f80_0001,
                0x7fc0_0000,
                0x7fff_ffff,
            ]);
            let below = all.iter().map(|word| word | 1 << 31);
            let mut all: Vec<_> = below.chain(all.iter().copied()).collect();
            if small {
                all.retain(|word| {
                    let x = f32::from_bits(*word).abs();
                    x == 0.0 || (1e-6..1000.0).contains(&x)
                });
            }
            all
        }
        Type::Color => vec![
            0,
            1,
            255,
            256,
            0x0101_01ff,
            0x8080_80ff,
            0x7f80_8180,
            0xff00_0000,
            0xffff_ff00,
            u32::MAX,
        ],
        _ => panic!("no arguments of this type"),
    }
}

/// The value that these words are, for the interpreter.
fn value(ty: &Type, words: &mut impl Iterator<Item = u32>) -> Value {
    let mut word = || words.next().expect("enough words");
    match ty {
        Type::Bool => Value::Bool(word() != 0),
        Type::Int(IntTy::U32) => Value::Int(word().into()),
        Type::Int(_) => Value::Int((word() as i32).into()),
        Type::Float => Value::Float(f32::from_bits(word()).into()),
        Type::Color => Value::Color(word()),
        Type::Struct { fields, .. } => {
            let parts: Vec<_> = fields.iter().map(|(_, ty)| value(ty, words)).collect();
            Value::Struct(parts.into())
        }
        _ => panic!("no arguments of this type"),
    }
}

/// The words of what the interpreter gives.
pub fn words(value: &Value, out: &mut Vec<u32>) {
    match value {
        Value::Void => {}
        Value::Bool(value) => out.push((*value).into()),
        Value::Int(value) => out.push(*value as u32),
        Value::Float(value) => out.push((*value as f32).to_bits()),
        Value::Color(value) => out.push(*value),
        Value::Enum(case, _) => out.push(*case),
        Value::Struct(parts) => parts.iter().for_each(|part| words(part, out)),
        Value::List(items) => items.iter().for_each(|item| words(&item, out)),
        _ => panic!("shaders have no such value"),
    }
}

pub fn interpreter(program: &Rc<Program>) -> Runtime {
    Runtime::new(
        program.clone(),
        Box::new(Memory::default()),
        Options::default(),
    )
}

/// Runs a function in the interpreter.
pub fn run(runtime: &mut Runtime, func: FuncId, args: &mut [Value]) -> End {
    match runtime.call(func, args) {
        Ok(value) => {
            let mut all = Vec::new();
            words(&value, &mut all);
            End::Words(all)
        }
        Err(trap) => End::Stop(trap.code().name(), trap.span().unwrap_or_default()),
    }
}

pub fn setting(name: &str, otherwise: usize) -> usize {
    std::env::var(name).map_or(otherwise, |text| text.parse().expect("a number"))
}

/// What is in `cases.mos`, or in the file that `MOSAIC_SOURCE` names, and the names of its functions.
fn source() -> (Program, Vec<String>) {
    let source = std::env::var("MOSAIC_SOURCE").map_or_else(
        |_| include_str!("../cases.mos").to_owned(),
        |path| std::fs::read_to_string(path).expect("a source"),
    );
    let mut program = compile(&source);
    if source.contains("func fade_reference") {
        let [func, reference] = ["fade", "fade_reference"].map(|name| find(&program, name));
        let kernel = program.kernels.push(Kernel {
            func,
            reference,
            impls: Vec::new(),
            card: None,
            verify: Verify::Sampled(1),
            keep: None,
        });
        program.funcs[func].body = FuncBody::Kernel(kernel);
    }
    let names = source
        .lines()
        .filter_map(|line| line.strip_prefix("export func ")?.split('(').next());
    let names = names.map(String::from).collect();
    (program, names)
}

/// Everything there, with random arguments.
pub fn cases() -> (Program, Vec<Case>) {
    let (program, names) = source();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    with_arguments(program, &names, MOST_ROUNDS)
}

/// What the optimizer leaves of a program with these functions, which is what release builds make shaders of. What they give stays the same.
pub fn optimized(program: Program, cases: &mut [Case]) -> Program {
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::release(Optimize::Balanced)
    };
    let program = opt(program, &options);
    for case in cases {
        case.func = find(&program, &case.name);
        case.exact_with_cuda = is_exact_with_cuda(&program, case.func);
    }
    program
}

/// Chooses arguments, as words and as values, for parameters of these types. It is told whether numbers have to be small.
type Choose<'a> = &'a mut dyn FnMut(&[Type], bool) -> Vec<(Vec<u32>, Vec<Value>)>;

/// Functions with random arguments. In a shader, those that have more than `most` rounds have to stop.
pub fn with_arguments(program: Program, names: &[&str], most: u32) -> (Program, Vec<Case>) {
    let count = setting("MOSAIC_CASES", 400);
    let mut rng = Rng::new(setting("MOSAIC_SEED", 1) as u64);
    run_with(program, names, most, &mut |params, small| {
        let one = |_| {
            let mut input = Vec::new();
            let types = params.iter();
            let args = types
                .map(|ty| random(&mut rng, ty, small, &mut input))
                .collect();
            (input, args)
        };
        (0..count).map(one).collect()
    })
}

/// Everything in `cases.mos` with the edges of all types: every pair of them if a function takes one or two words, and otherwise some.
pub fn cases_at_the_edges() -> (Program, Vec<Case>) {
    let (program, names) = source();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let mut rng = Rng::new(setting("MOSAIC_SEED", 1) as u64);
    run_with(program, &names, MOST_ROUNDS, &mut |params, small| {
        let all: Vec<_> = params
            .iter()
            .flat_map(kinds)
            .map(|kind| edges(&kind, small))
            .collect();
        let inputs: Vec<Vec<u32>> = match &all[..] {
            [a] => a.iter().map(|a| vec![*a]).collect(),
            [a, b] => a
                .iter()
                .flat_map(|a| b.iter().map(|b| vec![*a, *b]))
                .collect(),
            _ => (0..4096)
                .map(|_| all.iter().map(|all| rng.pick(all)).collect())
                .collect(),
        };
        let with_values = inputs.into_iter().map(|input| {
            let mut words = input.iter().copied();
            let args = params.iter().map(|ty| value(ty, &mut words)).collect();
            (input, args)
        });
        with_values.collect()
    })
}

/// Runs functions in the interpreter. It has no limit for loops, so functions with `rounds` in their name count for themselves: the first word
/// that they give says how many rounds there were.
fn run_with(program: Program, names: &[&str], most: u32, choose: Choose) -> (Program, Vec<Case>) {
    let only = std::env::var("MOSAIC_ONLY").unwrap_or_default();
    let program = Rc::new(program);
    let mut runtime = interpreter(&program);
    let mut all = Vec::new();
    for name in names.iter().filter(|name| name.contains(&only)) {
        let func = find(&program, name);
        let (small, kind) = match name.strip_prefix("small_") {
            Some(rest) => (true, rest),
            None => (false, *name),
        };
        let module = translate(&program, &[func], Language::Glsl)
            .unwrap_or_else(|problems| panic!("{name}: {problems:#?}"));
        let function = &module.functions[0];
        let mut case = Case {
            name: (*name).into(),
            func,
            alike: match kind.split_once('_') {
                Some(("near", _)) => Alike::Near,
                Some(("color", _)) => Alike::Color,
                _ => Alike::Exactly,
            },
            exact_with_cuda: is_exact_with_cuda(&program, func),
            kinds: function.params.iter().flat_map(kinds).collect(),
            inputs: Vec::new(),
            expected: Vec::new(),
            most,
        };
        for (input, mut args) in choose(&function.params, small) {
            let mut end = run(&mut runtime, func, &mut args);
            if matches!(&end, End::Words(words) if name.contains("rounds") && words[0] > most) {
                end = End::Stop(Stop::TooLong.name(), Span::default());
            }
            case.expected.push(end);
            case.inputs.push(input);
        }
        all.push(case);
    }
    drop(runtime);
    (Rc::try_unwrap(program).expect("nobody else has it"), all)
}

/// Statements of the dialect that run a function: `read` and `write` say how a word gets in and out. The first word is `run.stop`.
pub fn call(
    module: &Module,
    index: usize,
    read: &dyn Fn(usize) -> String,
    write: &dyn Fn(usize, &str) -> String,
) -> String {
    let function = &module.functions[index];
    let mut out = String::from("run.stop = 0u;\nrun.rounds = 0u;\n");
    let mut next = 0;
    let mut args: Vec<_> = function
        .params
        .iter()
        .map(|ty| get(ty, read, &mut next))
        .collect();
    if function.takes_run {
        args.insert(0, "RUN".into());
    }
    out += &format!(
        "{} result = {}({});\n",
        function.result.name(),
        function.name,
        args.join(", ")
    );
    out += &write(0, "run.stop");
    let mut next = 1;
    put(&function.result, "result", write, &mut next, &mut out);
    out
}

fn get(ty: &Type, read: &dyn Fn(usize) -> String, next: &mut usize) -> String {
    if let Type::Struct { name, fields } = ty {
        let parts: Vec<_> = fields.iter().map(|(_, ty)| get(ty, read, next)).collect();
        return format!("make_{name}({})", parts.join(", "));
    }
    let word = read(*next);
    *next += 1;
    match ty {
        Type::Bool => format!("({word} != 0u)"),
        Type::Int(IntTy::U32) | Type::Color | Type::Case => word,
        Type::Int(_) => format!("int({word})"),
        Type::Float => format!("native_as_float({word})"),
        _ => panic!("no arguments of this type"),
    }
}

fn put(
    ty: &Type,
    value: &str,
    write: &dyn Fn(usize, &str) -> String,
    next: &mut usize,
    out: &mut String,
) {
    let mut word = |text: &str| {
        *out += &write(*next, text);
        *next += 1;
    };
    match ty {
        Type::Void | Type::Layer | Type::Picture | Type::Buffer { .. } => {}
        Type::Bool => {
            *out += &format!("uint w{next} = 0u;\nif ({value}) {{ w{next} = 1u; }}\n");
            *out += &write(*next, &format!("w{next}"));
            *next += 1;
        }
        Type::Int(IntTy::U32) | Type::Color | Type::Case => word(value),
        Type::Int(_) => word(&format!("uint({value})")),
        Type::Float => word(&format!("native_as_uint({value})")),
        Type::Struct { fields, .. } => {
            for (name, ty) in fields {
                put(ty, &format!("{value}.{name}"), write, next, out);
            }
        }
        Type::List { item, count, .. } => {
            for i in 0..*count {
                put(item, &format!("{value}.at[{i}]"), write, next, out);
            }
        }
    }
}

/// How far floating-point results were off, in units in the last place, by function.
pub struct Judge {
    pub language: &'static str,
    /// Whether `+ - *` have to be exact and give NaN where they should. GLSL, WGSL and HLSL allow the compiler to compute `a * b + c` at once, to
    /// divide by multiplying, and to assume that arithmetic never gives NaN.
    pub strict: bool,
    /// Whether the other functions have to be nearly exact, which Vulkan and Direct3D don't promise either.
    pub near: bool,
    /// Whether quotients, roots and numbers near zero have to be exact, too, which few graphics cards promise.
    pub exact: bool,
    /// Whether numbers near zero may count as zero, in arithmetic and in comparisons.
    pub flushes: bool,
    /// Whether zeros keep their sign.
    pub signs: bool,
    pub problems: Vec<String>,
    pub runs: usize,
    pub stops: usize,
    /// Runs whose arguments the language promises nothing for.
    pub unpromised: usize,
    pub worst: Vec<(String, f64)>,
}

impl Judge {
    pub fn new(language: &'static str, strict: bool) -> Self {
        Self {
            language,
            strict,
            near: strict,
            exact: false,
            flushes: false,
            signs: true,
            problems: Vec::new(),
            runs: 0,
            stops: 0,
            unpromised: 0,
            worst: Vec::new(),
        }
    }

    /// For what has to follow the standard for numbers with a point everywhere.
    pub fn exact(language: &'static str) -> Self {
        Self {
            exact: true,
            ..Self::new(language, true)
        }
    }

    /// Compares the words that all runs of a function gave, one after the other.
    pub fn compare(&mut self, case: &Case, module: &Module, index: usize, words: &[u32]) {
        let result = &module.functions[index].result;
        let kinds = kinds(result);
        let row = 1 + kinds.len();
        assert_eq!(words.len(), row * case.inputs.len());
        let (mut wrong, mut worst, mut example) = (0, 0f64, String::new());
        for ((words, expected), input) in words.chunks(row).zip(&case.expected).zip(&case.inputs) {
            self.runs += 1;
            let parts = size_of_parts(case, input);
            let right = match (expected, module.stop(words[0])) {
                (End::Stop(..), stopped) => {
                    self.stops += 1;
                    expected.stops_like(stopped.as_ref())
                }
                (End::Words(_), Some(_)) => false,
                (End::Words(_), None) if self.is_unpromised(case, input, &kinds) => {
                    self.unpromised += 1;
                    true
                }
                (End::Words(expected), None) => {
                    expected.len() == kinds.len()
                        && expected.iter().zip(&words[1..]).zip(&kinds).all(
                            |((expected, found), kind)| {
                                let off = self.off(*expected, *found, kind, case, parts);
                                worst = worst.max(off);
                                off == 0.0 || off <= self.limit(*expected, kind, case)
                            },
                        )
                }
            };
            if !right {
                wrong += 1;
                if example.is_empty() {
                    let shown = |words: &[u32]| {
                        let all = words
                            .iter()
                            .map(|w| format!("{w:#x}/{}/{:?}", *w as i32, f32::from_bits(*w)));
                        all.collect::<Vec<_>>().join(", ")
                    };
                    let expected = match expected {
                        End::Words(words) => shown(words),
                        stop => format!("{stop:?}"),
                    };
                    example = format!(
                        "({}) gives {:?} [{}] and not {expected}",
                        shown(input),
                        module.stop(words[0]),
                        shown(&words[1..])
                    );
                }
            }
        }
        if worst > 0.0 {
            self.worst.push((case.name.clone(), worst));
        }
        if wrong > 0 {
            self.problems.push(format!(
                "{}: {wrong} of {} wrong, {example}",
                case.name,
                case.inputs.len()
            ));
        }
    }

    /// Compares only results: the words of some runs, none of which stops.
    pub fn compare_words(&mut self, case: &Case, runs: &[usize], result: &Type, words: &[u32]) {
        let kinds = kinds(result);
        assert_eq!(words.len(), kinds.len() * runs.len(), "{}", case.name);
        let mut worst = 0f64;
        for (words, run) in words.chunks(kinds.len()).zip(runs) {
            self.runs += 1;
            let End::Words(expected) = &case.expected[*run] else {
                panic!("it stops");
            };
            if self.is_unpromised(case, &case.inputs[*run], &kinds) {
                self.unpromised += 1;
                continue;
            }
            let size = size_of_parts(case, &case.inputs[*run]);
            let parts = expected.iter().zip(words).zip(&kinds);
            for ((expected, found), kind) in parts {
                let off = self.off(*expected, *found, kind, case, size);
                worst = worst.max(off);
                if off != 0.0 && off > self.limit(*expected, kind, case) {
                    self.problems.push(format!(
                        "{}: {:x?} gives {found:#x} and not {expected:#x}",
                        case.name, case.inputs[*run]
                    ));
                    return;
                }
            }
        }
        if worst > 0.0 {
            self.worst.push((case.name.clone(), worst));
        }
    }

    /// How alike the results of a function have to be.
    fn alike(&self, case: &Case) -> Alike {
        let is_exact = match case.name.as_str() {
            "near_div_f32" | "near_sqrt" | "near_exact_logarithms" => true,
            _ => case.exact_with_cuda && self.language.starts_with("CUDA"),
        };
        if self.exact && is_exact {
            return Alike::Exactly;
        }
        case.alike
    }

    /// How far off a value may be: in units in the last place, or in this part of 1 if the value is small.
    fn limit(&self, expected: u32, kind: &Type, case: &Case) -> f64 {
        match (kind, self.alike(case)) {
            // An exponent with 32 bits is off by half a unit, which counts up to 88 times: that is the logarithm of the largest number.
            (Type::Float, Alike::Near) if self.near && case.name == "near_gamma_f32" => 50.0,
            (Type::Float, Alike::Near) if self.near => 6.0,
            (Type::Float, Alike::Near) => match case.name.as_str() {
                // WGSL only promises 2^-11, and the tangent is their quotient. `exp` may be off by 3 + 2 * |x|.
                "small_near_sin" | "small_near_cos" | "small_near_sin_f32" => 4096.0,
                "small_near_tan" => {
                    let tan = f64::from(f32::from_bits(expected)).abs();
                    4096.0 * (1.0 + tan * tan) / tan.max(1.0)
                }
                "near_exp" | "near_exp_f32" => 256.0,
                "near_pow" | "near_pow_f32" | "near_gamma_f32" => 1024.0,
                _ => 16.0,
            },
            (Type::Float, _) if !self.strict && case.name.contains("not_contracted") => {
                f64::INFINITY
            }
            (Type::Color, Alike::Color) => 1.0,
            _ => 0.0,
        }
    }

    /// How far off a value is. If it may be off at all, that is in units of a number of this size, or of its own if it is larger.
    fn off(&self, expected: u32, found: u32, kind: &Type, case: &Case, size: f64) -> f64 {
        if expected == found {
            return 0.0;
        }
        let alike = self.alike(case);
        match kind {
            Type::Color => (0..4)
                .map(|i| (expected >> (8 * i) & 255).abs_diff(found >> (8 * i) & 255))
                .max()
                .unwrap_or(0)
                .into(),
            Type::Float => {
                let (a, b) = (f32::from_bits(expected), f32::from_bits(found));
                if a.is_nan() && (b.is_nan() || !self.strict && !only_chooses(&case.name)) {
                    return 0.0;
                }
                // It was too small before it was rounded.
                if self.flushes && a.abs() == f32::MIN_POSITIVE && b == 0.0 {
                    return 0.0;
                }
                // Too small for what every graphics card can tell from zero.
                if !self.exact
                    && a.abs() < f32::MIN_POSITIVE
                    && b.abs() < f32::MIN_POSITIVE
                    && (a.is_subnormal() || a == b)
                {
                    return if a == b
                        && a.is_sign_negative() != b.is_sign_negative()
                        && alike == Alike::Exactly
                        && self.strict
                        && self.signs
                    {
                        f64::INFINITY
                    } else {
                        0.0
                    };
                }
                if a.is_nan() || b.is_nan() || a.is_infinite() || b.is_infinite() {
                    return f64::INFINITY;
                }
                // Zeros with different signs.
                if a == b && alike == Alike::Exactly {
                    return f64::INFINITY;
                }
                let least = if alike == Alike::Near {
                    size
                } else {
                    f32::MIN_POSITIVE.into()
                };
                let unit = f64::from(a).abs().max(least) * f64::from(f32::EPSILON);
                (f64::from(a) - f64::from(b)).abs() / unit
            }
            _ => f64::INFINITY,
        }
    }

    /// Whether the language leaves open what a function gives for these arguments.
    fn is_unpromised(&self, case: &Case, input: &[u32], results: &[Type]) -> bool {
        let has = |what: &dyn Fn(f32) -> bool| {
            let floats = input.iter().zip(&case.kinds);
            let mut floats = floats.filter(|(_, kind)| **kind == Type::Float);
            floats.any(|(word, _)| what(f32::from_bits(*word)))
        };
        // 1 divided by such a number is too small to be told from 0, and 0 may have no sign.
        let near = case.alike == Alike::Near
            && has(&|x| x.abs() >= 2f32.powi(126) || x.to_bits() == (-0f32).to_bits());
        // It may be as far off as `exp2(y * log2(x))`. The logarithm of a number around 1 may be off by 2^-21, whatever it is, and `y` multiplies that.
        let is_steep = matches!(case.name.as_str(), "near_pow" | "near_pow_f32")
            && (0.5..=2.0).contains(&f32::from_bits(input[0]).abs())
            && f32::from_bits(input[1]).abs() > 256.0;
        // Infinity becomes NaN on the way to these colors, and then anything.
        let mixes = results.contains(&Type::Color) && has(&|x| !x.is_finite());
        let is_tiny = self.flushes && has(&f32::is_subnormal);
        (near || is_steep) && !self.near || mixes && !self.strict || is_tiny
    }

    pub fn finish(mut self) {
        self.worst.sort_by(|a, b| b.1.total_cmp(&a.1));
        println!(
            "{}: {} runs, {} of them stop, {} with arguments that nothing is promised for; the furthest off: {:.1?}",
            self.language,
            self.runs,
            self.stops,
            self.unpromised,
            &self.worst[..self.worst.len().min(12)]
        );
        assert!(
            self.problems.is_empty(),
            "{}: {} functions are wrong\n{}",
            self.language,
            self.problems.len(),
            self.problems.join("\n")
        );
    }
}

/// The size of the numbers that a function adds, or 1. `float` has 64 bits in the interpreter and 32 on graphics cards, so where two of them nearly
/// cancel, what is left is off by units of theirs, although each step is the nearest number.
fn size_of_parts(case: &Case, input: &[u32]) -> f64 {
    let all = input.iter().map(|word| f32::from_bits(*word).abs().into());
    match case.name.as_str() {
        "small_near_vectors" | "small_near_mixed" => all.fold(1.0, f64::max),
        // `a * b + c`
        "small_near_fused" => {
            let all: Vec<f64> = all.collect();
            (all[0] * all[1]).max(all[2]).max(1.0)
        }
        _ => 1.0,
    }
}

/// Whether a function computes nothing with numbers that have a point, or only what every language does exactly.
fn only_chooses(name: &str) -> bool {
    name.starts_with("chosen_") || name.starts_with("small_random")
}

/// The types of the words of a value.
pub fn kinds(ty: &Type) -> Vec<Type> {
    match ty {
        Type::Void => Vec::new(),
        Type::Struct { fields, .. } => fields.iter().flat_map(|(_, ty)| kinds(ty)).collect(),
        Type::List { item, count, .. } => (0..*count).flat_map(|_| kinds(item)).collect(),
        other => vec![other.clone()],
    }
}
