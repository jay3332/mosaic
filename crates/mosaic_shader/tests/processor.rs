//! Runs the translations into HLSL and CUDA on the processor, and compares them with the interpreter.
//!
//! Both look like C++ apart from a few names, which are given here. This says nothing about compilers for these languages, but the
//! arithmetic is what they get, and the compiler reports everything that C++ leaves undefined, which graphics cards do in their own ways.

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::fmt::Write as _;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::process::Command;

use common::kernels::{self, Given, Kernels};
use common::random::{random_cases, seeds};
use common::rounds::random_loops;
use common::{Case, Judge, translated};
use mosaic_ir::Program;
use mosaic_shader::{Kernel, Language};

const BOTH: &str = "#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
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
struct uint3 { uint x, y, z; };
struct uint4 { uint x, y, z, w; };
template <class T> struct StructuredBuffer { const T* at; T operator[](uint i) const { return at[i]; } };
template <class T> struct RWStructuredBuffer { T* at; T& operator[](uint i) const { return at[i]; } };
static void InterlockedMin(uint& at, uint value) { if (value < at) at = value; }
";
/// On macOS, C++ has some of these outside of `std` too, and has to be told which are meant.
const OWN: &str = "using hlsl::abs, hlsl::floor, hlsl::trunc, hlsl::sqrt, hlsl::sin, hlsl::cos, hlsl::tan, hlsl::atan, hlsl::exp, hlsl::log, hlsl::log2, hlsl::pow;
";
const CUDA: &str = "#define __device__
#define __float_as_uint as_uint
#define __uint_as_float as_float
static int __mulhi(int a, int b) { return int((int64_t(a) * int64_t(b)) >> 32); }
#include <math.h>
static float __fsqrt_rn(float x) { return sqrtf(x); }
// The library of Linux gives NaN here for a NaN that signals, and 1 for all others. A card gives 1 for each.
static float card_powf(float x, float y) { return x == 1.0f || y == 0.0f ? 1.0f : powf(x, y); }
#define powf card_powf
#define __noinline__
static long long __double_as_longlong(double x) { long long y; memcpy(&y, &x, 8); return y; }
static double __longlong_as_double(long long x) { double y; memcpy(&y, &x, 8); return y; }
#define __global__
static struct { uint x; } blockIdx, blockDim, threadIdx;
static uint atomicMin(uint* at, uint value) { uint before = *at; if (value < before) *at = value; return before; }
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

/// The compiler for C++, if there is one.
fn compiler() -> Option<String> {
    let compiler = std::env::var("CXX").unwrap_or_else(|_| "c++".into());
    let is_here = Command::new(&compiler).arg("--version").output().is_ok();
    if !is_here {
        left_out("there is no compiler for C++");
    }
    is_here.then_some(compiler)
}

/// Makes a program that ends with a message at everything that C++ leaves undefined.
fn compile(compiler: &str, folder: &Path, text: &str) {
    let path = |name: &str| folder.join(name);
    std::fs::write(path("shader.cpp"), text).unwrap();
    let compile = |more: &str| {
        Command::new(compiler)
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
}

/// Runs the program that [`compile`] has made: it reads words from one file, and writes some into another one.
fn start(folder: &Path, words: impl Iterator<Item = u32>) -> Vec<u32> {
    let path = |name: &str| folder.join(name);
    let bytes: Vec<_> = words.flat_map(u32::to_le_bytes).collect();
    std::fs::write(path("arguments"), bytes).unwrap();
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
    let words = bytes.as_chunks().0.iter();
    words.map(|word| u32::from_le_bytes(*word)).collect()
}

fn run(language: Language, folder: &Path, program: &Program, cases: &[Case]) {
    let Some(compiler) = compiler() else {
        return;
    };
    let module = translated(program, cases, language);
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
    compile(&compiler, folder, &text);
    let words = start(folder, cases.iter().flat_map(|case| case.inputs.concat()));
    let mut judge = Judge::exact(language.name());
    let mut rest = &words[..];
    for (i, case) in cases.iter().enumerate() {
        let (own, after) = rest.split_at(case.inputs.len() * results(i));
        judge.compare(case, &module, i, own);
        rest = after;
    }
    judge.finish();
}

fn in_folder(name: &str, act: impl FnOnce(&Path)) {
    let folder = std::env::temp_dir().join(format!("mosaic-shader-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| act(&folder)));
    std::fs::remove_dir_all(&folder).expect("it is there");
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

fn both(program: &Program, cases: &[Case]) {
    for language in [Language::Hlsl, Language::Cuda] {
        in_folder(language.name(), |folder| {
            run(language, folder, program, cases)
        });
    }
}

/// One after the other, because compilers are slow.
#[test]
fn hlsl_and_cuda_compute_the_same() {
    let (program, cases) = common::cases();
    both(&program, &cases);
    println!("edges");
    let (program, cases) = common::cases_at_the_edges();
    both(&program, &cases);
    for seed in seeds() {
        println!("seed {seed}");
        for (program, cases) in [random_cases(seed, 60, true), random_loops(seed, 60)] {
            both(&program, &cases);
        }
    }
}

/// Kernels in HLSL as C++. What has a register there is a variable, and each kernel is a function that gives these their values and then runs one item.
fn hlsl(kernels: &Kernels) -> String {
    let mut out = format!("{HLSL}}}\n");
    for (i, kernel) in kernels.kernels.iter().enumerate() {
        let (mut text, mut gives) = (String::new(), String::new());
        for line in kernel.hlsl.lines() {
            let Some((name, register)) = line.split_once(" : register(") else {
                let line = line.strip_prefix("[numthreads(64, 1, 1)] ").unwrap_or(line);
                text += &line.replace(" : SV_DispatchThreadID", "");
                text.push('\n');
                continue;
            };
            let (register, rest) = register.split_once(')').expect("its end");
            let (kind, number) = register.split_at(1);
            let number: usize = number.parse().expect("a number");
            if kind == "b" {
                let inside = rest.trim_matches([' ', '{', '}', ';']);
                writeln!(text, "static {inside};").unwrap();
                writeln!(gives, "memcpy(mo_c, all[{number}].data(), sizeof mo_c);").unwrap();
            } else {
                let at = number + if kind == "u" { 1 } else { 3 };
                writeln!(text, "static {name};").unwrap();
                let name = name.split_once(' ').expect("a type and a name").1;
                writeln!(gives, "{name}.at = all[{at}].data();").unwrap();
            }
        }
        writeln!(
            out,
            "namespace k{i} {{\nusing namespace hlsl;\n{OWN}{}static void one(std::vector<std::vector<uint>>& all, uint item) {{\n{gives}mo_main(uint3{{item, 0, 0}});\n}}\n}}",
            short_numbers(&text)
        )
        .unwrap();
    }
    out
}

/// Runs whole kernels, one item after the other.
fn one_by_one(language: Language, name: &str, kernels: fn() -> Kernels) {
    let Some(compiler) = compiler() else {
        return;
    };
    let kernels = kernels();
    let is_cuda = language == Language::Cuda;
    let (says, group) = if is_cuda {
        // Fewer than on a card, and not a divisor of most counts.
        ("CUDA as C++", 5)
    } else {
        // The kernel itself says how many.
        ("HLSL as C++", Kernel::group() as usize)
    };
    let mut calls = String::new();
    for (i, kernel) in kernels.kernels.iter().enumerate() {
        if !is_cuda {
            writeln!(
                calls,
                "case {i}: k{i}::one(all, blockIdx.x * blockDim.x + threadIdx.x); break;"
            )
            .unwrap();
            continue;
        }
        let lists = kernel.params.iter().filter(|param| param.is_list()).count();
        let lists: String = (0..lists)
            .map(|k| format!(", all[{}].data()", k + 3))
            .collect();
        writeln!(
            calls,
            "case {i}: {{ k{i}::mo_Numbers numbers; memcpy(&numbers, all[0].data(), sizeof numbers); k{i}::mo_main{i}(numbers, all[1].data(), all[2].data(){lists}); break; }}"
        )
        .unwrap();
    }
    let own = if is_cuda {
        format!("{CUDA}{}", kernels.text)
    } else {
        // The number of an item comes from the same places.
        format!(
            "static struct {{ uint x; }} blockIdx, blockDim, threadIdx;\n{}",
            hlsl(&kernels)
        )
    };
    // The file has the number of the kernel, how many blocks there are and items in each, how many lists of words follow, and before each of them how
    // many it has. All of them come back.
    let text = format!(
        "{BOTH}{own}int main(int, char** files) {{
FILE* file = fopen(files[1], \"rb\");
auto read = [&](uint* to, size_t count) {{ if (count && fread(to, 4, count, file) != count) exit(1); }};
uint head[4];
read(head, 4);
std::vector<std::vector<uint>> all(head[3]);
for (auto& list : all) {{ uint count; read(&count, 1); list.resize(count); read(list.data(), count); }}
fclose(file);
blockDim.x = head[2];
for (blockIdx.x = 0; blockIdx.x < head[1]; blockIdx.x++) for (threadIdx.x = 0; threadIdx.x < head[2]; threadIdx.x++) switch (head[0]) {{
{calls}}}
file = fopen(files[2], \"wb\");
for (auto& list : all) if (!list.empty() && fwrite(list.data(), 4, list.size(), file) != list.size()) return 1;
return fclose(file) != 0;
}}
"
    );
    in_folder(name, |folder| {
        compile(&compiler, folder, &text);
        kernels.check(Judge::exact(says), &|i, count, given| {
            let mut words = vec![
                i as u32,
                count.div_ceil(group) as u32,
                group as u32,
                given.len() as u32,
            ];
            for given in given {
                let list = match given {
                    Given::Words(list) | Given::Value(list) => list.to_vec(),
                    Given::Room(count, value) => vec![*value; *count],
                };
                words.push(list.len() as u32);
                words.extend(list);
            }
            let found = start(folder, words.into_iter());
            let mut rest = &found[..];
            let mut results = Vec::new();
            for given in given {
                let (count, is_result) = match given {
                    Given::Words(list) | Given::Value(list) => (list.len(), false),
                    Given::Room(count, _) => (*count, true),
                };
                let (own, after) = rest.split_at(count);
                if is_result {
                    results.push(own.to_vec());
                }
                rest = after;
            }
            results
        });
    });
}

#[test]
fn kernels_for_cuda_do_the_same() {
    one_by_one(Language::Cuda, "cuda-kernels", kernels::every);
}

#[test]
fn kernels_for_cuda_with_whole_lists_do_the_same() {
    one_by_one(Language::Cuda, "cuda-whole", kernels::whole);
}

#[test]
fn kernels_for_cuda_of_long_lists_do_the_same() {
    one_by_one(Language::Cuda, "cuda-lists", kernels::lists);
}

#[test]
fn kernels_in_hlsl_do_the_same() {
    one_by_one(Language::Hlsl, "hlsl-kernels", kernels::every);
}

#[test]
fn kernels_in_hlsl_with_whole_lists_do_the_same() {
    one_by_one(Language::Hlsl, "hlsl-whole", kernels::whole);
}

#[test]
fn kernels_in_hlsl_of_long_lists_do_the_same() {
    one_by_one(Language::Hlsl, "hlsl-lists", kernels::lists);
}
