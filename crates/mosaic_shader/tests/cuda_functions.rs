//! How far the functions of a card's library are off, and how long things take there. Nothing here can fail: these are tables to read.
//!
//! `cargo test -p mosaic_shader --test cuda_functions -- --ignored --nocapture --test-threads 1`
#![cfg(target_os = "linux")]

mod common;

use std::fmt::Write as _;

use common::cuda::{Card, Compiler};
use common::kernels::Given;
use mosaic_shader::{CUDA_OPTIONS, Language, Module, translate};

/// A type and an expression of Mosaic with it, the same in C++ with 64 bits, and the arguments that count for the last column.
const ONE: &[(&str, &str, &str, &str)] = &[
    ("float", "a.sin()", "sin(a)", "fabs(a) <= 100"),
    ("float", "a.cos()", "cos(a)", "fabs(a) <= 100"),
    ("float", "a.tan()", "tan(a)", "fabs(a) <= 100"),
    ("float", "a.exp()", "exp(a)", "a >= -87"),
    ("float", "a.ln()", "log(a)", "a >= 1e-37"),
    ("float", "a.log2()", "log2(a)", "a >= 1e-37"),
    ("float", "a.log10()", "log10(a)", "a >= 1e-37"),
    ("float", "a.cbrt()", "cbrt(a)", "fabs(a) >= 1e-37"),
    ("float", "a.sqrt()", "sqrt(a)", "a >= 1e-37"),
    ("float", "a.asin().radians()", "asin(a)", "fabs(a) >= 0.01"),
    ("float", "a.acos().radians()", "acos(a)", "a <= 0.99"),
    ("float", "a.atan().radians()", "atan(a)", "fabs(a) >= 0.01"),
    ("float32", "a.sin()", "sin(a)", "fabs(a) <= 100"),
    ("float32", "a.exp()", "exp(a)", "a >= -87"),
];

/// The same with two arguments. `a` is any number from 2^-8 to 2^8, and so is `b`, but with a sign.
const TWO: &[(&str, &str, &str, &str)] = &[
    ("float", "a.pow(b)", "pow(a, b)", "fabs(b) <= 4"),
    ("float", "a.hypot(b)", "hypot(a, b)", "true"),
    ("float", "a.atan2(b).radians()", "atan2(a, b)", "true"),
    ("float32", "a.pow(float(b))", "pow(a, b)", "fabs(b) <= 4"),
];

const HEAD: &str = "typedef unsigned long long ulong;
struct Counts { ulong all; ulong other; ulong few; ulong worst; ulong inside; ulong wrong; };
// How far `found` is off, in units in the last place of the nearest number.
__device__ static inline float units(float found, double exact) {
  int power;
  frexp((double)(float)exact, &power);
  if (power < -125) { power = -125; }
  return (float)(fabs((double)found - exact) / ldexp(1.0, power - 24));
}
__device__ static inline ulong more(ulong most, float off, uint word) {
  ulong here = ((ulong)__float_as_uint(off) << 32) | word;
  return here > most ? here : most;
}
";

/// Two numbers that look random, for each position.
const RANDOM: &str = "ulong mixed = word * 0x9e3779b97f4a7c15ull; mixed ^= mixed >> 29; mixed *= 0xbf58476d1ce4e5b9ull; mixed ^= mixed >> 32;
    uint word0 = 0x3b800000u + (uint)(mixed & 0xffffffffu) % 0x08000000u;
    uint word1 = (0x3b800000u + (uint)((mixed >> 24) & 0x7fffffffu) % 0x08000000u) | ((uint)(mixed >> 63) << 31);
    double b = __uint_as_float(word1);";

/// Functions made of these types and expressions.
fn module<'a>(all: impl Iterator<Item = (&'a str, &'a str)>) -> Module {
    let mut source = String::new();
    let mut names = Vec::new();
    for (i, (ty, expression)) in all.enumerate() {
        writeln!(
            source,
            "export func f{i}(a: {ty}, b: {ty}) -> {ty} = {expression}"
        )
        .unwrap();
        names.push(format!("f{i}"));
    }
    let program = common::compile(&source);
    let funcs: Vec<_> = names
        .iter()
        .map(|name| common::find(&program, name))
        .collect();
    translate(&program, &funcs, Language::Cuda).expect("every one could be")
}

#[test]
#[ignore = "only measures"]
fn how_far_off() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let Some(compiler) = compilers.first() else {
        return;
    };
    let all: Vec<_> = ONE.iter().chain(TWO).collect();
    let module = module(all.iter().map(|row| (row.0, row.1)));
    let mut text = module.text.clone() + HEAD;
    for (i, (_, _, exact, inside)) in all.iter().enumerate() {
        let body = common::call(&module, i, &|k| format!("word{k}"), &|k, word| match k {
            0 => String::new(),
            _ => format!("found = {word};\n"),
        });
        let words = if i < ONE.len() {
            "uint word0 = word, word1 = 0u;"
        } else {
            RANDOM
        };
        writeln!(
            text,
            "extern \"C\" __global__ void measure{i}(uint first, Counts* out) {{
  Counts own = {{}};
  for (uint k = 0; k < 64; k++) {{
    uint word = first + (blockIdx.x * blockDim.x + threadIdx.x) * 64u + k;
    {words}
    mo_Run run; uint found;
    {}
    double a = __uint_as_float(word0), exact = {exact};
    float nearest = (float)exact, y = __uint_as_float(found);
    own.all++;
    if (__float_as_uint(nearest) == found || (isnan(nearest) && isnan(y))) {{ continue; }}
    own.other++;
    if (!isfinite(nearest) || !isfinite(y)) {{ own.wrong++; continue; }}
    float off = units(y, exact);
    if (off > 1.0f) {{ own.few++; }}
    own.worst = more(own.worst, off, word);
    if ({inside}) {{ own.inside = more(own.inside, off, word); }}
  }}
  atomicAdd(&out->all, own.all); atomicAdd(&out->other, own.other); atomicAdd(&out->few, own.few); atomicAdd(&out->wrong, own.wrong);
  atomicMax(&out->worst, own.worst); atomicMax(&out->inside, own.inside);
}}",
            Language::Cuda.spell(&body)
        )
        .unwrap();
    }
    let loaded = card.compile(compiler, &text, &["-diag-suppress=177,550"]);
    println!(
        "| Function | Not the nearest number | By more than one unit | At most | At most where … | Infinite or no number instead |"
    );
    println!("| --- | --- | --- | --- | --- | --- |");
    // Short pieces, so that others can use the card in between.
    const THREADS: usize = 1 << 18;
    for (i, (ty, mosaic, _, inside)) in all.iter().enumerate() {
        let mut counts = [0u64; 6];
        for first in (0..1u64 << 32).step_by(THREADS * 64) {
            let given = [Given::Value(&[first as u32]), Given::Room(12, 0)];
            let words = loaded.run(&format!("measure{i}"), THREADS, 256, &given);
            for (k, pair) in words[0].chunks(2).enumerate() {
                let word = u64::from(pair[0]) | u64::from(pair[1]) << 32;
                counts[k] = if k == 3 || k == 4 {
                    counts[k].max(word)
                } else {
                    counts[k] + word
                };
            }
        }
        let [all, other, few, worst, there, wrong] = counts;
        let part = |count: u64| match count {
            0 => String::from("none"),
            1..1000 => count.to_string(),
            _ => format!("{:.3} %", count as f64 / all as f64 * 100.0),
        };
        let units = |worst: u64| format!("{:.2}", f32::from_bits((worst >> 32) as u32));
        println!(
            "| `{ty}`: `{mosaic}` | {} | {} | {} | {} where `{inside}` | {} |",
            part(other),
            part(few),
            units(worst),
            units(there),
            part(wrong)
        );
    }
}

/// What one round of a loop does with `a`, which grows a little each time. `sum` is what it gives.
const ROUNDS: &[(&str, &str)] = &[
    ("float", "a.sin()"),
    ("float32", "a.sin()"),
    ("float", "a.exp()"),
    ("float32", "a.exp()"),
    ("float", "a.pow(b)"),
    ("float32", "a.pow(float(b))"),
    ("float", "a.pow(2.4)"),
    ("float32", "a.pow(2.4)"),
    ("float32", "a / b"),
    ("float", "a.sqrt()"),
    (
        "float32",
        "((((((a * b + 0.1) * b + 0.2) * b + 0.3) * b + 0.4) * b + 0.5) * b + 0.6) * b + 0.7",
    ),
];

#[test]
#[ignore = "only measures"]
fn how_long() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let Some(compiler) = compilers.first() else {
        return;
    };
    let module = module(ROUNDS.iter().copied());
    let mut text = module.text.clone();
    for i in 0..ROUNDS.len() {
        let body = common::call(
            &module,
            i,
            &|k| format!("__float_as_uint({})", ["a", "b"][k]),
            &|k, word| match k {
                0 => String::new(),
                _ => format!("sum += __uint_as_float({word});\n"),
            },
        );
        let body = Language::Cuda.spell(&body);
        writeln!(
            text,
            "extern \"C\" __global__ void list{i}(uint count, uint rounds, const float* __restrict__ in, float* __restrict__ out) {{
  uint at = blockIdx.x * blockDim.x + threadIdx.x;
  if (at >= count) {{ return; }}
  float a = in[at], b = a * 0.7f + 0.3f, sum = 0.0f;
  mo_Run run;
  {body}
  out[at] = sum;
}}
extern \"C\" __global__ void loop{i}(uint count, uint rounds, const float* __restrict__ in, float* __restrict__ out) {{
  uint at = blockIdx.x * blockDim.x + threadIdx.x;
  if (at >= count) {{ return; }}
  float a = in[at], b = a * 0.7f + 0.3f, sum = 0.0f;
  mo_Run run;
  for (uint k = 0; k < rounds; k++) {{ {body} a += 0.001f; b += 0.001f; }}
  out[at] = sum;
}}"
        )
        .unwrap();
    }
    let flipped = |option: &str| match option.split_once('=') {
        Some((name, "true")) => format!("{name}=false"),
        Some((name, _)) => format!("{name}=true"),
        None => unreachable!("all have a value"),
    };
    let flipped: Vec<_> = CUDA_OPTIONS.iter().map(|option| flipped(option)).collect();
    let mut sets = vec![vec!["-arch"]; 0];
    let arch = format!("-arch={}", card.architecture);
    sets.push(vec![&arch]);
    sets.extend(flipped.iter().map(|option| vec![arch.as_str(), option]));
    let loaded: Vec<_> = sets
        .iter()
        .map(|more| card.compile(compiler, &text, more))
        .collect();
    const LIST: usize = 1 << 24;
    const LOOP: usize = 1 << 18;
    let input: Vec<_> = (0..LIST)
        .map(|i| (0.01 + (i * 7919 % 65536) as f32 / 11000.0).to_bits())
        .collect();
    let measure = |set: usize, name: &str, count: usize, rounds: u32| {
        let given = [
            Given::Value(&[count as u32]),
            Given::Value(&[rounds]),
            Given::Words(&input[..count]),
            Given::Room(count, 0),
        ];
        loaded[set].time(name, count, 256, &given, 12)
    };
    println!(
        "| Function | In a kernel over {LIST} numbers | Nothing but this | With {} |",
        flipped.join(" | With ")
    );
    println!("| --- | --- | --- |{}", " --- |".repeat(flipped.len()));
    for (i, (ty, mosaic)) in ROUNDS.iter().enumerate() {
        // As many rounds as take about half a millisecond.
        let mut rounds = 32;
        while rounds < 1 << 14 && measure(0, &format!("loop{i}"), LOOP, rounds) < 0.0004 {
            rounds *= 2;
        }
        let mut best = vec![f64::MAX; loaded.len()];
        let mut list = f64::MAX;
        // In turns, so that what others do on the card at the same time disturbs all alike.
        for _ in 0..5 {
            list = list.min(measure(0, &format!("list{i}"), LIST, 1));
            for (set, best) in best.iter_mut().enumerate() {
                *best = best.min(measure(set, &format!("loop{i}"), LOOP, rounds));
            }
        }
        let speed =
            |count: f64, seconds: f64| format!("{:.0} billion a second", count / seconds / 1e9);
        let others: Vec<_> = best[1..]
            .iter()
            .map(|time| format!("{:.2} of the time", time / best[0]))
            .collect();
        println!(
            "| `{ty}`: `{mosaic}` | {} | {} | {} |",
            speed(LIST as f64, list),
            speed(LOOP as f64 * f64::from(rounds), best[0]),
            others.join(" | ")
        );
    }
}
