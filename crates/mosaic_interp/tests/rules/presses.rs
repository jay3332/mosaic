//! Who gets a press when several want it: clicks, drags, scrolls and gestures, as chapter 13 of the specification says.

use crate::common::memory;
use crate::common::shown::Shown;
use mosaic_abi::Tap;
use mosaic_scene::PointerAction::{Down, Move, Up};

const LIST: &str = r#"
component App {
  state chosen = -1
  Scroll(width: 200px, height: 100px, on change(at) => print("scroll ${at.offset.y > 0px}")) {
    Column {
      for i in 0..<10 {
        Box(
          width: 200px, height: 50px,
          on pointer_down => print("$i down"),
          on pointer_up => print("$i up"),
          on pointer_cancel => print("$i cancelled"),
          on click => chosen = i,
        )
      }
    }
  }
  watch chosen { print("chosen $chosen") }
}
"#;

#[test]
fn a_finger_scrolls_or_clicks() {
    let mut shown = Shown::new(LIST);
    // The scene also tells the size of what can be scrolled, at the start.
    shown.printed();
    shown.pointer(0, Down, 1, 50.0, 70.0);
    shown.pointer(0, Move, 1, 50.0, 68.0);
    shown.pointer(0, Up, 1, 50.0, 68.0);
    shown.frame(16.0);
    assert_eq!(shown.printed(), "1 down; 1 up; chosen 1");

    shown.pointer(0, Down, 1, 50.0, 70.0);
    shown.pointer(0, Move, 1, 50.0, 62.0);
    assert_eq!(shown.printed(), "1 down");
    shown.pointer(0, Move, 1, 50.0, 40.0);
    shown.frame(16.0);
    assert_eq!(shown.printed(), "1 cancelled; scroll true");
    shown.pointer(0, Up, 1, 50.0, 40.0);
    shown.frame(16.0);
    let after = shown.printed();
    assert!(after.is_empty() || after == "scroll true", "{after}");
}

#[test]
fn a_mouse_does_not_scroll_by_pressing() {
    let mut shown = Shown::new(LIST);
    // The scene also tells the size of what can be scrolled, at the start.
    shown.printed();
    shown.pointer(0, Down, 0, 50.0, 95.0);
    shown.pointer(0, Move, 0, 50.0, 55.0);
    shown.pointer(0, Up, 0, 50.0, 55.0);
    shown.frame(16.0);
    assert_eq!(shown.printed(), "1 down; 1 up; chosen 1");
    // Letting go over another one takes it back.
    shown.pointer(0, Down, 0, 50.0, 95.0);
    shown.pointer(0, Move, 0, 50.0, 20.0);
    shown.pointer(0, Up, 0, 50.0, 20.0);
    shown.frame(16.0);
    assert_eq!(shown.printed(), "1 down; 1 up");
}

const CARD: &str = r#"
component App {
  Box(
    width: 200px, height: 200px,
    on drag(d) => print("drag ${phase(d.phase)} ${(d.offset.x / 1px).round()}"),
    on pointer_down => print("card down"),
    on pointer_cancel => print("card cancelled"),
    on click => print("card clicked"),
  ) {
    Box(
      width: 100px, height: 100px,
      on pointer_down => print("button down"),
      on pointer_up => print("button up"),
      on pointer_cancel => print("button cancelled"),
      on click => print("button clicked"),
    )
  }
  func phase(p: DragPhase) -> string = match p {
    case .started => "started"
    case .moved => "moved"
    case .ended => "ended"
    case .cancelled => "cancelled"
  }
}
import std.input.{DragPhase}
"#;

#[test]
fn a_drag_takes_the_press_from_a_button_in_it() {
    let mut shown = Shown::new(CARD);
    shown.pointer(0, Down, 0, 50.0, 50.0);
    assert_eq!(shown.printed(), "button down; card down; drag started 0");
    shown.pointer(0, Move, 0, 52.0, 50.0);
    assert_eq!(shown.printed(), "drag moved 2");
    shown.pointer(0, Up, 0, 52.0, 50.0);
    assert_eq!(shown.printed(), "button up; drag ended 2; button clicked");

    shown.pointer(0, Down, 0, 50.0, 50.0);
    shown.pointer(0, Move, 0, 60.0, 50.0);
    assert_eq!(
        shown.printed(),
        "button down; card down; drag started 0; button cancelled; drag moved 10"
    );
    shown.pointer(0, Up, 0, 60.0, 50.0);
    assert_eq!(shown.printed(), "drag ended 10");
}

#[test]
fn a_gesture_that_claims_at_once_hides_the_press() {
    let mut shown = Shown::new(
        r#"
gesture Grab(name: string) {
  event let_go()
  when idle { on pointer_down { print("$name grabs"); claim(); go held } }
  when held {
    on pointer_move(p) => print("$name moves")
    on pointer_up { let_go(); go idle }
  }
}
component App {
  state name = "first"
  Box(width: 200px, height: 200px, on pointer_down => print("outer down"), on pointer_cancel => print("outer cancelled"), on click => print("outer clicked"), on drag => print("outer drag")) {
    Box(
      width: 100px, height: 100px,
      use Grab(name: name, on let_go { print("$name lets go"); name = "next" }),
      use Grab(name: "second", on let_go => print("never")),
      on pointer_down => print("own down"),
      on click => print("own clicked"),
    )
  }
}
import std.input.{claim}
"#,
    );
    shown.pointer(0, Down, 1, 50.0, 50.0);
    shown.pointer(0, Move, 1, 150.0, 50.0);
    shown.pointer(0, Up, 1, 150.0, 50.0);
    assert_eq!(shown.printed(), "first grabs; first moves; first lets go");
    // The gesture stays, and has the new argument.
    shown.pointer(0, Down, 1, 50.0, 50.0);
    shown.pointer(0, Up, 1, 50.0, 50.0);
    assert_eq!(shown.printed(), "next grabs; next lets go");
    shown.pointer(0, Down, 1, 150.0, 50.0);
    shown.pointer(0, Up, 1, 150.0, 50.0);
    assert_eq!(
        shown.printed(),
        "outer down; outer drag; outer drag; outer clicked"
    );
}

#[test]
fn what_is_gone_hears_nothing_more() {
    let mut shown = Shown::new(
        r#"
component App {
  state open = true
  Box(width: 200px, height: 200px, on pointer_down => print("outer down"), on pointer_up => print("outer up"), on click => print("outer clicked")) {
    if open {
      Box(
        width: 100px, height: 100px,
        on pointer_down { print("inner down"); open = false },
        on pointer_up => print("inner up"),
        on click => print("inner clicked"),
        on disappear => print("inner disappears"),
      )
    }
  }
}
"#,
    );
    shown.pointer(0, Down, 0, 50.0, 50.0);
    assert_eq!(shown.printed(), "inner down; inner disappears; outer down");
    shown.pointer(0, Up, 0, 50.0, 50.0);
    // The view that is hit at the end has only the outer box in its chain, and so has what is left of the first one.
    assert_eq!(shown.printed(), "outer up; outer clicked");
}

#[test]
fn a_view_that_moves_in_a_list_keeps_its_press() {
    let mut shown = Shown::new(
        r#"
component App {
  state items = ["a", "b", "c"]
  Column {
    for item in items key item {
      Box(
        width: 100px, height: 50px,
        on pointer_down { print("$item down"); items = ["b", "c", "a"] },
        on pointer_up => print("$item up"),
        on click => print("$item clicked"),
      )
    }
  }
}
"#,
    );
    shown.pointer(0, Down, 0, 50.0, 25.0);
    shown.frame(16.0);
    shown.pointer(0, Up, 0, 50.0, 125.0);
    assert_eq!(shown.printed(), "a down; a up; a clicked");
}

#[test]
fn a_long_press_is_not_a_click() {
    let mut shown = Shown::new(
        r#"
component App {
  Box(
    width: 100px, height: 100px,
    on click(c) => print("click ${c.clicks}"),
    on double_click => print("double"),
    on long_press => print("long"),
  )
}
"#,
    );
    shown.pointer(0, Down, 1, 50.0, 50.0);
    shown.frame(300.0);
    shown.frame(300.0);
    assert_eq!(shown.printed(), "long");
    shown.pointer(0, Up, 1, 50.0, 50.0);
    assert_eq!(shown.printed(), "");
    shown.frame(1000.0);
    shown.click(0, 50.0, 50.0);
    shown.click(0, 50.0, 50.0);
    assert_eq!(shown.printed(), "click 1; click 2; double");
}

/// What a finger has picked up by resting on it lies under it, so it feels that. A mouse sees it.
#[test]
fn a_finger_feels_that_something_comes_loose() {
    let mut shown = Shown::new(
        r#"
component App {
  Column(on drop(name: string) => print(name)) {
    Box(width: 100px, height: 50px, carry: "a")
  }
}
"#,
    );
    shown.pointer(0, Down, 0, 50.0, 25.0);
    shown.frame(16.0);
    shown.pointer(0, Move, 0, 50.0, 60.0);
    shown.frame(600.0);
    shown.pointer(0, Up, 0, 50.0, 60.0);
    // It only begins to go back in the first frame, however late that is, and nothing can press it on its way.
    for _ in 0..3 {
        shown.frame(2000.0);
    }
    assert_eq!(memory(&mut shown.rt).tapped, []);
    shown.pointer(0, Down, 1, 50.0, 25.0);
    shown.frame(300.0);
    assert_eq!(memory(&mut shown.rt).tapped, []);
    shown.frame(300.0);
    shown.frame(300.0);
    assert_eq!(memory(&mut shown.rt).tapped, [Tap::Impact]);
}

#[test]
fn nothing_in_a_disabled_view_is_told() {
    let mut shown = Shown::new(
        r#"
component App {
  state off = true
  Column {
    Box(width: 100px, height: 100px, disabled: off, on click => print("outer clicked"), on pointer_down => print("outer down")) {
      Box(width: 50px, height: 50px, on click => print("inner clicked"))
    }
    Box(width: 100px, height: 100px, on click => off = !off)
  }
}
"#,
    );
    shown.click(0, 25.0, 25.0);
    assert_eq!(shown.printed(), "");
    shown.click(0, 25.0, 150.0);
    shown.click(0, 25.0, 25.0);
    assert_eq!(shown.printed(), "outer down; inner clicked");
}
