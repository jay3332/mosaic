//! Running tests, exploring states, and making variants.

mod common;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use mosaic_base::SourceMap;
use mosaic_interp::Code;
use mosaic_interp::data::Data;
use mosaic_interp::platform::{Memory, Platform};
use mosaic_interp::tools::{
    Changes, Dimension, Exploration, Explored, Limits, Outcome, Report, Session, Setup,
    TestOptions, explore, run_tests, variants,
};
use mosaic_ir::Program;
use mosaic_scene::Size;

fn world() -> Box<dyn Platform> {
    Box::new(Memory::default())
}

fn setup(component: &str) -> Setup {
    Setup {
        component: Some(component.to_owned()),
        size: Size::new(300.0, 300.0),
        ..Setup::default()
    }
}

const TESTS: &str = r#"
component Counter {
  property from: int = 0
  state count: int = from
  Column {
    Text("$count")
    Button(on click => count += 1) { "More" }
  }
}
test "adds one" {
  let view = render Counter(from: 3)
  view.find(.button, "More").click()
  expect view.text() == "4\nMore"
}
test "adds two" {
  let view = render Counter()
  view.find(.button, "More").click()
  print("clicked once")
  expect view.has(.button, "More") && view.text() == "2\nMore"
}
test "finds nothing" {
  let view = render Counter()
  view.find(.button, "Less").click()
}
test "never ends" {
  var n = 0
  while n >= 0 { n = 1 }
}
test "looks the same" {
  let view = render Counter() at (60px, 60px)
  expect view.matches_picture("counter")
}
"#;

fn run(source: &str, options: &TestOptions) -> Report {
    let program = common::lower(source);
    let mut sources = SourceMap::new();
    sources.add("app.mos", source);
    let mut count = 0;
    let report = run_tests(&program, &sources, options, &mut |_| count += 1);
    assert_eq!(count, report.results.len());
    report
}

fn folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("mosaic-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn failures_say_everything() {
    let folder = folder("pictures");
    let files: Vec<_> = common::lower(TESTS)
        .tests
        .iter()
        .map(|t| t.span.file)
        .collect();
    let options = TestOptions {
        time_limit: Duration::from_millis(300),
        folders: HashMap::from([(files[0], folder.clone())]),
        ..TestOptions::default()
    };
    let report = run(TESTS, &options);
    let names: Vec<_> = report.results.iter().map(|r| r.name.as_str()).collect();
    let all = [
        "adds one",
        "adds two",
        "finds nothing",
        "never ends",
        "looks the same",
    ];
    assert_eq!(names, all);
    assert_eq!(report.failed(), 3, "{}", report.to_text());
    let failure = |at: usize| match &report.results[at].outcome {
        Outcome::Failed(failure) => failure,
        Outcome::Passed => panic!("{} passed", all[at]),
    };
    let two = failure(1);
    assert_eq!(two.trap.code(), Code::TestExpect);
    assert_eq!(
        two.trap.sides().unwrap(),
        &["\"1\\nMore\"".to_owned(), "\"2\\nMore\"".to_owned()]
    );
    assert_eq!(two.source, "view.text() == \"2\\nMore\"");
    assert_eq!(report.results[1].printed, ["clicked once"]);
    assert_eq!(two.screens.len(), 1);
    assert!(two.screens[0].contains("Text \"1\""), "{}", two.screens[0]);
    let text = report.to_text();
    for part in ["left:  \"1\\nMore\"", "clicked once", "2 passed, 3 failed"] {
        assert!(text.contains(part), "{text}");
    }
    assert_eq!(failure(2).trap.code(), Code::TestNotFound);
    assert_eq!(failure(3).trap.code(), Code::Interrupted);
    assert!(failure(3).trap.message().contains("longer than 0.3 s"));
    // The picture is right from now on.
    assert_eq!(report.results[4].new_pictures, [folder.join("counter.png")]);
    let only = TestOptions {
        filter: Some("looks".to_owned()),
        ..options
    };
    let again = run(TESTS, &only);
    assert_eq!(
        (again.failed(), again.results.len(), again.left_out),
        (0, 1, 4)
    );
    assert!(again.results[0].new_pictures.is_empty());
    let other = run(
        &TESTS.replace("Text(\"$count\")", "Text(\"$count!\")"),
        &only,
    );
    let Outcome::Failed(failure) = &other.results[0].outcome else {
        panic!("the picture is another one")
    };
    assert_eq!(failure.pictures, [folder.join("counter.new.png")]);
    assert!(folder.join("counter.new.png").exists());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn many_tests_run_at_the_same_time() {
    let mut source = TESTS[..TESTS.find("test \"adds one\"").unwrap()].to_owned();
    for i in 0..40 {
        source += &format!(
            "test \"number {i}\" {{\n  let view = render Counter(from: {i})\n  \
             view.find(.button, \"More\").click()\n  expect view.text() == \"{}\\nMore\"\n}}\n",
            i + 1
        );
    }
    let threads = TestOptions {
        threads: 4,
        ..TestOptions::default()
    };
    let report = run(&source, &threads);
    assert_eq!(report.failed(), 0, "{}", report.to_text());
    let names: Vec<_> = report.results.iter().map(|r| r.name.clone()).collect();
    let wanted: Vec<_> = (0..40).map(|i| format!("number {i}")).collect();
    assert_eq!(names, wanted);
}

const DIALOG: &str = r#"
component App {
  state is_open = false
  state name = ""
  state saved = ""
  Column(width: 200px) {
    Button(on click => is_open = true) { "Edit" }
    if saved != "" { Text("Saved $saved") }
    if is_open {
      TextInput(label: "Name", value: name, on change(v) => name = v)
      Button(disabled: name == "", on click { saved = name; is_open = false; name = "" }) { "Save" }
      Button(on click => is_open = false) { "Cancel" }
    }
  }
}
"#;

fn explored(source: &str, limits: &Limits) -> Explored {
    let program = Rc::new(common::lower(source));
    explore(&program, &world, &setup("App"), &common::options(), limits).unwrap()
}

#[test]
fn finds_every_state() {
    let limits = Limits {
        depth: 10,
        ..Limits::default()
    };
    let found = explored(DIALOG, &limits);
    assert!(found.is_complete);
    let ways: Vec<_> = found
        .states
        .iter()
        .map(|state| {
            let way: Vec<_> = state.way.iter().map(ToString::to_string).collect();
            way.join("; ")
        })
        .collect();
    // Closed, open, open with a name, each also after something was saved, and closed with a name that isn't saved.
    assert!(ways.contains(&String::new()));
    assert!(
        ways.contains(&"click button \"Edit\"".to_owned()),
        "{ways:#?}"
    );
    assert!(
        ways.contains(
            &"click button \"Edit\"; type textbox \"Name\" \"Sample\"; click button \"Save\""
                .to_owned()
        ) || ways
            .iter()
            .any(|way| way.ends_with("click button \"Save\"")),
        "{ways:#?}"
    );
    assert_eq!(found.states.len(), 8, "{ways:#?}");
    let state = &found.states[1];
    assert!(state.picture.is_some() && state.tree.contains("Cancel"));
    assert!(
        found
            .edges
            .iter()
            .any(|edge| edge.from == 0 && edge.to == 1)
    );
    let few = explored(
        DIALOG,
        &Limits {
            states: 3,
            pictures: false,
            ..Limits::default()
        },
    );
    assert!(!few.is_complete);
    assert_eq!(few.states.len(), 3);
}

#[test]
fn explores_stops_time_and_lists() {
    let found = explored(
        r#"
component App {
  consume clock
  state left: int = 2
  state is_late = false
  mount { await clock.sleep(5s); is_late = true }
  Column(width: 200px) {
    for i in 0..<20 key i { Button(on click => left = 7 % left - 1) { "Row $i" } }
    if is_late { Text("late") }
  }
}
"#,
        &Limits {
            problems: false,
            ..Limits::default()
        },
    );
    let stopped: Vec<_> = found
        .states
        .iter()
        .filter_map(|s| s.stopped.as_ref())
        .collect();
    assert!(!stopped.is_empty());
    assert!(
        stopped
            .iter()
            .all(|trap| trap.code() == Code::IntDivideByZero)
    );
    assert!(found.states.iter().any(|state| state.tree.contains("late")));
    let from_start: Vec<_> = found.edges.iter().filter(|edge| edge.from == 0).collect();
    assert_eq!(from_start.len(), 3, "{from_start:#?}");
}

#[test]
fn shows_variants() {
    let source = r#"
component App {
  property space: px = 8px
  property label: string
  Column(gap: space, width: 100px) {
    Text(label, color: if dark { #eeeeee } else { #111111 })
    Text("Second", color: #111111)
    Text("$space", color: #111111, height: 0px, overflow: .hidden)
  }
}
"#
    .replace(", height: 0px, overflow: .hidden", "");
    let program = Rc::new(common::lower(&source));
    let px = |values: &[f64]| values.iter().copied().map(Data::Float).collect::<Vec<_>>();
    let exploration = Exploration {
        vary: vec![
            Dimension {
                what: Changes::Dark,
                values: vec![Data::Bool(false), Data::Bool(true)],
            },
            Dimension {
                what: Changes::Property("space".to_owned()),
                values: px(&[3.0, 8.0, 8.0]),
            },
        ],
        across: vec![Dimension {
            what: Changes::Width,
            values: px(&[200.0, 300.0]),
        }],
        judge: vec!["rhythm".to_owned(), "contrast".to_owned()],
    };
    let found = variants(
        &program,
        &world,
        &setup("App"),
        &common::options(),
        &exploration,
    )
    .unwrap();
    let numbers: Vec<_> = found.variants.iter().map(|v| v.number).collect();
    assert_eq!(numbers, [2, 1], "{:?}", found.left_out);
    assert_eq!(found.left_out.len(), 4);
    assert!(
        found.left_out[0].1.contains("same as number 2"),
        "{:?}",
        found.left_out
    );
    let best = &found.variants[0];
    assert_eq!(best.shown.len(), 2);
    assert_eq!(best.shown[1].picture.width(), 300);
    assert_eq!(best.measures.rhythm, 1.0);
    assert!(best.score > found.variants[1].score);
    let wrong = |exploration: &Exploration| {
        let found = variants(
            &program,
            &world,
            &setup("App"),
            &common::options(),
            exploration,
        );
        found.err().unwrap().0
    };
    let taste = Exploration {
        judge: vec!["taste".to_owned()],
        ..exploration.clone()
    };
    assert!(wrong(&taste).contains("These can: contrast"));
    let mut many = exploration;
    many.across[0].values = px(&[1.0; 100]);
    assert!(wrong(&many).contains("At most 256"));
}

#[test]
fn threads_can_share_programs() {
    fn shared<T: Send + Sync>() {}
    shared::<Program>();
    shared::<TestOptions>();
    shared::<Report>();
}

#[test]
fn private_fields_are_left_out() {
    let source = r#"
struct Token { id: int, private secret: string, private uses: int = 0 }
struct Lock { private code: int }
test "tokens" { expect Token(id: 1, secret: "abc") == Token(id: 1, secret: "def") }
test "locks" { expect [Lock(code: 1)] == [] }
"#;
    let report = run(source, &TestOptions::default());
    let text = report.to_text();
    assert!(text.contains("Token(id: 1, …)"), "{text}");
    assert!(text.contains("[Lock(…)]"), "{text}");
    assert!(
        !text.contains("uses:") && !text.contains("code: 1)]\n"),
        "{text}"
    );
}

#[test]
fn a_thousand_values_that_need_each_other() {
    let mut source = "component App {\n  state v0 = 1\n  Text(\"$v1000\")\n".to_owned();
    for i in 1..=1000 {
        source += &format!("  computed v{i} = v{} + 1\n", i - 1);
    }
    source += "}\ntest \"the last one\" {\n  let view = render App()\n  expect view.text() == \"1001\"\n}\n";
    let report = run(&source, &TestOptions::default());
    assert_eq!(report.failed(), 0, "{}", report.to_text());
}

const ENDS: &str = r#"
context dark: bool = false
component Counter {
  state count: int = 1
  Column(on disappear => print("${10 / (count - 3)}")) {
    Text("$count")
    Button(on click => count += 1) { "More" }
  }
}
test "ends with two" {
  let view = render Counter() with { dark: true } at (60px, 80px)
  view.find(.button, "More").click()
}
test "fails before three" {
  let view = render Counter() at (60px, 80px)
  view.find(.button, "More").click()
  expect view.has(.text, "Three")
  view.find(.button, "More").click()
}
test "fails when it goes" {
  let view = render Counter() at (60px, 80px)
  view.find(.button, "More").click()
  view.find(.button, "More").click()
}
test "shows nothing" { expect 1 == 1 }
"#;

/// What a test has on the screen stays there for whoever looks at it, and it passes or fails as it does with [`run_tests`].
#[test]
fn the_end_of_a_test_can_be_seen() {
    let program = Rc::new(common::lower(ENDS));
    let names: Vec<_> = program.tests.iter().map(|test| &*test.name).collect();
    let report = run(ENDS, &TestOptions::default());
    let after = |name: &str| {
        let at = names.iter().position(|one| *one == name).unwrap();
        let options = common::options();
        let session =
            Session::after_test(program.clone(), at, &world, Setup::default(), options).unwrap();
        let has_failed = matches!(report.results[at].outcome, Outcome::Failed(_));
        assert_eq!(session.stopped().is_some(), has_failed, "{name}");
        session
    };
    let mut two = after("ends with two");
    assert!(
        two.tree().to_string().contains("Text \"2\""),
        "{}",
        two.tree()
    );
    assert_eq!(two.scene().window_size(), Size::new(60.0, 80.0));
    assert!(two.is_dark());
    // What the test said about its window stays, and the rest is up to whoever looks.
    two.resize(Size::new(90.0, 40.0));
    assert_eq!(two.scene().window_size(), Size::new(90.0, 40.0));
    let early = after("fails before three");
    assert_eq!(early.stopped().unwrap().code(), Code::TestExpect);
    assert!(
        early.tree().to_string().contains("Text \"2\""),
        "{}",
        early.tree()
    );
    // Only what runs when it goes away divides by zero, so it is still to be seen.
    let late = after("fails when it goes");
    assert_eq!(late.stopped().unwrap().code(), Code::IntDivideByZero);
    assert!(
        late.tree().to_string().contains("Text \"3\""),
        "{}",
        late.tree()
    );
    assert_eq!(after("shows nothing").windows(), []);
}

const ITEMS: &str = r#"
struct Snack { name: string, price: int }
const prices: List<int> = [4, 7, -3, 0, -9]

test "for all" { expect forall x in prices { x > 0 } }
test "for all of some" { expect forall x in prices where x != -3 { x + 1 > 0 && x < 5 } }
test "for pairs" { expect forall a, b in prices where a != b { a + b != 4 } }
test "for all of a set" { let seen: Set<string> = ["a", "bc"]; expect forall x in seen { x.count == 1 } }
test "for all in all" {
  let rows = [[1, 2], [3, 40, 5]]
  expect forall row in rows { forall x in row { x < 10 } }
}
test "for one" { expect exists x in prices { x == 5 } }
test "for one of two" { expect exists x in prices.take(2) where x > 0 { x == 5 } }
test "for one of none" { let none_there: List<int> = []; expect exists x in none_there { x == 5 } }
test "all" {
  let snacks = [Snack("Tea", 2), Snack("Cake", 5)]
  expect snacks.all(snack => snack.price < 5)
}
test "all, with a function" { let is_small = (x: int) => x < 5; expect prices.all(is_small) }
test "any" { expect prices.any(x => x == 5) }
test "the second part" { expect prices.count == 5 && prices.any(x => x == 4) && prices.all(x => x > -9) }
test "these are true" {
  let none_there: List<int> = []
  expect forall x in none_there { x > 5 }
  expect none_there.all(x => x > 5) && !none_there.any(x => x > 5)
  expect prices.all(x => x < 10) && prices.any(x => x == -9)
  expect exists a, b in prices { a + b == 4 && a != b }
  var tried = 0
  expect prices.any(x => { tried += 1; x == 7 })
  expect tried == 2
}
"#;

#[test]
fn a_failure_names_the_items() {
    let report = run(ITEMS, &TestOptions::default());
    let one = |name: &str| {
        let result = report.results.iter().find(|result| result.name == name);
        match &result.unwrap_or_else(|| panic!("no {name}")).outcome {
            Outcome::Failed(failure) => {
                assert_eq!(failure.trap.code(), Code::TestExpect, "{:?}", failure.trap);
                let items = failure.trap.items();
                let items = items.unwrap_or_else(|| panic!("{name}: {:?}", failure.trap));
                let sides = failure.trap.sides().map(|sides| sides.join(" and "));
                (items.lines(str::to_owned).join("; "), sides)
            }
            Outcome::Passed => panic!("{name} passed"),
        }
    };
    for (name, items, sides) in [
        ("for all", "`x` is -3, at position 2", Some("-3 and 0")),
        (
            "for all of some",
            "`x` is 7, at position 1",
            Some("7 and 5"),
        ),
        (
            "for pairs",
            "`a` is 4, at position 0; `b` is 0, at position 3",
            Some("4 and 4"),
        ),
        ("for all of a set", "`x` is \"bc\"", Some("2 and 1")),
        (
            "for all in all",
            "`row` is [3, 40, 5], at position 1; `x` is 40, at position 1",
            Some("40 and 10"),
        ),
        ("for one", "none of the 5 items fits: 4, 7, -3, …", None),
        ("for one of two", "none of the 2 items fits: 4, 7", None),
        ("for one of none", "there are no items", None),
        ("all, with a function", "the item is 7, at position 1", None),
        ("any", "none of the 5 items fits: 4, 7, -3, …", None),
        ("the second part", "`x` is -9, at position 4", None),
    ] {
        let (seen, both) = one(name);
        assert_eq!((seen.as_str(), both.as_deref()), (items, sides), "{name}");
    }
    let (snack, _) = one("all");
    assert!(
        snack.starts_with("`snack` is ")
            && snack.contains("Cake")
            && snack.ends_with("at position 1"),
        "{snack}"
    );
    assert_eq!(report.failed(), 12, "{}", report.to_text());
}
