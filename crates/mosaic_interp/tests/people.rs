//! What a person does with a finger, and wants from all programs, in programs that the checker has read.

mod common;

use common::shown::Shown;
use mosaic_check::Project;
use mosaic_interp::Look;
use mosaic_interp::testing::items;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, Sizes, opt};
use mosaic_paint::{Pixmap, Renderer};
use mosaic_scene::{Input, Key, NamedKey, PointerAction};

/// Starts a program on a target as it is, and optimized.
fn shown(target: &str, source: &str) -> impl Iterator<Item = Shown> {
    let project = Project::single("main.mos", source);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let text = mosaic_base::render::text(project.sources(), found, false);
        panic!("{text}");
    }
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let levels = [OptLevel::None, OptLevel::Release];
    levels.into_iter().map(move |level| {
        let options = OptOptions {
            level,
            sizes: Sizes::Running,
            ..OptOptions::default()
        };
        Shown::run(
            target,
            opt(program.clone(), &options),
            common::options(),
            false,
        )
    })
}

/// Fonts and controls follow the size that the person wants, and what is made from them follows, too: each once.
#[test]
fn texts_have_the_size_that_the_person_wants() {
    let source = |setting: &str| {
        format!(
            r#"
import std.ui.{{Base}}

theme Light: Base {{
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
    let follows = source("");
    let usual = "all 15/21 400, 32 32, 21 10; part 15/21 400, 20 20, 21 10";
    for mut shown in shown("web", &follows) {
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
    }
    // Also with a single theme, where the values could be written into the program.
    let single = (follows.replace("(theme: Small)", ""))
        .replace("theme Small: Light { control { high = 20px } }", "");
    for mut shown in shown("web", &single) {
        shown.printed();
        let one = "30/42 400, 64 64, 42 10";
        assert_eq!(larger(&mut shown, 2.0), format!("all {one}; part {one}"));
    }
    // Saying it changes nothing.
    for mut shown in shown("web", &source("text_scale = system.text_scale")) {
        shown.printed();
        assert!(larger(&mut shown, 2.0).starts_with("all 30/42"));
    }
    // A program that doesn't want it stays as it is, and so does one in a terminal.
    let stays = source("text_scale = 1");
    for mut shown in shown("web", &stays).chain(shown("terminal", &follows)) {
        shown.printed();
        assert_eq!(larger(&mut shown, 2.0), "");
    }
}

/// `Base` has other colors where the person wants more contrast, and themes and views can ask for it. The size of text stays what it is.
#[test]
fn themes_answer_to_more_contrast() {
    let source = r#"
theme Light: Base { look { dark = false }; control { high: px = 32px } }
theme Card: Light { color { text_muted = if look.high_contrast { #000000 } else { #555555 } } }
app Main { theme = Light; window Main() { App() } }
component Told {
  property name: string
  computed text = "$name ${look.high_contrast} ${color.line == color.line_strong} ${color.text_muted == #000000} ${control.high / 1px}"
  mount { print(text) }
  watch text { print(text) }
  Box(size: control.high, background: color.text_muted)
}
component App {
  Column { Told(name: "all"); Column(theme: Card) { Told(name: "part") } }
}
import std.ui.{Base}
"#;
    let wants = |shown: &mut Shown, high_contrast: bool, scale: f32| {
        shown.rt.set_look(Look {
            high_contrast,
            text_size: mosaic_abi::text_step(scale),
            ..Look::default()
        });
        shown.frame(16.0);
        shown.printed()
    };
    let usual = "all false false false 32; part false false false 32";
    for mut shown in shown("web", source) {
        assert_eq!(shown.printed(), usual);
        assert_eq!(
            wants(&mut shown, true, 1.0),
            "all true true false 32; part true true true 32"
        );
        assert_eq!(
            wants(&mut shown, true, 2.0),
            "all true true false 64; part true true true 64"
        );
        assert_eq!(wants(&mut shown, false, 1.0), usual);
    }
    // A terminal has colors of its own.
    for mut shown in shown("terminal", source) {
        assert!(shown.printed().starts_with("all false"));
        assert_eq!(wants(&mut shown, true, 1.0), "");
    }
}

/// A field of the library gets the focus from a finger when that is lifted, and not if it scrolls. A mouse gives it at once.
#[test]
fn a_finger_that_scrolls_leaves_fields_alone() {
    let source = r#"
app Main { window Main() { App() } }
component App {
  state name = ""
  state about = ""
  Scroll(width: 300px, height: 200px) {
    TextField(label: "Name", hide_label: true, value: bind name)
    TextArea(label: "About", hide_label: true, value: bind about)
    Box(width: 100px, height: 900px)
  }
}
import std.ui.{TextArea, TextField}
"#;
    use PointerAction::{Down, Move, Up};
    let has_focus = |shown: &mut Shown| shown.rt.window_scene(0).focused().is_some();
    let begin = || shown("web", source).next().expect("a program");
    // At the edge of the field, where only its outline is, and in its text.
    for (x, y) in [(5.0, 4.0), (60.0, 18.0), (60.0, 60.0)] {
        let mut shown = begin();
        shown.frame(16.0);
        shown.pointer(0, Down, 1, x, y);
        assert!(!has_focus(&mut shown), "{x} {y}");
        for up in [15.0, 40.0, 80.0] {
            shown.frame(16.0);
            shown.pointer(0, Move, 1, x, y - up);
        }
        shown.pointer(0, Up, 1, x, y - 80.0);
        assert!(!has_focus(&mut shown), "{x} {y}");

        let mut shown = begin();
        shown.frame(16.0);
        shown.pointer(0, Down, 1, x, y);
        shown.frame(16.0);
        shown.pointer(0, Up, 1, x, y);
        assert!(has_focus(&mut shown), "{x} {y}");

        let mut shown = begin();
        shown.frame(16.0);
        shown.pointer(0, Down, 0, x, y);
        assert!(has_focus(&mut shown), "{x} {y}");
    }
}

/// The mark of the arrow keys in a list that opens is there for a mouse and for keys. After a finger has opened it, it comes with the first key. In a
/// narrow window, a finger gets the list as a sheet, which has a button that closes it.
#[test]
fn a_list_that_a_finger_opens_marks_nothing() {
    let source = r#"
app Main { window Main() { App() } }
component App {
  state city: string? = none
  Column(height: .fill) {
    Select(label: "City", hide_label: true, options: ["Oslo", "Rome", "Lima"], name: c => c, value: bind city)
  }
}
import std.ui.{Select}
"#;
    use PointerAction::{Down, Up};
    /// Whether the first two entries look the same beside their words.
    fn are_equal(shown: &mut Shown) -> bool {
        for _ in 0..60 {
            shown.frame(16.0);
        }
        let scene = shown.rt.window_scene(0);
        let mut picture = Pixmap::new(400, 300);
        let area = picture.bounds();
        scene.paint(&mut Renderer::new().paint(&mut picture, area), area);
        let place = |name: &str| {
            let entry = items(scene).into_iter().find(|item| item.label == name);
            let node = entry.expect(name).node;
            let (corner, size) = scene.rect_of_letters(node).expect("a place");
            (
                (corner.x + size.width - 12.0) as i32,
                (corner.y + 6.0) as i32,
            )
        };
        let [first, second] = ["Oslo", "Rome"].map(place);
        picture.get(first.0, first.1) == picture.get(second.0, second.1)
    }
    for (id, is_unmarked) in [(1, true), (0, false)] {
        let mut shown = shown("web", source).next().expect("a program");
        shown.frame(16.0);
        shown.pointer(0, Down, id, 30.0, 18.0);
        shown.pointer(0, Up, id, 30.0, 18.0);
        assert_eq!(are_equal(&mut shown), is_unmarked, "{id}");
        let has = |shown: &mut Shown, name: &str| {
            let all = items(shown.rt.window_scene(0));
            all.iter().any(|item| item.label == name)
        };
        assert_eq!(has(&mut shown, "Close"), is_unmarked, "{id}");
        let key = Key {
            named: NamedKey::Down,
            ..Key::default()
        };
        shown.rt.input(
            0,
            Input::Key {
                time: shown.now,
                key,
            },
        );
        assert!(!are_equal(&mut shown), "{id}");
        // The marked one is chosen, and the list is gone.
        let enter = Key {
            named: NamedKey::Enter,
            ..Key::default()
        };
        shown.rt.input(
            0,
            Input::Key {
                time: shown.now,
                key: enter,
            },
        );
        for _ in 0..60 {
            shown.frame(16.0);
        }
        assert!(
            !has(&mut shown, "Oslo") && !has(&mut shown, "Close"),
            "{id}"
        );
    }
}
