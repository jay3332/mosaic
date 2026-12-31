//! Where things are in parts with a direction of their own.

#![allow(missing_docs)]

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::answer::{Input, Verdict};
use mosaic_prove::prove::{Prover, SpecAnswer};

/// Components of which every statement says behind it what the answer has to be.
const SOURCE: &str = r#"
/// A quotation in another language, within a page.
component Quotation {
  Column(width: .fill) {
    Row(width: .fill, pad_start: 10px) { Box(width: 20px, height: 20px) }
    Row(width: .fill, pad_start: 10px, direction: .right_to_left) {
      Box(width: 20px, height: 20px)
      Row(width: 100px, direction: .left_to_right) { Box(width: 30px, height: 20px) }
    }
  }
  spec {
    given self.width >= 200px && direction is .left_to_right
    assert self.children[0].children[0].left == self.left + 10px  // proved
    assert self.children[1].children[0].right == self.right - 10px  // proved
    assert self.children[1].children[0].left == self.left + 10px  // refuted
    assert self.children[1].children[1].right == self.children[1].children[0].left  // proved
    assert self.children[1].children[1].children[0].left == self.children[1].children[1].left  // proved
  }
  spec {
    // Everything counts from where the component begins, which can be the right side.
    given self.width >= 200px && direction is .right_to_left
    assert self.children[0].children[0].left == self.left + 10px  // proved
    assert self.children[1].children[0].left == self.left + 10px  // proved
    assert self.children[1].children[1].children[0].right == self.children[1].children[1].right  // proved
  }
}

/// Moving goes by the direction of the view itself.
component Moved {
  Column(width: 200px) {
    Box(width: 20px, height: 20px, offset_x: 5px)
    Box(width: 20px, height: 20px, offset_x: 5px, direction: .right_to_left)
  }
  spec {
    given direction is .left_to_right
    assert self.children[0].left == self.left + 5px  // proved
    assert self.children[1].left == self.left - 5px  // proved
  }
}

/// The padding is where the view itself starts.
component Padded {
  Row(width: 200px, pad_start: 50px, direction: .right_to_left) { Box(width: 150px, height: 20px) }
  spec {
    assert fits(self)  // proved
  }
}
component Within {
  Column(width: 200px) {
    Row(width: 200px, pad_start: 50px, direction: .right_to_left) {
      Box(width: 100px, height: 20px, fill: true)
      Box(width: 40px, height: 20px)
    }
  }
  spec {
    given direction is .left_to_right
    assert fits(self)  // proved
    assert self.children[0].children[1].left == self.left  // proved
    assert self.children[0].children[1].left == self.left + 50px  // refuted
  }
}

/// Only known when it runs.
component Either {
  property arabic: bool
  Row(width: 200px, direction: if arabic { .right_to_left } else { .left_to_right }) {
    Row(width: .fill) { Box(width: 20px, height: 20px) }
  }
  spec {
    // The direction of the root is that of the component.
    assert self.children[0].children[0].left == self.left  // proved
  }
}
"#;

#[test]
fn edges_go_by_the_direction_of_the_part() {
    let project = Project::single("app.mos", SOURCE);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let prover = Prover::new(&program);
    let (mut count, mut wrong) = (0, Vec::new());
    for (comp, component) in program.comps.iter_enumerated() {
        if !["Quotation", "Moved", "Padded", "Within", "Either"].contains(&component.name.as_str())
        {
            continue;
        }
        for index in 0..component.specs.len() {
            let SpecAnswer::Answers(answers) = prover.spec(comp, index) else {
                panic!("{}: no answers", component.name);
            };
            for answer in answers {
                let at = answer.span.start as usize;
                let line = SOURCE[at..].lines().next().unwrap_or_default();
                let (statement, expected) = line.rsplit_once("  // ").unwrap_or((line, ""));
                count += 1;
                if answer.verdict.name() != expected {
                    wrong.push(format!(
                        "{}: {statement}\nshould be {expected}: {}\n",
                        component.name, answer.verdict
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    assert_eq!(count, 15);
}

/// What the prover says about both specs of the component `Bar`.
fn both_of_bar(source: String) -> [&'static str; 2] {
    verdicts_of_bar(source).map(|verdict| verdict.name())
}

fn verdicts_of_bar(source: String) -> [Verdict; 2] {
    let project = Project::single("app.mos", source);
    let checked = mosaic_check::check(&project);
    assert!(!checked.diagnostics.iter().any(|d| d.is_error()));
    let options = MonoOptions {
        exported: true,
        specs: true,
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let prover = Prover::new(&program);
    let mut comps = program.comps.iter_enumerated();
    let (bar, _) = comps
        .find(|(_, comp)| comp.name == "Bar")
        .expect("it is there");
    [0, 1].map(|index| match prover.spec(bar, index) {
        SpecAnswer::Answers(answers) => answers[0].verdict.clone(),
        other => panic!("{other:?}"),
    })
}

/// Texts and controls have any of the sizes that a person can choose, if the app follows that.
#[test]
fn statements_hold_for_each_size_of_text() {
    // A font has parts, which get larger with it.
    for (height, usual, most) in [
        ("control.height", 50, 80),
        ("font.small.line", 20, 40),
        ("font.small.size", 14, 28),
    ] {
        let bar = format!(
            r#"
export component Bar {{
  Column(width: 200px, height: 60px) {{ Box(width: 100px, height: {height}) }}
  spec {{ assert self.children[0].height <= {usual}px }}
  spec {{ assert self.children[0].height <= {most}px }}
}}
"#
        );
        // An app that uses it can follow the size.
        let alone = both_of_bar(bar.clone());
        assert_eq!(alone, ["refuted", "proved"], "{height}, without an app");
        for (setting, expected) in [
            ("", ["refuted", "proved"]),
            ("text_scale = system.text_scale", ["refuted", "proved"]),
            ("text_scale = 1", ["proved", "proved"]),
            // Where no system says a size.
            ("targets { web, macos }", ["proved", "proved"]),
            ("targets { web, ios }", ["refuted", "proved"]),
        ] {
            let app = format!("app Small {{\n  {setting}\n  window Main {{ Bar() }}\n}}\n");
            let found = both_of_bar(format!("{bar}{app}"));
            assert_eq!(found, expected, "{height}, {setting}");
        }
    }
}

/// An example says that the text is larger, unless the statement is wrong at the usual size already.
#[test]
fn an_example_says_how_large_text_is() {
    let source = |most: u32| {
        format!(
            r#"
component Bar {{
  Column(width: 200px, height: 60px) {{ Box(width: 100px, height: font.small.line) }}
  spec {{ assert self.children[0].height <= {most}px }}
  spec {{ assert self.children[0].width <= 90px }}
}}
app Small {{ window Main {{ Bar() }} }}
"#
        )
    };
    for (most, says) in [(20, true), (10, false)] {
        let [height, width] = verdicts_of_bar(source(most)).map(|verdict| match verdict {
            Verdict::Refuted(refutation) => refutation.inputs,
            other => panic!("{other}"),
        });
        let has_size = |inputs: &[Input]| inputs.iter().any(|i| i.path == "system.text_scale");
        assert_eq!(has_size(&height), says, "{most}: {height:?}");
        assert!(!has_size(&width), "{width:?}");
    }
}
