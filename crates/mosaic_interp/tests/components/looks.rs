//! Rules about looks, sizes and leaving, for programs that use the library: from the source through the checker to the scene, as it is
//! written and optimized.

use std::rc::Rc;

use mosaic_abi::{PropId, Tap};
use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::testing::items;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_scene::{
    Button, Input, Modifiers, NodeId, Point, PointerAction, PointerKind, Size, Value,
};

struct Page {
    session: Session,
    level: OptLevel,
}

impl Page {
    /// The component `App` of a program, in a window of 400 by 300.
    fn each(source: &str, is_still: bool, check: impl Fn(&mut Self)) {
        let project = Project::single("app.mos", source);
        let checked = mosaic_check::check(&project);
        if let Some(found) = checked.diagnostics.iter().find(|found| found.is_error()) {
            panic!(
                "{}",
                mosaic_base::render::text(project.sources(), found, false)
            );
        }
        let options = MonoOptions {
            roots: vec!["App".into()],
            ..MonoOptions::app()
        };
        let program = mono_with(checked.program, &options).expect("a program that ends");
        for level in [OptLevel::None, OptLevel::Release] {
            let options = OptOptions {
                level,
                ..OptOptions::default()
            };
            let setup = Setup {
                component: Some("App".to_owned()),
                size: Size::new(400.0, 300.0),
                still: is_still,
                ..Setup::default()
            };
            let program = Rc::new(opt(program.clone(), &options));
            let platform = Box::new(Memory::default());
            let session = Session::start(program, platform, setup, super::options());
            let mut page = Self {
                session: session.unwrap_or_else(|why| panic!("{level:?}: {why}")),
                level,
            };
            assert!(page.session.stopped().is_none(), "{level:?}");
            check(&mut page);
        }
    }

    #[track_caller]
    fn act(&mut self, actions: &str) {
        for action in Action::parse_all(actions).expect("these are actions") {
            let done = self.session.act(&action);
            assert!(
                done.is_ok(),
                "{:?}, {action}: {done:?}\n{}",
                self.level,
                self.session.tree()
            );
        }
    }

    #[track_caller]
    fn node(&mut self, id: &str) -> NodeId {
        let scene = self.session.scene();
        let mut work = vec![scene.root()];
        while let Some(node) = work.pop() {
            if scene.prop(node, PropId::Id) == Value::Str(id.into()) {
                return node;
            }
            work.extend(scene.children(node));
        }
        panic!(
            "{:?}: there is no #{id}\n{}",
            self.level,
            self.session.tree()
        );
    }

    #[track_caller]
    fn prop(&mut self, id: &str, prop: PropId) -> Value {
        let node = self.node(id);
        self.session.scene().prop(node, prop)
    }

    /// Width and height.
    #[track_caller]
    fn size(&mut self, id: &str) -> (f32, f32) {
        let node = self.node(id);
        let (_, size) = self.session.scene().rect(node).expect("it is there");
        (size.width, size.height)
    }

    /// The color of the window at a place, without how opaque it is.
    fn pixel(&mut self, x: i32, y: i32) -> [u8; 3] {
        let [r, g, b, _] = self.session.picture().get(x, y).to_le_bytes();
        [r, g, b]
    }
}

/// Each edge has a color, a width and a style, and one that is given alone wins over `border`, wherever it comes from.
#[test]
fn borders() {
    let source = r#"
component Tag {
  property wide: bool = false
  Box(id: "tag", size: 40px, border: Border(#ff0000, 4px), border_end: Border(#00ff00, 2px, .dashed),
    when wide { set border_start = Border(#0000ff, 8px) })
}
component App {
  state wide = false
  Column(id: "all", role: .button, label: "Wide", on click => wide = !wide) {
    Tag(wide: wide, border_bottom: Border(#ffff00, 1px, .dotted))
  }
}
"#;
    Page::each(source, true, |page| {
        let edges = |page: &mut Page, props: [PropId; 4]| props.map(|prop| page.prop("tag", prop));
        let before = [0xff00_00ff, 0x00ff_00ff, 0xffff_00ff, 0xff00_00ff];
        assert_eq!(edges(page, PropId::BORDER_COLORS), before.map(Value::Color));
        assert_eq!(
            edges(page, PropId::BORDER_WIDTHS),
            [4.0, 2.0, 1.0, 4.0].map(Value::F32)
        );
        assert_eq!(
            edges(page, PropId::BORDER_STYLES),
            [0, 1, 2, 0].map(Value::Enum)
        );
        page.act("click #all");
        assert_eq!(
            page.prop("tag", PropId::BorderStartColor),
            Value::Color(0x0000_ffff)
        );
        assert_eq!(page.prop("tag", PropId::BorderStart), Value::F32(8.0));
        assert_eq!(
            page.prop("tag", PropId::BorderTopColor),
            Value::Color(0xff00_00ff)
        );
    });
}

/// Another theme for a part changes the tokens there and the colors that are passed on, but nothing beside it.
#[test]
fn themes_of_parts() {
    let source = r#"
theme Day: Base {
  color {
    text = if look.dark { #eeeeee } else { #111111 }
    surface = if look.dark { #222222 } else { #fefefe }
  }
}
theme Warm: Day { color { text = if look.dark { #ffeedd } else { #331100 } } }
app Main {
  theme = Day
  dark_theme = Day
  window Main() { App() }
}
component Card {
  Box(id: "card", size: 20px, background: color.text)
}
component App {
  state night = false
  Column {
    Text("out", id: "out")
    Column(id: "part", theme: if night { Day.dark } else { Day }, background: color.surface) {
      Text("in", id: "in")
      Card()
      Column(theme: Warm) { Text("again", id: "again") }
    }
    Button(on click => night = !night) { "Switch" }
  }
}
import std.ui.{Base, Button}
"#;
    Page::each(source, true, |page| {
        let colors = |page: &mut Page| {
            [
                page.prop("out", PropId::Color),
                page.prop("in", PropId::Color),
                page.prop("again", PropId::Color),
            ]
        };
        let fill = |page: &mut Page, id| page.prop(id, PropId::Background);
        let (dark, light) = (Value::Color(0x1111_11ff), Value::Color(0xeeee_eeff));
        let warm = Value::Color(0x3311_00ff);
        let day = (fill(page, "part"), fill(page, "card"));
        assert_eq!(colors(page), [dark.clone(), dark.clone(), warm.clone()]);
        page.act(r#"click button "Switch""#);
        assert_eq!(colors(page), [dark.clone(), light, warm.clone()]);
        let night = (fill(page, "part"), fill(page, "card"));
        assert!(day.0 != night.0 && day.1 != night.1, "{day:?} {night:?}");
        page.act(r#"click button "Switch""#);
        assert_eq!(colors(page), [dark.clone(), dark, warm]);
        assert_eq!((fill(page, "part"), fill(page, "card")), day);
    });
}

/// The nearest theme that uses templates for a component counts, with all that it uses for it: the last one is the strongest.
#[test]
fn several_templates_of_a_theme() {
    let source = r#"
template Wide for Box { set width = 40px; set height = 40px }
template Low for Box { set height = 10px }
template High for Box { set height = 70px }
theme Both { use Wide for Box; use Low for Box }
theme Turned { use Low for Box; use Wide for Box }
theme Extended: Both { use High for Box }
component App {
  Column(theme: Both, align: .start) {
    Box(id: "both")
    Column(theme: Turned, align: .start) { Box(id: "turned") }
    Column(theme: Extended, align: .start) { Box(id: "extended") }
  }
}
"#;
    Page::each(source, true, |page| {
        assert_eq!(page.size("both"), (40.0, 10.0));
        assert_eq!(page.size("turned"), (40.0, 40.0));
        assert_eq!(page.size("extended"), (0.0, 70.0));
    });
}

/// What a component takes for itself doesn't reach its root view, but what a template for `View` sets does.
#[test]
fn templates_for_any_view() {
    let source = r#"
template Fifty for View { set width = 50px }
template Sixty for Bar { set width = 60px }
component Bar {
  property width: px = 20px
  Box(width: width * 2, height: 10px)
}
component App {
  Column(align: .start) {
    Bar(id: "argument", width: 5px)
    Bar(id: "own", use Sixty)
    Bar(id: "any", use Fifty)
    Bar(id: "both", use Fifty, width: 5px)
  }
}
"#;
    Page::each(source, true, |page| {
        let widths = ["argument", "own", "any", "both"].map(|id| page.size(id).0);
        assert_eq!(widths, [10.0, 120.0, 50.0, 50.0]);
    });
}

/// One line with `.ellipsis`, unless `max_lines` says something else, and 0 is always any number.
#[test]
fn lines_of_a_text() {
    let source = r#"
component App {
  state lines: int? = none
  let words = "one two three four five six seven eight nine ten eleven twelve"
  Column(width: 100px) {
    Button(on click => lines = if lines == none { 3 } else { none }) { "More" }
    Text(words, id: "all")
    Text(words, id: "one", overflow: .ellipsis)
    Text(words, id: "any", overflow: .ellipsis, max_lines: 0)
    Text(words, id: "two", max_lines: 2)
    Heading(words, id: "head", font: font.body, overflow: .ellipsis, max_lines: lines)
  }
}
import std.ui.{Button, Heading}
"#;
    Page::each(source, true, |page| {
        let line = page.size("one").1;
        let lines = |page: &mut Page, id| (page.size(id).1 / line).round();
        assert!(lines(page, "all") > 3.0);
        assert_eq!(lines(page, "any"), lines(page, "all"));
        assert_eq!(lines(page, "two"), 2.0);
        assert_eq!(lines(page, "head"), 1.0);
        page.act("click button");
        assert_eq!(lines(page, "head"), 3.0);
        page.act("click button");
        assert_eq!(lines(page, "head"), 1.0);
    });
}

/// `none` counts as not given, whether an argument, a rule or a template says it, so the next weaker value counts.
#[test]
fn values_that_are_none() {
    let source = r#"
template Short for Text { set max_lines = 1 }
template Most(most: int?) for Text { set max_lines = most }
component App {
  state most: int? = none
  let words = "one two three four five six seven eight nine ten eleven twelve"
  Column(width: 100px) {
    Button(on click => most = if most == none { 2 } else { none }) { "More" }
    Text(words, id: "alone", max_lines: most)
    Text(words, id: "argument", use Short, max_lines: most)
    Text(words, id: "rule", max_lines: 1, when most != 5 { set max_lines = most })
    Text(words, id: "template", use Short, use Most(most))
  }
}
import std.ui.{Button}
"#;
    Page::each(source, true, |page| {
        let line = page.size("argument").1;
        let lines = |page: &mut Page| {
            ["alone", "argument", "rule", "template"].map(|id| (page.size(id).1 / line).round())
        };
        let [alone, others @ ..] = lines(page);
        assert!(alone > 3.0 && others == [1.0; 3], "{alone} {others:?}");
        page.act("click button");
        assert_eq!(lines(page), [2.0; 4]);
        page.act("click button");
        assert_eq!(lines(page), [alone, 1.0, 1.0, 1.0]);
    });
}

/// `focus_ring: .clear` is for the view that says it, and any other ring goes on.
#[test]
fn rings() {
    let source = r#"
component App {
  Column(id: "list", focusable: true, focus_ring: .clear) {
    Link("inside", href: "/", id: "inside")
    Column(focus_ring: #ff0000) { Link("red", href: "/", id: "red") }
  }
}
import std.ui.{Link}
"#;
    Page::each(source, true, |page| {
        assert_eq!(page.prop("list", PropId::FocusRing), Value::Color(0));
        let inside = page.prop("inside", PropId::FocusRing);
        assert!(
            matches!(inside, Value::Color(ring) if ring & 0xff != 0),
            "{inside:?}"
        );
        assert_eq!(
            page.prop("red", PropId::FocusRing),
            Value::Color(0xff00_00ff)
        );
    });
}

/// The sizes that chapter 11 gives to views that are cut, that fill beside others, that belong to a layer, and to drawings.
#[test]
fn sizes() {
    let source = r#"
component App {
  Column(id: "top", height: 100%) {
    Column(id: "cut", clip: true) { Box(height: 900px) }
    Box(id: "both", align_self: .start) {
      Box(id: "bar", height: 4px, width: .fill)
      Box(width: 90px, height: 30px)
    }
    Icon(.search, id: "icon", size: 20px, pad: 5px, align_self: .start)
    Column(width: 60px, align: .start) { Text("Donaudampfschifffahrt", id: "word") }
    Box(height: 10px) {
      Layer(id: "layer", anchor: .below) { Column(width: .fill) { Box(width: 70px, height: 10px) } }
    }
  }
}
"#;
    Page::each(source, true, |page| {
        let tree = page.session.tree();
        assert_eq!(page.size("top"), (400.0, 300.0), "{tree}");
        assert_eq!(page.size("both"), (90.0, 30.0));
        assert_eq!(page.size("bar"), (90.0, 4.0));
        assert_eq!(page.size("icon"), (30.0, 30.0));
        assert_eq!(page.size("layer").0, 70.0);
        let word = page.size("word");
        assert!(word.0 <= 60.0 && word.1 > 30.0, "{word:?}");
        // What is left of the window.
        let rest = 300.0 - 30.0 - 30.0 - word.1 - 10.0;
        assert_eq!(page.size("cut"), (400.0, rest));
    });
}

/// How a view goes is decided as it goes: by the handler that takes it away, and by the item that it had last.
#[test]
fn what_leaves_knows_why() {
    let source = r#"
struct Mail { name: string, paint: Color }
component App {
  state goes = 0px
  state mails = [Mail("one", #ff0000), Mail("two", #0000ff)]
  func remove(to: px) {
    goes = to
    mails = [mails[1]]
  }
  Column(pad_x: 150px) {
    for mail in mails key mail.name {
      Row(
        size: 100px,
        background: mail.paint,
        exit: Transition(opacity: 100%, offset_x: if mail.name == "one" { goes } else { 0px }, motion: curve(100ms, 0.0, 0.0, 1.0, 1.0)),
      )
    }
    Row {
      Button(on click => remove(140px)) { "Archive" }
      Button(on click => remove(-140px)) { "Delete" }
    }
  }
}
import std.style.{curve}
import std.ui.{Button}
"#;
    const RED: [u8; 3] = [255, 0, 0];
    for (button, inside, outside) in [("Archive", 330, 70), ("Delete", 70, 330)] {
        Page::each(source, false, |page| {
            assert_eq!(page.pixel(200, 50), RED);
            page.act(&format!("click button \"{button}\""));
            page.session.advance(90.0).expect("it goes on");
            assert_eq!(page.pixel(inside, 50), RED, "{button}");
            assert_ne!(page.pixel(outside, 50), RED, "{button}");
            page.session.advance(200.0).expect("it goes on");
            assert_ne!(page.pixel(inside, 50), RED, "{button}");
            assert_eq!(items(page.session.scene()).len(), 2);
        });
    }
}

/// The call of a component that leaves doesn't run again, so its properties are the last ones that it got.
#[test]
fn properties_of_what_leaves() {
    let source = r#"
component Card {
  property goes: px
  Row(size: 100px, background: #ff0000, exit: Transition(opacity: 100%, offset_x: goes, motion: curve(100ms, 0.0, 0.0, 1.0, 1.0)))
}
component App {
  state goes = 100px
  state open = true
  func close() {
    goes = -140px
    open = false
  }
  Column(pad_x: 150px) {
    if open { Card(goes: goes) }
    Button(on click => close()) { "Close" }
  }
}
import std.style.{curve}
import std.ui.{Button}
"#;
    const RED: [u8; 3] = [255, 0, 0];
    Page::each(source, false, |page| {
        page.act("click button \"Close\"");
        page.session.advance(90.0).expect("it goes on");
        assert_eq!(page.pixel(330, 50), RED);
        assert_ne!(page.pixel(70, 50), RED);
    });
}

/// A finger that pushes a row feels when letting go would do its last action. A mouse doesn't, nor does anybody on a page.
#[test]
fn a_finger_feels_how_far_it_has_pushed_a_row() {
    let source = r#"
import std.ui.{ListRow, SwipeAction, SwipeRow}

component App {
  state done = 0
  SwipeRow("Lunch", id: "row", actions: [SwipeAction("Archive", icon: .archive, act: () => done += 1)]) {
    ListRow("Lunch, archived $done times")
  }
}
"#;
    Page::each(source, true, |page| {
        for (kind, system, taps) in [
            (PointerKind::Touch, "ios", 2),
            (PointerKind::Touch, "web", 0),
            (PointerKind::Mouse, "ios", 0),
        ] {
            let world = page.session.platform::<Memory>().expect("the platform");
            system.clone_into(&mut world.name);
            world.tapped.clear();
            let row = page.node("row");
            let (at, size) = page.session.scene().rect(row).expect("it is there");
            let y = at.y + size.height / 2.0;
            // It is 400px wide, and 60% of that is far enough: not yet, far enough, back, and far enough again.
            let steps = [0.0, 30.0, 230.0, 250.0, 260.0, 200.0, 270.0, 270.0];
            for (i, by) in steps.into_iter().enumerate() {
                let action = match i {
                    0 => PointerAction::Down,
                    7 => PointerAction::Up,
                    _ => PointerAction::Move,
                };
                page.session.input(Input::Pointer {
                    time: page.session.now(),
                    action,
                    position: Point::new(300.0 - by, y),
                    kind,
                    id: 1,
                    button: Button::Primary,
                    pressure: 1.0,
                    modifiers: Modifiers::default(),
                });
                page.session.advance(20.0).expect("it goes on");
            }
            let world = page.session.platform::<Memory>().expect("the platform");
            assert_eq!(world.tapped, vec![Tap::Impact; taps], "{kind:?}, {system}");
        }
        let tree = page.session.tree();
        assert!(tree.contains("archived 3 times"), "{tree}");
    });
}
