//! Programs in windows, as a shell or a preview runs them.

mod common;

use std::sync::atomic::Ordering;
use std::time::Duration;

use common::shown::Shown;
use mosaic_interp::{Code, Look, Options};
use mosaic_scene::PointerAction;

#[test]
fn routes_show_components_and_keep_their_state() {
    let mut shown = Shown::new(
        r#"
service router {
  state path: string = "/"
  func push(to: string) { path = to }
}
app Notes {
  route "/" => Home()
  route "/notes/:id" => Note(id: route.id)
  route "/files/*path" => Files(path: route.path)
  route "/*rest" => Nothing(rest: route.rest)
  window Main(title: "Notes") { Router() }
}
component Home {
  consume router
  mount { print("home") }
  Box(width: 100px, height: 100px, on click => router.push("/notes/a%20b"))
}
component Note {
  property id: string
  consume router
  state visits = 0
  watch id { visits += 1  ; print("now $id, $visits") }
  mount { print("note $id") }
  Box(width: 100px, height: 100px, on click => router.push(if id == "7" { "/files/x/y" } else { "/notes/7" }))
}
component Files {
  property path: string
  consume router
  mount { print("files $path") }
  Box(width: 100px, height: 100px, on click => router.push("/none/of/these"))
}
component Nothing {
  property rest: string
  mount { print("nothing at $rest") }
  Box(width: 100px, height: 100px)
}
"#,
    );
    for wanted in [
        "home",
        "note a b",
        "now 7, 1",
        "files x/y",
        "nothing at none/of/these",
        "",
    ] {
        assert_eq!(shown.printed(), wanted);
        shown.click(0, 50.0, 50.0);
    }
    assert_eq!(shown.stopped(), None);
}

const CLOCK: &str = r#"
component App {
  consume clock
  state count = 0
  mount {
    while true {
      await clock.sleep(100ms)
      count += 1
      let before = clock.now().ms
      spin()
      print("$count at ${before.round()} ${clock.now().ms == before}")
    }
  }
  mount {
    let first = await clock.frame()
    let second = await clock.frame()
    print("frames ${(first / 1ms).round()} ${(second / 1ms).round()}")
  }
  Text("count $count")
  func spin() {
    var i = 0
    while i < 1000 { i += 1 }
  }
}
"#;

#[test]
fn timers_and_frames_go_by_the_clock_of_the_platform() {
    let mut shown = Shown::new(CLOCK);
    assert_eq!(
        shown.rt.wake_at(),
        Some(0.0),
        "somebody waits for the next frame"
    );
    shown.frame(16.0);
    shown.frame(20.0);
    assert_eq!(shown.printed(), "frames 16 20");
    assert_eq!(shown.rt.wake_at(), Some(100.0));
    shown.frame(50.0);
    assert_eq!(shown.printed(), "");
    shown.frame(20.0);
    assert_eq!(shown.printed(), "1 at 106 true");
    assert_eq!(shown.labels(0), "count 1");
    // Late timers don't catch up.
    shown.rt.wake(1000.0);
    assert_eq!(shown.printed(), "2 at 1000 true");
    assert_eq!(shown.rt.wake_at(), Some(1100.0));
}

/// The next frame is one with a later time, in whichever window. The time that passed is counted from the turn of the call.
#[test]
fn frames_of_two_windows() {
    let source = r#"
app Two {
  window First() { Part(name: "first") }
  window Second(width: 300px) { Part(name: "second") }
}
component Part {
  property name: string
  consume clock
  mount {
    while true {
      let passed = await clock.frame()
      print("$name ${(passed / 1ms).round()} at ${clock.now().ms.round()}")
    }
  }
  mount {
    await clock.sleep(25ms)
    let passed = await clock.frame()
    print("$name slept, then ${(passed / 1ms).round()}")
  }
  Text(name)
}
"#;
    let mut shown = Shown::new(source);
    shown.printed();
    shown.frame(16.0);
    let start = shown.printed();
    assert!(
        start.contains("first 16 at 16") && start.contains("second 16 at 16"),
        "{start}"
    );
    assert_eq!(start.matches(" at ").count(), 2, "{start}");
    // One window has a frame at a time of its own, and then both have one at the same time.
    shown.now = 21.0;
    shown.rt.frame(0, 21.0);
    assert_eq!(shown.printed(), "first 5 at 21; second 5 at 21");
    shown.rt.frame(1, 21.0);
    assert_eq!(shown.printed(), "", "no time has passed");
    // The sleep ends at 25, but its turn is one at 30.
    shown.rt.wake(30.0);
    assert_eq!(shown.printed(), "");
    shown.frame(20.0);
    let slept = shown.printed();
    assert_eq!(slept.matches("20 at 41").count(), 2, "{slept}");
    assert_eq!(slept.matches("slept, then 11").count(), 2, "{slept}");
}

#[test]
fn windows_share_services() {
    let source = r#"
service shared {
  state count: int = 0
  func add() { count += 1 }
  mount { defer print("the service ends"); print("the service starts") }
}
app Two {
  window First() { Part(name: "first") }
  window Second(width: 300px) { Part(name: "second") }
}
component Part {
  property name: string
  consume shared
  mount { defer print("$name ends") }
  watch shared.count { print("$name sees ${shared.count}") }
  Box(width: 100px, height: 100px, on click => shared.add()) { Text("${shared.count}") }
}
"#;
    let mut shown = Shown::new(source);
    assert_eq!(shown.rt.window_info(1).expect("a window").name, "Second");
    assert_eq!(shown.printed(), "the service starts");
    shown.click(0, 50.0, 50.0);
    assert_eq!(shown.printed(), "first sees 1; second sees 1");
    shown.click(1, 50.0, 50.0);
    assert_eq!((shown.labels(0), shown.labels(1)), ("2".into(), "2".into()));
    shown.printed();
    shown.rt.close(1);
    assert_eq!(shown.printed(), "second ends");
    shown.click(0, 50.0, 50.0);
    assert_eq!(shown.printed(), "first sees 3");
    // The first window is the program.
    shown.rt.close(0);
    assert_eq!(shown.printed(), "first ends; the service ends");
}

/// Three windows that say when their content comes and goes.
const THREE: &str = r#"
service shared {
  state count: int = 0
  func add() { count += 1 }
}
app Three {
  window First() { Part(name: "first") }
  window Second(width: 300px) { Part(name: "second") }
  window Third() { Part(name: "third") }
}
component Part {
  property name: string
  consume shared
  state clicks = 0
  mount { defer print("$name ends"); print("$name begins") }
  Box(width: 100px, height: 100px, on click => { clicks += 1; if name == "third" { shared.add() } }) {
    Text("$name $clicks ${shared.count}")
  }
}
"#;

#[test]
fn windows_need_a_frame_when_something_has_happened() {
    let mut shown = Shown::new(THREE);
    let stale = |shown: &Shown| [0, 1, 2].map(|window| shown.rt.is_stale(window));
    assert_eq!(stale(&shown), [false; 3]);
    // The pointer is only in one of them.
    shown.pointer(1, PointerAction::Move, 0, 50.0, 50.0);
    assert_eq!(stale(&shown), [false, true, false]);
    shown.frame(16.0);
    assert_eq!(stale(&shown), [false; 3]);
    shown.pointer(2, PointerAction::Down, 0, 50.0, 50.0);
    shown.pointer(2, PointerAction::Up, 0, 50.0, 50.0);
    assert_eq!(stale(&shown), [true; 3], "all of them show the service");
}

#[test]
fn closed_windows_stay_closed_in_a_changed_program() {
    let mut shown = Shown::changing(THREE);
    shown.click(1, 50.0, 50.0);
    shown.click(2, 50.0, 50.0);
    shown.rt.close(2);
    shown.printed();
    // Another window comes between them, and the first has another name.
    let changed = THREE
        .replace(
            "window Second",
            "window New() { Part(name: \"new\") }\n  window Second",
        )
        .replace("window First", "window Main");
    let open = |shown: &Shown| shown.rt.windows().collect::<Vec<_>>();
    shown.change(&changed);
    assert_eq!(open(&shown), [0, 1, 2]);
    assert_eq!(shown.printed(), "first begins; new begins; second begins");
    assert_eq!(shown.labels(2), "second 1 1");
    // It is known also after it was closed for two versions.
    shown.change(THREE);
    assert_eq!(open(&shown), [0, 1]);
    // A stop in the first one doesn't close the others.
    let wrong = THREE.replace("${shared.count}", "${1 / (clicks - clicks)}");
    shown.change(&wrong);
    assert_eq!(shown.stopped(), Some(Code::IntDivideByZero));
    assert_eq!(open(&shown), [0, 1]);
    shown.rt.close(1);
    assert_eq!(
        open(&shown),
        [0],
        "nothing runs any more, and it closes all the same"
    );
    shown.printed();
    shown.change(THREE);
    assert_eq!(open(&shown), [0]);
    assert_eq!(shown.printed(), "first begins");
}

#[test]
fn a_terminal_has_only_the_first_window() {
    let mut shown = Shown::on("terminal", THREE, common::options());
    assert_eq!(shown.rt.windows().collect::<Vec<_>>(), [0]);
    assert_eq!(shown.printed(), "first begins");
}

/// `window` means the window in which the code runs that calls it, also through a service. A service that calls by itself means the first one.
#[test]
fn a_window_closes_itself() {
    let source = r#"
service window { intrinsic func close() }
service desk {
  consume window
  func leave() { window.close() }
  state asked = 0
  func ask() { asked += 1 }
  watch asked { window.close() }
}
app Two {
  window First() { Part() }
  window Second() { Part() }
}
component Part {
  consume desk, window, clock
  Column(gap: 0px) {
    Box(width: 100px, height: 100px, on click => desk.leave())
    Box(width: 100px, height: 100px, on click { await clock.sleep(1s); window.close() })
    Box(width: 100px, height: 100px, on click => desk.ask())
  }
}
"#;
    let mut shown = Shown::new(source);
    for window in [1, 0] {
        shown.click(window, 50.0, 50.0);
        let memory = common::memory(&mut shown.rt);
        assert_eq!(std::mem::take(&mut memory.closed), [window]);
    }
    shown.click(1, 50.0, 150.0);
    shown.frame(1000.0);
    assert_eq!(common::memory(&mut shown.rt).closed, [1]);
    shown.click(1, 50.0, 250.0);
    assert_eq!(common::memory(&mut shown.rt).closed, [1, 0]);
}

/// What waits with `window.closing()` keeps its own window open, and any window with which the program ends.
#[test]
fn a_window_asks_before_it_closes() {
    let source = r#"
service window {
  intrinsic func close()
  async intrinsic func closing()
}
app Two {
  window First() { Part(name: "first") }
  window Second() { Part(name: "second") }
}
component Part {
  property name: string
  state holds = false
  Column(gap: 0px) {
    Box(width: 100px, height: 100px, on click => holds = !holds)
    if holds { Hold(name: name) }
  }
}
component Hold {
  property name: string
  consume window
  mount { while true { await window.closing(); print("$name is asked") } }
  Box(width: 100px, height: 100px, on click => window.close())
}
"#;
    let mut shown = Shown::new(source);
    let may = |shown: &mut Shown, window, by_program| {
        let may = shown.rt.may_close(window, by_program);
        (may, shown.printed())
    };
    let free = (true, String::new());
    assert_eq!(may(&mut shown, 0, false), free);
    shown.click(1, 50.0, 50.0);
    // The first window ends the program, and with it the second one. It is asked each time.
    for window in [1, 0, 0] {
        assert_eq!(
            may(&mut shown, window, false),
            (false, "second is asked".into())
        );
    }
    // The second one answers for itself, and nobody else.
    assert_eq!(may(&mut shown, 1, true), free);
    assert!(!may(&mut shown, 0, true).0);
    shown.printed();
    shown.click(0, 50.0, 50.0);
    assert_eq!(may(&mut shown, 1, false), (false, "second is asked".into()));
    // In the order in which they began to wait.
    assert_eq!(
        may(&mut shown, 0, false),
        (false, "first is asked; second is asked".into())
    );
    // What is gone holds nothing.
    shown.click(1, 50.0, 50.0);
    assert_eq!(may(&mut shown, 1, false), free);
    shown.click(0, 50.0, 50.0);
    assert_eq!(may(&mut shown, 0, false), free);
}

#[test]
fn the_look_can_change() {
    let source = r#"
theme Light {
  look { dark = false }
  space { md = 10px }
  color { accent = #0000ff }
}
theme Dark: Light {
  look { dark = true }
  space { md = 20px }
  color { accent = #8888ff }
}
app Main {
  window Main() { App() }
}
component App {
  watch space.md { print("space ${(space.md / 1px).round()}, dark: $dark") }
  Box(pad: space.md, color: color.accent) { Text(if dark { "night" } else { "day" }) }
}
"#;
    let mut shown = Shown::new(source);
    assert_eq!(shown.labels(0), "day");
    shown.rt.set_look(Look {
        dark: true,
        reduced_motion: false,
        rtl: None,
        ..Look::default()
    });
    shown.frame(16.0);
    assert_eq!(
        (shown.labels(0).as_str(), shown.printed().as_str()),
        ("night", "space 20, dark: true")
    );
    shown.rt.set_look(Look {
        dark: true,
        reduced_motion: true,
        rtl: None,
        ..Look::default()
    });
    shown.frame(16.0);
    assert_eq!(shown.printed(), "");
}

/// With `text_scale`, fonts and controls follow the size that the person wants, and what is made from them follows, too: each once.
#[test]
fn texts_have_the_size_that_the_person_wants() {
    let source = |setting: &str| {
        format!(
            r#"
theme Light {{
  look {{ dark = false }}
  font {{ body = Font(size: 15px, line: 21px, weight: 400) }}
  control {{ high = 32px, square = control.high }}
  space {{ line = font.body.line, wide = 10px }}
  color {{ surface = #ffffff }}
}}
theme Small: Light {{ control {{ high = 20px }} }}
app Main {{
  theme = Light
  {setting}
  window Main() {{ App() }}
}}
component Told {{
  property name: string
  computed text = "$name ${{font.body.size / 1px}}/${{font.body.line / 1px}} ${{font.body.weight}}, ${{control.high / 1px}} ${{control.square / 1px}}, ${{space.line / 1px}} ${{space.wide / 1px}}"
  mount {{ print(text) }}
  watch text {{ print(text) }}
  Box(width: control.high, height: control.high)
}}
component App {{
  Column {{ Told(name: "all"); Column(theme: Small) {{ Told(name: "part") }} }}
}}
"#
        )
    };
    let larger = |shown: &mut Shown, scale: f32| {
        shown.rt.set_look(Look {
            text_size: mosaic_abi::text_step(scale),
            ..Look::default()
        });
        shown.frame(16.0);
        shown.printed()
    };
    let follows = source("text_scale = system.text_scale");
    let mut shown = Shown::new(&follows);
    let usual = "all 15/21 400, 32 32, 21 10; part 15/21 400, 20 20, 21 10";
    assert_eq!(shown.printed(), usual);
    assert_eq!(
        larger(&mut shown, 3.1),
        "all 30/42 400, 64 64, 42 10; part 30/42 400, 40 40, 42 10"
    );
    // Half pixels are the smallest steps: 15 * 1.15 is 17.25.
    assert_eq!(
        larger(&mut shown, 1.18),
        "all 17.5/24 400, 37 37, 24 10; part 17.5/24 400, 23 23, 24 10"
    );
    assert_eq!(larger(&mut shown, 0.8), usual);
    // A program that doesn't ask for it stays as it is, and so does one in a terminal.
    let mut shown = Shown::new(&source(""));
    assert_eq!(shown.printed(), usual);
    assert_eq!(larger(&mut shown, 2.0), "");
    let mut shown = Shown::on("terminal", &follows, common::options());
    shown.printed();
    assert_eq!(larger(&mut shown, 2.0), "");
}

/// In a terminal, the app has other themes, and those say whether it is dark.
#[test]
fn terminals_have_their_own_themes() {
    let source = r#"
theme Light { look { dark = false }; color { surface = #ffffff } }
theme Green: Light { color { surface = #e0ffe0 } }
theme DarkGreen: Light { look { dark = true }; color { surface = #002000 } }
theme Dark: Light { look { dark = true }; color { surface = #101010 } }
app Main {
  theme = Light
  dark_theme = Dark
  terminal_theme = Green
  terminal_dark_theme = DarkGreen
  window Main() { App() }
}
component App { Text(if dark { "night" } else { "day" }) }
"#;
    for (name, light, dark) in [
        ("web", 0xffff_ffff, 0x1010_10ff),
        ("terminal", 0xe0ff_e0ff, 0x0020_00ff),
    ] {
        let mut shown = Shown::on(name, source, common::options());
        assert_eq!(shown.rt.window_scene(0).backdrop(), Some(light), "{name}");
        assert_eq!(shown.labels(0), "day");
        shown.rt.set_look(Look {
            dark: true,
            reduced_motion: false,
            rtl: None,
            ..Look::default()
        });
        shown.frame(16.0);
        assert_eq!(shown.rt.window_scene(0).backdrop(), Some(dark), "{name}");
        assert_eq!(shown.labels(0), "night");
    }
}

/// A changed program goes on with the state that it had, wherever something is still the same.
#[test]
fn a_program_can_change_while_it_runs() {
    let source = |step: u32, word: &str, more: &str| {
        format!(
            r#"
app Main {{
  window Main() {{ App() }}
}}
component App {{
  state count = 0
  {more}
  mount {{ print("begins at $count") }}
  Column {{
    Box(width: 100px, height: 100px, on click => count += {step})
    for item in ["a", "b"] key item {{ Row(name: item) }}
    Text("{word} $count")
  }}
}}
component Row {{
  property name: string
  state clicks = 0
  Box(width: 100px, height: 50px, on click => clicks += 1) {{ Text("$name $clicks") }}
}}
"#
        )
    };
    let mut shown = Shown::changing(&source(1, "count", ""));
    shown.click(0, 50.0, 50.0);
    shown.click(0, 50.0, 50.0);
    shown.click(0, 50.0, 175.0);
    assert_eq!(shown.labels(0), "a 0; b 1; count 2");
    assert_eq!(shown.printed(), "begins at 0");
    let next = source(10, "now", r#"state other = "new""#);
    let restored = shown.change(&next);
    assert!(restored.lost.is_empty(), "{:?}", restored.lost);
    assert_eq!(shown.labels(0), "a 0; b 1; now 2");
    assert_eq!(shown.printed(), "begins at 2");
    // New code runs, and it can change again.
    shown.click(0, 50.0, 50.0);
    assert_eq!(shown.labels(0), "a 0; b 1; now 12");
    shown.change(
        &source(1, "at last", "")
            .replace("clicks = 0", "clicks = \"none\"")
            .replace("clicks += 1", "clicks = \"one\""),
    );
    assert_eq!(shown.labels(0), "a none; b none; at last 12");
    // Its time goes on, and what stops it has nothing to do with the next one.
    assert_eq!(shown.stopped(), None);
}

/// A program that has stopped goes on with one that is correct.
#[test]
fn a_stopped_program_can_be_corrected() {
    let source = |last: u32| {
        format!(
            r#"
component App {{
  state at = 0
  Column {{
    Box(width: 100px, height: 100px, on click => at += 1)
    Text("${{[10, 20][if at < {last} {{ at }} else {{ {last} }}]}}")
  }}
}}
"#
        )
    };
    let mut shown = Shown::changing(&source(9));
    for wanted in [None, Some(Code::ListIndex)] {
        shown.click(0, 50.0, 50.0);
        assert_eq!(shown.stopped(), wanted);
    }
    shown.change(&source(1));
    assert_eq!(shown.stopped(), None);
    assert_eq!(shown.labels(0), "20");
}

const ENDLESS: &str = r#"
component App {
  Column {
    Box(width: 100px, height: 100px, on click { while true { } })
    Box(width: 100px, height: 100px, on click => print("${deep(0)}"))
    Box(width: 100px, height: 100px, on click => print("${deep(1000)}"))
    Box(
      width: 100px,
      height: 100px,
      on click {
        var left = 1
        while left > 0 {
          if left == 1 { continue }
          left -= 1
        }
      },
    )
  }
  func deep(n: int) -> int = if n == 1 { 0 } else { deep(n - 1) + 1 }
}
"#;

#[test]
fn endless_loops_can_be_stopped() {
    for y in [50.0, 350.0] {
        let mut shown = Shown::with(
            ENDLESS,
            Options {
                step_limit: Some(1_000_000),
                ..Options::default()
            },
        );
        shown.click(0, 50.0, y);
        assert_eq!(shown.stopped(), Some(Code::Interrupted));
        assert!(shown.rt.steps() <= 1_100_000, "{}", shown.rt.steps());
        // Nothing runs from here on.
        shown.click(0, 50.0, 250.0);
        assert_eq!(shown.printed(), "");
    }

    let options = Options::default();
    let cancel = options.cancel.clone();
    let mut shown = Shown::with(ENDLESS, options);
    let waiting = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        cancel.store(true, Ordering::Relaxed);
    });
    shown.click(0, 50.0, 50.0);
    waiting.join().expect("it does not panic");
    assert_eq!(shown.stopped(), Some(Code::Interrupted));
}

#[test]
fn endless_recursion_is_a_stop() {
    let mut shown = Shown::with(ENDLESS, Options::default());
    shown.click(0, 50.0, 250.0);
    assert_eq!(shown.printed(), "999");
    shown.click(0, 50.0, 150.0);
    assert_eq!(shown.stopped(), Some(Code::TooDeep));
}

#[test]
fn a_finger_that_is_claimed_leaves_the_others_alone() {
    let source = r#"
gesture Hold(name: string) {
  when idle {
    on pointer_down(p) { print("$name down ${p.id}"); go held }
  }
  when held {
    on pointer_down(p) { print("$name also ${p.id}"); claim() }
    on pointer_move(p) => print("$name move ${p.id}")
    on pointer_up(p) { print("$name up ${p.id}"); go idle }
    on pointer_cancel(p) { print("$name cancelled ${p.id}"); go idle }
  }
}
component App {
  Box(width: 300px, height: 300px, on pointer_cancel => print("outer cancelled"), on pointer_down(p) => print("outer down ${p.id}")) {
    Box(width: 200px, height: 200px, use Hold(name: "one"), use Hold(name: "two"), on pointer_up => print("box up"))
  }
}
"#;
    let mut shown = Shown::new(source);
    shown.pointer(0, PointerAction::Down, 1, 50.0, 50.0);
    assert_eq!(shown.printed(), "one down 1; two down 1; outer down 1");
    // The first gesture takes both fingers. Nobody else hears of the second one.
    shown.pointer(0, PointerAction::Down, 2, 60.0, 60.0);
    assert_eq!(
        shown.printed(),
        "one also 2; two cancelled 1; outer cancelled"
    );
    shown.pointer(0, PointerAction::Move, 2, 250.0, 60.0);
    assert_eq!(shown.printed(), "one move 2");
    shown.pointer(0, PointerAction::Up, 1, 50.0, 50.0);
    assert_eq!(shown.printed(), "one up 1");
    shown.pointer(0, PointerAction::Up, 2, 50.0, 50.0);
    assert_eq!(shown.printed(), "");
}

#[test]
fn a_press_can_be_claimed_as_it_ends() {
    let source = r#"
gesture Tap(name: string) {
  when idle {
    on pointer_down { print("$name down"); go held }
    on pointer_cancel => print("$name idle, cancelled")
  }
  when held {
    on pointer_up { print("$name up"); claim(); go idle }
    on pointer_cancel { print("$name cancelled"); go idle }
  }
}
component App {
  Box(width: 300px, height: 300px, on pointer_up => print("outer up"), on pointer_cancel => print("outer cancelled")) {
    Box(
      width: 200px, height: 200px, use Tap(name: "one"), use Tap(name: "two"),
      on pointer_up => print("box up"), on pointer_cancel => print("box cancelled"), on click => print("clicked"),
    )
  }
}
"#;
    let mut shown = Shown::new(source);
    for _ in 0..2 {
        shown.pointer(0, PointerAction::Down, 0, 50.0, 50.0);
        assert_eq!(shown.printed(), "one down; two down");
        shown.pointer(0, PointerAction::Up, 0, 50.0, 50.0);
        assert_eq!(
            shown.printed(),
            "one up; two cancelled; box cancelled; outer cancelled"
        );
    }
}

#[test]
fn a_program_that_stops_shows_its_last_picture() {
    let source = r#"
component App {
  state items = [1, 2, 3]
  state at = 0
  Column {
    Box(width: 100px, height: 100px, on click => at = 5)
    Text("item ${items[at]}")
  }
}
"#;
    let mut shown = Shown::new(source);
    shown.click(0, 50.0, 50.0);
    let trap = shown.rt.stopped().expect("it stops").clone();
    assert_eq!(trap.code(), Code::ListIndex);
    let span = trap.span().expect("a place");
    assert_eq!(&source[span.start as usize..span.end as usize], "items[at]");
    assert_eq!(shown.labels(0), "item 1");
}

#[test]
fn another_size_of_the_window_before_the_first_layout() {
    let mut shown = Shown::new(
        r#"
app Sizes {
  window Main(title: "Sizes") { Page() }
}
component Page {
  state clicks = 0
  Column {
    Box(width: 50px, height: 50px, on click => clicks += 1)
    if clicks > 0 { Part(clicks: clicks) }
  }
}
component Part {
  property clicks: int
  computed small: bool = self.width < 500px
  state first: bool = small
  watch clicks { print("then $small") }
  mount { print("first $first, now $small") }
  Column { if small { Text("small") } else { Text("wide") } }
}
"#,
    );
    let click = |shown: &mut Shown| {
        shown.pointer(0, PointerAction::Down, 0, 5.0, 5.0);
        shown.pointer(0, PointerAction::Up, 0, 5.0, 5.0);
    };
    click(&mut shown);
    // Until it is laid out, a component goes by the size of the window, and what has read that follows.
    shown.resize(0, 800.0, 300.0);
    click(&mut shown);
    assert_eq!(shown.printed(), "then false");
    shown.frame(0.0);
    assert_eq!(shown.printed(), "first true, now false");
    assert_eq!(shown.labels(0), "wide");
}

/// A field of the library gets the focus from a finger when that is lifted, and not if it scrolls. A mouse gives it at once.
#[test]
fn a_finger_that_scrolls_leaves_fields_alone() {
    let source = r#"
app Main { window Main() { App() } }
component App {
  state name = ""
  state about = ""
  consume focus
  Scroll(width: 300px, height: 200px) {
    TextField(label: "Name", hide_label: true, value: bind name, on submit { print("submitted") })
    TextArea(label: "About", hide_label: true, value: bind about)
    Box(width: 100px, height: 900px)
  }
}
"#;
    use PointerAction::{Down, Move, Up};
    let has_focus = |shown: &mut Shown| shown.rt.window_scene(0).focused().is_some();
    // At the edge of the field, where only its outline is, and in its text.
    for (x, y) in [(5.0, 4.0), (60.0, 18.0), (60.0, 60.0)] {
        let mut shown = Shown::new(source);
        shown.frame(16.0);
        shown.pointer(0, Down, 1, x, y);
        assert!(!has_focus(&mut shown), "{x} {y}");
        for up in [15.0, 40.0, 80.0] {
            shown.frame(16.0);
            shown.pointer(0, Move, 1, x, y - up);
        }
        shown.pointer(0, Up, 1, x, y - 80.0);
        assert!(!has_focus(&mut shown), "{x} {y}");

        let mut shown = Shown::new(source);
        shown.frame(16.0);
        shown.pointer(0, Down, 1, x, y);
        shown.frame(16.0);
        shown.pointer(0, Up, 1, x, y);
        assert!(has_focus(&mut shown), "{x} {y}");

        let mut shown = Shown::new(source);
        shown.frame(16.0);
        shown.pointer(0, Down, 0, x, y);
        assert!(has_focus(&mut shown), "{x} {y}");
    }
}
