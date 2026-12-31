//! Kernels in Mosaic, compiled by the checker.
//!
//! Many cases have a version `other` with a mistake next to the right one, and the language has no such name. So each `reference` and `impl` of
//! them is turned into a function of its own here. `kernels_of_the_checker_are_proved` takes kernels as they are.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use mosaic_base::{FileId, Span, Symbol};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions};
use mosaic_ir::{
    Code, Const, Expr, ExprKind, Func, FuncBody, FuncId, Global, Kernel, KernelId, Program, Ty,
    Verify,
};
use mosaic_prove::check::{Checker, Options};
use mosaic_prove::kernel::{Fit, How, KernelAnswer, Outcome, Ran};
use mosaic_prove::prove::Prover;
use mosaic_syntax::ast::{self, ItemKind};

const EXAMPLES: &str = include_str!("../../../examples/kernels.mos");
const CASES: &str = include_str!("cases/kernels.mos");
const LANES: &str = include_str!("cases/lanes.mos");

/// Names of versions whose code doesn't work on lanes.
const PLAIN: [&str; 3] = ["portable", "gpu", "other"];

/// A project in which functions can use lanes, as the versions of a kernel do.
fn project(code: &str) -> Project {
    let mut project = Project::single("kernels.mos", code);
    let is_lanes = |file: &FileId| project.sources().file(*file).path == "std/core/simd.mos";
    let lanes = project
        .files()
        .find(is_lanes)
        .expect("the library has lanes");
    let text = project
        .sources()
        .file(lanes)
        .text
        .replace("\nextend", "\nexport extend");
    project.set_file(lanes, text);
    project
}

/// A program with the kernels of a source.
fn compile(source: &str) -> Program {
    compiled(source).0
}

fn compiled(source: &str) -> (Program, Project) {
    let parsed = mosaic_syntax::parse(FileId(0), source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let text = |span: Span| &source[span.start as usize..span.end as usize];
    let mut bases = HashMap::new();
    for item in &parsed.module.items {
        if let Some((name, base)) = text(item.span)
            .strip_prefix("type ")
            .and_then(|rest| rest.split(" where ").next()?.split_once(" = "))
        {
            bases.insert(name, base);
        }
    }
    let mut code = String::new();
    let mut kernels = Vec::new();
    for item in &parsed.module.items {
        match &item.kind {
            ItemKind::Kernel(kernel) => {
                functions(kernel, &text, &bases, &mut code);
                let verify = kernel.verify.as_ref().map(|verify| text(verify.span));
                let verify = match verify {
                    Some("exhaustive") => Verify::Exhaustive,
                    Some("solver") => Verify::Solver,
                    Some(sampled) => {
                        let count = sampled.trim_start_matches("sampled(");
                        let count = count.trim_end_matches(')').parse();
                        Verify::Sampled(count.expect("a number"))
                    }
                    None => panic!("a kernel says how to verify it"),
                };
                let versions = kernel.impls.iter().map(|(name, _)| name.name);
                kernels.push((kernel.name.name, versions.collect::<Vec<_>>(), verify));
            }
            // They call the kernels.
            ItemKind::Test(_) => {}
            _ => writeln!(code, "{}\n", text(item.span)).expect("strings don't fail"),
        }
    }
    code += &mosaic_check::imports_for(&code);
    let project = project(&code);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let mut program = mono_with(checked.program, &options).expect("a program that ends");
    for (name, versions, verify) in kernels {
        let find = |version: &str| -> FuncId {
            let name = format!("{name}__{version}");
            let mut funcs = program.funcs.iter_enumerated();
            let found = funcs.find(|(_, func)| func.name.as_str() == name);
            found.unwrap_or_else(|| panic!("no `{name}`")).0
        };
        let reference = find("reference");
        let impls: Vec<(Symbol, FuncId)> =
            versions.iter().map(|v| (*v, find(v.as_str()))).collect();
        program.kernels.push(Kernel {
            func: reference,
            reference,
            impls,
            card: None,
            verify,
            keep: None,
        });
    }
    (program, project)
}

fn functions<'a>(
    kernel: &ast::Kernel,
    text: &impl Fn(Span) -> &'a str,
    bases: &HashMap<&str, &str>,
    code: &mut String,
) {
    let mut function = |version: &str, body: &ast::FuncBody| {
        let is_plain = version == "reference" || PLAIN.contains(&version);
        let ty = |ty: &str| match is_plain {
            true => ty.to_string(),
            false => format!("Lanes<{}>", bases.get(ty).copied().unwrap_or(ty)),
        };
        let params: Vec<String> = kernel
            .params
            .iter()
            .map(|p| {
                let of = text(p.ty.as_ref().expect("a type").span);
                format!("{}: {}", p.name.name, ty(of))
            })
            .collect();
        let body = match body {
            ast::FuncBody::Expr(value) => format!("= {}", text(value.span)),
            ast::FuncBody::Block(block) => text(block.span).to_string(),
        };
        let ret = ty(text(kernel.ret.span));
        let (name, params) = (kernel.name.name, params.join(", "));
        writeln!(code, "func {name}__{version}({params}) -> {ret} {body}\n")
            .expect("strings don't fail");
    };
    function("reference", kernel.reference.as_ref().expect("a reference"));
    for (version, body) in &kernel.impls {
        function(version.name.as_str(), body);
    }
}

/// Every answer about a program, with its name and how long it took.
fn answers(program: &Program) -> Vec<(String, KernelAnswer, Duration)> {
    let prover = Prover::new(program);
    let mut all = Vec::new();
    for id in 0..program.kernels.len() {
        let id = KernelId(id as u32);
        let kernel = &program.kernels[id];
        let name = program.funcs[kernel.reference].name.as_str();
        let name = name.trim_end_matches("__reference").to_string();
        let start = Instant::now();
        let answers = prover.kernel(id);
        let time = start.elapsed() / answers.len().max(1) as u32;
        for answer in answers {
            println!(
                "{time:>9.1?}  {name} {}: {}",
                answer.version, answer.outcome
            );
            all.push((name.clone(), answer, time));
        }
    }
    all
}

/// What stands in the comment behind an `impl`.
fn shown(outcome: &Outcome) -> String {
    let ran = |ran: &Ran| match ran {
        Ran::Gives(value) => value.clone(),
        Ran::Stops { .. } => "stops".into(),
    };
    match outcome {
        Outcome::Refuted(difference) => {
            let inputs = difference.inputs.iter();
            let inputs: Vec<String> = inputs.map(|(name, v)| format!("{name} = {v}")).collect();
            let (expected, found) = (ran(&difference.expected), ran(&difference.found));
            format!("refuted {}: {expected}, {found}", inputs.join(", "))
        }
        outcome => outcome.name().into(),
    }
}

#[test]
fn kernels_get_the_expected_answers() {
    get_the_expected_answers(CASES);
}

/// The functions of `Lanes` do in every lane what the specification says.
#[test]
fn lanes_get_the_expected_answers() {
    get_the_expected_answers(LANES);
    let project = project("");
    let is_lanes = |file: &FileId| project.sources().file(*file).path == "std/core/simd.mos";
    let lanes = project
        .files()
        .find(is_lanes)
        .expect("the library has lanes");
    let functions = project.sources().file(lanes).text.lines();
    let functions =
        functions.filter_map(|line| line.split_once("func ")?.1.split(['(', '<']).next());
    for function in functions {
        assert!(
            LANES.contains(&format!(".{function}(")),
            "no kernel uses `{function}`"
        );
    }
}

/// The ones with one number of 32 bits, for all of them.
#[test]
#[ignore = "takes minutes with optimizations"]
fn lanes_are_right_for_all_inputs() {
    let mut program = compile(LANES);
    let names: Vec<_> = (program.kernels.iter())
        .map(|kernel| program.funcs[kernel.reference].name)
        .collect();
    let mut asked = 0;
    for (kernel, name) in program.kernels.iter_mut().zip(names) {
        if ["nearest__reference", "positive__reference"].contains(&name.as_str()) {
            kernel.verify = Verify::Exhaustive;
            asked += 1;
        }
    }
    let all = answers(&program);
    let is_proved = |(name, answer, _): &&(String, KernelAnswer, Duration)| {
        ["nearest", "positive"].contains(&name.as_str())
            && matches!(answer.outcome, Outcome::Proved { .. })
    };
    assert_eq!(all.iter().filter(is_proved).count(), asked);
}

fn get_the_expected_answers(source: &str) {
    let mut expected = HashMap::new();
    let (mut kernel, mut version) = ("", "");
    for line in source.lines() {
        if let Some(rest) = line.strip_prefix("kernel ") {
            kernel = rest.split('(').next().expect("a name");
        }
        if let Some(rest) = line.strip_prefix("  impl ") {
            version = rest.split(' ').next().expect("a name");
        }
        if let Some((_, answer)) = line.split_once("  // ") {
            expected.insert((kernel.to_string(), version.to_string()), answer);
        }
    }
    let program = compile(source);
    let mut wrong = Vec::new();
    for (name, answer, _) in answers(&program) {
        let wanted = expected.remove(&(name.clone(), answer.version.to_string()));
        let found = shown(&answer.outcome);
        if wanted != Some(&found) {
            let of = format!("{name} {}", answer.version);
            wrong.push(format!(
                "{of}\n  expected {wanted:?}\n  found    {found}\n  {}",
                answer.outcome
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(expected.is_empty(), "{expected:?}");
}

/// Shows the answers for the file in `MOSAIC_PROVE_FILE`.
#[test]
#[ignore = "for looking at a file"]
fn answers_for_a_file() {
    let path = std::env::var("MOSAIC_PROVE_FILE").expect("the path of a file");
    answers(&compile(&std::fs::read_to_string(path).expect("a file")));
}

#[test]
fn kernels_of_the_examples_are_proved() {
    let program = compile(EXAMPLES);
    let all = answers(&program);
    assert_eq!(all.len(), 3);
    for (name, answer, _) in all {
        let Outcome::Proved { inputs, how } = &answer.outcome else {
            panic!("{name} {}: {}", answer.version, answer.outcome);
        };
        let count = if name == "fade" {
            256 * 256 * 257
        } else {
            65536
        };
        assert_eq!(*inputs, Some(count), "{name}");
        assert!(
            matches!(how, How::Tried { .. } | How::Form),
            "{name}: {how:?}"
        );
    }
}

/// What `mosaic check` says.
#[test]
fn errors_about_kernels() {
    let (program, project) = compiled(CASES);
    let prover = Prover::new(&program);
    let checker = Checker::new(&prover, project.sources(), Options::default());
    let found = checker.program();
    let ids = program.kernels.indices();
    let codes = ids.flat_map(|id| prover.kernel(id));
    let codes: Vec<_> = codes.filter_map(|answer| answer.outcome.code()).collect();
    assert!(codes.len() > 10, "{codes:?}");
    assert_eq!(found.iter().map(|d| d.code).collect::<Vec<_>>(), codes);
    let messages: Vec<String> = found
        .iter()
        .map(|d| {
            [vec![d.message.clone()], d.notes.clone()]
                .concat()
                .join("; ")
        })
        .collect();
    for message in [
        "`portable` gives 0 when `a` is 0 and `b` is 128 and `t` is 1, where the reference gives 1",
        "`other` gives 0 when `a` is 0 and `b` is 0, where the reference stops with a division by zero",
        "18446744073709551616 inputs are too many to try them all",
        "nothing shows that `portable` gives the same as the reference; the result of arithmetic with floats isn't known exactly",
    ] {
        assert!(
            messages.iter().any(|m| m == message),
            "{message}\n{messages:#?}"
        );
    }
}

/// The kernels as the checker makes them.
#[test]
fn kernels_of_the_checker_are_proved() {
    let checked = mosaic_check::check(&Project::single("kernels.mos", EXAMPLES));
    assert!(checked.is_ok(), "{:?}", checked.diagnostics);
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let prover = Prover::new(&program);
    let answers = program.kernels.indices().flat_map(|id| prover.kernel(id));
    let mut versions = Vec::new();
    for answer in answers {
        assert!(
            matches!(answer.outcome, Outcome::Proved { .. }),
            "{}: {}",
            answer.version,
            answer.outcome
        );
        versions.push(answer.version.to_string());
    }
    versions.sort();
    assert_eq!(versions, ["portable", "simd", "simd"]);
}

/// Functions with a value that the checker can't place in its type, and what is found out about it.
const OBLIGATIONS: &str = "
type Percent = int where self >= 0 && self <= 100
type Name = string where self.count > 0
type Even = int where self.modulo(2) == 0

func share(part: Percent, of: Percent) -> Percent = part * of / 100  // proved
func square(x: Percent) -> Percent = x * x  // refuted x = 11: 121
func double(x: int8) -> Even = int(x) * 2  // proved
func masked(x: int) -> Percent = x & 63  // proved
func masked_more(x: int) -> Percent = x & 127  // refuted x = 101: 101
func greeting(name: string) -> Name = name + \"!\"  // proved
func same(name: string) -> Name = name  // refuted name = \"\": \"\"
func summed(items: List<int8>) -> Percent {
  var sum = 0
  for item in items {
    if item > 0 {
      sum += int(item)
    }
  }
  return sum  // refuted items = [101]: 101
}
func early(x: uint8, y: uint8) -> Percent {
  if x > 10 || y > 10 {
    return 0
  }
  return int(x) * int(y)  // proved
}
func first(x: int?) -> Percent? {
  let known = x?
  let percent: Percent = known.modulo(100)  // proved
  return percent
}
";

#[test]
fn obligations_of_the_checker_are_decided() {
    let project = Project::single("obligations.mos", OBLIGATIONS);
    let checked = mosaic_check::check(&project);
    let obligations = checked.obligations();
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let prover = Prover::new(&program);
    let mut found = Vec::new();
    for obligation in &obligations {
        let start = Instant::now();
        let fit = prover.fits(obligation.span);
        let line = OBLIGATIONS[..obligation.span.start as usize]
            .lines()
            .count();
        println!("{:>9.1?}  line {line}: {fit}", start.elapsed());
        let shown = match &fit {
            Fit::Always => "proved".into(),
            Fit::Not { inputs, value } => {
                let inputs: Vec<String> =
                    inputs.iter().map(|(n, v)| format!("{n} = {v}")).collect();
                format!("refuted {}: {value}", inputs.join(", "))
            }
            Fit::Unknown(_) => "unknown".into(),
        };
        found.push((line, shown));
        let mut errors = checked.diagnostics.iter();
        let error = errors
            .find(|d| d.span == obligation.span)
            .expect("an error");
        println!("{:?}", fit.explain(error.clone()).notes);
    }
    let expected: Vec<(usize, String)> = OBLIGATIONS
        .lines()
        .zip(1..)
        .filter_map(|(line, at)| Some((at, line.split_once("  // ")?.1.to_string())))
        .collect();
    found.sort();
    assert_eq!(found, expected);
}

/// Numbers that something may happen at, and others.
fn number(seed: &mut u64, least: i128, most: i128) -> i128 {
    *seed = seed
        .wrapping_mul(0x5851_f42d_4c95_7f2d)
        .wrapping_add(0x1405_7b7e_f767_814f);
    let random = i128::from(*seed >> 16);
    let any = match random % 5 {
        0 => least + random / 5 % 3,
        1 => most - random / 5 % 3,
        2 => random / 5 % 7 - 3,
        _ => least + random / 5 % (most - least + 1),
    };
    any.clamp(least, most)
}

/// Runs of the prover give what the optimizer computes, which has its own idea of the language.
#[test]
fn runs_agree_with_constants() {
    let mut seed = 1;
    let (mut same, mut left_out) = (0, 0);
    for source in [CASES, LANES, EXAMPLES] {
        let mut program = compile(source);
        let mut calls = Vec::new();
        for (id, func) in program.funcs.clone().iter_enumerated() {
            let mut types = func.locals.iter().map(|l| l.ty).chain([func.ret]);
            let name = func.name.as_str();
            // Constants don't have lanes.
            if !name.contains("__")
                || types.any(|ty| matches!(program.types.get(ty), Ty::Opaque(..)))
            {
                continue;
            }
            for _ in 0..40 {
                let params = func.locals.iter().take(func.params as usize);
                let args: Option<Vec<Expr>> = params
                    .map(|param| {
                        let mut ty = param.ty;
                        while let Ty::Refined(id) = program.types.get(ty) {
                            ty = program.refined[*id].base;
                        }
                        let value = match program.types.get(ty) {
                            Ty::Bool => Const::Bool(number(&mut seed, 0, 1) == 1),
                            Ty::Color => Const::Color(number(&mut seed, 0, u32::MAX.into()) as u32),
                            Ty::Int(int) => {
                                Const::Int(number(&mut seed, int.range().0, int.range().1))
                            }
                            Ty::Float | Ty::Float32 => {
                                let whole = number(&mut seed, -1000, 1000) as f64;
                                let special = [f64::NAN, -0.0, f64::INFINITY, 2_147_483_648.0];
                                Const::Float(match number(&mut seed, 0, 9) {
                                    at @ 0..4 => special[at as usize],
                                    at => whole / f64::from(1 << at),
                                })
                            }
                            _ => return None,
                        };
                        Some(Expr::new(ExprKind::Const(value), param.ty, func.span))
                    })
                    .collect();
                let Some(args) = args else { break };
                let call = Expr::new(ExprKind::Call(id, Vec::new(), args), func.ret, func.span);
                let code = Code {
                    locals: Default::default(),
                    expr: call.clone(),
                    deps: Default::default(),
                    needs_size: false,
                };
                let global = program.globals.push(Global {
                    name: func.name,
                    ty: func.ret,
                    value: code,
                    span: func.span,
                });
                let found = |expr: Expr| Func {
                    locals: Default::default(),
                    params: 0,
                    defaults: Vec::new(),
                    body: FuncBody::Expr(expr),
                    ..func.clone()
                };
                let known = Expr::new(ExprKind::Global(global), func.ret, func.span);
                let runs = program.funcs.push(found(call));
                let known = program.funcs.push(found(known));
                calls.push((global, runs, known));
            }
        }
        let program = mosaic_ir::opt::opt(
            program,
            &OptOptions {
                level: OptLevel::Dev,
                ..Default::default()
            },
        );
        let prover = Prover::new(&program);
        for (global, runs, known) in calls {
            // Where the program stops, the call is still there.
            if matches!(program.globals[global].value.expr.kind, ExprKind::Call(..)) {
                left_out += 1;
                continue;
            }
            let body = &program.funcs[runs].body;
            let is_call = matches!(body, FuncBody::Expr(e) if matches!(e.kind, ExprKind::Call(..)));
            assert!(is_call, "the optimizer has done it already");
            let outcome = prover.matches(known, runs, Verify::Solver);
            let name = program.funcs[runs].name;
            assert!(
                matches!(outcome, Outcome::Proved { .. }),
                "{name}: {outcome}"
            );
            same += 1;
        }
    }
    println!("{same} the same, {left_out} that stop");
    assert!(same > 1000, "{same}");
}

/// Mistakes in the kernels of the examples: the version where each shows, what is replaced, and by what.
const MISTAKES: &[(&str, &str, &str, &str)] = &[
    (
        "add_light",
        "simd",
        "a.saturating_add(b)",
        "a.wrapping_add(b)",
    ),
    (
        "add_light",
        "simd",
        "a.saturating_add(b)",
        "a.saturating_sub(b)",
    ),
    ("add_light", "simd", "a.saturating_add(b)", "a.average(b)"),
    ("add_light", "simd", "a.saturating_add(b)", "a.max(b)"),
    (
        "add_light",
        "simd",
        "a.saturating_add(b)",
        "a.saturating_add(b).min(.all(254))",
    ),
    ("fade", "portable", "* t + 128) >> 8)", "* t) >> 8)"),
    ("fade", "portable", "* t + 128) >> 8)", "* t + 127) >> 8)"),
    ("fade", "portable", "* t + 128) >> 8)", "* t + 128) >> 7)"),
    ("fade", "portable", "int(a) * 256 +", "int(a) * 255 +"),
    ("fade", "portable", "(int(b) - int(a))", "(int(a) - int(b))"),
    (
        "fade",
        "portable",
        "(int(b) - int(a)) * t",
        "(int(b) - int(a)) * (if t == 255 { 254 } else { t })",
    ),
    ("fade", "simd", ".all(128)", ".all(127)"),
    ("fade", "simd", "shift_left(8)", "shift_left(7)"),
    ("fade", "simd", "shift_right(8)", "shift_right(9)"),
    ("fade", "simd", "wrapping_sub(from)", "wrapping_add(from)"),
    (
        "fade",
        "simd",
        "from.shift_left(8).wrapping_add(change)",
        "from.shift_left(8).wrapping_sub(change)",
    ),
    (
        "fade",
        "simd",
        ".wrapping_mul(t)",
        ".to_uint8_clamped().to_int().wrapping_mul(t)",
    ),
];

/// Each mistake is found, with an input for which the reference gives what it should and the version something else.
#[test]
fn mistakes_in_the_examples_are_found() {
    let start = Instant::now();
    for (kernel, version, from, to) in MISTAKES {
        assert!(EXAMPLES.contains(from), "{from}");
        let program = compile(&EXAMPLES.replacen(from, to, 1));
        let mut found = false;
        for (name, answer, _) in answers(&program) {
            let is_wrong = name == *kernel && answer.version.as_str() == *version;
            let Some(difference) = answer.outcome.difference() else {
                assert!(!is_wrong, "{to} in {name}: {}", answer.outcome);
                assert!(
                    matches!(answer.outcome, Outcome::Proved { .. }),
                    "{}",
                    answer.outcome
                );
                continue;
            };
            assert!(is_wrong, "{to} in {name}: {}", answer.outcome);
            found = true;
            let inputs = difference.inputs.iter();
            let inputs: Vec<i64> = inputs.map(|(_, v)| v.parse().expect("a number")).collect();
            let expected = match inputs[..] {
                [a, b] => (a + b).min(255),
                [a, b, t] => (a * (256 - t) + b * t + 128) >> 8,
                _ => panic!("two or three numbers"),
            };
            assert_eq!(
                difference.expected,
                Ran::Gives(expected.to_string()),
                "{to}"
            );
            assert_ne!(difference.expected, difference.found, "{to}");
            let diagnostic = answer.diagnostic().expect("an error");
            assert_eq!(diagnostic.code, "kernel.refuted");
        }
        assert!(found, "{to}");
    }
    println!("{} mistakes in {:.1?}", MISTAKES.len(), start.elapsed());
}
