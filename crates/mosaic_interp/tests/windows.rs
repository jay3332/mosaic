//! Programs in windows, as a shell or a preview runs them.

mod common;

use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use mosaic_interp::platform::Memory;
use mosaic_interp::testing::items;
use mosaic_interp::{Code, Look, Options, Runtime};
use mosaic_scene::{Button, Input, Modifiers, Point, PointerAction, PointerKind, Size};

/// A running program and its clock.
struct Shown {
    rt: Runtime,
    now: f64,
}

impl Shown {
    fn with(source: &str, options: Options) -> Self {
        let mut rt = Runtime::new(
            Rc::new(common::lower(source)),
            Box::new(Memory::default()),
            options,
        );
        rt.start(None, 0.0);
        let mut shown = Self { rt, now: 0.0 };
        for window in shown.rt.windows().collect::<Vec<_>>() {
            shown.resize(window, 400.0, 300.0);
        }
        shown.frame(0.0);
        shown
    }

    fn new(source: &str) -> Self {
        Self::with(source, common::options())
    }

    fn resize(&mut self, window: u32, width: f32, height: f32) {
        self.rt.input(
            window,
            Input::Resize {
                size: Size::new(width, height),
                scale: 1.0,
                insets: [0.0; 4],
            },
        );
    }

    /// Lets time pass, and makes a frame of each window.
    fn frame(&mut self, by: f64) {
        self.now += by;
        for window in self.rt.windows().collect::<Vec<_>>() {
            self.rt.frame(window, self.now);
        }
    }

    fn pointer(&mut self, window: u32, action: PointerAction, id: i32, x: f32, y: f32) -> bool {
        self.rt.input(
            window,
            Input::Pointer {
                time: self.now,
                action,
                position: Point::new(x, y),
                kind: if id == 0 {
                    PointerKind::Mouse
                } else {
                    PointerKind::Touch
                },
                id,
                button: Button::Primary,
                pressure: 1.0,
                modifiers: Modifiers::default(),
            },
        )
    }

    fn click(&mut self, window: u32, x: f32, y: f32) {
        self.pointer(window, PointerAction::Down, 0, x, y);
        self.pointer(window, PointerAction::Up, 0, x, y);
        self.frame(0.0);
    }

    fn printed(&mut self) -> String {
        common::printed(&mut self.rt).join("; ")
    }

    /// The names of everything that a window shows.
    fn labels(&mut self, window: u32) -> String {
        let scene = self.rt.window_scene(window);
        items(scene)
            .into_iter()
            .map(|item| item.label.to_string())
            .filter(|label| !label.is_empty())
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn stopped(&self) -> Option<Code> {
        self.rt.stopped().map(|trap| trap.code())
    }
}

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
        rtl: false,
    });
    shown.frame(16.0);
    assert_eq!(
        (shown.labels(0).as_str(), shown.printed().as_str()),
        ("night", "space 20, dark: true")
    );
    shown.rt.set_look(Look {
        dark: true,
        reduced_motion: true,
        rtl: false,
    });
    shown.frame(16.0);
    assert_eq!(shown.printed(), "");
}

const ENDLESS: &str = r#"
component App {
  Column {
    Box(width: 100px, height: 100px, on click { while true { } })
    Box(width: 100px, height: 100px, on click => print("${deep(0)}"))
    Box(width: 100px, height: 100px, on click => print("${deep(1000)}"))
  }
  func deep(n: int) -> int = if n == 1 { 0 } else { deep(n - 1) + 1 }
}
"#;

#[test]
fn endless_loops_can_be_stopped() {
    let mut shown = Shown::with(
        ENDLESS,
        Options {
            step_limit: Some(1_000_000),
            ..Options::default()
        },
    );
    shown.click(0, 50.0, 50.0);
    assert_eq!(shown.stopped(), Some(Code::Interrupted));
    assert!(shown.rt.steps() <= 1_100_000, "{}", shown.rt.steps());
    // Nothing runs from here on.
    shown.click(0, 50.0, 250.0);
    assert_eq!(shown.printed(), "");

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
