//! Things inside of things inside of things, and very many of them. A program can be too much for an implementation, but this is a stop with a
//! code, and never the end of the process.

use crate::common::shown::Shown;
use mosaic_interp::Code;

/// Shows an app with this in it, and clicks on the box above it.
fn app(rest: &str) -> Shown {
    let mut shown = Shown::new(&format!(
        r#"
component App {{
  consume clock
  state n = 0
  state shown = ""
  Column {{
    Box(width: 100px, height: 20px, on click => n += 1)
    Part(n: n)
  }}
}}
{rest}
"#
    ));
    shown.click(0, 5.0, 5.0);
    shown
}

#[test]
fn components_in_themselves_without_an_end() {
    let shown = app(r#"
component Part {
  property n: int
  Column { Part(n: n + 1) }
}
"#);
    assert_eq!(shown.stopped(), Some(Code::TooDeep));
    let shown = app(r#"
component Part {
  property n: int
  Around { Around { Part(n: n + 1) } }
}
component Around {
  property children: View
  Box { children }
}
"#);
    assert_eq!(shown.stopped(), Some(Code::TooDeep));
    // Without a node in between.
    let shown = app(r#"
component Part {
  property n: int
  Part(n: n + 1)
}
"#);
    assert_eq!(shown.stopped(), Some(Code::TooDeep));
}

#[test]
fn components_a_few_hundred_levels_deep() {
    // Without optimizing, a level takes more of the stack on Windows than a test has for it.
    let roomy = std::thread::Builder::new().stack_size(16 << 20);
    roomy.spawn(levels).unwrap().join().unwrap();
}

fn levels() {
    let mut shown = app(r#"
component Part {
  property n: int
  if n > 0 { Level(left: 250, n: n) }
}
component Level {
  property left: int
  property n: int
  watch n { if left % 100 == 0 { print("$left: $n") } }
  Column(on disappear => if left % 100 == 0 { print("$left is gone") }) {
    if left > 0 { Level(left: left - 1, n: n) } else { Text("$n") }
  }
}
"#);
    assert_eq!(shown.stopped(), None);
    assert_eq!(shown.labels(0), "1");
    shown.click(0, 5.0, 5.0);
    assert_eq!(shown.printed(), "200: 2; 100: 2; 0: 2");
    assert_eq!(shown.labels(0), "2");
    shown.rt.close(0);
    assert_eq!(shown.printed(), "0 is gone; 100 is gone; 200 is gone");
    assert_eq!(shown.rt.remains(), [""; 0]);
}

/// Prints what a function gives, or stops because it is too deep.
#[track_caller]
fn either(name: &str, functions: &str, wanted: &str) {
    let mut shown = app(&format!(
        r#"
component Part {{
  property n: int
  consume clock
  watch n {{ run() }}
  Text("$n")
  {functions}
}}
"#
    ));
    shown.frame(16.0);
    match shown.stopped() {
        None => assert_eq!(shown.printed(), wanted, "{name}"),
        stopped => assert_eq!(stopped, Some(Code::TooDeep), "{name}"),
    }
}

#[test]
fn calls_through_functions_of_lists() {
    for depth in [100, 1000, 100_000] {
        either(
            "lambdas",
            &format!(
                r#"
  func run() {{ print("${{deep({depth})}}") }}
  func deep(n: int) -> int = if n == 0 {{ 0 }} else {{ [n].map(x => next(x))[0] }}
  func next(n: int) -> int = deep(n - 1) + 1
"#
            ),
            &depth.to_string(),
        );
    }
}

#[test]
fn tasks_that_wait_for_tasks() {
    for depth in [100, 1000, 20_000] {
        either(
            "tasks",
            &format!(
                r#"
  async func run() {{ print("${{await deep({depth})}}") }}
  async func deep(n: int) -> int {{
    if n == 0 {{ return 0 }}
    return (await deep(n - 1)) + 1
  }}
"#
            ),
            &depth.to_string(),
        );
        // They all end one after the other, or are cancelled from the inside.
        either(
            "tasks that wait",
            &format!(
                r#"
  async func run() {{ print("${{await deep({depth})}}") }}
  async func deep(n: int) -> int {{
    if n == 0 {{ await clock.sleep(10ms); return 0 }}
    return (await deep(n - 1)) + 1
  }}
"#
            ),
            &depth.to_string(),
        );
    }
}

#[test]
fn many_tasks_that_are_cancelled() {
    let mut shown = app(r#"
component Part {
  property n: int
  if n % 2 == 1 { Waits() }
}
component Waits {
  consume clock
  state left = 0
  mount { await deep(3000) }
  mount { for i in 0..<3000 { spawn one() } }
  async func one() { defer left += 1; await clock.sleep(1s) }
  async func deep(n: int) {
    defer { left += 1; if left == 6000 { print("all") } }
    if n == 1 { await clock.sleep(1s) } else { await deep(n - 1) }
  }
  Text("$left")
}
"#);
    assert_eq!(shown.stopped(), None);
    shown.click(0, 5.0, 5.0);
    assert_eq!(shown.stopped(), None);
    assert_eq!(shown.printed(), "all");
    assert_eq!(shown.rt.remains(), [""; 0]);
}

#[test]
fn ranges_that_no_memory_can_hold() {
    let shown = app(r#"
component Part {
  property n: int
  Column { for i in 0..<(n * 2000000000) { Text("$i") } }
}
"#);
    assert!(
        matches!(shown.stopped(), Some(Code::OutOfMemory | Code::ListTooLong)),
        "{:?}",
        shown.stopped()
    );
}

#[test]
fn a_long_lazy_list_changes() {
    let mut shown = app(r#"
component Part {
  property n: int
  state items: List<int> = []
  state base = 0
  watch n {
    if n == 1 { for i in 0..<300000 { items.push(i) } }
    if n == 2 { items.insert(-1, 0) }
    if n == 3 { let gone = items.remove(1) }
    if n == 4 {
      let old = items
      for i in 0..<old.count { items[i] = old[old.count - 1 - i] }
    }
    if n == 5 { base = 7 }
  }
  Scroll(width: 300px, height: 60px) {
    Column(lazy: true) {
      for i in items key i { Text("${i + base}", height: 40px) }
    }
  }
}
"#);
    let first = |shown: &mut Shown| {
        let labels = shown.labels(0);
        labels.split("; ").take(2).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(shown.stopped(), None);
    for wanted in ["0 1", "-1 0", "-1 1", "299999 299998", "300006 300005"] {
        assert_eq!(first(&mut shown), wanted);
        shown.click(0, 5.0, 5.0);
        assert_eq!(shown.stopped(), None);
    }
}
