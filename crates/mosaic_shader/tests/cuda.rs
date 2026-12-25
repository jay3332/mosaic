//! Compiles functions for CUDA, runs them on a card of NVIDIA, and compares them with the interpreter.
//!
//! It needs a card, and NVRTC or `nvcc`, and says so if one of them isn't there. Every piece of work is short, because others use the card, too.
#![cfg(target_os = "linux")]

mod common;

use std::fmt::Write as _;

use common::cuda::{Card, Compiler, Given};
use common::random::{random_cases, seeds};
use common::{Case, Judge};
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};

/// Runs all cases, and compares them.
fn compare(
    card: &Card,
    compiler: &Compiler,
    options: &[&str],
    program: &Program,
    cases: &[Case],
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
    if let Ok(to) = std::env::var("MOSAIC_WRITE") {
        std::fs::write(format!("{to}/cuda.cu"), &text).expect("a folder");
    }
    let before = std::time::Instant::now();
    let (ptx, log) = compiler.compile(&text, options);
    let compiled = before.elapsed();
    if let Ok(to) = std::env::var("MOSAIC_WRITE") {
        std::fs::write(format!("{to}/cuda.ptx"), &ptx).expect("a folder");
        std::fs::write(format!("{to}/cuda.log"), &log).expect("a folder");
    }
    let before = std::time::Instant::now();
    let loaded = card
        .load(&ptx)
        .unwrap_or_else(|problem| panic!("{problem}"));
    println!(
        "{} {options:?}: compiled in {compiled:.1?}, {} bytes of PTX, loaded in {:.1?}",
        compiler.name,
        ptx.len(),
        before.elapsed()
    );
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
    judge
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let (program, cases) = common::cases();
    for compiler in compilers {
        compare(&card, &compiler, &["-fmad=false"], &program, &cases).finish();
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
            compare(&card, compiler, &["-fmad=false"], &program, &cases).finish();
        }
    }
}
