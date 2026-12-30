//! What happens in one test reaches no other one, although all of them are in one program.

use std::fs;

use mosaic_base::progress::{self, What};
use mosaic_interp::tools::{Action, Target};
use mosaic_paint::Pixmap;

use super::*;
use crate::testing::TestFolder;
use crate::workspace::Workspace;

/// Each test changes a service, what is stored, a file, the clock and which random numbers come next, or shows what it has of these. A
/// picture and a font come from files of the package.
const NOTES: &str = "\
app Notes { window Main { Page() } }
service notes {
  consume storage, random
  state lines: List<string> = storage.load(\"lines\") ?? []
  state number = random.int(0, 1_000_000)
  func write() {
    lines.push(\"line ${lines.count + 1} of ${random.int(0, 1_000_000)}\")
    storage.save(\"lines\", lines)
  }
}
component Page {
  consume notes, clock, files
  state shown = 0
  state time = \"\"
  state saved = \"nothing\"
  mount {
    while true {
      time = clock.now().iso
      await clock.sleep(1s)
      shown += 1
    }
  }
  async func keep() {
    let before = await files.read(\"notes.txt\")
    let _ = await files.write(\"notes.txt\", \"kept\")
    saved = match before { case ok(text) => text, case error(_) => \"new\" }
  }
  Column(gap: 8px, pad: 8px) {
    Button(\"Write\", on click => notes.write())
    Button(\"Keep\", on click => await keep())
    if notes.lines.is_empty { Image(asset(\"flag.svg\"), label: \"Nothing\", size: 20px) }
    Text(\"number ${notes.number}\", font: font.body.with(family: \"Amiri\"))
    Text(\"$shown s until $time, $saved\")
    for line in notes.lines { Text(line) }
  }
}
test \"writes\" {
  let clock = TestClock()
  let page = render Page() with { clock } at (300px, 300px)
  page.find(.button, \"Write\").click()
  page.find(.button, \"Write\").click()
  page.find(.button, \"Keep\").click()
  clock.advance(5s)
}
test \"looks\" {
  let page = render Page() at (300px, 300px)
  page.find(.button, \"Keep\").click()
}
test \"looks again\" {
  let page = render Page() at (300px, 300px)
  page.find(.button, \"Write\").click()
}
import std.test.{TestClock}
import std.ui.{Button}
";

const FLAG: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='20' height='20'><rect width='20' height='20' fill='#c02040'/></svg>";

fn notes() -> TestFolder {
    let folder = TestFolder::package(NOTES);
    folder.write("flag.svg", FLAG);
    let here = env!("CARGO_MANIFEST_DIR");
    let font = format!("{here}/../mosaic_text/tests/fonts/ligatures.ttf");
    folder.write("fonts/amiri.ttf", fs::read(font).unwrap());
    folder
}

fn tests(workspace: &Workspace) -> Vec<Subject> {
    let all = crate::stage::test_names(workspace).into_iter();
    let all = all.map(|(name, file)| Subject::Test {
        file,
        name,
        inside: None,
    });
    all.collect()
}

/// All that there is to compare, as text because threads share it.
fn seen(stage: &mut Stage) -> (String, Pixmap) {
    assert!(stage.stop().is_none());
    let shown = Shown::of(stage);
    let views = shown.windows.iter().map(|window| &*window.views);
    let views: String = views.collect();
    (
        format!("{views}{:?}", shown.state),
        stage.session().picture(),
    )
}

/// Each in a program that has only this test.
fn alone(workspace: &Workspace, all: &[Subject]) -> Vec<(String, Pixmap)> {
    let one = |subject: &Subject| {
        let play = Play::new(workspace, subject, &Surroundings::default());
        seen(&mut Stage::of(play.unwrap()).unwrap())
    };
    all.iter().map(one).collect()
}

fn ready(workspace: &Workspace, all: &[Subject]) -> Ready {
    Ready::new(workspace, all.to_vec()).unwrap()
}

#[test]
fn tests_do_not_reach_each_other() {
    let folder = notes();
    let workspace = Workspace::open(folder.path()).unwrap();
    let all = tests(&workspace);
    let expected = alone(&workspace, &all);
    // They would show it.
    assert_eq!(all.len(), 3);
    assert!(expected[0] != expected[1] && expected[1] != expected[2]);
    let words = &expected[0].0;
    assert!(words.contains("5 s until"), "{words}");
    assert!(words.contains("line 2 of"), "{words}");
    let ready = ready(&workspace, &all);
    let orders = [[0, 1, 2], [2, 1, 0], [1, 0, 2], [0, 0, 1]];
    let in_order = |play: &Play, order: [usize; 3]| {
        // All are there at the same time, and what is done with one shows nowhere else.
        let start = |at: usize| {
            let play = ready.show(play, at, &Surroundings::default());
            (at, Stage::of(play).unwrap())
        };
        let mut stages = order.map(start);
        for (n, (at, stage)) in stages.iter_mut().enumerate() {
            assert!(seen(stage) == expected[*at], "{order:?}, {n}");
            walk::walk(stage, false, &mut Vec::new());
            stage.session().advance(3000.0).unwrap();
            if let Some(shown) = stage.session().scene().tab_stops().first().copied() {
                let press = Action::Click(Target::View(shown));
                stage.session().act(&press).unwrap();
            }
            assert!(seen(stage) != expected[*at], "{order:?}, {n}");
        }
    };
    // One after the other in one copy of the program.
    let play = ready.play();
    for order in orders {
        in_order(&play, order);
    }
    // At the same time, in several.
    thread::scope(|scope| {
        for order in orders {
            let (ready, in_order) = (&ready, &in_order);
            let thread = thread::Builder::new().stack_size(STACK);
            let run = move || in_order(&ready.play(), order);
            thread.spawn_scoped(scope, run).unwrap();
        }
    });
}

/// What is found doesn't depend on the threads, or on which of them was faster.
#[test]
fn threads_change_nothing() {
    let folder = notes();
    let workspace = Workspace::open(folder.path()).unwrap();
    let all = tests(&workspace);
    let about = About {
        is_in_cells: false,
        is_for_web: true,
    };
    let look = |threads: usize| {
        let ready = [ready(&workspace, &all)];
        let looks = look_with(&ready, about, &progress::begin(What::Trying), threads);
        let looks = looks.into_iter().flatten();
        let said = looks.map(|look| {
            let problems = look.problems.into_iter();
            let problems: Vec<_> = problems.map(|(one, at, _)| (one.wrong, at)).collect();
            let seen = look.on_screen.into_iter().chain(look.on_the_way);
            let seen: Vec<_> = seen.map(|one| (one.message, one.span)).collect();
            (look.was_seen, look.stop, problems, seen)
        });
        said.collect::<Vec<_>>()
    };
    let one = look(1);
    assert_eq!(one.len(), all.len() * all_around(false).len());
    assert!(one.iter().all(|look| look.0));
    for threads in [2, 3, 5] {
        assert_eq!(look(threads), one, "{threads} threads");
    }
}
