//! What is removed is forgotten, unless something can still get to it.

use crate::common::shown::Shown;

/// Clicks on the box in the corner this many times, and checks each time that nothing that was removed is left.
#[track_caller]
fn comes_and_goes(name: &str, source: &str) {
    let mut shown = Shown::new(source);
    for round in 0..6 {
        shown.click(0, 5.0, 5.0);
        assert_eq!(shown.stopped(), None, "{name}");
        assert_eq!(shown.rt.remains(), [""; 0], "{name}, after click {round}");
    }
    assert_eq!(shown.printed(), "", "{name}");
}

/// An app with a component that can be closed and opened again.
fn with(inner: &str) -> String {
    format!(
        r#"
context depth: int = 0
service log {{
  state count: int = 0
  func note(what: string) {{ count += 1 }}
}}
service Named for log {{
  property name: string
  state count: int = 0
  consume log
  state act: (() -> void)? = none
  func note(what: string) {{ count += 1; act = () => note(name) }}
}}
component App {{
  state open = false
  state count = 0
  Column {{
    Box(width: 100px, height: 20px, on click {{ open = !open; count += 1 }})
    if open {{ Inner(count: count) {{ Text("in the slot $count") }} }}
  }}
}}
component Slot {{
  property children: View
  state width = 1
  Column {{ children }}
}}
{inner}
"#
    )
}

#[test]
fn a_component_that_provides_a_service_goes() {
    comes_and_goes(
        "a service",
        &with(
            r#"
component Inner {
  property count: int
  property children: View
  provide log = Named(name: "$count") {
    User()
    Slot { User(); children }
  }
}
component User {
  consume log
  mount { log.note("mounted") }
  Text("${log.count}")
}
"#,
        ),
    );
}

#[test]
fn a_component_that_provides_a_context_goes() {
    comes_and_goes(
        "a context",
        &with(
            r#"
component Inner {
  property count: int
  property children: View
  consume depth
  provide depth = depth + count { Slot { Leaf() } }
}
component Leaf {
  consume depth
  Text("$depth")
}
"#,
        ),
    );
}

#[test]
fn what_a_provided_value_keeps_goes() {
    comes_and_goes(
        "functions of consumers in the one that provides",
        &with(
            r#"
struct Host { enter: (() -> string) -> void }
context host: Host = Host(enter: _ => {})
component Inner {
  property count: int
  property children: View
  state entries: List<() -> string> = []
  provide host = Host(enter: entry => entries.push(entry)) {
    Slot { Entry(act: () => count + 1); children }
  }
}
component Entry {
  property act: () -> int
  consume host
  Text("${act()}", on appear => host.enter(() => "${act()}"))
}
"#,
        ),
    );
}

#[test]
fn functions_in_the_cells_of_their_own_component_go() {
    comes_and_goes(
        "functions",
        &with(
            r#"
component Inner {
  property count: int
  property children: View
  state act: (() -> void)? = none
  state all: List<() -> void> = []
  computed change = () => { act = none }
  mount {
    act = () => all.push(() => note(count))
    all.push(() => note(1))
    if let run = act { run() }
  }
  func note(n: int) { print("$n") }
  Column {
    for i in 0..<3 {
      let show = () => i + count
      Text("${show()}")
    }
    children
  }
}
"#,
        ),
    );
}

#[test]
fn what_still_runs_goes_with_its_component() {
    comes_and_goes(
        "tasks",
        &with(
            r#"
component Inner {
  property count: int
  property children: View
  consume clock
  state ticks = 0
  async computed slow = wait(count)
  async computed quick = give(ticks)
  watch ticks { await clock.sleep(1000s) }
  watch quick { let t = spawn wait(5); await t }
  mount { ticks += 1; await clock.sleep(1000s) }
  mount { defer ticks += 1; ticks += 1 }
  mount {
    let all = await [1, 2, 3, 4].map_async(async n => {
      await wait(n)
      return n
    }, 2)
  }
  mount { let (a, b) = await (wait(1), clock.frame()) }
  async func wait(n: int) -> int { await clock.sleep(1000s); return n }
  async func give(n: int) -> int { return n }
  Slot { Text("${quick is .ready} $ticks", on disappear => ticks += 1); children }
}
"#,
        ),
    );
}

#[test]
fn gestures_and_items_go() {
    comes_and_goes(
        "gestures and items",
        &with(
            r#"
gesture Press(name: string) {
  event done()
  state times = 0
  when idle { on pointer_down { times += 1; go down } }
  when down { on pointer_up { done(); go idle } }
}
component Inner {
  property count: int
  property children: View
  state chosen = -1
  Column {
    for i in 0..<count key i {
      Row(use Press(name: "$i", on done => chosen = i), use Press(name: "again", on done => chosen = -1), on click => chosen = i) {
        if i % 2 == 0 { Slot { Text("$i $chosen"); children } } else { children }
      }
    }
    Scroll(height: 40px) {
      Column(lazy: true) {
        for i in 0..<1000 { Text("$i", height: 20px) }
      }
    }
  }
}
"#,
        ),
    );
}

#[test]
fn what_can_still_be_reached_stays() {
    let mut shown = Shown::new(
        r#"
service undo {
  state last: List<() -> void> = []
  func keep(act: () -> void) { last.push(act) }
  func run() { let act = last.remove(0); act() }
}
component App {
  consume undo
  state open = true
  Column {
    Box(width: 100px, height: 20px, on click => open = !open)
    Box(width: 100px, height: 20px, on click => undo.run())
    if open { Item() }
  }
}
component Item {
  consume undo
  state n = 1
  computed square = n * n
  mount { undo.keep(() => { n += 1; print("$n $square") }) }
  Text("$n")
}
"#,
    );
    shown.click(0, 5.0, 5.0);
    assert_eq!(
        shown.rt.remains(),
        ["Item", "a block of App"],
        "the function needs its component, and that is the content of a block"
    );
    shown.click(0, 5.0, 25.0);
    assert_eq!(shown.printed(), "2 4");
    assert_eq!(shown.rt.remains(), [""; 0]);
}

#[test]
fn many_that_come_and_go_leave_nothing() {
    let source = with(
        r#"
component Inner {
  property count: int
  property children: View
  state act: (() -> int)? = none
  mount { act = () => count }
  provide log = Named(name: "a") { Text("$count") }
}
"#,
    );
    let mut shown = Shown::new(&source);
    for _ in 0..1000 {
        shown.click(0, 5.0, 5.0);
    }
    // Without being asked.
    assert!(shown.rt.removed() < 300, "{} are left", shown.rt.removed());
}
