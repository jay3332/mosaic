//! Compiles functions and kernels for CUDA, runs them on a card of NVIDIA, and compares them with the interpreter.
//!
//! It needs a card, and NVRTC, `nvcc` or clang, and says so if one of them isn't there. Every piece of work is short, because others use the
//! card, too.
#![cfg(target_os = "linux")]

mod common;

use std::fmt::Write as _;

use common::cuda::{Card, Compiler};
use common::kernels::{self, Given, Kernels};
use common::random::{random_cases, seeds};
use common::{Case, Judge, Rng};
use mosaic_ir::Program;
use mosaic_shader::{CUDA_OPTIONS, Language, translate};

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
    let loaded = card.compile(compiler, &text, more);
    let mut judge = Judge::new("CUDA", true);
    judge.exact = true;
    for (i, case) in cases.iter().enumerate() {
        let (rows, input) = (case.inputs.len(), case.inputs.concat());
        let given = [
            Given::Words(&input),
            Given::Room(rows * results(i), 0xdead_beef),
        ];
        let words = loaded.run(&format!("main{i}"), rows, 32, &given);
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

/// Release builds make kernels of what the optimizer leaves.
#[test]
fn optimized_functions_do_the_same() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let (program, mut cases) = common::cases();
    let program = common::optimized(program, &mut cases);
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

/// Compares results with those of a function on the processor, which is given the position of each. NaN can have any bits.
fn check(name: &str, found: &[u32], ours: impl Fn(usize) -> f64 + Sync) {
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    let size = found.len().div_ceil(threads);
    std::thread::scope(|scope| {
        for (part, found) in found.chunks(size).enumerate() {
            let ours = &ours;
            scope.spawn(move || {
                for (i, found) in found.iter().enumerate() {
                    let at = part * size + i;
                    let (found, ours) = (f32::from_bits(*found), ours(at) as f32);
                    let is_same =
                        found.to_bits() == ours.to_bits() || found.is_nan() && ours.is_nan();
                    assert!(is_same, "{name}, {at}: {found:?} and not {ours:?}");
                }
            });
        }
    });
}

/// `float32.sin`, `exp` and `pow` give the same bits as on the processor: for every 251st number, and with `MOSAIC_ALL=1` for each, which takes
/// some minutes.
#[test]
fn functions_of_float32_are_exact() {
    use mosaic_ir::math::{exp_float32, pow_float32, sin_float32};
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let Some(compiler) = compilers.first() else {
        return;
    };
    let source = "export func f0(a: float32) -> float32 = a.sin()
export func f1(a: float32) -> float32 = a.exp()
export func f2(a: float32, b: float32) -> float32 = a.pow(float(b))
export func f3(a: float32) -> float32 = a.pow(1.0 / 2.4)
";
    let program = common::compile(source);
    let funcs: Vec<_> = (0..4)
        .map(|i| common::find(&program, &format!("f{i}")))
        .collect();
    let module = translate(&program, &funcs, Language::Cuda).expect("every one could be");
    let mut text = module.text.clone();
    for i in 0..4 {
        let word = |k| match i {
            2 => format!("input[at * 2u + {k}u]"),
            _ => String::from("first + at * step"),
        };
        let body = common::call(&module, i, &word, &|k, word| match k {
            0 => String::new(),
            _ => format!("output[at] = {word};\n"),
        });
        writeln!(
            text,
            "extern \"C\" __global__ void main{i}(uint first, uint step, const uint* input, uint* output) {{\nuint at = blockIdx.x * blockDim.x + threadIdx.x;\nmo_Run run;\n{}}}",
            Language::Cuda.spell(&body)
        )
        .unwrap();
    }
    let loaded = card.compile(compiler, &text, &[]);
    const COUNT: usize = 1 << 22;
    let all = common::setting("MOSAIC_ALL", 0) == 1;
    let step = if all { 1 } else { 251 };
    type Ours = fn(f64) -> f64;
    let ones: [(usize, &str, Ours); 3] = [
        (0, "sin", sin_float32),
        (1, "exp", exp_float32),
        (3, "pow", |x| pow_float32(x, 1.0 / 2.4)),
    ];
    for (i, name, ours) in ones {
        for first in (0..1u64 << 32).step_by(COUNT * step) {
            let (first, step) = (first as u32, step as u32);
            let numbers = [first, step];
            let given = [
                Given::Value(&numbers[..1]),
                Given::Value(&numbers[1..]),
                Given::Words(&[]),
                Given::Room(COUNT, 0),
            ];
            let found = loaded.run(&format!("main{i}"), COUNT, 256, &given);
            check(
                &format!("{name}, from {first:#x} on, each {step}"),
                &found[0],
                |at| ours(f32::from_bits(first.wrapping_add(at as u32 * step)).into()),
            );
        }
    }
    // Any numbers, then such that the result isn't too large or small, and then whole and half exponents.
    let mut rng = Rng::new(common::setting("MOSAIC_SEED", 1) as u64);
    for turn in 0..if all { 300 } else { 3 } {
        let pairs = (0..COUNT).flat_map(|_| {
            let (x, y) = (f32::from_bits(rng.next()), f32::from_bits(rng.next()));
            let y = match turn % 3 {
                0 => y,
                1 => (rng.next() as f32 / u32::MAX as f32 - 0.5) * 180.0 / x.abs().ln(),
                _ => (rng.below(161) as f32 - 80.0) * 0.5,
            };
            [x.to_bits(), y.to_bits()]
        });
        let pairs: Vec<_> = pairs.collect();
        let given = [
            Given::Value(&[0]),
            Given::Value(&[0]),
            Given::Words(&pairs),
            Given::Room(COUNT, 0),
        ];
        let found = loaded.run("main2", COUNT, 256, &given);
        check(&format!("pow, turn {turn}"), &found[0], |at| {
            let [x, y] = [pairs[at * 2], pairs[at * 2 + 1]].map(|word| f32::from_bits(word).into());
            pow_float32(x, y)
        });
    }
}

/// Runs whole kernels as `mosaic_compute` does.
fn on_card(kernels: fn() -> Kernels) {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let kernels = kernels();
    for compiler in compilers {
        let loaded = card.compile(&compiler, &kernels.text, &[]);
        kernels.check("CUDA", &|i, count, given| {
            loaded.run(&format!("mo_main{i}"), count, 64, given)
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

#[test]
fn kernels_of_long_lists_do_the_same() {
    on_card(kernels::lists);
}
