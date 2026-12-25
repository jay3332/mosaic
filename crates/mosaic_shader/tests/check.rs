//! What can't be on a graphics card and how that is said, and what a shader says about a run that stopped.

mod common;

use common::{compile, find};
use mosaic_shader::{Language, OnStop, Pixel, Stop, check, translate};

#[test]
fn all_cases_can_be_translated() {
    let (program, cases) = common::cases();
    let funcs: Vec<_> = cases.iter().map(|case| case.func).collect();
    for language in Language::ALL {
        let module = translate(&program, &funcs, language).expect("every one could be");
        // The same every time.
        let again = translate(&program, &funcs, language).expect("it was a moment ago");
        assert_eq!(module.text, again.text);
        // Only WGSL gets to NVIDIA's compiler for Vulkan, and a branch that stays one costs time.
        let is_kept = module.text.contains("mo_keep();");
        assert_eq!(is_kept, matches!(language, Language::Wgsl));
        if let Ok(to) = std::env::var("MOSAIC_WRITE") {
            std::fs::write(format!("{to}/all.{}", language.name()), &module.text).unwrap();
        }
    }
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
        "export enum E { case one(int)  case two }\nexport func it(e: E) -> int = 1",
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
const LOOPS: &str = "1 1 for i in 0..<a { for j in 0..<(i & 3) { n += j } }
1 1 for i in 1..a { for j in 0..(i & 3) { n += j } }
1 0 for i in 0..<9 { for j in 0..<9 { if j == i { break } } }
1 0 for i in [a, 5] { for j in [a, 5] { if j == i { return i } } }
1 0 for i in 0..<9 { for j in 0..<9 { if i == a { panic(\"a\") } } }
2 1 for i in 0..<9 { for j in 0..<9 { for k in 0..<a { n += k } } }
1 1 for i in 0..<9 { n += open(i) }
0 1 for i in 0..<a { if n == i { break } }
0 0 for i in 0..<9 { if n == i { break }; for j in 0..<9 { n += j } }
0 1 for i in 0..<99 { for j in 0..<99 { n = n ^ (i + j) } }";

/// What `masked_end` in `cases.mos` needs on a card of NVIDIA. If it isn't known when translating how often a loop runs, a round of the loops
/// around it can skip everything. All others stay as they are, so that compilers can unroll them.
#[test]
fn rounds_around_open_loops_can_be_skipped() {
    for line in LOOPS.lines() {
        let (expected, loops) = line.split_at(4);
        let program = compile(&format!(
            "func open(a: int) -> int {{ var n = 0; for i in 0..<a {{ n += i }}; return n }}
export func it(a: int) -> int {{ var n = 0; {loops}; return n }}"
        ));
        for language in Language::ALL {
            let module = translate(&program, &[find(&program, "it")], language).expect(loops);
            let count = |end: &str| {
                let checks = module.text.lines().filter(|l| l.contains("!mo_round("));
                checks.filter(|l| l.contains(end)).count()
            };
            let found = format!("{} {} ", count(" continue; }"), count("{ break; }"));
            assert_eq!(found, expected, "{loops}\n{}", module.text);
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
    refused("export func it(at: Point) -> Color = #ffffff", form);
    refused("export func it(at: Point, size: Size) -> int = 1", form);
    refused(
        "export func it(at: int, size: Size) -> Color = #ffffff",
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
