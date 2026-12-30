//! Kernels of every function that the tests of `mosaic_shader` have, and of random ones, and all shaders for pictures.
//!
//! `spirv-val` of the SDK of Vulkan reads the result, if it is there. `SPIRV_VAL` says where, if it isn't in the usual places. `MOSAIC_WRITE` is a folder
//! for all modules.

#[path = "../../mosaic_shader/tests/common/mod.rs"]
mod common;

use std::collections::HashSet;
use std::io::Write;
use std::process::{Command, Stdio};

use common::effect::{effects, with_layer};
use common::random::{random_cases, seeds};
use common::{Case, cases};
use mosaic_ir::Program;
use mosaic_shader::{Kernel, OnStop, Pixel};

/// The instructions of a module: the number of each, and all its words.
fn instructions(words: &[u32]) -> Vec<(u16, &[u32])> {
    assert_eq!(words[0], 0x0723_0203, "every module begins with this");
    let (mut rest, mut all) = (&words[5..], Vec::new());
    while let Some(first) = rest.first() {
        let (instruction, more) = rest.split_at((first >> 16) as usize);
        all.push((*first as u16, instruction));
        rest = more;
    }
    all
}

const FLOAT_TYPE: u16 = 22;
const DECORATE: u16 = 71;
/// Sums, differences and products.
const EXACT: [u16; 3] = [129, 131, 133];
/// Quotients and two kinds of remainders.
const DIVISIONS: [u16; 3] = [136, 140, 141];
/// Functions of the extension with mathematics, and the last of those with angles, powers and roots, which begin with number 11.
const EXTENDED: u16 = 12;
const LAST_ROOT: u32 = 34;

/// What a module asks for: to keep NaN and the sign of zero, and to round to the nearest.
fn abilities(words: &[u32]) -> (bool, bool) {
    let has = |ability: u32| {
        let all = instructions(words);
        let asks = all.iter().any(|(_, i)| **i == [2 << 16 | 17, ability]);
        let mode = all
            .iter()
            .any(|(op, i)| *op == 16 && i[2..] == [ability - 5, 32]);
        assert_eq!(asks, mode);
        asks
    };
    (has(4466), has(4467))
}

/// Looks whether a kernel asks for what it needs.
fn asks_for_enough(name: &str, words: &[u32]) {
    let all = instructions(words);
    let has = |ops: &[u16]| all.iter().any(|(op, _)| ops.contains(op));
    let (keeps, rounds) = abilities(words);
    assert_eq!(keeps, has(&[FLOAT_TYPE]), "{name}");
    // A division and this together end the program that gives them to the driver of NVIDIA. Tangents have one.
    let is_angle = |(op, i): &(u16, &[u32])| *op == EXTENDED && (11..=LAST_ROOT).contains(&i[4]);
    assert!(
        !rounds || !has(&DIVISIONS) && !all.iter().any(is_angle),
        "{name}"
    );
}

/// Looks whether a module is right.
fn validate(name: &str, words: &[u32]) {
    let all = instructions(words);
    let marked: Vec<u32> = all
        .iter()
        .filter(|(op, i)| *op == DECORATE && i[2] == 42)
        .map(|(_, i)| i[1])
        .collect();
    for (op, i) in &all {
        if EXACT.contains(op) {
            assert!(marked.contains(&i[2]), "{name}");
        }
    }
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    if let Ok(to) = std::env::var("MOSAIC_WRITE") {
        std::fs::write(format!("{to}/{name}.spv"), &bytes).expect("a folder");
    }
    let tool = std::env::var_os("SPIRV_VAL").unwrap_or("spirv-val".into());
    let tool = Command::new(tool)
        .args(["--target-env", "vulkan1.1", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut tool) = tool else {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| eprintln!("not everything is tested: spirv-val isn't there"));
        return;
    };
    tool.stdin.take().unwrap().write_all(&bytes).unwrap();
    let result = tool.wait_with_output().unwrap();
    assert!(result.status.success(), "{name}: {result:?}");
}

/// Every function with lists as its arguments, and with a list and one value for all.
fn translate(program: &Program, cases: &[Case]) -> usize {
    let mut count = 0;
    for case in cases {
        let params = program.funcs[case.func].params as usize;
        for all in [true, false] {
            let each: Vec<_> = (0..params).map(|i| all || i == 0).collect();
            let Ok(kernel) = Kernel::new(program, case.func, &each) else {
                continue;
            };
            let words = mosaic_spirv::kernel(&kernel.wgsl)
                .unwrap_or_else(|why| panic!("{}: {why}", case.name));
            asks_for_enough(&case.name, &words);
            validate(&case.name, &words);
            count += 1;
        }
    }
    count
}

#[test]
fn kernels_are_right() {
    let (program, cases) = cases();
    let count = translate(&program, &cases);
    println!("{count} kernels");
    assert!(count > 200);
}

#[test]
fn random_kernels_are_right() {
    for seed in seeds() {
        let (program, cases) = random_cases(seed, 60, true);
        assert!(translate(&program, &cases) > 60, "seed {seed}");
    }
}

/// Every function that can be one, with and without pictures, and effects.
#[test]
fn shaders_for_pictures_are_right() {
    let programs = [
        common::compile(include_str!("../../mosaic_shader/tests/pixel.mos")),
        effects(),
        with_layer(include_str!("../../mosaic_gpu/tests/programs.mos")),
    ];
    let (mut all, mut effects, mut reads) = (0, 0, 0);
    for program in &programs {
        for (func, decl) in program.funcs.iter_enumerated() {
            let Ok(pixel) = Pixel::new(program, func, OnStop::Magenta) else {
                continue;
            };
            let name = decl.name.as_str();
            let texts = [0, 1].map(|i| pixel.glsl[i].as_str());
            let [corners, pixels] =
                mosaic_spirv::pixel(texts).unwrap_or_else(|why| panic!("{name}: {why}"));
            // Every card takes these.
            assert_eq!(abilities(&corners), (false, false), "{name}");
            assert_eq!(abilities(&pixels), (false, false), "{name}");
            validate(&format!("{name}-corners"), &corners);
            validate(name, &pixels);
            all += 1;
            effects += usize::from(pixel.is_effect);
            reads += usize::from(pixel.pictures > 0);
        }
    }
    println!("{all} shaders, {effects} of them effects, {reads} read pictures");
    assert!(all >= 10 && effects >= 5 && reads >= 1);
}

/// Only what is exact anyway asks for a way to round, and only if something is rounded.
#[test]
fn what_modules_ask_for() {
    let kernel = |function: &str| {
        let program = common::compile(function);
        let made = Kernel::new(&program, common::find(&program, "f"), &[true]).unwrap();
        mosaic_spirv::kernel(&made.wgsl).unwrap()
    };
    let float = |body: &str| {
        abilities(&kernel(&format!(
            "export func f(x: float32) -> float32 = {body}"
        )))
    };
    assert_eq!(
        abilities(&kernel("export func f(x: int) -> int = x / 3")),
        (false, false)
    );
    // A remainder is computed with integers.
    for exact in ["x * 2 + 1", "x - 1", "x.abs() * x"] {
        assert_eq!(float(exact), (true, true), "{exact}");
    }
    for chosen in ["x", "x.abs()", "max(x, 3)", "x % 3"] {
        assert_eq!(float(chosen), (true, false), "{chosen}");
    }
    assert_eq!(
        abilities(&kernel("export func f(x: float) -> int = x.round()")),
        (true, true)
    );
    for other in ["x / 3", "x.sqrt()", "x.sin()"] {
        assert_eq!(float(other), (true, false), "{other}");
    }
    assert_eq!(
        abilities(&kernel("export func f(x: float) -> float = x.tan()")),
        (true, false)
    );
}

/// Only branches that change something need one, and what follows in a round behind something that may leave it.
#[test]
fn where_barriers_are() {
    let count = |body: &str| {
        let text = format!(
            "@group(0) @binding(0) var<storage, read_write> out: array<i32>;
            var<private> stopped: i32;
            fn add(to: ptr<function, i32>) {{ *to += 1; }}
            fn f(x: i32) -> i32 {{ var s = x; var y = x; {body} return s + y; }}
            @compute @workgroup_size(64) fn mo_main(@builtin(global_invocation_id) id: vec3<u32>) {{
                out[id.x] = f(i32(id.x)) + stopped;
            }}"
        );
        let words = mosaic_spirv::kernel(&text).unwrap_or_else(|why| panic!("{body}: {why}"));
        validate("barriers", &words);
        let all = instructions(&words);
        let barriers = all.iter().filter(|(op, _)| *op == mosaic_spirv::BARRIER);
        let count = barriers.count();
        // `spirv-val` doesn't miss this, but the specification wants it.
        let ability = [2 << 16 | 17, mosaic_spirv::SUBGROUPS];
        let asks = all.iter().any(|(_, instruction)| *instruction == ability);
        assert_eq!(asks, count > 0, "{body}");
        count
    };
    for (body, right) in [
        ("s = s * 3; y = s + 1;", 0),
        ("if x > 3 { s = s * 3; y = s + 1; }", 1),
        ("if x > 3 { s = s * 3; } else { y = s + 1; }", 2),
        ("if x > 3 { if x > 5 { s = y; } }", 2),
        ("if x > 3 { add(&s); }", 1),
        ("if x > 3 { return s; }", 1),
        ("if x > 3 { return 7; }", 0),
        ("if x > 3 { stopped = 1; }", 0),
        (
            "switch x { case 1: { s = y; } case 2: { return 7; } default: { y = s; } }",
            2,
        ),
        // The round itself, because it only happens if `i` is less.
        ("for (var i = 0; i < x; i++) { s = s * 3; }", 1),
        (
            "for (var i = 0; i < x; i++) { s = s * 3; if s > 9 { continue; } y = s; }",
            2,
        ),
        ("for (var i = 0; i < x; i++) { if s > 9 { break; } }", 0),
        (
            "for (var i = 0; i < x; i++) { if s > 9 { if y > 9 { break; } s = y; } y = s; }",
            4,
        ),
    ] {
        assert_eq!(count(body), right, "{body}");
    }
    // There is no integer in this one, which the barrier needs.
    let text = "@compute @workgroup_size(64) fn mo_main() { var s = 1.0; if s > 0.5 { s = 2.0; } }";
    validate("floats", &mosaic_spirv::kernel(text).unwrap());
}

/// The compiler of NVIDIA loses products of sums: see the README of `mosaic_shader`. Factors are hidden with a 0 that it can't know.
#[test]
fn factors_are_hidden() {
    const LOAD: u16 = 61;
    const PART: u16 = 81;
    /// The same bits with another type.
    const CAST: u16 = 124;
    const XOR: u16 = 198;
    let program = common::compile(
        "export func pixel(at: Point, size: Size) -> Color {
            let x = (at.x / 1px).floor() + 8
            return if x.wrapping_mul(x) & 64 == 0 { #ffffff } else { #000000 }
        }\nimport std.drawing.{Point, Size}",
    );
    let func = common::find(&program, "pixel");
    let pixel = Pixel::new(&program, func, OnStop::Magenta).unwrap();
    let texts = [0, 1].map(|i| pixel.glsl[i].as_str());
    let [_, words] = mosaic_spirv::pixel(texts).unwrap();
    validate("factors", &words);
    // What comes from memory, and what it is mixed with.
    let (mut read, mut zeros, mut factors) = (HashSet::new(), HashSet::new(), 0);
    for (op, i) in instructions(&words) {
        match op {
            LOAD => _ = read.insert(i[2]),
            PART | CAST if read.contains(&i[3]) => _ = read.insert(i[2]),
            CAST if zeros.contains(&i[3]) => _ = zeros.insert(i[2]),
            XOR if zeros.contains(&i[4]) => factors += 1,
            XOR if read.contains(&i[3]) => _ = zeros.insert(i[2]),
            _ => {}
        }
    }
    assert_eq!(factors, 2);
}

#[test]
fn mistakes_have_a_place() {
    let error = mosaic_spirv::kernel("fn f() -> i32 { return true; }").unwrap_err();
    assert!(error.contains("wgsl:1:"), "{error}");
}
