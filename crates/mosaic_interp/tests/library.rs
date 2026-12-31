//! The standard library itself, compiled by the checker: the tests in `tests/library`, and `math.mos` against
//! [`mosaic_ir::math`].

mod common;
#[path = "library/sockets/joined.rs"]
mod joined;
#[path = "library/media/joined.rs"]
mod media;

use std::rc::Rc;

use mosaic_base::FileId;
use mosaic_check::Project;
use mosaic_interp::platform::{Memory, StorageProblem};
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_interp::{Code, Look, Options, Runtime, Trap, Value};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::{FuncId, Program, math};
use mosaic_scene::Size;

/// Compiles a project, which must have no mistakes.
fn compile(project: &Project, options: &MonoOptions) -> Program {
    let checked = mosaic_check::check(project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    mono_with(checked.program, options).expect("a program that ends")
}

/// A program as it is, and optimized.
fn optimized(program: &Program) -> impl Iterator<Item = (OptLevel, Rc<Program>)> {
    [OptLevel::None, OptLevel::Release]
        .into_iter()
        .map(|level| {
            let options = OptOptions {
                level,
                keep_unused: true,
                ..Default::default()
            };
            (level, Rc::new(opt(program.clone(), &options)))
        })
}

fn runtime(program: Rc<Program>) -> Runtime {
    let options = Options {
        step_limit: Some(500_000_000),
        ..Default::default()
    };
    Runtime::new(program, Box::new(Memory::default()), options)
}

/// Runs a program as it is, and optimized.
fn runtimes(program: &Program) -> impl Iterator<Item = (OptLevel, Runtime)> {
    optimized(program).map(|(level, program)| (level, runtime(program)))
}

fn show(project: &Project, trap: &Trap) -> String {
    let at = trap.span().map(|span| project.sources().locate(span));
    format!("{}: {trap}", at.unwrap_or_default())
}

/// Runs the tests of a file, and compares what they print with what it should be.
#[track_caller]
fn check(path: &str, source: &str, printed: &str) {
    check_in(&Project::single(path, source), path, source, printed);
}

/// The same for a file of a project.
#[track_caller]
fn check_in(project: &Project, path: &str, source: &str, printed: &str) {
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = compile(project, &options);
    let file = project.find(path);
    let tests = program.tests.iter().enumerate();
    let tests: Vec<usize> = tests
        .filter(|(_, test)| Some(test.span.file) == file)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(tests.len(), source.matches("\ntest \"").count());
    for (level, program) in optimized(&program) {
        let mut found = Vec::new();
        for i in &tests {
            // Each is a program of its own, as in `mosaic test`: with a test, its services end.
            let mut runtime = runtime(program.clone());
            let result = runtime.run_test(*i);
            let name = &program.tests[*i].name;
            assert!(
                result.is_ok(),
                "{name:?}, {level:?}: {}",
                show(project, &result.unwrap_err())
            );
            found.push(all_printed(&mut runtime));
        }
        found.retain(|printed| !printed.is_empty());
        assert_eq!(found.join("\n"), printed, "{level:?}");
    }
}

/// The same for a file whose tests only call functions, which are made of the tests.
#[track_caller]
fn check_functions(path: &str, source: &str, printed: &str) {
    let mut count = 0;
    let mut changed = String::new();
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with("test \"") {
            changed += &format!("func test_{count}() {{");
            count += 1;
        } else if let Some(what) = line.trim_start().strip_prefix("expect ") {
            let mut what = what.to_owned();
            let goes_on = |line: &&str| {
                ["&&", "||", "=="]
                    .iter()
                    .any(|op| line.trim_start().starts_with(op))
            };
            while let Some(more) = lines.next_if(goes_on) {
                what = format!("{what}\n{more}");
            }
            changed += &format!("if !({what}) {{ panic(\"not as expected\") }}");
        } else if let Some((before, what)) = line.split_once("{ expect ")
            && let Some(what) = what.strip_suffix(" }")
        {
            // `for x in xs { expect … }`
            changed += &format!("{before}{{ if !({what}) {{ panic(\"not as expected\") }} }}");
        } else {
            changed += line;
        }
        changed.push('\n');
    }
    assert!(count > 0);
    let project = Project::single(path, changed);
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = compile(&project, &options);
    let file = project.find(path).expect("it was added");
    for (level, mut runtime) in runtimes(&program) {
        for i in 0..count {
            let func = find(&program, file, &format!("test_{i}"));
            if let Err(trap) = runtime.call(func, &mut []) {
                panic!("{level:?}: {}", show(&project, &trap));
            }
        }
        assert_eq!(all_printed(&mut runtime), printed, "{level:?}");
    }
}

/// A function of a file by its name.
fn find(program: &Program, file: FileId, name: &str) -> FuncId {
    let mut funcs = program.funcs.iter_enumerated();
    let is_it = |func: &mosaic_ir::Func| {
        func.span.file == file && func.name.as_str().rsplit('.').next() == Some(name)
    };
    let found = funcs.find(|(_, func)| is_it(func));
    found.unwrap_or_else(|| panic!("there is no {name}")).0
}

fn all_printed(runtime: &mut Runtime) -> String {
    printed_by(runtime).join("\n")
}

/// The lines that a program has printed until now.
fn printed_by(runtime: &mut Runtime) -> Vec<String> {
    let platform: &mut dyn std::any::Any = runtime.platform();
    let memory: &mut Memory = platform.downcast_mut().expect("the one that was given");
    std::mem::take(&mut memory.printed)
}

/// Files whose path is computed, which the compiler reads.
#[test]
fn computed_paths() {
    let source = include_str!("library/files/main.mos");
    let mut project = Project::single("files.mos", source);
    let package = project.root().expect("the program");
    for path in include_str!("library/files/files.txt").lines() {
        project.add_asset(package, path, path);
    }
    check_in(&project, "files.mos", source, "");
}

/// A megabyte of Markdown, which is more work than the compiler does for a constant. It isn't done again for the second call.
#[test]
fn a_constant_without_a_limit() {
    const WHOLE: &str = include_str!("../../../docs/design/additions.md");
    let source = "import std.markdown
const name = \"large\"
const blocks = markdown.parse(asset.text(\"$name.md\"))
func test_0() {
  if blocks.count < 1000 { panic(\"${blocks.count} blocks\") }
}
";
    let mut project = Project::single("large.mos", source);
    let package = project.root().expect("the program");
    let mut text = WHOLE.repeat(1_000_000 / WHOLE.len() + 1);
    text.truncate(text.floor_char_boundary(1_000_000));
    project.add_asset(package, "large.md", text);
    let program = compile(
        &project,
        &MonoOptions {
            keep_all: true,
            ..Default::default()
        },
    );
    let test = find(&program, project.find("large.mos").expect("it"), "test_0");
    for (level, mut runtime) in runtimes(&program) {
        for _ in 0..2 {
            if let Err(trap) = runtime.call(test, &mut []) {
                panic!("{level:?}: {}", show(&project, &trap));
            }
        }
    }
}

const TEXT: &str = "3 0.30000000000000004 1e+21 1e-7 0 Infinity\n12px 1500ms 90deg true c";

#[test]
fn text() {
    check_functions("text.mos", include_str!("library/text.mos"), TEXT);
}

/// Scenarios of the executable model in `spec/model`, like those in `model.rs`.
#[test]
fn scenarios_of_the_model() {
    macro_rules! scenarios {
        ($($name:ident)*) => {
            [$((stringify!($name), include_str!(concat!("../../../spec/model/scenarios/", stringify!($name), ".mos")))),*]
        };
    }
    let all = scenarios! {
        a_lambda_that_names_the_width
        gone_in_the_same_turn
        inputs_that_are_computed
    };
    for (name, source) in all {
        let options = MonoOptions {
            tests: true,
            ..MonoOptions::app()
        };
        let program = compile(&Project::single(name, source), &options);
        common::check_program(name, source, &program);
    }
}

#[test]
fn numbers() {
    check_functions("numbers.mos", include_str!("library/numbers.mos"), "");
}

#[test]
fn locale() {
    check_functions("locale.mos", include_str!("library/locale.mos"), "");
}

#[test]
fn locale_in_views() {
    check(
        "locale_views.mos",
        include_str!("library/locale_views.mos"),
        "",
    );
}

#[test]
fn direction_of_a_view() {
    check("direction.mos", include_str!("library/direction.mos"), "");
}

#[test]
fn collections() {
    check_functions(
        "collections.mos",
        include_str!("library/collections.mos"),
        "",
    );
}

/// What the key of an item prints when the library sorts three of them.
const KEYS: &str = "key of 3\nkey of 1\nkey of 1\nkey of 2\nkey of 3\nkey of 2";

#[test]
fn sorting() {
    check_functions("sorting.mos", include_str!("library/sorting.mos"), KEYS);
}

/// The first item whose key can't be worked out stops the program, at its place in the source.
#[test]
fn a_key_that_stops() {
    const SOURCE: &str = "func keys(all: List<int>) -> List<int> = all.sorted(by: n => if n == 3 {
  10 / (n - 3)
} else if n == 5 {
  all[n * 100]
} else {
  n
})
";
    let project = Project::single("keys.mos", SOURCE);
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = compile(&project, &options);
    let file = project.find("keys.mos").expect("it was added");
    for (level, mut runtime) in runtimes(&program) {
        for (items, line) in [([1, 3, 5, 2], ":2:"), ([5, 1, 3, 2], ":4:")] {
            let func = find(&program, file, "keys");
            let items = Value::list(items.into_iter().map(Value::Int).collect());
            let trap = runtime.call(func, &mut [items]).unwrap_err();
            let shown = show(&project, &trap);
            assert!(shown.contains(line), "{level:?}: {shown}");
        }
    }
}

/// What the library doesn't take stops the program, with a sentence that names it.
#[test]
fn arguments_that_stop() {
    const SOURCE: &str = "func pieces(all: List<int>, size: int) -> int = all.chunked(size).count
func lowest(all: List<int>, unused: int) -> int = all.index_of_min()
func power(all: List<int>, exponent: int) -> int = all.count.pow(exponent)
func part(all: List<int>, from: int) -> int = all[from..<from + 2].count
func until(all: List<int>, to: int) -> int = all[1..<to].count
func up_to(all: List<int>, last: int) -> int = all[0..last].count
func set(all: List<int>, to: int) -> int { var new = all; new[1..<to] = [7]; return new[1] }
func grow(all: List<int>, by: int) -> int { var new = all; new[0..<1].push(by); return new.count }
";
    let project = Project::single("stops.mos", SOURCE);
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = compile(&project, &options);
    let file = project.find("stops.mos").expect("it was added");
    let needs_size = "chunked(size) needs a `size` of 1 or more, and it is";
    let needs_exponent = "pow(exponent) of an `int` needs an `exponent` of 0 or more, and it is";
    let cases = [
        ("pieces", 3, 2, Ok(2)),
        ("pieces", 0, 1, Ok(0)),
        ("pieces", 3, 0, Err(format!("{needs_size} 0"))),
        ("pieces", 3, -2, Err(format!("{needs_size} -2"))),
        // It doesn't depend on whether there is anything to take apart.
        ("pieces", 0, 0, Err(format!("{needs_size} 0"))),
        ("lowest", 3, 0, Ok(0)),
        (
            "lowest",
            0,
            0,
            Err("index_of_min() of an empty list".into()),
        ),
        ("power", 3, 2, Ok(9)),
        ("power", 3, 0, Ok(1)),
        ("power", 3, -1, Err(format!("{needs_exponent} -1"))),
        ("power", 0, -1, Err(format!("{needs_exponent} -1"))),
        ("part", 3, 1, Ok(2)),
        ("part", 3, 2, Err("[2..<4] in a list of 3".into())),
        ("part", 3, -1, Err("[-1..<1] in a list of 3".into())),
        ("until", 3, 1, Ok(0)),
        ("until", 3, 0, Err("[1..<0] in a list of 3".into())),
        ("up_to", 3, 2, Ok(3)),
        ("up_to", 3, 3, Err("[0..<4] in a list of 3".into())),
        // One more than this is no `int`.
        (
            "up_to",
            3,
            2_147_483_647,
            Err("[0..<2147483647] in a list of 3".into()),
        ),
        ("set", 3, 2, Ok(7)),
        (
            "set",
            3,
            3,
            Err("1 new items for [1..<3], which has 2".into()),
        ),
        ("set", 1, 2, Err("[1..<2] in a list of 1".into())),
        (
            "grow",
            3,
            1,
            Err("2 new items for [0..<1], which has 1".into()),
        ),
    ];
    for (level, mut runtime) in runtimes(&program) {
        for (name, count, number, wanted) in &cases {
            let func = find(&program, file, name);
            let items = Value::list((0..*count).map(Value::Int).collect());
            let found = runtime.call(func, &mut [items, Value::Int(*number)]);
            let found = found.map(|value| value.as_int());
            let shown = format!("{level:?}: {name} of {count} with {number}");
            match (found, wanted) {
                (Ok(found), Ok(wanted)) => assert_eq!(found, *wanted, "{shown}"),
                (Err(trap), Err(wanted)) => {
                    let text = show(&project, &trap);
                    assert!(text.contains(wanted.as_str()), "{shown}: {text}");
                }
                (found, _) => panic!("{shown}: {found:?}"),
            }
        }
    }
}

/// A table that makes all of its rows, because somebody said that there are few, and then there are many.
#[test]
fn a_table_with_too_many_rows_is_told() {
    let source = r#"
import std.ui.{Button, Table, TableColumn}

export component App {
  state count = 200
  Column {
    Button(on click => count += 1) { "More" }
    Table(
      label: "Numbers",
      rows: (0..<count).map(i => i),
      key: i => "$i",
      columns: [TableColumn("Number", text: i => "$i")],
      lazy: false,
    )
  }
}
"#;
    let options = MonoOptions {
        advice: true,
        ..Default::default()
    };
    let program = compile(&Project::single("app.mos", source), &options);
    for (level, program) in optimized(&program) {
        let setup = Setup {
            component: Some("App".into()),
            size: Size::new(300.0, 400.0),
            ..Setup::default()
        };
        let memory = Box::new(Memory::default());
        let mut session = Session::start(program, memory, setup, Options::default()).unwrap();
        assert!(session.runtime().warnings().is_empty(), "{level:?}");
        for action in Action::parse_all("click \"More\"; click \"More\"").unwrap() {
            session.act(&action).unwrap();
        }
        let warnings = session.runtime().warnings();
        let messages: Vec<_> = warnings.iter().map(|w| w.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "the `Table` \"Numbers\" makes all of its 201 rows at once, because of `lazy: false`. Leave that out, and only those near the visible part are made"
            ],
            "{level:?}"
        );
    }
}

/// Values whose code would stop the program, while nobody reads them.
#[test]
fn values_that_stop() {
    check(
        "stops.mos",
        include_str!("library/stops.mos"),
        "first 1\nnone",
    );
}

/// The keyboard in a `Table`: one stop for Tab, and arrow keys from cell to cell.
#[test]
fn keys_of_a_table() {
    check("table_keys.mos", include_str!("library/table_keys.mos"), "");
}

/// The same for a `watch` and an `async computed`, together with what else ends or changes something in the same turn.
#[test]
fn values_that_wait_for_the_views() {
    check(
        "waits_for_views.mos",
        include_str!("library/waits_for_views.mos"),
        WAITING,
    );
}

const WAITING: &str = "0 is another one\n1 is another one\nnewest is milk\nlabel is tea\nlabel is salt\n\
    milk was here\njam goes\nmilk goes\nbread goes";

/// Each rung needs both values of the one below. Were the ones that stop worked out again for everybody who asks, the work would double with
/// each rung, and the limit for the steps would end the program.
#[test]
fn values_that_stop_are_worked_out_a_few_times() {
    const RUNGS: usize = 60;
    let mut source = "component App {
  state n = 2
  computed left_0 = 100 / n
  computed right_0 = 100 / (n + n)
"
    .to_owned();
    for i in 1..=RUNGS {
        let below = i - 1;
        source += &format!(
            "  computed left_{i} = max(left_{below}, right_{below})
  computed right_{i} = min(right_{below}, left_{below})
"
        );
    }
    source += &format!(
        "  Column {{
    if n > 0 {{ Text(\"$left_{RUNGS} $right_{RUNGS}\") }}
    Button(on click => n -= 1) {{ \"less\" }}
    Button(on click => n = 5) {{ \"five\" }}
  }}
}}
test \"a ladder\" {{
  let view = render App()
  for name in [\"less\", \"less\", \"less\", \"five\"] {{
    view.find(.button, name).click()
    print(view.text.lines().first ?? \"\")
  }}
}}
import std.ui.{{Button}}
"
    );
    check("ladder.mos", &source, "100 50\nless\nless\n20 10");
}

#[test]
fn editing() {
    check_functions("editing.mos", include_str!("library/editing.mos"), "");
}

#[test]
fn bytes() {
    check_functions("bytes.mos", include_str!("library/bytes.mos"), "");
}

#[test]
fn addresses() {
    check("url.mos", include_str!("library/url.mos"), "");
}

#[test]
fn random() {
    check("random.mos", include_str!("library/random.mos"), "");
}

#[test]
fn optionals() {
    check("optionals.mos", include_str!("library/optionals.mos"), "");
}

#[test]
fn drawing() {
    check_functions("drawing.mos", include_str!("library/drawing.mos"), "");
}

/// A finished program that shows this, printed.
fn finished(shown: &str) -> String {
    let source = format!(
        "export component App {{\n  state name = \"js\"\n  Column {{\n    TextField(label: \"Name\", value: bind name)\n    {shown}\n  }}\n}}\nimport std.ui.{{Code, TextField}}\n"
    );
    let project = Project::single("main.mos", source);
    let mut checked = mosaic_check::check(&project);
    mosaic_check::start(&project, &mut checked).expect("a component to start with");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let options = OptOptions {
        level: OptLevel::Release,
        ..Default::default()
    };
    mosaic_ir::print::program(&opt(program, &options))
}

/// The tables for the languages are only in programs that show one, and only that of the one if its name is constant. Each has a word that no other
/// has. Where they stand is up to the optimizer.
#[test]
fn code_brings_only_the_languages_that_it_shows() {
    let words = ["judge", "esac", "fileprivate", "ilike", "nonlocal"];
    let brought = |shown: &str| {
        let program = finished(shown);
        words.map(|word| program.contains(word))
    };
    assert_eq!(brought("Code(name, block: true)"), [false; 5]);
    assert_eq!(
        brought("Code(name, block: true, language: \"python\")"),
        [false, false, false, false, true]
    );
    assert_eq!(
        brought("Code(name, block: true, language: name)"),
        [true; 5]
    );
}

/// A component of a program in a window without a display.
fn session(source: &str, width: f32, height: f32) -> Session {
    let program = compile(&Project::single("app.mos", source), &MonoOptions::app());
    let setup = Setup {
        component: Some("App".to_owned()),
        size: Size::new(width, height),
        ..Setup::default()
    };
    let platform = Box::new(Memory::default());
    let session = Session::start(Rc::new(program), platform, setup, Options::default());
    let session = session.expect("the setup is right");
    assert_eq!(session.stopped(), None);
    session
}

/// The same numbers as the picture of an `Image`, behind a view, and in a `draw`.
#[test]
fn pictures_from_numbers_are_painted() {
    let mut session = session(
        r"
draw Painted(source: image) {
  func paint(canvas: Canvas, size: Size) { canvas.image(source, Rect(0px, 0px, size.width, size.height)) }
}
export component App {
  // Red, half of a blue one, nothing and green.
  computed colors: Bytes = [255, 0, 0, 255, 0, 0, 255, 128, 255, 255, 255, 0, 0, 255, 0, 255]
  computed picture = image.pixels(colors, width: 2)
  Row(size: .hug, background: #ffffff) {
    Image(picture, label: .decorative, size: 20px, fit: .fill)
    Box(size: 20px, background: .picture(picture)) {}
    Painted(source: picture, size: 20px)
    Image(image.pixels(colors.slice(1), width: 2), label: .decorative, size: 20px)
  }
}
import std.binary.{Bytes}
import std.drawing.{Canvas, Rect, Size}
",
        80.0,
        20.0,
    );
    let picture = session.picture();
    if let Ok(folder) = std::env::var("MOSAIC_KEEP") {
        let file = std::path::Path::new(&folder).join("pixels.png");
        std::fs::write(file, session.png()).expect("a folder for the picture");
    }
    let (red, blue, white, green) = (0xff00_00ff, 0xffff_7f7f, 0xffff_ffff, 0xff00_ff00);
    // Far from the middle, where the four colors mix.
    for left in [0, 20, 40] {
        let at = |x, y| picture.get(left + x, y);
        assert_eq!(
            [at(1, 1), at(18, 1), at(1, 18), at(18, 18)],
            [red, blue, white, green],
            "at {left}"
        );
    }
    // The last one has a byte too few.
    assert!((60..80).all(|x| (0..20).all(|y| picture.get(x, y) == white)));
}

#[test]
fn many_parts_of_one_picture() {
    let mut session = session(
        r"
draw Tiles(sheet: image, places: List<int>) {
  func paint(canvas: Canvas, size: Size) {
    canvas.scale(2)
    canvas.sprites(sheet, places.map(at => Sprite(Rect(10px * at, 0px, 10px, 5px), part: part(at))), smooth: false)
    let last = Sprite(Rect(0px, 5px, 10px, 5px), mirrored: true, opacity: 100%, tint: #00ffff)
    canvas.sprites(sheet, [last, Sprite(Rect(20px, 5px, 5px, 5px), part: part(0), rotate: 90deg)], smooth: false)
    canvas.sprites(sheet, [])
  }
}
// Red and blue, and below them green and white.
func part(number: int) -> Rect = Rect(1px * (number % 2), 1px * (number / 2), 1px, 1px)
export component App {
  computed colors: Bytes = [255, 0, 0, 255, 0, 0, 255, 255, 0, 255, 0, 255, 255, 255, 255, 255]
  Tiles(sheet: image.pixels(colors, width: 2), places: [0, 1, 2, 3], width: 80px, height: 20px)
}
import std.binary.{Bytes}
import std.drawing.{Canvas, Rect, Size, Sprite}
",
        80.0,
        20.0,
    );
    let picture = session.picture();
    let colors = |at: [(i32, i32); 4]| at.map(|(x, y)| picture.get(x, y));
    let (red, blue, green, white) = (0xff00_00ff, 0xffff_0000, 0xff00_ff00, 0xffff_ffff);
    // Up to their edges.
    let row = [red, blue, green, white];
    assert_eq!(colors([(0, 0), (20, 0), (40, 0), (60, 0)]), row);
    assert_eq!(colors([(19, 9), (39, 9), (59, 9), (79, 9)]), row);
    // The other way round, and without the red of each color.
    let low = colors([(5, 11), (15, 11), (5, 18), (15, 18)]);
    assert_eq!(low, [blue, 0xff00_0000, 0xffff_ff00, green]);
    assert_eq!(colors([(40, 10), (49, 19), (40, 19), (49, 10)]), [red; 4]);
}

/// An SVG has as many pixels as it needs where it is shown, already in the first picture.
#[test]
fn drawings_are_sharp_in_every_size() {
    let mut session = session(
        r#"
export component App {
  // 8 px large, and its left half is red.
  computed half = image.bytes("<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><path fill='red' d='M0 0h4v8H0z'/></svg>".to_bytes())
  Row(size: .hug, background: #ffffff) {
    Image(half, label: .decorative, size: 80px)
    Box(size: 80px, background: .picture(half)) {}
    Image(half, label: .decorative, size: 8px)
  }
}
"#,
        200.0,
        80.0,
    );
    let picture = session.picture();
    for (left, half) in [(0, 40), (80, 40), (160, 4)] {
        let row = (0..2 * half).map(|x| picture.get(left + x, 40));
        let red = row.take_while(|color| *color == 0xff00_00ff).count();
        let next = picture.get(left + half, 40);
        assert_eq!((red as i32, next), (half, 0xffff_ffff), "at {left}");
    }
}

/// A video: each frame is a new picture, and what nobody shows any more is forgotten.
#[test]
fn a_new_picture_in_every_frame() {
    let mut session = session(
        r#"
export component App {
  state n = 0
  computed here: Bytes = [uint8.clamped(n), 0, 0, 255]
  Column {
    Image(image.pixels(List.filled(1048576, uint8.clamped(n)).concat(here), width: 1), label: "Video", width: 1px, height: 10px, fit: .natural)
    Image(image.pixels(here, width: 1), label: "Now", size: 10px)
    Button(on click => n += 1) { "Next" }
  }
}
import std.binary.{Bytes}
import std.ui.{Button}
"#,
        100.0,
        100.0,
    );
    for n in 0..100 {
        assert_eq!(session.picture().get(5, 15), 0xff00_0000 | n);
        let click = Action::parse_all("click \"Next\"").expect("an action");
        assert!(click.iter().all(|action| session.act(action).is_ok()));
    }
}

#[test]
fn positions() {
    check_functions("positions.mos", include_str!("library/positions.mos"), "");
}

#[test]
fn angles() {
    check_functions("angles.mos", include_str!("library/angles.mos"), "");
}

#[test]
fn vectors() {
    check_functions("vectors.mos", include_str!("library/vectors.mos"), "");
}

#[test]
fn types_that_follow() {
    check_functions("follow.mos", include_str!("library/follow.mos"), "");
}

#[test]
fn optional() {
    check_functions("optional.mos", include_str!("library/optional.mos"), "");
}

#[test]
fn const_funcs() {
    let source = include_str!("library/const_funcs.mos");
    check("const_funcs.mos", source, "");
}

#[test]
fn regex() {
    check_functions("regex.mos", include_str!("library/regex.mos"), "");
}

/// What a pattern is prepared for is private in the library, so this test is in a copy of its module.
#[test]
fn plain_patterns() {
    let source = format!(
        "{}\n{PLAIN_PATTERNS}",
        include_str!("../../../std/core/regex.mos")
    );
    check("regex.mos", &source, "");
}

const PLAIN_PATTERNS: &str = r#"
test "which patterns are plain text" {
  let plain = (pattern: string) => Regex.parse(pattern).value?.plan.plain?.text
  expect plain("a b\\.") == "a b." && plain("é") == "é"
  expect plain("(?i)A1ks") == "a1ks" && plain("(?i)é") == none && plain("a(?i)b") == none
  expect plain("[aA]") == "a" && plain("[ab]") == none && plain("[a-b]") == none && plain("(?i)[a-b]") == none
  expect plain("") == none && plain("a*") == none && plain("(a)") == none && plain("^a") == none
  expect "abcdefghijklmnopqrstuvwxyz".chars().all(c => plain("(?i)$c") == "$c")
  expect plain("a".repeated(100)) != none && plain("a".repeated(101)) == none
}
"#;

const JSON: &str = r#"{"name":"a \"b\"\n","shapes":["dot",{"circle":{"radius":1.5}},{"pair":{"0":2,"1":"é"}}],"tags":{"x":1},"size":2}
shapes.0.circle.radius: expected a number but found a text"#;

#[test]
fn json() {
    check_functions("json.mos", include_str!("library/json.mos"), JSON);
}

/// Values out of files, beside what the program reads from their texts.
#[test]
fn contents() {
    let source = include_str!("library/contents/main.mos");
    let mut project = Project::single("main.mos", source);
    let package = project.root().expect("the program");
    let articles = include_str!("library/contents/articles.json");
    project.add_asset(package, "articles.json", articles);
    let settings = include_str!("library/contents/settings.toml");
    project.add_asset(package, "settings.toml", settings);
    let shelf = include_str!("library/contents/shelf.toml");
    project.add_asset(package, "shelf.toml", shelf);
    check_in(&project, "main.mos", source, "");
}

/// Folders of texts.
#[test]
fn texts() {
    let source = include_str!("library/texts/main.mos");
    check_texts(source, include_str!("library/texts/files.txt"));
}

/// The programs of the design that are made of them.
#[test]
fn pages() {
    let source = include_str!("library/pages/main.mos");
    check_texts(source, include_str!("library/pages/files.txt"));
}

/// `markdown.files` reads only the parts of a text that can have a link or a picture. The whole text at once has to give the same.
#[test]
fn parts_of_texts() {
    let source = "import std.markdown\n\
        struct Head { order: int = 0 }\n\
        const files = markdown.files<Head>(\"all\", at: name => \"/$name\")\n\
        const texts = asset.names(\"all\").filter(name => name.ends_with(\".md\")).map(name => asset.text(\"all/$name\"))\n\
        func moved(to: string) -> string = if to == \"x.md\" || to.starts_with(\"x.md#\") { \"/x\" + to.slice(4) } else if to == \"p.png\" { \"all/p.png\" } else { to }\n\
        test \"parts and the whole\" {\n\
          expect files.count == texts.count && files.count > 400\n\
          for (i, file) in files.enumerated() {\n\
            expect file.text == markdown.with_links(texts[i].trim_prefix(\"---\\ntitle: T\\n---\\n\"), link: moved)\n\
          }\n\
        }\n";
    // The checker itself looks for pictures, and doesn't see each one below a program that has no end. So one stands at the start.
    let picture = "![c](p.png)";
    let starts = [
        " a\n",
        "\n# a\n",
        "\n===\n",
        "\n- a\n",
        "\n```\n",
        "\n:::note\n",
    ];
    let parts = [
        "a",
        "[b](x.md)",
        picture,
        "[d][e]",
        "[e]: x.md",
        "\n",
        "\n\n",
        "\n\n",
        "\n\n",
        "    ",
        "  ",
        "- ",
        "2. ",
        "> ",
        "```\n",
        "~~~\n",
        "\t",
        "# ",
        "===",
        "---",
        "|",
        ":::",
        "`",
        "](",
        "\r\n",
    ];
    let mut files = "// file: all/p.png\n// file: all/x.md\n---\ntitle: T\n---\na".to_owned();
    let mut seed = 5u32;
    for i in 0..600 {
        let mut text = format!("{picture}{}", starts[i / 2 % 6]);
        for _ in 0..16 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            text += parts[(seed >> 16) as usize % parts.len()];
        }
        if i % 2 == 1 {
            text = text.replace(picture, "a");
        }
        files += &format!("// file: all/{i}.md\n---\ntitle: T\n---\n{text}");
    }
    check_texts(source, &files);
}

/// Tests a program with files beside it. Each of them stands behind a line with its path.
#[track_caller]
fn check_texts(source: &str, files: &str) {
    let mut project = Project::single("main.mos", source);
    let package = project.root().expect("the program");
    for file in files.split("// file: ").skip(1) {
        let (path, text) = file.split_once('\n').expect("a path");
        project.add_asset(package, path, text);
    }
    check_in(&project, "main.mos", source, "");
}

#[test]
fn markdown() {
    check_functions("markdown.mos", include_str!("library/markdown.mos"), "");
}

const SERVICES: &str = "noted\nnothing\nvalue\nnothing\ncopied\ncopied too\n1500ms\nat /next";

#[test]
fn services() {
    check(
        "services.mos",
        include_str!("library/services.mos"),
        SERVICES,
    );
}

#[test]
fn sound() {
    check("media.mos", include_str!("library/media.mos"), "");
    check("microphone.mos", include_str!("library/microphone.mos"), "");
    check("player_bar.mos", include_str!("library/player_bar.mos"), "");
    check("video.mos", include_str!("library/video.mos"), "");
    check("moving.mos", include_str!("library/moving.mos"), "");
    check("camera.mos", include_str!("library/camera.mos"), "");
    check("media_rules.mos", &media::media_rules(), "");
}

#[test]
fn gamepad() {
    check("gamepad.mos", include_str!("library/gamepad.mos"), "");
}

#[test]
fn sockets() {
    check("sockets.mos", include_str!("library/sockets.mos"), "");
    check("socket_rules.mos", &joined::socket_rules(), "");
}

#[test]
fn location() {
    check("location.mos", include_str!("library/location.mos"), "");
}

#[test]
fn secrets() {
    check("secrets.mos", include_str!("library/secrets.mos"), "");
    let source = include_str!("library/secrets_printed.mos");
    let printed = "Bearer •••, pin tok\ntok_of_a_test";
    check("secrets_printed.mos", source, printed);
}

#[test]
fn answers_in_parts() {
    let source = include_str!("library/answers_in_parts.mos");
    check("answers_in_parts.mos", source, "");
}

#[test]
fn streams_and_uploads() {
    let source = include_str!("library/streams_and_uploads.mos");
    check("streams_and_uploads.mos", source, "");
}

const BACKGROUND: &str = "got 13, now 310
started
a works
a gave 27
b works
b gave 6
42
6 27 6 27
not yet
works for 10
10 gave 27";

#[test]
fn background() {
    let source = include_str!("library/background.mos");
    check("background.mos", source, BACKGROUND);
}

const ARRIVALS: &str = "works for one
27
works for two
works for three
6 27, and four was started
works for four
10
nothing came
mounted
works for a mounted view
computed 6
sum 6";

#[test]
fn arrivals() {
    let source = include_str!("library/arrivals.mos");
    check("arrivals.mos", source, ARRIVALS);
}

const FIRST: &str = "slow begins
fast begins
other begins
5ms
fast ends
fast is over
other is over
slow is over
slow outside is over
said fast
10ms
one begins
two is there
one is over
said two
limit:
short begins
short ends
short is over
long begins
long is over
long outside is over
even begins
even ends
even is over
short none even
nested:
x begins
y begins
z begins
w begins
w is over
z is over
y is over
x is over
none
error:
it failed, too long
named:
named begins
none
named ends
named is over
later named
a2 begins
b2 begins
b2 is over
a2 is over
a3 begins
b3 begins
another one
a3 ends
a3 is over
b3 is over
watch a3
a4 begins
b4 begins
b4 is over
a4 is over
q is over
p is over
q";

const UNTIL: &str = "a goes on, busy: false
a is over
b goes on, busy: false
5ms
b is over
c goes on, busy: false
5ms
c is over
5ms
5ms
0 is reached
a moment is not enough
3 is reached
twice is 6
twice is 8
no longer waits
found -1
no longer waits
found 50
no longer waits
found 50
a goes on, busy: false
no longer waits
c is over
b is over
a is over";

#[test]
fn until_something_holds() {
    let source = include_str!("../../mosaic_c/tests/programs/until.mos");
    check("until.mos", source, UNTIL);
}

#[test]
fn first_and_within() {
    let source = include_str!("../../mosaic_c/tests/programs/first.mos");
    check("first.mos", source, FIRST);
}

/// A window keeps its pictures while a work runs that takes longer than one of them.
#[test]
fn a_long_work_leaves_time_for_pictures() {
    let source = r#"
app Long { window Main() { Page() } }
component Page {
  state sum = 0
  mount {
    sum = await in_background(() => {
      print("begins")
      return count_to(10000000)
    })
    print("$sum")
  }
  Text("$sum")
}
func count_to(most: int) -> int {
  var sum = 0
  for i in 1..most { sum += i % 7 }
  return sum
}
import std.threads.{in_background}
"#;
    let program = compile(&Project::single("app.mos", source), &MonoOptions::app());
    let platform = Box::new(Memory::default());
    let mut runtime = Runtime::new(Rc::new(program), platform, Options::default());
    runtime.start(None, 0.0);
    let mut pictures = 0;
    while pictures == 0 || runtime.wake_at().is_some() {
        pictures += 1;
        assert!(all_printed(&mut runtime).is_empty(), "it hasn't arrived");
        assert!(pictures < 100_000, "it goes on");
        runtime.frame(0, f64::from(pictures) * 16.0);
        assert_eq!(runtime.stopped(), None);
    }
    assert!(pictures > 3, "{pictures}");
    assert_eq!(all_printed(&mut runtime), "begins\n29999997");
}

/// What a work has printed comes with its value, and so does its stop.
#[test]
fn a_work_that_stops() {
    let source = r#"
component Page {
  async func start() {
    let work = spawn in_background(() => fail(1))
    print("started")
    print("${await work}")
  }
  Button("start", on click => start())
}
func fail(n: int) -> int {
  print("works")
  if n > 0 { panic("too much") }
  return n
}
test "it stops" {
  let view = render Page()
  view.find(.button, "start").click()
}
import std.threads.{in_background}
import std.ui.{Button}
"#;
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = compile(&Project::single("app.mos", source), &options);
    for (level, mut runtime) in runtimes(&program) {
        let trap = runtime.run_test(0).expect_err("it stops");
        assert_eq!(trap.code().name(), "program.panic", "{level:?}");
        assert_eq!(all_printed(&mut runtime), "started\nworks", "{level:?}");
    }
}

/// What a service says when the program is over, whether it is opened again or not.
const TESTS: &str = "\
over after 2
over after 1
over after 102
over after 1
one ends with 4 lines
4 steps are over
one ends with 0 lines
0 steps are over
one ends with 1 lines
one ends with 0 lines
1 steps are over
one ends with 1 lines
one ends with 0 lines
two ends with 0 lines
1 steps are over";

#[test]
fn stand_ins_and_restarts() {
    check("tests.mos", include_str!("library/tests.mos"), TESTS);
}

#[test]
fn feeds_and_facts_of_a_site() {
    check("site_files.mos", include_str!("library/site_files.mos"), "");
}

#[test]
fn routes_of_lists_and_files() {
    check("routes.mos", include_str!("library/routes.mos"), "");
}

#[test]
fn titles_of_pages() {
    check("titles.mos", include_str!("library/titles.mos"), "");
}

/// The result of the only test of a program.
fn result_of_test(source: &str) -> Result<(), Trap> {
    let project = Project::single("app.mos", source);
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let program = Rc::new(compile(&project, &options));
    let test = program.tests.iter().position(|test| test.name == "it");
    let platform = Box::new(Memory::default());
    let mut runtime = Runtime::new(program, platform, Options::default());
    runtime.run_test(test.expect("a test with this name"))
}

#[test]
fn components_in_other_themes() {
    check(
        "other_themes.mos",
        include_str!("library/other_themes.mos"),
        "",
    );
}

#[test]
fn measured_texts() {
    check(
        "measure.mos",
        include_str!("library/measure.mos"),
        "painted",
    );
}

/// What depends on the size of a text is worked out again when the window has other fonts.
#[test]
fn other_fonts_give_other_sizes() {
    let mut session = session(
        r#"
service notes { computed width: px = Font().measure("Rounded words").width }
func is_wide(width: px) -> bool = width > Font().measure("Rounded words").width - 1px
/// Knows about it only from the service.
component Told {
  consume notes
  property before: px
  Text(if notes.width == before { "as before" } else { "another one" })
}
export component App {
  consume notes
  state first = Font().measure("Rounded words").width
  state changes = 0
  computed width = Font().measure("Rounded words").width
  watch width { changes += 1 }
  Column {
    Text("$changes ${width == first} ${width == notes.width} ${is_wide(width)}")
    Told(before: first)
  }
}
"#,
        400.0,
        100.0,
    );
    let tree = session.tree();
    assert!(
        tree.contains("0 true true true") && tree.contains("as before"),
        "{tree}"
    );
    let fonts = mosaic_text::FontDb::cells(mosaic_text::Cells {
        width: 8.0,
        height: 16.0,
        joins: true,
    });
    *session.scene().fonts() = fonts;
    session.scene().fonts_changed();
    // The next frame notices it.
    session.resize(Size::new(401.0, 100.0));
    session.advance(20.0).expect("nothing stops");
    let tree = session.tree();
    assert!(
        tree.contains("1 false true true") && tree.contains("another one"),
        "{tree}"
    );
}

/// The same when the theme changes the font.
#[test]
fn another_theme_gives_other_sizes() {
    let mut session = session(
        r#"
theme Day { font { body = Font(size: 16px, line: 24px) } }
theme Night: Day { look { dark = true }; font { body = Font(size: 32px, line: 40px) } }
app Main {
  theme = Day
  dark_theme = Night
  window Main() { App() }
}
export component App {
  state first = font.body.measure("Rounded words")
  state changes = 0
  computed size = font.body.measure("Rounded words")
  watch size { changes += 1 }
  Text("$changes ${size.height} ${size.width > first.width * 1.7}")
}
"#,
        400.0,
        100.0,
    );
    let mut look = Look::default();
    for (dark, wanted) in [
        (false, "0 24px false"),
        (true, "1 40px true"),
        (false, "2 24px false"),
    ] {
        look.dark = dark;
        session.set_look(look);
        assert!(session.tree().contains(wanted), "{}", session.tree());
    }
}

/// Views see that nothing can be stored any more, and that it works again.
#[test]
fn a_storage_that_is_full() {
    let mut session = session(
        r#"
service notes {
  consume storage
  state all = storage.get("notes") ?? ""
  computed is_safe = storage.problem == none
  func add(text: string) { all += text; storage.set("notes", all) }
}
export component App {
  consume notes
  consume storage
  state changes = 0
  computed kept = match storage.problem {
    case none => "kept"
    case .full => "full"
    case .refused => "refused"
  }
  watch storage.problem { changes += 1 }
  Column {
    Button("Write", on click => notes.add("a"))
    Button("Forget", on click => storage.remove("notes"))
    Text("${notes.all}, $kept, ${notes.is_safe}, $changes")
  }
}
import std.ui.{Button}
"#,
        400.0,
        100.0,
    );
    let mut press = |name: &str, problem: Option<StorageProblem>, wanted: &str| {
        let memory: &mut Memory = session.platform().expect("the one of these tests");
        memory.storage_problem = problem;
        for action in Action::parse_all(&format!("click {name:?}")).expect("an action") {
            session.act(&action).expect("nothing stops");
        }
        assert!(session.tree().contains(wanted), "{}", session.tree());
        let memory: &mut Memory = session.platform().expect("the one of these tests");
        memory.storage.get("notes").map(ToString::to_string)
    };
    let (full, refused) = (Some(StorageProblem::Full), Some(StorageProblem::Refused));
    let kept = |text: &str| Some(text.to_owned());
    assert_eq!(press("Write", None, "a, kept, true, 0"), kept("a"));
    assert_eq!(press("Write", full, "aa, full, false, 1"), kept("a"));
    assert_eq!(press("Write", full, "aaa, full, false, 1"), kept("a"));
    assert_eq!(
        press("Forget", refused, "aaa, refused, false, 2"),
        kept("a")
    );
    assert_eq!(press("Forget", None, "aaa, kept, true, 3"), None);
}

/// What pressed a button, as far as the system tells.
#[test]
fn a_click_says_what_pressed() {
    let mut session = session(
        r#"
export component App {
  state kinds: List<PointerKind> = []
  Column {
    Box(role: .button, label: "Go", focusable: true, on click(p) => kinds.push(p.kind)) { Text("Go") }
    Text(kinds.map(kind => kind.name).join(" "))
  }
}
import std.input.{PointerKind}
"#,
        400.0,
        100.0,
    );
    let actions = "click \"Go\"; focus \"Go\"; press enter; press space";
    for action in Action::parse_all(actions).expect("actions") {
        session.act(&action).expect("nothing stops");
    }
    let tree = session.tree();
    assert!(tree.contains("mouse keyboard keyboard"), "{tree}");
}

/// Something that was found before a restart is gone, also when something else has its place now.
#[test]
fn what_was_found_before_a_restart_is_gone() {
    let source = r#"
export component App { Button("Write", on click {}) }
test "it" {
  let view = render App()
  let button = view.find(.button)
  button.click()
  view.restart()
  view.find(.button).click()
  button.click()
}
import std.ui.{Button}
"#;
    let trap = result_of_test(source).unwrap_err();
    assert_eq!(trap.code(), mosaic_interp::Code::TestGone, "{trap}");
}

#[test]
fn a_program_is_opened_again_twice() {
    let source = r#"
export component App { Text("a") }
test "it" {
  let view = render App()
  view.restart()
  view.restart()
  expect view.text == "a"
}
"#;
    assert_eq!(result_of_test(source), Ok(()));
}

#[test]
fn seams() {
    check(
        "seams.mos",
        include_str!("library/seams.mos"),
        "undone\nheard the last word",
    );
}

#[test]
fn states_that_are_lent() {
    check(
        "lent_states.mos",
        include_str!("library/lent_states.mos"),
        "",
    );
}

#[test]
fn lent_places_in_difficult_positions() {
    check(
        "lent_places.mos",
        include_str!("library/lent_places.mos"),
        "",
    );
}

#[test]
fn guarded() {
    check(
        "guarded.mos",
        include_str!("library/guarded.mos"),
        "part of 2\npart of 50\npart 5\npart 7",
    );
}

#[test]
fn lazy() {
    check("lazy.mos", include_str!("library/lazy.mos"), "");
}

/// Shows what the tests of any other program print, and why one fails, to look into something: `FILE=…`.
#[test]
#[ignore = "needs a file"]
fn blocks_of_a_file() {
    let path = std::env::var("FILE").expect("FILE is the path of a program");
    let source = std::fs::read_to_string(&path).expect("the file");
    let project = Project::single("file.mos", source);
    let options = MonoOptions {
        tests: true,
        ..MonoOptions::app()
    };
    let file = project.find("file.mos");
    for (level, program) in optimized(&compile(&project, &options)) {
        for (i, test) in program.tests.iter().enumerate() {
            if Some(test.span.file) != file {
                continue;
            }
            let mut runtime = runtime(program.clone());
            let end = runtime.run_test(i);
            println!("== {}, {level:?}\n{}", test.name, all_printed(&mut runtime));
            if let Err(trap) = end {
                println!("!! {}", show(&project, &trap));
            }
        }
    }
}

const ANSWERS: &str = "files\nhttp\nnot found\nThere is a file with this name already\none\n3 bytes\nThe file isn't text in UTF-8\ngone\n200 hello";

#[test]
fn answers() {
    check("answers.mos", include_str!("library/answers.mos"), ANSWERS);
}

#[test]
fn bodies_of_requests() {
    check("bodies.mos", include_str!("library/bodies.mos"), "");
}

/// The C and JavaScript of the same tests print the same: `blocks.rs` of `mosaic_c`, `views.rs` of `mosaic_js`.
#[test]
fn disk() {
    let printed = include_str!("library/disk.txt");
    check("disk.mos", include_str!("library/disk.mos"), printed);
}

const VIEWS: &str = "A form, heading level 1\nName, text field, Ada!\nSure, checkbox, checked\nSave, button\nclicks: 0\npainted";

#[test]
fn optional_views() {
    let source = include_str!("library/optional_views.mos");
    check("optional_views.mos", source, "text\nline\ntext\nline");
}

#[test]
fn what_changes_meanwhile() {
    check("meanwhile.mos", include_str!("library/meanwhile.mos"), "");
}

#[test]
fn contexts_of_function_values() {
    check("contexts.mos", include_str!("library/contexts.mos"), "");
}

#[test]
fn contexts_without_a_value() {
    check("options.mos", include_str!("library/options.mos"), "");
}

#[test]
fn members_for_bits() {
    check_functions(
        "bit_members.mos",
        include_str!("library/bit_members.mos"),
        "",
    );
}

#[test]
fn modules_of_the_library() {
    for (name, source) in [
        ("compression.mos", include_str!("library/compression.mos")),
        ("csv.mos", include_str!("library/csv.mos")),
        ("hash.mos", include_str!("library/hash.mos")),
        ("paths.mos", include_str!("library/paths.mos")),
    ] {
        check_functions(name, source, "");
    }
}

#[test]
fn values_as_bytes() {
    check_functions("binary.mos", include_str!("library/binary.mos"), "");
}

#[test]
fn lists_of_a_fixed_length() {
    let source = include_str!("library/fixed_lists.mos");
    check_functions("fixed_lists.mos", source, "");
}

#[test]
fn numbers_for_keys() {
    check_functions("keys.mos", include_str!("library/keys.mos"), "");
}

#[test]
fn own_type_in_expressions() {
    let source = include_str!("library/selfs.mos");
    check_functions("selfs.mos", source, "");
}

#[test]
fn constants_of_traits() {
    let source = include_str!("library/trait_constants.mos");
    check_functions("trait_constants.mos", source, "");
}

#[test]
fn types_of_traits() {
    let source = include_str!("library/trait_types.mos");
    check_functions("trait_types.mos", source, "");
}

#[test]
fn traits_above_traits() {
    let source = include_str!("library/traits_above.mos");
    check_functions("traits_above.mos", source, "");
}

#[test]
fn traits_of_signs() {
    let source = include_str!("library/sign_traits.mos");
    check_functions("sign_traits.mos", source, "");
}

#[test]
fn numbers_of_cases() {
    let source = include_str!("library/case_numbers.mos");
    check_functions("case_numbers.mos", source, "");
}

#[test]
fn places_that_are_lent() {
    let printed = "by\nto\nto first\nthen by";
    check_functions("lent.mos", include_str!("library/lent.mos"), printed);
}

#[test]
fn parts_of_lists() {
    check_functions("parts.mos", include_str!("library/parts.mos"), "");
}

#[test]
fn values_that_wait_for_a_type() {
    check_functions("waiting.mos", include_str!("library/waiting.mos"), "");
}

#[test]
fn signs_of_types() {
    check_functions("signs.mos", include_str!("library/signs.mos"), "");
}

#[test]
fn bits_of_literals() {
    check_functions("bits.mos", include_str!("library/bits.mos"), "");
}

#[test]
fn handled_events() {
    check("handled.mos", include_str!("library/handled.mos"), "");
}

#[test]
fn keys_that_a_gesture_uses() {
    let source = include_str!("library/keys_in_gestures.mos");
    check("keys_in_gestures.mos", source, "");
}

#[test]
fn fields_for_passwords() {
    check("passwords.mos", include_str!("library/passwords.mos"), "");
}

#[test]
fn pointers_that_can_hover() {
    check("can_hover.mos", include_str!("library/can_hover.mos"), "");
}

#[test]
fn states_that_may_not_be() {
    check("tristate.mos", include_str!("library/tristate.mos"), "");
}

#[test]
fn written_beside_equals() {
    check("written.mos", include_str!("library/written.mos"), "");
}

#[test]
fn names_behind_none() {
    check("arms.mos", include_str!("library/arms.mos"), "");
}

#[test]
fn the_pointer_in_a_component() {
    check(
        "self_hovered.mos",
        include_str!("library/self_hovered.mos"),
        "",
    );
}

#[test]
fn views_that_move_under_the_pointer() {
    check(
        "hover_moved.mos",
        include_str!("library/hover_moved.mos"),
        "",
    );
}

#[test]
fn what_goes_by_its_own_size() {
    check("own_sizes.mos", include_str!("library/own_sizes.mos"), "");
}

#[test]
fn offsets_in_parts_of_the_own_size() {
    check("own_parts.mos", include_str!("library/own_parts.mos"), "");
}

#[test]
fn presses_that_end_early() {
    check("presses.mos", include_str!("library/presses.mos"), "");
}

#[test]
fn views_with_a_key() {
    let printed = "-a\n-b\n-b";
    check("keyed.mos", include_str!("library/keyed.mos"), printed);
}

#[test]
fn the_date_of_today() {
    check("today.mos", include_str!("library/today.mos"), "");
}

#[test]
fn components_in_a_text() {
    check("text_parts.mos", include_str!("library/text_parts.mos"), "");
}

#[test]
fn braces_as_arguments() {
    check("braces.mos", include_str!("library/braces.mos"), "");
}

#[test]
fn lambdas_that_take_a_tuple_apart() {
    check(
        "taken_apart.mos",
        include_str!("library/taken_apart.mos"),
        "",
    );
}

#[test]
fn events_that_are_passed_on() {
    check("passed_on.mos", include_str!("library/passed_on.mos"), "");
}

#[test]
fn presses_at_a_place() {
    check("pressed_at.mos", include_str!("library/pressed_at.mos"), "");
}

#[test]
fn scrolls_that_are_pulled() {
    check("pulled.mos", include_str!("library/pulled.mos"), "");
}

#[test]
fn texts_that_are_only_said() {
    check("said.mos", include_str!("library/said.mos"), "");
}

const FULL: &str = "full screen: true
answer: true, full screen: true
full screen: false
answer: true, full screen: false
full screen: true
full screen: true
answer: true, full screen: true
full screen: true
answer: true, full screen: true
answer: false, full screen: false";

#[test]
fn windows_that_fill_the_screen() {
    check("full.mos", include_str!("library/full.mos"), FULL);
    check("full_each.mos", include_str!("library/full_each.mos"), "");
}

#[test]
fn windows_that_open_later() {
    check(
        "more_windows.mos",
        include_str!("library/more_windows.mos"),
        "",
    );
}

#[test]
fn controls_with_large_text() {
    check("large_text.mos", include_str!("library/large_text.mos"), "");
}

#[test]
fn screens_that_stay_on() {
    check("awake.mos", include_str!("library/awake.mos"), "");
}

#[test]
fn taps_that_are_felt() {
    check("felt.mos", include_str!("library/felt.mos"), "");
}

#[test]
fn controls_that_a_finger_feels() {
    check(
        "control_taps.mos",
        include_str!("library/control_taps.mos"),
        "",
    );
}

#[test]
fn what_two_fingers_enlarge() {
    check("zooming.mos", include_str!("library/zooming.mos"), "");
}

#[test]
fn texts_that_are_read_aloud() {
    check("spoken.mos", include_str!("library/spoken.mos"), "");
}

#[test]
fn what_the_system_opens() {
    check("opened.mos", include_str!("library/opened.mos"), "");
}

#[test]
fn messages_at_a_time() {
    check("later.mos", include_str!("library/later.mos"), "");
}

#[test]
fn messages_with_answers() {
    check("asked.mos", include_str!("library/asked.mos"), "");
}

#[test]
fn keys_that_are_let_go() {
    check("key_up.mos", include_str!("library/key_up.mos"), "");
}

/// `on key` around a text field, and on one.
#[test]
fn what_is_typed_goes_to_the_field_first() {
    check(
        "field_first.mos",
        include_str!("library/field_first.mos"),
        "",
    );
}

#[test]
fn keys_of_commands() {
    check("shortcuts.mos", include_str!("library/shortcuts.mos"), "");
}

#[test]
fn selections_of_fields() {
    check("selections.mos", include_str!("library/selections.mos"), "");
}

/// `on paste`, `on drop` with files, and `clipboard.picture`.
#[test]
fn pasting() {
    check("pasting.mos", include_str!("library/pasting.mos"), "");
}

/// `image.decode` and `png`.
#[test]
fn pictures_become_pixels() {
    check("pictures.mos", include_str!("library/pictures.mos"), "");
}

/// What handlers and functions read from the `let`s of a view.
#[test]
fn lets_of_views() {
    check("view_lets.mos", include_str!("library/view_lets.mos"), "");
    check(
        "unread_lets.mos",
        include_str!("library/unread_lets.mos"),
        "",
    );
}

#[test]
fn lists_in_their_struct() {
    // As it is printed, without a line end.
    let printed = include_str!("library/inline_lists.txt");
    let source = include_str!("library/inline_lists.mos");
    check("inline_lists.mos", source, printed);
}

#[test]
fn values_in_storage() {
    // It says why it can't use something.
    let said =
        "error: what `storage` has under \"todos\" doesn't fit at `0.name`: there is no \"name\"";
    check("keeping.mos", include_str!("library/keeping.mos"), said);
}

#[test]
fn keys_with_conditions() {
    check("guards.mos", include_str!("library/guards.mos"), "");
}

#[test]
fn whether_somebody_looks_at_the_window() {
    check("looking.mos", include_str!("library/looking.mos"), "");
}

/// `carry` and `on drop`, with a mouse.
#[test]
fn carrying() {
    check("carrying.mos", include_str!("library/carrying.mos"), "");
}

#[test]
fn where_scrolls_are() {
    check("scrolls.mos", include_str!("library/scrolls.mos"), "");
}

#[test]
fn what_scrolls_hold_on_to() {
    check("holds.mos", include_str!("library/holds.mos"), "");
}

#[test]
fn where_programs_want_scrolls_to_be() {
    let source = include_str!("library/scroll_places.mos");
    check("scroll_places.mos", source, "");
}

#[test]
fn the_scroll_of_the_page() {
    let source = include_str!("library/page_scroll.mos");
    check("page_scroll.mos", source, "");
}

#[test]
fn components_in_the_background() {
    check(
        "without_a_view.mos",
        include_str!("library/without_a_view.mos"),
        "",
    );
}

#[test]
fn open_services() {
    let source = include_str!("library/open_services.mos");
    check("open_services.mos", source, "");
}

#[test]
fn private_members() {
    let declared = include_str!("library/private.mos");
    let user = include_str!("library/private_user.mos");
    let mut project = Project::new();
    let package = project.add_package("example", "");
    project.add_file(package, "private_members.mos", declared);
    project.add_file(package, "private_user.mos", user);
    check_in(&project, "private_members.mos", declared, "");
    check_in(&project, "private_user.mos", user, "");
}

#[test]
fn focus_rules() {
    check("focus.mos", include_str!("library/focus.mos"), "");
}

#[test]
fn views() {
    check("views.mos", include_str!("library/views.mos"), VIEWS);
}

#[test]
fn grids() {
    check("grids.mos", include_str!("library/grids.mos"), "");
}

#[test]
fn moments() {
    // What the first two tests have rendered goes when they end.
    check(
        "moments.mos",
        include_str!("library/moments.mos"),
        // At the end of a test, everything in it goes too.
        "gone\ngone\ngone\nsettled",
    );
}

#[test]
fn rest() {
    check("rest.mos", include_str!("library/rest.mos"), "");
}

#[test]
fn views_below_the_prompt() {
    check("ask.mos", include_str!("library/ask.mos"), "");
}

#[test]
fn a_program_that_is_no_app_asks() {
    check("ask_alone.mos", include_str!("library/ask_alone.mos"), "");
}

#[test]
fn generic_functions_of_services() {
    let source = include_str!("library/service_generics.mos");
    check("service_generics.mos", source, "");
}

#[test]
fn simd() {
    check("simd.mos", include_str!("library/simd.mos"), "");
}

/// What an app shows for somebody with a language. As when a program is built, only what it uses of the library has code.
fn shown(project: &Project, language: &str) -> String {
    let checked = mosaic_check::check_for(project, &[]);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let mut platform = Memory::default();
    platform.language = language.to_owned();
    let session = Session::start(
        Rc::new(program),
        Box::new(platform),
        Setup::default(),
        Options::default(),
    );
    let session = session.expect("an app that starts");
    assert_eq!(session.stopped().map(ToString::to_string), None);
    session.tree()
}

/// A preview opens a component that nothing calls, so there is no `Text` around one that is a part of a text.
#[test]
fn a_part_of_a_text_alone_in_a_window() {
    let source = r#"
component Term {
  property word: string = "word"
  Span("a $word", underline: true)
}
export component App { if 1 < 2 { Term() } }
"#;
    let tree = session(source, 200.0, 40.0).tree();
    assert!(tree.contains("App Term \"a word\" 0,0"), "{tree}");
}

/// Nothing in this program names the router, which the window has that it doesn't write.
#[test]
fn an_app_with_routes_and_no_window() {
    let source = "app Demo { route \"/\" => Home() }\ncomponent Home { Text(\"at home\") }\n";
    let tree = shown(&Project::single("main.mos", source), "en");
    assert!(tree.contains("at home"), "{tree}");
}

/// Only the forms of the translations call these functions of the library.
#[test]
fn forms_that_depend_on_a_real_number() {
    let source = r#"
app Stars { window Main { Sky() } }
component Sky {
  state size = 1.0
  Column {
    "${size.text(digits: 0)} stars"
    "${size.compact()} moons"
  }
}
"#;
    let german = r#"
"${size.text(digits: 0)} stars" = { one = "${size.text(digits: 0)} Stern", other = "${size.text(digits: 0)} Sterne" }
"${size.compact()} moons" = { one = "${size.compact()} Mond", other = "${size.compact()} Monde" }
"#;
    let mut project = Project::new();
    let package = project.add_package("example", "example/");
    project.add_file(package, "main.mos", source);
    project.add_translations(package, "de", "languages/de.toml", german);
    for (language, wanted) in [
        ("en", ["1 stars", "1 moons"]),
        ("de-AT", ["1 Stern", "1 Mond"]),
    ] {
        let tree = shown(&project, language);
        assert!(wanted.iter().all(|text| tree.contains(text)), "{tree}");
    }
}

/// A function of a real number, as `math.mos` and as the compiler has it.
type One = (&'static str, &'static str, fn(f64) -> f64);
type Two = (&'static str, &'static str, fn(f64, f64) -> f64);
type Three = (&'static str, &'static str, fn(f64, f64, f64) -> f64);

const ONE: [One; 15] = [
    ("sin", "x.sin()", math::sin),
    ("cos", "x.cos()", math::cos),
    ("tan", "x.tan()", math::tan),
    ("asin", "x.asin() / 1deg", math::asin),
    ("acos", "x.acos() / 1deg", math::acos),
    ("atan", "x.atan() / 1deg", math::atan),
    ("exp", "x.exp()", math::exp),
    ("ln", "x.ln()", math::ln),
    ("log2", "x.log2()", math::log2),
    ("log10", "x.log10()", math::log10),
    ("cbrt", "x.cbrt()", math::cbrt),
    ("sin_degrees", "(x * 1deg).sin()", math::sin_degrees),
    ("cos_degrees", "(x * 1deg).cos()", math::cos_degrees),
    ("sin_float32", "x.to_float32().sin()", |x| {
        math::sin_float32(narrow(x))
    }),
    ("exp_float32", "x.to_float32().exp()", |x| {
        math::exp_float32(narrow(x))
    }),
];

const TWO: [Two; 4] = [
    ("atan2", "x.atan2(y) / 1deg", math::atan2),
    ("pow", "x.pow(y)", math::pow),
    ("hypot", "x.hypot(y)", math::hypot),
    ("pow_float32", "x.to_float32().pow(y)", |x, y| {
        math::pow_float32(narrow(x), y)
    }),
];

const THREE: [Three; 2] = [
    ("multiply_add", "x.multiply_add(y, z)", f64::mul_add),
    (
        "multiply_add_float32",
        "x.to_float32().multiply_add(y.to_float32(), z.to_float32())",
        |x, y, z| f64::from((x as f32).mul_add(y as f32, z as f32)),
    ),
];

/// Arguments for `multiply_add`: those of others, sums of which almost nothing is left, and sums a little below the middle between two numbers.
fn sums(pairs: &[(f64, f64)]) -> Vec<(f64, f64, f64)> {
    let near = |v: f64| f64::from_bits(v.to_bits() ^ 1);
    let mut sums = Vec::new();
    for (i, (x, y)) in pairs.iter().enumerate() {
        let product = x * y;
        for z in [
            SPECIAL[i % SPECIAL.len()],
            -product,
            near(-product),
            pairs[i / 2].1,
        ] {
            sums.push((*x, *y, z));
        }
    }
    let two = |k: i32| 2_f64.powi(k);
    let least = f64::from_bits(1);
    // The last number of each is odd, so exactly in the middle the next one would be nearer.
    for (half, digits, z) in [
        (-53, 30, 1.0 + f64::EPSILON),
        (-1001, 30, (1.0 + f64::EPSILON) * two(-948)),
        (-1075, 30, least),
        (-1075, 30, f64::MIN_POSITIVE - least),
        (970, 30, f64::MAX),
        // For `float32`.
        (-24, 23, 1.0 + two(-23)),
        (-100, 23, (1.0 + two(-23)) * two(-76)),
        (-150, 23, two(-149)),
        (103, 23, f64::from(f32::MAX)),
    ] {
        let x = two(half / 2) * (1.0 + two(-digits));
        let y = two(half - half / 2) * (1.0 - two(-digits));
        sums.extend([(x, y, z), (-x, y, z), (x, -y, -z), (-x, -y, -z)]);
    }
    sums
}

/// The nearest `float32`.
fn narrow(x: f64) -> f64 {
    f64::from(x as f32)
}

/// Numbers at which something changes in the functions.
const SPECIAL: [f64; 40] = [
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    -0.5,
    2.0,
    3.0,
    -8.0,
    10.0,
    27.0,
    1000.0,
    1024.0,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    f64::MIN_POSITIVE,
    5e-324,
    f64::MAX,
    f64::MIN,
    0.4375,
    0.6875,
    1.1875,
    2.4375,
    std::f64::consts::FRAC_PI_4,
    std::f64::consts::FRAC_PI_2,
    std::f64::consts::PI,
    709.782_712_893_384,
    -745.133_219_101_941_1,
    710.0,
    -746.0,
    9_007_199_254_740_992.0,
    1e150,
    1e-140,
    1e15,
    30.0,
    45.0,
    90.0,
    270.0,
    360.0,
];

/// How many numbers are tried for each function. More with `MATH_INPUTS=1000000`.
fn inputs() -> Vec<f64> {
    let count = std::env::var("MATH_INPUTS").map_or(3000, |count| count.parse().unwrap());
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let random = (0..count).map(|i| {
        let unit = (next() >> 11) as f64 / (1_u64 << 53) as f64;
        match i % 6 {
            0 => f64::from_bits(next()),
            1 => unit * 2.0 - 1.0,
            2 => (unit * 2.0 - 1.0) * 1000.0,
            3 => (next() % 2001) as f64 / 8.0 - 125.0,
            4 => (unit - 0.5) * 2_f64.powi((next() % 90) as i32 - 40),
            _ => (unit - 0.5) * 1e15,
        }
    });
    SPECIAL.into_iter().chain(random).collect()
}

#[test]
fn math_has_the_same_bits_as_the_compiler() {
    let mut source = String::new();
    for (name, body, _) in ONE {
        source += &format!("func {name}(x: float) -> float = {body}\n");
    }
    for (name, body, _) in TWO {
        source += &format!("func {name}(x: float, y: float) -> float = {body}\n");
    }
    for (name, body, _) in THREE {
        source += &format!("func {name}(x: float, y: float, z: float) -> float = {body}\n");
    }
    let project = Project::single("functions.mos", source);
    let file = project.find("functions.mos").expect("it was added");
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = compile(&project, &options);
    let inputs = inputs();
    let same = |a: f64, b: f64| a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan();
    for (level, mut runtime) in runtimes(&program) {
        let find = |name: &str| find(&program, file, name);
        let mut call = |func: FuncId, args: &[f64]| -> f64 {
            let mut args: Vec<Value> = args.iter().map(|x| Value::Float(*x)).collect();
            runtime.call(func, &mut args).unwrap().as_float()
        };
        for (name, _, of_compiler) in ONE {
            let func = find(name);
            for x in &inputs {
                let (a, b) = (call(func, &[*x]), of_compiler(*x));
                assert!(
                    same(a, b),
                    "{level:?}: {name}({x:e}) is {a:e}, and {b:e} in the compiler"
                );
            }
        }
        let pairs = SPECIAL
            .iter()
            .flat_map(|x| SPECIAL.iter().map(move |y| (*x, *y)));
        let pairs: Vec<(f64, f64)> = pairs
            .chain(inputs.windows(2).map(|w| (w[0], w[1])))
            .collect();
        for (name, _, of_compiler) in TWO {
            let func = find(name);
            for (x, y) in &pairs {
                let (a, b) = (call(func, &[*x, *y]), of_compiler(*x, *y));
                assert!(
                    same(a, b),
                    "{level:?}: {name}({x:e}, {y:e}) is {a:e}, and {b:e} in the compiler"
                );
            }
        }
        let sums = sums(&pairs);
        for (name, _, of_compiler) in THREE {
            let func = find(name);
            for (x, y, z) in &sums {
                let (a, b) = (call(func, &[*x, *y, *z]), of_compiler(*x, *y, *z));
                assert!(
                    same(a, b),
                    "{level:?}: {name}({x:e}, {y:e}, {z:e}) is {a:e}, and {b:e} in the compiler"
                );
            }
        }
    }
}

/// Signs that the font for code would join, in a text and in a `draw`: as they come, without ligatures, in `font.code`, and each
/// character on its own.
#[test]
fn ligatures_can_be_off() {
    let mut session = session(
        r##"
draw Drawn(text: string, kind: Font) {
  func paint(canvas: Canvas, size: Size) { canvas.text(text, Point(0px, 24px), font: kind, color: #000000) }
}
component Signs {
  property kind: Font
  Row(size: .hug) {
    Text("a != b, a -> b, a <= b, --help", font: kind, width: 560px)
    Drawn("a != b, a -> b, a <= b, --help", kind: kind, width: 560px, height: 30px)
  }
}
export component App {
  computed joined = Font("system_mono", size: 20px, line: 30px)
  Column(size: .hug, background: color.surface, color: color.text) {
    Signs(kind: joined)
    Signs(kind: joined.with(ligatures: false))
    Signs(kind: font.code.with(size: 20px, line: 30px))
    Row(size: .hug) {
      for c in "a != b, a -> b, a <= b, --help" { Text("$c", font: joined, width: 12px, overflow: .clip) }
    }
  }
}
import std.drawing.{Canvas, Point, Size}
import std.ui.{Base}
"##,
        1120.0,
        120.0,
    );
    let picture = session.picture();
    if let Ok(folder) = std::env::var("MOSAIC_KEEP") {
        let file = std::path::Path::new(&folder).join("ligatures.png");
        std::fs::write(file, session.png()).expect("a folder for the picture");
    }
    let row = |left: u32, n: u32| -> Vec<u32> {
        (0..30)
            .flat_map(|y| (0..560).map(move |x| (left + x, 30 * n + y)))
            .map(|(x, y)| picture.get(x as _, y as _))
            .collect()
    };
    for left in [0, 560] {
        assert!(row(left, 0) != row(left, 1), "joined at {left}");
        assert!(row(left, 1) == row(left, 2), "`font.code` at {left}");
    }
    assert!(row(0, 1) == row(0, 3), "every character on its own");
}

/// `Path.parse` and the reader of icons in `mosaic_paint` know the same shapes: those of all icons, and texts made of pieces.
#[test]
fn paths_are_read_as_icons_are() {
    let source = "
export func numbers(text: string) -> List<float>? {
  var out: List<float> = []
  let path = Path.parse(text)?
  for command in path.commands {
    match command {
      case .move(p) => { out = out.concat([0.0, p.x / 1px, p.y / 1px]) }
      case .line(p) => { out = out.concat([1.0, p.x / 1px, p.y / 1px]) }
      case .quad(a, p) => { out = out.concat([2.0, a.x / 1px, a.y / 1px, p.x / 1px, p.y / 1px]) }
      case .cubic(a, b, p) => {
        out = out.concat([3.0, a.x / 1px, a.y / 1px, b.x / 1px, b.y / 1px, p.x / 1px, p.y / 1px])
      }
      case .close => { out.push(4.0) }
    }
  }
  return out
}
import std.drawing.{Path}
";
    let project = Project::single("paths.mos", source);
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = compile(&project, &options);
    let func = find(&program, project.find("paths.mos").unwrap(), "numbers");
    let (_, mut runtime) = runtimes(&program).last().expect("two of them");
    let mut read = |text: &str| -> Option<Vec<f64>> {
        let found = runtime.call(func, &mut [Value::from(text)]).unwrap();
        found
            .into_option()
            .map(|list| list.as_list().iter().map(|x| x.as_float()).collect())
    };

    let icons = include_str!("../../../std/icons/lucide.mos");
    let mut texts: Vec<String> = icons
        .split("path: \"")
        .skip(1)
        .map(|rest| rest[..rest.find('"').unwrap()].to_owned())
        .collect();
    assert!(texts.len() > 1000);
    let pieces: Vec<&str> =
        "M m L l H h V v C c S s Q q T t A a Z z 0 1 01 11 2 3.5 -4 .5 -.25 1e1 2e-1 9. , - e x"
            .split(' ')
            .collect();
    let mut state = 7_u64;
    let mut next = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % below
    };
    for n in 0..4000 {
        let mut text = "M1 2".to_owned();
        for _ in 0..next(1 + n % 12) {
            // Mostly numbers, of which commands need up to seven.
            let piece = if next(4) == 0 {
                next(pieces.len())
            } else {
                20 + next(12)
            };
            text += pieces[piece];
            text += ["", " ", ","][next(3)];
        }
        texts.push(text);
    }

    let (mut wrong, mut rounded) = (0, 0);
    for text in &texts {
        let right = mosaic_paint::Path::from_svg(text);
        let ours = read(text);
        // Such as `1e1013`, which has no place in a picture.
        let is_endless = |path: &mosaic_paint::Path| {
            let shown = format!("{path:?}");
            shown.contains("inf") || shown.contains("NaN")
        };
        if right.as_ref().is_some_and(is_endless) {
            continue;
        }
        assert_eq!(right.is_some(), ours.is_some(), "{text}");
        let (Some(right), Some(ours)) = (right, ours) else {
            wrong += 1;
            continue;
        };
        let mut path = mosaic_paint::Path::new();
        let mut rest = ours.iter().map(|x| *x as f32);
        while let Some(kind) = rest.next() {
            let mut point = || mosaic_paint::Point::new(rest.next().unwrap(), rest.next().unwrap());
            match kind as i32 {
                0 => path.move_to(point()),
                1 => path.line_to(point()),
                2 => path.quad_to(point(), point()),
                3 => path.cubic_to(point(), point(), point()),
                _ => path.close(),
            }
        }
        let shown = [&right, &path].map(|path| format!("{path:?}"));
        let [(verbs, points), (our_verbs, our_points)] = shown
            .each_ref()
            .map(|shown| shown.split_once("points").unwrap());
        if verbs != our_verbs {
            // The other one has less precise numbers, so half of a circle can become five curves instead of four.
            let without = |verbs: &str| verbs.replace("Cubic, ", "").replace("Cubic", "");
            assert_eq!(without(verbs), without(our_verbs), "{text}");
            rounded += 1;
            continue;
        }
        let numbers = |text: &str| -> Vec<f32> {
            text.split(|c: char| !(c.is_ascii_digit() || ".-+e".contains(c)))
                .filter_map(|word| word.parse().ok())
                .collect()
        };
        let (points, our_points) = (numbers(points), numbers(our_points));
        assert_eq!(points.len(), our_points.len(), "{text}");
        for (a, b) in points.iter().zip(&our_points) {
            assert!(
                (a - b).abs() <= 2e-4 * a.abs().max(1.0),
                "{a} is {b} in {text}"
            );
        }
    }
    println!(
        "{} texts, {wrong} of them no paths, {rounded} with other pieces",
        texts.len()
    );
    assert!(wrong < texts.len() / 2 && rounded < 50);
}

/// The shape of an icon, painted by a `draw`, next to the icon itself.
#[test]
fn a_path_from_svg_is_painted() {
    let mut session = session(
        r##"
const shape = "M10 13H6M10 15v-4a2 2 0 0 0-4 0v4M14 14.5a.5.5 0 0 0 .5.5h1a2.5 2.5 0 0 0 2.5-2.5v-1A2.5 2.5 0 0 0 15.5 9h-1a.5.5 0 0 0-.5.5zM4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-16a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2z"
draw Shape(tint: Color) {
  func paint(canvas: Canvas, size: Size) {
    canvas.scale(by: 5.0)
    canvas.stroke_path(Path.parse(shape) ?? Path(), Stroke(2px, tint, cap: .round))
  }
}
export component App {
  Row(size: .hug, background: color.surface, color: color.text) {
    Shape(tint: color.text, size: 120px)
    Icon(IconData("ad", path: shape), size: 120px)
  }
}
import std.drawing.{Canvas, Path, Size, Stroke}
import std.style.{IconData}
"##,
        240.0,
        120.0,
    );
    let picture = session.picture();
    if let Ok(folder) = std::env::var("MOSAIC_KEEP") {
        let file = std::path::Path::new(&folder).join("path.png");
        std::fs::write(file, session.png()).expect("a folder for the picture");
    }
    let red = |x, y| i64::from(picture.get(x, y) & 0xff);
    let all = (0..120).flat_map(|y| (0..120).map(move |x| (x, y)));
    let (mut dark, mut other) = (0, 0);
    for (x, y) in all {
        dark += usize::from(red(x, y) < 128);
        other += usize::from((red(x, y) - red(120 + x, y)).abs() > 48);
    }
    // Only the ends of lines and corners may differ, as icons have round ones.
    assert!(dark > 1500 && other < 60, "{dark} px, {other} differ");
}

const LAST_MOMENT: &str = r#"
service drafts {
  state text = ""
  state count = 0
  func write(new: string) {
    text = new
    let last = [1][new.count]
    count = last
  }
}
component App {
  consume drafts, storage
  state later = ""
  watch drafts.text { later = drafts.text; storage.set("watched", later) }
  Column {
    Button(on click => drafts.write("a")) { "one" }
    Button(on click => drafts.write("ab")) { "two" }
  }
}
app Notes {
  window Main { App() }
  on stop(problem) {
    storage.set("draft", "${drafts.text} ${drafts.count}")
    storage.set("problem", "${problem.code} at ${problem.place}: ${problem.message}")
    files.write("log.txt", problem.code)
    drafts.write("abc")
    storage.set("after", "never")
  }
}
import std.ui.{Button}
"#;

#[test]
fn the_last_moment_has_the_place_in_the_program() {
    let source = r#"
component App {
  state all = [int.greatest]
  state total = 0
  Button(on click { all.push(1); total = all.sum() }) { "add $total" }
}
app Sums {
  window Main { App() }
  on stop(problem) { storage.set("at", problem.place) }
}
import std.ui.{Button}
"#;
    let project = Project::single("app.mos", source);
    let program = Rc::new(compile(&project, &MonoOptions::app()));
    let sources = project.sources().clone();
    let options = Options {
        places: Some(Rc::new(move |span| sources.locate(span))),
        ..Options::default()
    };
    let platform = Box::new(Memory::default());
    let mut session =
        Session::start(program, platform, Setup::default(), options).expect("the setup is right");
    let click: Action = "click button".parse().expect("an action");
    let trap = session.act(&click).expect_err("the program stops");
    assert_eq!(trap.code(), Code::IntOverflow);
    let memory = session.platform::<Memory>().expect("it is this one");
    let at = memory.storage.get("at").map(|text| text.to_string());
    assert_eq!(at.as_deref(), Some("app.mos:5:42"));
}

#[test]
fn a_program_that_stops_can_still_save_something() {
    let project = Project::single("app.mos", LAST_MOMENT);
    let program = Rc::new(compile(&project, &MonoOptions::app()));
    let options = Options {
        places: Some(Rc::new(|span| format!("app.mos:{}", span.start))),
        ..Options::default()
    };
    let setup = Setup::default();
    let platform = Box::new(Memory::default());
    let mut session =
        Session::start(program, platform, setup, options).expect("the setup is right");
    let click: Action = r#"click "one""#.parse().expect("an action");
    let trap = session.act(&click).expect_err("the program stops");
    assert_eq!(trap.code(), Code::ListIndex);
    let memory = session.platform::<Memory>().expect("it is this one");
    let kept = |key: &str| memory.storage.get(key).map(|text| text.to_string());
    let log = memory.files.read("log.txt").expect("it was written");
    assert_eq!(log, b"list.index");
    assert_eq!(kept("draft").as_deref(), Some("a 0"));
    let place = LAST_MOMENT.find("[1][new.count]").expect("it is there");
    let problem =
        format!("list.index at app.mos:{place}: position 1 is outside of a list with 1 item");
    assert_eq!(kept("problem"), Some(problem));
    assert_eq!(kept("after"), None);
    assert_eq!(kept("watched"), None);
    // The first reason counts.
    assert_eq!(session.stopped(), Some(&trap));
}

/// A file that no test names is never run, and nobody would see that it fails.
#[test]
fn each_file_is_run() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut forgotten = Vec::new();
    for entry in std::fs::read_dir(here.join("tests/library")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "mos") {
            continue;
        }
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let named = format!("library/{name}.mos");
        if !include_str!("library.rs").contains(&named) {
            forgotten.push(name);
        }
    }
    forgotten.sort();
    assert_eq!(forgotten, [""; 0], "add a test above for each");
}
