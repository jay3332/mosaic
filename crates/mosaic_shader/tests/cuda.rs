//! Compiles functions and kernels for CUDA, runs them on a card of NVIDIA, and compares them with the interpreter.
//!
//! It needs a card, and NVRTC or `nvcc`, and says so if one of them isn't there. Every piece of work is short, because others use the card, too.
//! `MOSAIC_CUDA_OPTIONS` has more options for the compilers.
#![cfg(target_os = "linux")]

mod common;

use std::fmt::Write as _;

use common::cuda::{Card, Compiler, Program as Loaded};
use common::kernels::{self, Given, Kernels};
use common::random::{random_cases, seeds};
use common::{Case, Judge};
use mosaic_ir::Program;
use mosaic_shader::{CUDA_OPTIONS, Language, translate};

/// A program may have things that it doesn't use, and compare a number without a sign with 0. Compilers say so, and nothing else.
const QUIET: &[&str] = &["-diag-suppress=177,186,550"];

/// Compiles a text, and has the driver make programs for the card of it. `nvcc` makes PTX for this card, and NVRTC what it makes if nobody says
/// for which one, which is for much older ones. Options in `more` take the place of those of [`CUDA_OPTIONS`] with the same name.
fn load<'a>(card: &'a Card, compiler: &Compiler, text: &str, more: &[&str]) -> Loaded<'a> {
    let name = |option: &str| option.split('=').next().map(String::from);
    let from_outside = std::env::var("MOSAIC_CUDA_OPTIONS").unwrap_or_default();
    let own = format!("-arch={}", card.architecture);
    let mut options = more.to_vec();
    options.extend(from_outside.split_whitespace());
    if compiler.name.starts_with("nvcc") {
        options.push(&own);
    }
    for usual in CUDA_OPTIONS.iter().chain(QUIET) {
        if options.iter().all(|option| name(option) != name(usual)) {
            options.push(usual);
        }
    }
    let written = |name: &str, text: &str| {
        if let Ok(to) = std::env::var("MOSAIC_WRITE") {
            std::fs::write(format!("{to}/{name}"), text).expect("a folder");
        }
    };
    written("cuda.cu", text);
    let begin = std::time::Instant::now();
    let (ptx, log) = compiler.compile(text, &options);
    let compiled = begin.elapsed();
    written("cuda.ptx", &ptx);
    assert_eq!(log.trim(), "", "{}", compiler.name);
    let loaded = card
        .load(&ptx)
        .unwrap_or_else(|problem| panic!("{problem}"));
    println!(
        "{}: {} bytes of PTX in {compiled:.1?}, loaded in {:.1?}",
        compiler.name,
        ptx.len(),
        begin.elapsed() - compiled
    );
    loaded
}

/// Runs all cases, and compares them.
fn compare(
    card: &Card,
    compiler: &Compiler,
    program: &Program,
    cases: &[Case],
    more: &[&str],
) -> Judge {
    let funcs: Vec<_> = cases.iter().map(|case| case.func).collect();
    let module = translate(program, &funcs, Language::Cuda).expect("every one could be");
    let mut text = module.text.clone();
    let results = |i: usize| 1 + common::size(&module.functions[i].result);
    for (i, case) in cases.iter().enumerate() {
        let (columns, results) = (case.inputs[0].len(), results(i));
        let body = common::call(
            &module,
            i,
            &|k| format!("input[row * {columns}u + {k}u]"),
            &|k, word| format!("output[row * {results}u + {k}u] = {word};\n"),
        );
        writeln!(
            text,
            "extern \"C\" __global__ void main{i}(const uint* input, uint* output) {{\nuint row = blockIdx.x * blockDim.x + threadIdx.x;\nif (row >= {}u) {{ return; }}\nmo_Run run;\n{}}}",
            case.inputs.len(),
            Language::Cuda.spell(&body)
        )
        .unwrap();
    }
    let loaded = load(card, compiler, &text, more);
    let mut judge = Judge::new("CUDA", true);
    judge.exact = true;
    for (i, case) in cases.iter().enumerate() {
        let (rows, input) = (case.inputs.len(), case.inputs.concat());
        let given = [
            Given::Words(&input),
            Given::Room(rows * results(i), 0xdead_beef),
        ];
        let words = loaded.run(&format!("main{i}"), rows, 32, &given);
        let words = words.unwrap_or_else(|problem| panic!("{}: {problem}", case.name));
        judge.compare(case, &module, i, &words[0]);
    }
    judge
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let (program, cases) = common::cases();
    for compiler in compilers {
        compare(&card, &compiler, &program, &cases, &[]).finish();
    }
}

#[test]
fn edges_do_the_same() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let (program, cases) = common::cases_at_the_edges();
    for compiler in compilers {
        compare(&card, &compiler, &program, &cases, &[]).finish();
    }
}

#[test]
fn random_functions_do_the_same() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_cases(seed, 60, true);
        for compiler in &compilers {
            compare(&card, compiler, &program, &cases, &[]).finish();
        }
    }
}

/// Each of the options, set to the other value, makes something wrong.
#[test]
fn every_option_is_needed() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let (program, cases) = common::cases_at_the_edges();
    let needs = [
        ("-fmad=false", "-fmad=true", "small_not_contracted"),
        ("-ftz=false", "-ftz=true", "add_f32"),
        ("-prec-div=true", "-prec-div=false", "near_div_f32"),
        ("-prec-sqrt=true", "-prec-sqrt=false", "near_sqrt"),
    ];
    assert_eq!(needs.map(|(option, ..)| option), CUDA_OPTIONS);
    for compiler in &compilers {
        for (_, other, name) in needs {
            let i = cases.iter().position(|case| case.name == name);
            let case = std::slice::from_ref(&cases[i.expect("it is there")]);
            let judge = compare(&card, compiler, &program, case, &[other]);
            println!("{other}: {}", judge.problems.join(", "));
            assert!(!judge.problems.is_empty(), "nothing is wrong with {other}");
            compare(&card, compiler, &program, case, &[]).finish();
        }
    }
}

/// Runs whole kernels as `mosaic_compute` does.
fn on_card(kernels: fn() -> Kernels) {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let kernels = kernels();
    for compiler in compilers {
        let loaded = load(&card, &compiler, &kernels.text, &[]);
        kernels.check("CUDA", &|i, count, given| {
            let results = loaded.run(&format!("mo_main{i}"), count, 64, given);
            results.unwrap_or_else(|problem| panic!("{problem}"))
        });
    }
}

#[test]
fn kernels_do_the_same() {
    on_card(kernels::every);
}

#[test]
fn kernels_with_whole_lists_do_the_same() {
    on_card(kernels::whole);
}
