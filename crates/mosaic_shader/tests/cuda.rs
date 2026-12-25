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
/// for which one, which is for much older ones.
fn load<'a>(card: &'a Card, compiler: &Compiler, text: &str) -> Loaded<'a> {
    let more = std::env::var("MOSAIC_CUDA_OPTIONS").unwrap_or_default();
    let mut more: Vec<_> = more.split_whitespace().collect();
    let own = format!("-arch={}", card.architecture);
    if compiler.name.starts_with("nvcc") {
        more.push(&own);
    }
    let written = |name: &str, text: &str| {
        if let Ok(to) = std::env::var("MOSAIC_WRITE") {
            std::fs::write(format!("{to}/{name}"), text).expect("a folder");
        }
    };
    written("cuda.cu", text);
    let begin = std::time::Instant::now();
    let (ptx, log) = compiler.compile(text, &[CUDA_OPTIONS, QUIET, &more].concat());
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
fn compare(card: &Card, compiler: &Compiler, program: &Program, cases: &[Case]) {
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
    let loaded = load(card, compiler, &text);
    let mut judge = Judge::new("CUDA", true);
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
    judge.finish();
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let (program, cases) = common::cases();
    for compiler in compilers {
        compare(&card, &compiler, &program, &cases);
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
            compare(&card, compiler, &program, &cases);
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
        let loaded = load(&card, &compiler, &kernels.text);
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
