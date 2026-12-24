//! Runs the translations into HLSL and CUDA on the processor, and compares them with the interpreter.
//!
//! Both look like C++ apart from a few names, which are given here. This says nothing about compilers for these languages, but the
//! arithmetic is what they get, and the compiler reports everything that C++ leaves undefined, which graphics cards do in their own ways.

mod common;

use std::fmt::Write as _;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::process::Command;

use common::random::{random_cases, seeds};
use common::{Case, Judge};
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};

const BOTH: &str = "#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>
typedef unsigned int uint;
static uint as_uint(float x) { uint y; memcpy(&y, &x, 4); return y; }
static float as_float(uint x) { float y; memcpy(&y, &x, 4); return y; }
";
const HLSL: &str = "#define asuint as_uint
#define asfloat as_float
namespace hlsl {
#define ONE(name) static float name(float x) { return std::name(x); }
ONE(abs) ONE(floor) ONE(trunc) ONE(sqrt) ONE(sin) ONE(cos) ONE(tan) ONE(atan) ONE(exp) ONE(log) ONE(log2)
static float pow(float x, float y) { return std::pow(x, y); }
";
const CUDA: &str = "#define __device__
#define __float_as_uint as_uint
#define __uint_as_float as_float
static int __mulhi(int a, int b) { return int((int64_t(a) * int64_t(b)) >> 32); }
static uint __umulhi(uint a, uint b) { return uint((uint64_t(a) * uint64_t(b)) >> 32); }
";

/// Numbers such as `1.5` have 32 bits in HLSL.
fn short_numbers(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    while let Some(first) = rest.chars().next() {
        let mut length = rest
            .find(|c| !is_word(c))
            .unwrap_or(rest.len())
            .max(first.len_utf8());
        let mut end = "";
        if first.is_ascii_digit() {
            length = rest.find(|c| !is_word(c) && c != '.').unwrap_or(rest.len());
            if rest[..length].ends_with('e') {
                let after = &rest[length + 1..];
                length += 1 + after.find(|c| !is_word(c)).unwrap_or(after.len());
            }
            if rest[..length].contains(['.', 'e']) {
                end = "f";
            }
        }
        out += &rest[..length];
        out += end;
        rest = &rest[length..];
    }
    out
}

fn run(language: Language, folder: &Path, program: &Program, cases: &[Case]) {
    let compiler = std::env::var("CXX").unwrap_or_else(|_| "c++".into());
    if Command::new(&compiler).arg("--version").output().is_err() {
        println!("there is no compiler for C++");
        return;
    }
    let funcs: Vec<_> = cases.iter().map(|case| case.func).collect();
    let module = translate(program, &funcs, language).expect("every one could be");
    let mut text = String::from(BOTH);
    let mut functions = module.text.clone();
    let mut calls = String::new();
    for (i, case) in cases.iter().enumerate() {
        let body = common::call(&module, i, &|k| format!("arguments[{k}]"), &|k, word| {
            format!("results[{k}] = {word};\n")
        });
        let own = if language == Language::Cuda {
            "mo_Run run;\n"
        } else {
            ""
        };
        writeln!(
            functions,
            "static void main{i}(const uint* arguments, uint* results) {{\n{own}{}}}",
            language.spell(&body)
        )
        .unwrap();
        writeln!(
            calls,
            "for (int row = 0; row < {}; row++) {{ {}main{i}(in, out); in += {}; out += {}; }}",
            case.inputs.len(),
            if language == Language::Hlsl {
                "hlsl::"
            } else {
                ""
            },
            case.inputs[0].len(),
            1 + common::size(&module.functions[i].result),
        )
        .unwrap();
    }
    if language == Language::Hlsl {
        text += HLSL;
        text += &short_numbers(&functions);
        text += "}\n";
    } else {
        text += CUDA;
        text += &functions;
    }
    let results = |i: usize| 1 + common::size(&module.functions[i].result);
    let given: usize = cases.iter().map(|case| case.inputs.concat().len()).sum();
    let gives: usize = cases
        .iter()
        .enumerate()
        .map(|(i, case)| case.inputs.len() * results(i))
        .sum();
    write!(
        text,
        "int main(int, char** files) {{
std::vector<uint> arguments({given} + 1), results({gives});
FILE* file = fopen(files[1], \"rb\");
if (!file || fread(arguments.data(), 4, {given}, file) != {given}) return 1;
fclose(file);
const uint* in = arguments.data();
uint* out = results.data();
{calls}file = fopen(files[2], \"wb\");
return fwrite(results.data(), 4, {gives}, file) != {gives} || fclose(file) != 0;
}}
"
    )
    .unwrap();
    let path = |name: &str| folder.join(name);
    std::fs::write(path("shader.cpp"), text).unwrap();
    let bytes: Vec<_> = cases
        .iter()
        .flat_map(|case| case.inputs.concat())
        .flat_map(u32::to_le_bytes)
        .collect();
    std::fs::write(path("arguments"), bytes).unwrap();
    let compile = |more: &str| {
        Command::new(&compiler)
            .args(["-std=c++17", "-O0", "-ffp-contract=off", "-w"])
            .args(["-fsanitize=undefined", more, "-o"])
            .args([path("shader"), path("shader.cpp")])
            .output()
            .expect("it was there")
    };
    let mut done = compile("-fno-sanitize-recover=undefined");
    if String::from_utf8_lossy(&done.stderr).contains("ubsan") {
        // GCC for Windows doesn't bring the library that says what was wrong. This ends the program without it.
        done = compile("-fsanitize-undefined-trap-on-error");
    }
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let done = Command::new(path("shader"))
        .args([path("arguments"), path("results")])
        .output()
        .expect("it was made");
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let bytes = std::fs::read(path("results")).unwrap();
    let words: Vec<_> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word))
        .collect();
    let mut judge = Judge::new(language.name(), true);
    let mut rest = &words[..];
    for (i, case) in cases.iter().enumerate() {
        let (own, after) = rest.split_at(case.inputs.len() * results(i));
        judge.compare(case, &module, i, own);
        rest = after;
    }
    judge.finish();
}

fn in_folder(language: Language, program: &Program, cases: &[Case]) {
    let folder = std::env::temp_dir().join(format!(
        "mosaic-shader-{}-{}",
        language.name(),
        std::process::id()
    ));
    std::fs::create_dir_all(&folder).expect("a folder");
    let result =
        std::panic::catch_unwind(AssertUnwindSafe(|| run(language, &folder, program, cases)));
    std::fs::remove_dir_all(&folder).expect("it is there");
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// One after the other, because compilers are slow.
#[test]
fn hlsl_and_cuda_compute_the_same() {
    let (program, cases) = common::cases();
    in_folder(Language::Hlsl, &program, &cases);
    in_folder(Language::Cuda, &program, &cases);
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_cases(seed, 60, true);
        in_folder(Language::Hlsl, &program, &cases);
        in_folder(Language::Cuda, &program, &cases);
    }
}
