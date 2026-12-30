//! What can't be on a graphics card and how that is said, and what a shader says about a run that stopped.

mod common;

use std::collections::BTreeSet;

use common::{compile, find};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Optimize, intrinsics};
use mosaic_shader::{
    Language, OnStop, Pixel, Stop, check, is_exact_with_cuda, translate, translate_pixel,
};

#[test]
fn all_cases_can_be_translated() {
    let (program, cases) = common::cases();
    let funcs: Vec<_> = cases.iter().map(|case| case.func).collect();
    for language in Language::ALL {
        let module = translate(&program, &funcs, language).expect("every one could be");
        // The same every time.
        let again = translate(&program, &funcs, language).expect("it was a moment ago");
        assert_eq!(module.text, again.text);
        // Only WGSL gets to NVIDIA's compiler for Vulkan, and what helps there costs time.
        for help in ["mo_keep();", "mo_zero()"] {
            let has_it = module.text.contains(help);
            assert_eq!(has_it, matches!(language, Language::Wgsl), "{help}");
        }
        if let Ok(to) = std::env::var("MOSAIC_WRITE") {
            std::fs::write(format!("{to}/all.{}", language.name()), &module.text).unwrap();
        }
    }
}

/// Only what may be a sum is hidden from the compiler that loses products, because it costs time.
#[test]
fn products_of_data_stay_as_they_are() {
    for (body, hidden) in [
        ("a.wrapping_mul(b).wrapping_mul(b & 255) + int(c) * 3", 0),
        ("(a >> 8) * (int(c) * b)", 0),
        ("(a + 1) * b", 1),
        ("(a ^ b).wrapping_mul(b.wrapping_sub(a))", 2),
    ] {
        let source = format!("export func it(a: int, b: int, c: uint8) -> int = {body}\n");
        let program = compile(&source);
        let text = |language| {
            let module = translate(&program, &[find(&program, "it")], language);
            module.expect("a card can do it").text
        };
        assert_eq!(
            text(Language::Wgsl).matches("mo_zero()").count(),
            hidden,
            "{body}"
        );
        assert!(!text(Language::Metal).contains("mo_zero()"));
    }
}

/// `mosaic_spirv` makes SPIR-V of the GLSL for pictures.
#[test]
fn pictures_hide_factors_too() {
    let source = "export func it(at: Point, size: Size) -> Color {
        let x = (at.x / 1px).floor() + 8
        return #ffffff.faded(1% * (x.wrapping_mul(x) & 15))
    }\nimport std.drawing.{Point, Size}";
    let program = compile(source);
    let pixel =
        Pixel::new(&program, find(&program, "it"), OnStop::Magenta).expect("a card can do it");
    assert_eq!(pixel.glsl[1].matches("^ int(mo_zero())").count(), 2);
    assert!(pixel.glsl[1].contains("#define mo_zero() 0u\n"));
    assert!(!pixel.metal.contains("mo_zero()"));
}

/// A program in which the function `it` has something that no graphics card can do, what the message has to say, and the source it has to
/// be at.
const REFUSED: &[(&str, &str, &str)] = &[
    ("export func it(a: int) -> string = \"a\"", "text", "\"a\""),
    ("export func it(a: string) -> int = 1", "text", "a"),
    ("export func it(a: int) -> int = \"{a}\".count", "text", ""),
    ("export func it(a: int64) -> int = 1", "`int64`", "a"),
    ("export func it(a: uint64) -> int = 1", "`uint64`", ""),
    (
        "export func it(a: int) -> int = if int64(a) > 1 { 1 } else { 2 }",
        "`int64`",
        "",
    ),
    ("export func it(a: ByteSize) -> int = 1", "`ByteSize`", ""),
    ("export func it(a: int?) -> int = a ?? 1", "an optional", ""),
    (
        "export func it(a: List<int>) -> int = a.count",
        "a list",
        "",
    ),
    (
        "export func it(a: int) -> int = List.filled(a, 1).count",
        "a list",
        "",
    ),
    (
        "export func it(a: int) -> int {\n  var xs = [a]\n  xs.push(a)\n  return xs[0]\n}",
        "",
        "xs.push(a)",
    ),
    (
        "export func it(a: int) -> int = [1, 2].map(x => x * a)[0]",
        "",
        "",
    ),
    ("export func it(a: Map<int, int>) -> int = 1", "a `Map`", ""),
    ("export func it(a: Set<int>) -> int = 1", "a `Set`", ""),
    (
        "export func it(f: (int) -> int) -> int = f(1)",
        "a function value",
        "",
    ),
    (
        "export enum E { case one(int), case two }\nexport func it(e: E) -> int = 1",
        "the enum `E`",
        "",
    ),
    (
        "export func it(a: int) -> int {\n  var b = a\n  while b > 3 { b -= 1 }\n  return b\n}",
        "`while`",
        "while b > 3 { b -= 1 }",
    ),
    (
        "export func it(a: int) -> int = if a < 1 { 1 } else { it(a - 1) }",
        "a call of `it` inside of itself",
        "it(a - 1)",
    ),
    // Reads a service, which only components can.
    (
        "component C {\n  consume clock\n  func it(a: int) -> bool = clock.now() == clock.now()\n  Text(\"{it(1)}\")\n}",
        "",
        "",
    ),
    (
        "export func it(a: int) -> int {\n  print(\"{a}\")\n  return a\n}",
        "",
        "",
    ),
];

#[test]
fn everything_else_is_refused() {
    for (source, what, place) in REFUSED {
        let program = compile(source);
        let name = if source.starts_with("component") {
            "C.it"
        } else {
            "it"
        };
        let problems = check(&program, find(&program, name));
        assert!(!problems.is_empty(), "nothing is said about\n{source}");
        for problem in &problems {
            println!("{}\n  {}", problem.message, problem.notes.join(" "));
            assert_eq!(problem.code, "gpu.unsupported");
            assert!(
                problem
                    .message
                    .ends_with(" can't be used on a graphics card")
            );
            assert!(!problem.notes.is_empty());
        }
        let first = &problems[0];
        assert!(
            first.message.contains(what),
            "{} for\n{source}",
            first.message
        );
        let at = &source[first.span.start as usize..first.span.end as usize];
        assert!(place.is_empty() || at == *place, "at `{at}` for\n{source}");
        for language in Language::ALL {
            let refused = translate(&program, &[find(&program, name)], language);
            assert_eq!(refused.expect_err("it was refused").len(), problems.len());
        }
    }
}

#[test]
fn a_problem_says_which_calls_lead_there() {
    let source = "func inner(a: int) -> int = \"{a}\".count
func middle(a: int) -> int = inner(a) + 1
export func it(a: int) -> int = middle(a * 2)";
    let program = compile(source);
    let problems = check(&program, find(&program, "it"));
    let calls: Vec<_> = problems[0]
        .labels
        .iter()
        .map(|label| &source[label.span.start as usize..label.span.end as usize])
        .collect();
    assert_eq!(calls, ["inner(a)", "middle(a * 2)"]);
}

#[test]
fn a_stop_says_why_and_where() {
    let source = "export func it(a: int) -> int {
  if a > 3 { panic(\"no more than 3\") }
  return 6 / a
}";
    let program = compile(source);
    let module = translate(&program, &[find(&program, "it")], Language::Wgsl).unwrap();
    let all: Vec<_> = (0..=u32::from(u16::MAX))
        .filter_map(|n| module.stop(n))
        .collect();
    let panic = all
        .iter()
        .find(|s| s.message.is_some())
        .expect("there is one");
    assert_eq!(panic.message.unwrap().as_str(), "no more than 3");
    assert!(all.iter().any(|s| s.reason == Stop::Panic));
    let division = all
        .iter()
        .find(|s| s.reason == Stop::DivideByZero && s.message.is_none());
    let span = division.expect("there is one").span;
    assert_eq!(&source[span.start as usize..span.end as usize], "6 / a");
    assert!(module.stop(0).is_none());
}

/// In how many of the loops a round can skip everything, how many can only be left, and the loops.
/// Loops, and how the shader counts them. In the order of the text:
/// - `end`: a look at the count in each round that can end the loop, and adds the round. `skip` goes to the last number and skips the rest instead.
/// - `+8`: so many rounds are added.
/// - `leave`: a look that can end the function. `last` is the one before it ends anyway.
const LOOPS: &str = "
  for i in 0..<9 { for j in 0..<9 { n += i } }
  for i in 0..<255 { for j in 0..<255 { n += i ^ j } }
  for i in 0..<65536 { n += i & 1 }
end last  for i in 0..<65537 { n += i & 1 }
+1 end +255 last  for i in 0..<256 { for j in 0..<255 { n += i ^ j } }; for i in 0..<1 { n += i }
end last  for i in 0..<a { n += i }
end last  for i in 0..<a { if n == i { break } }
end +2 last  for i in 0..<a { for j in [1, 2] { n += j } }
end +90 last  for i in 0..<a { for j in 0..<9 { for k in 0..<9 { n += k } } }
end +1024 last  for i in 0..<a { for j in 0..<9 { n += j }; for j in 0..<1015 { n += j } }
end +1025 leave last  for i in 0..<a { for j in 0..<9 { n += j }; for j in 0..<1016 { n += j } }
end end +8 last  for i in 0..<a { for j in 0..<1000 { for k in 0..<8 { n += k } } }
end +9 +4 last  for i in 0..<a { for j in 0..<9 { n += j; if n == j { for k in 0..<4 { n += k } } } }
end +4 +5 last  for i in 0..<a { if i == n { for j in 0..<4 { n += j } } else { for j in 0..<5 { n += j } } }
end +9 +8 last  for i in 0..<a { for j in 0..<9 { n += j }; if n == i { continue }; for j in 0..<8 { n += j } }
end +9 +8 last  for i in 0..<a { for j in 0..<9 { n += j }; if n == i { break }; for j in 0..<8 { n += j } }
skip +1 last  for i in 0..<a { for j in 0..<9 { if n == j { break } } }
skip +9 +8 last  for i in 0..<a { for j in 0..<9 { for k in 0..<8 { n += k }; if n == j { break } }; for j in 0..<8 { n += j } }
skip end last  for i in 0..<a { for j in 0..<(i & 3) { n += j } }
skip skip end last  for i in 0..<9 { for j in 0..<9 { for k in 0..<a { n += k } } }
skip  for i in 0..<9 { for j in 0..<9 { if j == i { break } } }
skip +1 last last  for i in 0..<a { for j in 0..<9 { if n == j { return i } } }
skip end last  for i in 1..a { for j in 0..(i & 3) { n += j } }
+3000 leave leave end last  for i in 0..<1000 { n += i }; for i in 0..<1000 { n += i }; for i in 0..<1000 { n += i }; for i in 0..<a { n += i }";

fn how_it_counts(text: &str) -> String {
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("if (!mo_round(") {
            let is_end = line.ends_with("{ break; }");
            found.push(if is_end { "end" } else { "skip" }.to_owned());
        } else if let Some(rounds) = line.strip_prefix("run.rounds = run.rounds + ") {
            found.push(format!("+{}", rounds.trim_end_matches("u;")));
        } else if line.starts_with("if (mo_too_long(") {
            found.push("leave".into());
        } else if line.starts_with("mo_too_long(") {
            found.push("last".into());
        }
    }
    found.join(" ")
}

/// What always takes place is added at once, and nothing is counted if there can't be too many rounds. A round whose loops can end anywhere can
/// skip everything, which `masked_end` in `cases.mos` needs on a card of NVIDIA.
#[test]
fn loops_count_their_rounds() {
    for line in LOOPS.lines().skip(1) {
        let (expected, loops) = line.split_once("  ").expect("two parts");
        let program = compile(&format!(
            "export func it(a: int) -> int {{ var n = a; {loops}; return n }}"
        ));
        for language in Language::ALL {
            let module = translate(&program, &[find(&program, "it")], language).expect(loops);
            let (_, own) = module.text.split_once("f0_it(").expect("the function");
            assert_eq!(how_it_counts(own), expected, "{loops}\n{}", module.text);
        }
    }
}

#[test]
fn shaders_need_a_position_a_size_and_a_color() {
    let refused = |source: &str, why: &str| {
        let program = compile(source);
        let problems = Pixel::new(&program, find(&program, "it"), OnStop::Clear).expect_err(source);
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].code, "gpu.unsupported");
        assert!(problems[0].notes.join("").contains(why), "{problems:?}");
    };
    let form = "pixel(at: Point, size: Size) -> Color";
    refused(
        "export func it(at: Point) -> Color = #ffffff\nimport std.drawing.{Point}",
        form,
    );
    refused(
        "export func it(at: Point, size: Size) -> int = 1\nimport std.drawing.{Point, Size}",
        form,
    );
    refused(
        "export func it(at: int, size: Size) -> Color = #ffffff\nimport std.drawing.{Size}",
        form,
    );
}

#[test]
fn only_effects_see_what_is_behind() {
    let program = common::effect::effects();
    for name in ["Waves.pixel", "same", "larger"] {
        let func = find(&program, name);
        assert_eq!(check(&program, func).len(), 0);
        let pixel = Pixel::new(&program, func, OnStop::Clear).expect(name);
        assert!(pixel.is_effect && pixel.metal.contains("t0") && pixel.glsl[1].contains("t0"));
        let problems = [
            translate(&program, &[func], Language::Wgsl).expect_err(name),
            mosaic_shader::Kernel::new(&program, func, &[true; 3]).expect_err(name),
        ];
        for problems in problems {
            assert_eq!(problems[0].code, "gpu.unsupported");
            assert!(
                problems[0].notes.join("").contains("effect"),
                "{problems:?}"
            );
        }
    }
}

#[test]
fn whole_lists_are_only_read() {
    for (source, each, what) in [
        (
            "export func it(at: int, all: List<int>) -> bool = all == [at]",
            [true, false],
            "comparing",
        ),
        (
            "export func it(at: int, all: List<int>) -> int { var own = all; own[at] = 2; return own[0] }",
            [true, false],
            "a change of",
        ),
        (
            "export func it(at: int, all: List<int>) -> List<int> = all",
            [true, false],
            "it",
        ),
        (
            "export func it(at: int, all: List<int>) -> int = all[at]",
            [true, true],
            "it",
        ),
        (
            "export func it(at: int, all: List<string>) -> int = all.count",
            [true, false],
            "text",
        ),
        (
            "export func it(at: int, all: List<int>) -> int = all.concat([1]).count",
            [true, false],
            "list.concat",
        ),
    ] {
        let program = common::compile(source);
        let func = find(&program, "it");
        let problems = mosaic_shader::Kernel::new(&program, func, &each).expect_err(source);
        assert_eq!(problems[0].code, "gpu.unsupported");
        assert!(problems[0].message.contains(what), "{problems:?}");
    }
}

/// Compilers for cards need not find out themselves that nothing gets there, and one of them crashed.
#[test]
fn arms_that_nothing_reaches_are_left_out() {
    let source = "export func it(a: int) -> int = match a {
  case 1 => 10
  case n if n == 2 => 20
  case n => n ^ 5
  case 3 => 12345
  case _ => 23456
}
export enum Nothing { }
export func nobody(n: Nothing) -> int = match n { }";
    let program = compile(source);
    let funcs = ["it", "nobody"].map(|name| find(&program, name));
    for language in Language::ALL {
        let module = translate(&program, &funcs, language).expect("both only choose");
        assert!(module.text.contains("20"), "{}", module.text);
        for left_out in ["12345", "23456"] {
            assert!(!module.text.contains(left_out), "{}", module.text);
        }
    }
}

/// Tests with CUDA compare the bits of what is said to be exact there.
#[test]
fn what_is_exact_with_cuda() {
    let (_, cases) = common::cases();
    for case in &cases {
        if case.name.ends_with("_f32") {
            assert!(case.exact_with_cuda, "{} isn't", case.name);
        }
    }
    let source = "export struct Light { red: float32, green: float32 }
export struct Place { at: px, light: Light }
const gamma: float = 2.4
func twice(a: float) -> float = a * 2.0
func half(a: float32) -> float32 = a * 0.5
extend float32 {
  func pow() -> float32 = self * self
  func abs(more: float) -> float32 = (float(self) * 3.0 + more).to_float32()
}
";
    for (is_exact, func) in [
        (true, "it(a: int, b: uint8) -> int = a * int(b)"),
        (true, "it(a: Color, b: Color) -> bool = a == b"),
        (
            true,
            "it(a: Light, by: float32) -> Light = Light(half(a.red), a.green * by)",
        ),
        (
            true,
            "it(a: List<float32>, at: int) -> float32 = a[at] + a[at + 1]",
        ),
        (
            true,
            "it(a: float32, b: float32) -> float32 = a.pow(float(b)) + a.pow(1.0 / gamma)",
        ),
        (
            true,
            "it(a: float32, b: uint8) -> float32 = a.pow(-float(b)) + float(b).to_float32()",
        ),
        (
            true,
            "it(a: int) -> float32 = float(a).to_float32() * 0.1.to_float32()",
        ),
        (
            true,
            "it(a: float32) -> int = if float(a) < 0.5 { float(a).floor() } else { 1 }",
        ),
        // 0.1 is another number with 32 bits, and so are most of these.
        (false, "it(a: float32) -> bool = float(a) <= 0.1"),
        (false, "it(a: float32, b: int) -> float32 = a.pow(float(b))"),
        (
            false,
            "it(a: float32) -> float32 = (float(a) * 3.0 + 0.1).to_float32()",
        ),
        (
            true,
            "it(a: float32, b: float32) -> float32 = a.multiply_add(b, 0.1)",
        ),
        (
            false,
            "it(a: float32, b: float32) -> float = float(a).multiply_add(float(b), 0.5)",
        ),
        // What is made of constants has 64 bits there too, but only until it meets something else.
        (
            true,
            "it(a: float32) -> float32 = a + (1.1 - 0.7).to_float32()",
        ),
        (
            true,
            "it(a: float32) -> float32 = (float(a) * (gamma - 1.4 + 2.0)).to_float32()",
        ),
        (
            false,
            "it(a: float32) -> float32 = (float(a) * (1.1 - 0.7)).to_float32()",
        ),
        (
            false,
            "it(a: float32) -> float32 = twice(float(a)).to_float32()",
        ),
        // The first is the same number with 32 bits, and the others aren't.
        (
            true,
            "it(a: float32) -> float32 {\n  let b = float(a)\n  return b.to_float32()\n}",
        ),
        (
            false,
            "it(a: float32) -> float32 {\n  let b = float(a) * 3.0\n  return b.to_float32()\n}",
        ),
        (
            false,
            "it(a: float32) -> float32 {\n  var b = float(a)\n  b *= 3.0\n  return b.to_float32()\n}",
        ),
        // Rounding once more changes nothing, but only after one step.
        (
            true,
            "it(a: float32) -> float32 = (float(a) * 3.0).to_float32()",
        ),
        (
            false,
            "it(a: float32) -> float32 = (float(a) * 3.0 + 1.0).to_float32()",
        ),
        (false, "it(a: float32) -> int = (float(a) * 3.0).round()"),
        (false, "it(a: float) -> int = 1"),
        (false, "it(a: Place) -> float32 = a.light.red"),
        (
            false,
            "it(a: float32) -> float32 = a.pow(2.4) + float(a).sin().to_float32()",
        ),
        (false, "it(a: Color, b: Color) -> Color = a.covered(b)"),
        (false, "it(a: Color, b: Color) -> Color = a.mix(b)"),
        // The library's `abs` is exact, and this one isn't.
        (true, "it(a: float32) -> float32 = a.pow() + a.abs()"),
        (false, "it(a: float32) -> float32 = a.abs(more: 1.0)"),
    ] {
        let program = compile(&format!("{source}export func {func}"));
        let it = find(&program, "it");
        assert_eq!(is_exact_with_cuda(&program, it), is_exact, "{func}");
    }
}

/// Release builds make shaders of what the optimizer leaves, and it puts small functions in the place of their calls.
#[test]
fn what_is_exact_with_cuda_stays_so_when_optimized() {
    let source =
        "export func it(a: float32, b: float32) -> (float32, float32, float32, bool, bool) =
  (a.sqrt(), a.floored(), a.abs(), a.is_nan(), a.compare(b) == .less)";
    let mut calls = Vec::new();
    for favor in [Optimize::Speed, Optimize::Balanced, Optimize::Size] {
        let options = OptOptions {
            keep_unused: true,
            ..OptOptions::release(favor)
        };
        let program = opt(compile(source), &options);
        let it = find(&program, "it");
        let module = translate(&program, &[it], Language::Cuda).expect("it only computes");
        assert!(
            is_exact_with_cuda(&program, it),
            "{favor:?}\n{}",
            module.text
        );
        calls.push(module.text.matches("_sqrt(").count());
    }
    assert!(calls.contains(&0), "`sqrt` is a call everywhere: {calls:?}");
    let (program, mut cases) = common::cases();
    let before: Vec<_> = cases.iter().map(|case| case.exact_with_cuda).collect();
    common::optimized(program, &mut cases);
    for (case, was_exact) in cases.iter().zip(before) {
        assert!(case.exact_with_cuda || !was_exact, "{} isn't", case.name);
    }
}

/// On the processor, the exponent of `float32.pow` has 64 bits, and the function for CUDA takes all of them. Angles are those of the card there,
/// also in release builds: the optimizer doesn't put the library's small functions in the place of their calls when a program has a kernel.
#[test]
fn cuda_has_some_functions_of_its_own() {
    let source = "const gamma: float = 2.4
export func it(a: float32) -> (float32, float32, float32) = (a.pow(1.0 / gamma), a.pow(-0.1), a.pow(0.5))
export func angles(a: float, b: float) -> (deg, deg, deg, deg) = (a.asin(), a.acos(), a.atan(), a.atan2(b))
export kernel turned(at: int, angles: List<float>) -> float { reference = angles[at].atan().radians() }";
    let program = compile(source);
    let options = OptOptions {
        keep_unused: true,
        ..OptOptions::release(Optimize::Speed)
    };
    for program in [program.clone(), opt(program, &options)] {
        let funcs = ["it", "angles"].map(|name| find(&program, name));
        let text = |language| {
            let module = translate(&program, &funcs, language);
            module.expect("both only compute").text
        };
        let (cuda, metal) = (text(Language::Cuda), text(Language::Metal));
        for exponent in ["0.4166666666666667", "(-0.1)", "0.5f"] {
            let call = format!("mo_pow_float32(a_l0, {exponent})");
            assert!(cuda.contains(&call), "{call} isn't in\n{cuda}");
        }
        for call in ["mo_asin(a_", "mo_acos(a_", "mo_atan(a_", "mo_atan2(a_"] {
            assert!(cuda.contains(call), "{call} isn't in\n{cuda}");
            assert!(!metal.contains(call), "{call} is in\n{metal}");
        }
        assert!(metal.contains("mo_pow(a_l0, 0.5f)"), "{metal}");
        assert!(!metal.contains("_float32"), "{metal}");
    }
}

/// `mosaic_c` makes C of the text for CUDA of a pixel. It knows these words, and none else that C doesn't have.
#[test]
fn text_of_a_pixel_for_cuda_is_almost_c() {
    const KNOWN: &[&str] = &[
        "__device__",
        "__float_as_uint",
        "__fsqrt_rn",
        "__mulhi",
        "__uint_as_float",
    ];
    let (program, cases) = common::cases();
    for case in &cases {
        let module = translate_pixel(&program, case.func, Language::Cuda);
        let text = module.expect("every one could be").text;
        for word in text.split(|c: char| !c.is_ascii_alphanumeric() && !"_.".contains(c)) {
            let is_known = !word.starts_with("__") || KNOWN.contains(&word);
            assert!(is_known && word != "double", "`{word}` is in\n{text}");
            let has_point = word.starts_with(|c: char| c.is_ascii_digit()) && word.contains('.');
            assert!(
                !has_point || word.ends_with(['f', 'e']),
                "{word} in\n{text}"
            );
        }
        let mut names = BTreeSet::new();
        for line in text.lines().filter(|line| line.starts_with("__device__")) {
            let head = line.strip_prefix("__device__ static inline ");
            let name = head.and_then(|head| head.split('(').next());
            assert!(name.is_some() && names.insert(name), "{line}");
        }
    }
}

/// `fma` only where the language promises that it rounds once. In a program for C the function has no body any more.
#[test]
fn multiply_add_is_rounded_once() {
    let program = compile(
        "export func short(a: float32, b: float32) -> float32 = a.multiply_add(b, 0.5)
export func long(a: float, b: float) -> float = a.multiply_add(b, 0.5)
",
    );
    let funcs = ["short", "long"].map(|name| find(&program, name));
    let mut for_c = program.clone();
    intrinsics::leave_to_machine(&mut for_c);
    for language in Language::ALL {
        let text = |program| {
            translate(program, &funcs, language)
                .expect("both can be")
                .text
        };
        let found = text(&program);
        assert_eq!(found, text(&for_c));
        // Each is defined once and called once.
        assert_eq!(found.matches(" mo_multiply_add(").count(), 2, "{found}");
        let exact = " mo_multiply_add_float32(";
        assert_eq!(found.matches(exact).count(), 2, "{found}");
        let instruction = match language {
            Language::Metal => "return fma(a, b, c);",
            Language::Cuda => "return fmaf(a, b, c);",
            Language::Glsl | Language::Wgsl | Language::Hlsl => {
                assert!(!found.contains("fma"), "{found}");
                continue;
            }
        };
        assert_eq!(found.matches(instruction).count(), 2, "{found}");
    }
}

/// Microsoft's older compiler refuses to change an item of a list in a structure if it only knows the position when the program runs.
#[test]
fn lists_that_change_are_in_arrays_in_hlsl() {
    let source = "struct Row { cells: (int, int), sum: int }
export func it(a: int, b: int) -> int {
  var xs = [a, b, 0]
  var rows = [Row(cells: (a, b), sum: 0), Row(cells: (b, a), sum: 1)]
  let before = xs
  xs[a & 1] = b
  rows[b & 1].sum += xs[a & 1]
  return rows[a & 1].sum + before[b & 1]
}";
    let program = compile(source);
    let text = |language| {
        let module = translate(&program, &[find(&program, "it")], language);
        module.expect("it only computes").text
    };
    let (hlsl, glsl) = (text(Language::Hlsl), text(Language::Glsl));
    let has = |text: &str, name: &str, path: &str| {
        let mut uses = text.split(name).skip(1);
        uses.any(|rest| {
            let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            rest.starts_with(path)
        })
    };
    for name in ["xs_l", "rows_l"] {
        assert!(has(&hlsl, name, "[0].at[t"), "{hlsl}");
        assert!(!has(&hlsl, name, ".at["), "{hlsl}");
        assert!(has(&glsl, name, ".at[t"), "{glsl}");
    }
    assert!(has(&hlsl, "before_l", ".at[t"), "{hlsl}");
}
