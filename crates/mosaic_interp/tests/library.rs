//! The standard library itself, compiled by the checker: the tests in `tests/library`, and `math.mos` against
//! [`mosaic_ir::math`].

use std::rc::Rc;

use mosaic_base::FileId;
use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Trap, Value};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::{FuncId, Program, math};

/// Compiles a project, which must have no mistakes.
fn compile(project: &Project, options: &MonoOptions) -> Program {
    let checked = mosaic_check::check(project);
    if let Some(found) = checked.diagnostics.iter().find(|_| !checked.is_ok()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    mono_with(checked.program, options).expect("a program that ends")
}

/// Runs a program as it is, and optimized.
fn runtimes(program: &Program) -> impl Iterator<Item = (OptLevel, Runtime)> {
    [OptLevel::None, OptLevel::Release]
        .into_iter()
        .map(|level| {
            let options = OptOptions {
                level,
                keep_unused: true,
                ..Default::default()
            };
            let program = Rc::new(opt(program.clone(), &options));
            let options = Options {
                step_limit: Some(500_000_000),
                ..Default::default()
            };
            let platform = Box::new(Memory::default());
            (level, Runtime::new(program, platform, options))
        })
}

fn show(project: &Project, trap: &Trap) -> String {
    let at = trap.span().map(|span| project.sources().locate(span));
    format!("{}: {trap}", at.unwrap_or_default())
}

/// Runs the tests of a file, and compares what they print with what it should be.
#[track_caller]
fn check(path: &str, source: &str, printed: &str) {
    check_in(&Project::single(path, source), path, source, printed);
}

/// The same for a file of a project.
#[track_caller]
fn check_in(project: &Project, path: &str, source: &str, printed: &str) {
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = compile(project, &options);
    let file = project.find(path);
    let tests = program.tests.iter().enumerate();
    let tests: Vec<usize> = tests
        .filter(|(_, test)| Some(test.span.file) == file)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(tests.len(), source.matches("\ntest \"").count());
    for (level, mut runtime) in runtimes(&program) {
        for i in &tests {
            let result = runtime.run_test(*i);
            let name = &program.tests[*i].name;
            assert!(
                result.is_ok(),
                "{name:?}, {level:?}: {}",
                show(project, &result.unwrap_err())
            );
        }
        assert_eq!(all_printed(&mut runtime), printed, "{level:?}");
    }
}

/// The same for a file whose tests only call functions, which are made of the tests.
#[track_caller]
fn check_functions(path: &str, source: &str, printed: &str) {
    let mut count = 0;
    let mut changed = String::new();
    for line in source.lines() {
        if line.starts_with("test \"") {
            changed += &format!("func test_{count}() {{");
            count += 1;
        } else if let Some(what) = line.trim_start().strip_prefix("expect ") {
            changed += &format!("if !({what}) {{ panic(\"not as expected\") }}");
        } else {
            changed += line;
        }
        changed.push('\n');
    }
    assert!(count > 0);
    let project = Project::single(path, changed);
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = compile(&project, &options);
    let file = project.find(path).expect("it was added");
    for (level, mut runtime) in runtimes(&program) {
        for i in 0..count {
            let func = find(&program, file, &format!("test_{i}"));
            if let Err(trap) = runtime.call(func, &mut []) {
                panic!("{level:?}: {}", show(&project, &trap));
            }
        }
        assert_eq!(all_printed(&mut runtime), printed, "{level:?}");
    }
}

/// A function of a file by its name.
fn find(program: &Program, file: FileId, name: &str) -> FuncId {
    let mut funcs = program.funcs.iter_enumerated();
    let is_it = |func: &mosaic_ir::Func| {
        func.span.file == file && func.name.as_str().rsplit('.').next() == Some(name)
    };
    let found = funcs.find(|(_, func)| is_it(func));
    found.unwrap_or_else(|| panic!("there is no {name}")).0
}

fn all_printed(runtime: &mut Runtime) -> String {
    let platform: &mut dyn std::any::Any = runtime.platform();
    let memory: &mut Memory = platform.downcast_mut().expect("the one that was given");
    memory.printed.join("\n")
}

const TEXT: &str = "3 0.30000000000000004 1e+21 1e-7 0 Infinity\n12px 1500ms 90deg true c";

#[test]
fn text() {
    check_functions("text.mos", include_str!("library/text.mos"), TEXT);
}

#[test]
fn numbers() {
    check_functions("numbers.mos", include_str!("library/numbers.mos"), "");
}

#[test]
fn locale() {
    check_functions("locale.mos", include_str!("library/locale.mos"), "");
}

#[test]
#[ignore = "the checker can't compile tests and components yet"]
fn locale_in_views() {
    check(
        "locale_views.mos",
        include_str!("library/locale_views.mos"),
        "",
    );
}

#[test]
fn collections() {
    check_functions(
        "collections.mos",
        include_str!("library/collections.mos"),
        "",
    );
}

#[test]
fn positions() {
    check_functions("positions.mos", include_str!("library/positions.mos"), "");
}

#[test]
fn angles() {
    check_functions("angles.mos", include_str!("library/angles.mos"), "");
}

#[test]
fn vectors() {
    check_functions("vectors.mos", include_str!("library/vectors.mos"), "");
}

#[test]
fn types_that_follow() {
    check_functions("follow.mos", include_str!("library/follow.mos"), "");
}

#[test]
fn optional() {
    check_functions("optional.mos", include_str!("library/optional.mos"), "");
}

#[test]
fn regex() {
    check_functions("regex.mos", include_str!("library/regex.mos"), "");
}

const JSON: &str = r#"{"name":"a \"b\"\n","shapes":["dot",{"circle":{"radius":1.5}},{"pair":{"0":2,"1":"é"}}],"tags":{"x":1},"size":2}
shapes.0.circle.radius: expected a number but found a text"#;

#[test]
fn json() {
    check_functions("json.mos", include_str!("library/json.mos"), JSON);
}

const SERVICES: &str = "noted\nnothing\nvalue\nnothing\ncopied\n1500ms\nat /next";

#[test]
fn services() {
    check(
        "services.mos",
        include_str!("library/services.mos"),
        SERVICES,
    );
}

const ANSWERS: &str = "files\nhttp\nnot found\none\n3 bytes\ngone\n200 hello";

#[test]
fn answers() {
    check("answers.mos", include_str!("library/answers.mos"), ANSWERS);
}

const VIEWS: &str = "A form, heading level 1\nName, text field, Ada!\nSure, checkbox, checked\nSave, button\nclicks: 0\npainted";

#[test]
fn optional_views() {
    let source = include_str!("library/optional_views.mos");
    check("optional_views.mos", source, "text\nline\ntext\nline");
}

#[test]
fn open_services() {
    let source = include_str!("library/open_services.mos");
    check("open_services.mos", source, "");
}

#[test]
fn private_members() {
    let declared = include_str!("library/private.mos");
    let user = include_str!("library/private_user.mos");
    let mut project = Project::new();
    let package = project.add_package("example", "");
    project.add_file(package, "private_members.mos", declared);
    project.add_file(package, "private_user.mos", user);
    check_in(&project, "private_members.mos", declared, "");
    check_in(&project, "private_user.mos", user, "");
}

#[test]
fn views() {
    check("views.mos", include_str!("library/views.mos"), VIEWS);
}

#[test]
fn simd() {
    check("simd.mos", include_str!("library/simd.mos"), "");
}

/// A function of a real number, as `math.mos` and as the compiler has it.
type One = (&'static str, &'static str, fn(f64) -> f64);
type Two = (&'static str, &'static str, fn(f64, f64) -> f64);

const ONE: [One; 13] = [
    ("sin", "x.sin()", math::sin),
    ("cos", "x.cos()", math::cos),
    ("tan", "x.tan()", math::tan),
    ("asin", "x.asin() / 1deg", math::asin),
    ("acos", "x.acos() / 1deg", math::acos),
    ("atan", "x.atan() / 1deg", math::atan),
    ("exp", "x.exp()", math::exp),
    ("ln", "x.ln()", math::ln),
    ("log2", "x.log2()", math::log2),
    ("log10", "x.log10()", math::log10),
    ("cbrt", "x.cbrt()", math::cbrt),
    ("sin_degrees", "(x * 1deg).sin()", math::sin_degrees),
    ("cos_degrees", "(x * 1deg).cos()", math::cos_degrees),
];

const TWO: [Two; 3] = [
    ("atan2", "x.atan2(y) / 1deg", math::atan2),
    ("pow", "x.pow(y)", math::pow),
    ("hypot", "x.hypot(y)", math::hypot),
];

/// Numbers at which something changes in the functions.
const SPECIAL: [f64; 40] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    -0.5,
    2.0,
    3.0,
    -8.0,
    10.0,
    27.0,
    1000.0,
    1024.0,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    f64::MIN_POSITIVE,
    5e-324,
    f64::MAX,
    f64::MIN,
    0.4375,
    0.6875,
    1.1875,
    2.4375,
    std::f64::consts::FRAC_PI_4,
    std::f64::consts::FRAC_PI_2,
    std::f64::consts::PI,
    709.782_712_893_384,
    -745.133_219_101_941_1,
    710.0,
    -746.0,
    9_007_199_254_740_992.0,
    1e150,
    1e-140,
    1e15,
    30.0,
    45.0,
    90.0,
    270.0,
    360.0,
];

/// How many numbers are tried for each function. More with `MATH_INPUTS=1000000`.
fn inputs() -> Vec<f64> {
    let count = std::env::var("MATH_INPUTS").map_or(3000, |count| count.parse().unwrap());
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let random = (0..count).map(|i| {
        let unit = (next() >> 11) as f64 / (1_u64 << 53) as f64;
        match i % 6 {
            0 => f64::from_bits(next()),
            1 => unit * 2.0 - 1.0,
            2 => (unit * 2.0 - 1.0) * 1000.0,
            3 => (next() % 2001) as f64 / 8.0 - 125.0,
            4 => (unit - 0.5) * 2_f64.powi((next() % 90) as i32 - 40),
            _ => (unit - 0.5) * 1e15,
        }
    });
    SPECIAL.into_iter().chain(random).collect()
}

#[test]
fn math_has_the_same_bits_as_the_compiler() {
    let mut source = String::new();
    for (name, body, _) in ONE {
        source += &format!("func {name}(x: float) -> float = {body}\n");
    }
    for (name, body, _) in TWO {
        source += &format!("func {name}(x: float, y: float) -> float = {body}\n");
    }
    let project = Project::single("functions.mos", source);
    let file = project.find("functions.mos").expect("it was added");
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = compile(&project, &options);
    let inputs = inputs();
    let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
    for (level, mut runtime) in runtimes(&program) {
        let find = |name: &str| find(&program, file, name);
        let mut call = |func: FuncId, args: &[f64]| -> f64 {
            let mut args: Vec<Value> = args.iter().map(|x| Value::Float(*x)).collect();
            runtime.call(func, &mut args).unwrap().as_float()
        };
        for (name, _, of_compiler) in ONE {
            let func = find(name);
            for x in &inputs {
                let (a, b) = (call(func, &[*x]), of_compiler(*x));
                assert!(
                    same(a, b),
                    "{level:?}: {name}({x:e}) is {a:e}, and {b:e} in the compiler"
                );
            }
        }
        let pairs = SPECIAL
            .iter()
            .flat_map(|x| SPECIAL.iter().map(move |y| (*x, *y)));
        let pairs: Vec<(f64, f64)> = pairs
            .chain(inputs.windows(2).map(|w| (w[0], w[1])))
            .collect();
        for (name, _, of_compiler) in TWO {
            let func = find(name);
            for (x, y) in &pairs {
                let (a, b) = (call(func, &[*x, *y]), of_compiler(*x, *y));
                assert!(
                    same(a, b),
                    "{level:?}: {name}({x:e}, {y:e}) is {a:e}, and {b:e} in the compiler"
                );
            }
        }
    }
}
