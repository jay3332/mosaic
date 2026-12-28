//! What components say of the page that they are on, in programs that the checker has read.

mod common;

use common::shown::Shown;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};

/// Starts a program as it is, and optimized.
fn shown(source: &str) -> impl Iterator<Item = Shown> {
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
            ..OptOptions::default()
        };
        Shown::of(opt(program.clone(), &options))
    })
}

/// The titles that the first window has got since the last time.
fn titles(shown: &mut Shown) -> Vec<String> {
    let said = std::mem::take(&mut common::memory(&mut shown.rt).titles);
    assert!(said.iter().all(|(window, _)| *window == 0), "{said:?}");
    said.into_iter().map(|(_, title)| title).collect()
}

#[test]
fn a_page_says_its_title() {
    let source = r#"
app Notes {
  title = "Notes"
  window Main { Shelf() }
  window Second(title: "Second") { Box(width: 10px, height: 10px) }
}
component Shelf {
  state step = 0
  state words = "a"
  page(title: "Shelf $step", description: "All of them")
  Column {
    Box(width: 100px, height: 100px, label: "On", on click => step += 1)
    if step == 1 { Note(words: "first") }
    if step in 1..<4 { Note(words: words) }
    if step == 2 { Plain() }
    Box(width: 100px, height: 100px, label: "More", on click => words += "a")
  }
}
component Note {
  property words: string
  page(title: "Note $words")
  Box(width: 10px, height: 10px)
}
component Plain {
  page(description: "Has no title")
  Box(width: 10px, height: 10px)
}
"#;
    for mut shown in shown(source) {
        assert_eq!(titles(&mut shown), ["Shelf 0"]);
        // The last one in the tree counts, and what is inside comes after what is around it.
        shown.click(0, 50.0, 50.0);
        assert_eq!(titles(&mut shown), ["Note a"]);
        // Neither what is behind it nor the same title again is news.
        shown.click(0, 50.0, 50.0);
        assert_eq!(titles(&mut shown), [""; 0]);
        shown.click(0, 50.0, 150.0);
        assert_eq!(titles(&mut shown), ["Note aa"]);
        shown.click(0, 50.0, 50.0);
        assert_eq!(titles(&mut shown), [""; 0]);
        shown.click(0, 50.0, 50.0);
        assert_eq!(titles(&mut shown), ["Shelf 4"]);
        assert_eq!(shown.stopped(), None);
    }
}

#[test]
fn a_window_gets_its_own_title_back() {
    for (window, own) in [("Main", "All"), ("Main(title: \"Desk\")", "Desk")] {
        let source = format!(
            r#"
app Desk {{
  title = "All"
  window {window} {{ Folder() }}
}}
component Folder {{
  state is_open = true
  Column {{
    Box(width: 100px, height: 100px, label: "Open", on click => is_open = !is_open)
    if is_open {{ Letter() }}
  }}
}}
component Letter {{
  page(title: "A letter")
  Box(width: 10px, height: 10px)
}}
"#
        );
        for mut shown in shown(&source) {
            shown.click(0, 50.0, 50.0);
            shown.click(0, 50.0, 50.0);
            assert_eq!(titles(&mut shown), ["A letter", own, "A letter"]);
            assert_eq!(shown.stopped(), None);
        }
    }
}
