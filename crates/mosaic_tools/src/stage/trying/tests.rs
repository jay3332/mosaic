use mosaic_live::{Lost, Moment, Program, Question, Wait};

use super::super::seen::ALL;
use super::{Attempt, Steps, Tried};
use crate::stage::{Play, Stage, Subject, Surroundings};
use crate::{Answer, Workspace};

mod secrets;
mod wait;

fn stage(text: &str) -> Stage {
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", text)]);
    let subject = match text.contains("\napp ") {
        true => Subject::App(None),
        false => Subject::find(&workspace, "App").unwrap(),
    };
    let play = Play::new(&workspace, &subject, &Surroundings::default()).unwrap();
    Stage::of(play).unwrap()
}

/// A stage that is asked and answers with text, as a program that is running does it.
struct Far(Stage);

impl Program for Far {
    fn ask(&mut self, question: &Question) -> Result<Moment, Lost> {
        let question = Question::read(&question.text()).map_err(Lost::Broken)?;
        let answer = self.0.ask(&question)?;
        let (text, pixels) = answer.text();
        Moment::read(&text, pixels.to_vec()).map_err(Lost::Broken)
    }
}

fn far(text: &str) -> Attempt<Far> {
    let mut stage = stage(text);
    stage.begin_try();
    let around = Some(Surroundings::default());
    Attempt::with(Far(stage), None, ALL, around).unwrap()
}

/// Tries a program on a stage, and once more from far away. The answer is the same.
fn tried(text: &str, actions: &str) -> Tried {
    let steps = Steps::read(actions).unwrap();
    let (mut near, mut far) = (Attempt::on(stage(text)), far(text));
    near.act_all(&steps, true);
    far.act_all(&steps, true);
    let (near, far) = (near.end(), far.end());
    assert_eq!(far.json().to_string(), near.json().to_string());
    assert_eq!(far.text(Default::default()), near.text(Default::default()));
    near
}

/// A program that goes on by itself: half a second passes before each question.
struct Runs {
    stage: Stage,
    /// How often somebody has asked for all views.
    looks: usize,
}

impl Program for Runs {
    fn ask(&mut self, question: &Question) -> Result<Moment, Lost> {
        let wait = Wait {
            within: 500.0,
            ..Wait::default()
        };
        self.stage.ask(&Question {
            wait: Some(wait),
            ..Question::default()
        })?;
        self.looks += usize::from(question.look.is_some());
        let moment = self.stage.ask(question)?;
        Ok(Moment {
            is_still: false,
            ..moment
        })
    }
}

/// The lines about states after one click on "Go".
fn states(cells: &str, code: &str) -> Vec<String> {
    let text = format!(
        "struct Todo {{ text: string, done: bool = false }}
enum Phase {{
  case idle
  case typing(text: string)
}}
component App {{
{cells}
  Button(\"Go\", on click {{ {code} }})
}}
import std.ui.{{Button}}
"
    );
    let answer = tried(&text, "click \"Go\"").text(Default::default());
    let lines = answer
        .lines()
        .filter_map(|line| line.strip_prefix("  App."));
    lines.map(str::to_owned).collect()
}

#[test]
fn only_what_is_different_about_a_state() {
    let todos = "  state all = [Todo(\"a\"), Todo(\"b\"), Todo(\"c\")]";
    assert_eq!(
        states(todos, "all[1].done = true"),
        ["all[1].done: false -> true"]
    );
    assert_eq!(
        states(todos, "all.push(Todo(\"d\"))"),
        ["all[3]: + Todo(text: \"d\", done: false)"]
    );
    assert_eq!(
        states(todos, "all.remove(0)"),
        ["all[0]: - Todo(text: \"a\", done: false)"]
    );
    assert_eq!(states(todos, "all = []").len(), 1);
    let numbers = "  state all = [1, 2, 3, 4, 5]";
    assert_eq!(
        states(numbers, "all = all.reversed()"),
        ["all: [1, 2, 3, 4, 5] -> [5, 4, 3, 2, 1]"]
    );
    assert_eq!(
        states(numbers, "all = [1, 9, 3, 4, 5, 6]"),
        ["all[1]: 2 -> 9", "all[5]: + 6"]
    );
    assert_eq!(
        states(
            "  state phase = Phase.typing(\"a\")",
            "phase = .typing(\"ab\")"
        ),
        ["phase.typing: \"a\" -> \"ab\""]
    );
    assert_eq!(
        states("  state phase = Phase.idle", "phase = .typing(\"ab\")").len(),
        1
    );
    assert_eq!(
        states("  state name: string? = none", "name = \"x\""),
        ["name: none -> \"x\""]
    );
    // What is as before in the end didn't change.
    assert_eq!(states("  state count = 0", "count = 1; count = 0"), [""; 0]);
}

#[test]
fn going_back() {
    let text = "\
component App {
  consume router
  Column {
    Text(\"at ${router.path}\")
    Button(\"More\", on click => router.push(\"/more\"))
  }
}
import std.ui.{Button}
";
    let tried = tried(text, "click \"More\"; back; back");
    let went = |at: usize| {
        tried.steps[at]
            .outside
            .iter()
            .map(|one| format!("{} {}", one.kind, one.what))
            .collect::<Vec<_>>()
    };
    assert_eq!(went(0), ["went to /more"]);
    assert_eq!(went(1), ["went to /"]);
    let answer = tried.text(Default::default());
    assert!(
        answer.contains("~ Text \"at /more\" -> \"at /\""),
        "{answer}"
    );
    let refused = tried.steps[2].refused.as_deref();
    assert_eq!(
        refused,
        Some("there is no place to go back to: this is the first one")
    );
}

#[test]
fn a_program_that_stops() {
    let text = "\
component App {
  state count = 1
  Column {
    Button(\"Less\", on click => count -= 1)
    Text(\"${10 / count}\")
  }
}
import std.ui.{Button}
";
    let tried = tried(text, "click \"Less\"; click \"Less\"");
    assert!(!tried.is_done());
    assert_eq!(tried.steps.len(), 1, "nothing can be done afterwards");
    assert_eq!(tried.left, ["click \"Less\""]);
    let answer = tried.text(Default::default());
    assert!(answer.contains("a.mos:5"), "{answer}");
}

#[test]
fn a_film() {
    let text = "component App {\n  state on = false\n  Button(\"Go\", on click => on = !on)\n}\nimport std.ui.{Button}\n";
    let mut attempt = Attempt::on(stage(text));
    let steps = Steps::read("click \"Go\"; click \"Go\"").unwrap();
    attempt.begin_film(&steps, None).unwrap();
    attempt.act_all(&steps, false);
    let mut film = attempt.end_film().unwrap();
    assert_eq!(film.count(), 3);
    let sheet = film.sheet();
    let mut far = far(text);
    far.begin_film(&steps, None).unwrap();
    far.act_all(&steps, false);
    let same = far.end_film().unwrap().sheet();
    assert!(same.pixels == sheet.pixels && same.places == sheet.places);
    assert_eq!(sheet.places.len(), 3);
    let sizes = [0, 1, 2].map(|at| {
        (
            sheet.places[at].area.width(),
            sheet.places[at].area.height(),
        )
    });
    assert!(sizes.iter().all(|size| *size == sizes[0]), "{sizes:?}");
    // The window is higher than the button, but the pictures aren't.
    let (width, height) = sizes[0];
    assert!(height < width / 2, "{sizes:?}");
}

/// All views of a large window take the longest, so they are only asked for once more if something can't be done, because it may be
/// different by now.
#[test]
fn a_program_that_goes_on_by_itself() {
    let text = "\
component App {
  consume clock
  state count = 0
  state is_late = false
  Column {
    Button(\"Add\", on click => count += 1)
    if is_late { Button(\"Late\", on click => count += 10) }
  }
  watch count {
    if count == 1 {
      await clock.sleep(1s)
      is_late = true
    }
  }
}
import std.ui.{Button}
";
    let mut stage = stage(text);
    stage.begin_try();
    let mut program = Runs { stage, looks: 0 };
    let mut attempt = Attempt::running(&mut program, None).unwrap();
    let steps = Steps::read("click \"Add\"; click \"Late\"; click \"Later\"").unwrap();
    attempt.act_all(&steps, true);
    let tried = attempt.end();
    let refused = |at: usize| tried.steps[at].refused.as_deref();
    assert_eq!([refused(0), refused(1)], [None; 2]);
    assert!(refused(2).is_some_and(|why| why.contains("There is button \"Late\"")));
    let states = |at: usize| {
        let states = tried.steps[at].states.iter();
        states.map(|state| state.name.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(states(0), ["App.count"]);
    // It came by itself after the first click.
    assert_eq!(states(1), ["App.is_late", "App.count"]);
    assert_eq!(program.looks, 5);
}

const TWO: &str = "\
component First {
  consume window
  Button(\"More\", on click => window.open(.sound))
}
app Two {
  window Main(width: 300px, height: 200px) { First() }
  window Sound(title: \"Sound\") { Text(\"loud\") }
}
import std.ui.{Button}
";

#[test]
fn a_component_alone_has_no_other_windows() {
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", TWO)]);
    let subject = Subject::find(&workspace, "First").unwrap();
    let around = Surroundings::default();
    let mut attempt = Attempt::begin(&workspace, &subject, &around).unwrap();
    let steps = Steps::read("click \"More\"; click \"More\"").unwrap();
    attempt.act_all(&steps, true);
    let text = attempt.end().text(Default::default());
    let said = "> click \"More\"\n  asked for another window, which only the whole `app` has: ";
    assert_eq!(text.matches(said).count(), 2, "{text}");
}

/// Here another window covers the first one, as on a phone.
#[test]
fn a_window_that_opens_later() {
    let tried = tried(TWO, "click \"More\"; click \"Close\"");
    let answer = tried.text(Default::default());
    assert!(answer.contains("dialog \"Sound\""), "{answer}");
    assert!(
        tried.steps.iter().all(|step| step.refused.is_none()),
        "{answer}"
    );
}

const HORN: &str = "\
component App {
  state is_loud = false
  Column(focusable: true, id: \"horn\", on key(_) => sound(), on key_up(_) => is_loud = false) {
    if is_loud { \"Toot\" } else { \"Hold a key\" }
  }
  func sound() -> bool {
    is_loud = true
    return true
  }
}
";

#[test]
fn a_key_that_is_held() {
    let answer = tried(HORN, "focus #horn; hold right; wait 1s; release right");
    let text = answer.text(Default::default());
    assert!(
        text.contains("> hold right\n  App.is_loud: false -> true\n"),
        "{text}"
    );
    assert!(
        text.contains("> release right\n  App.is_loud: true -> false\n"),
        "{text}"
    );
    assert!(answer.steps[2].states.is_empty(), "{text}");
}

/// A program that is running goes on after somebody has tried it, and nothing in it stays down.
#[test]
fn what_is_held_at_the_end_is_let_go() {
    let mut stage = stage(HORN);
    stage.begin_try();
    for (actions, held) in [
        ("focus #horn; hold right", 1),
        ("hold right; release right", 0),
    ] {
        let mut attempt = Attempt::running(&mut stage, None).unwrap();
        attempt.act_all(&Steps::read(actions).unwrap(), false);
        assert_eq!(attempt.held.len(), held);
        attempt.end();
        assert!(stage.session().tree().contains("Hold a key"));
    }
}

#[test]
fn several_windows() {
    let text = "\
component First {
  consume window
  state count = 0
  Column {
    Button(\"Add\", on click => count += 1)
    Button(\"Close\", on click => window.close())
  }
}
component Second {
  state on = false
  Switch(label: \"Loud\", value: bind on)
}
app Two {
  window Main(width: 300px, height: 200px) { First() }
  window Sound(width: 300px, height: 100px) { Second() }
}
import std.ui.{Button, Switch}
";
    let steps = "click \"Add\"; click \"Loud\"; click \"Add\"; click \"Close\"; click \"Add\"";
    let mut stage = stage(text);
    stage.begin_try();
    stage.session().open_windows();
    let mut attempt = Attempt::running(&mut stage, None).unwrap();
    attempt.act_all(&Steps::read(steps).unwrap(), true);
    let tried = attempt.end();
    let windows: Vec<_> = tried
        .steps
        .iter()
        .map(|step| step.window.as_deref())
        .collect();
    assert_eq!(windows, [None, Some("Sound"), Some("Main"), None, None]);
    assert_eq!(tried.steps[2].states[0].name, "First.count");
    // Without the first window there is no program.
    let answer = tried.text(Default::default());
    let end = "\
> click \"Close\"
  closed the window
  the program has ended
> click \"Add\"
  can't be done: the program has ended, because its window is closed
";
    assert!(answer.contains(end), "{answer}");
}

/// Hears of everything that other programs give.
const TAKES: &str = r##"func told(item: DropItem) -> string = match item {
  case text(text) => text
  case file(file) => "file ${file.name} ${file.size}"
  case picture(data) => "picture ${data.count}"
}

component App {
  state note = ""
  state got: List<string> = []
  Column(on paste(items) => got = items.map(told)) {
    TextField(label: "Note", value: bind note)
    TextField(label: "Password", value: "", input: .password, on change(_) {})
    Box(id: "files", size: 40px, on drop(items: List<DropItem>) => got = items.map(told))
    Text("Nothing", id: "other")
  }
}
import std.input.{DropItem}
import std.ui.{TextField}
"##;

#[test]
fn what_other_programs_give() {
    let folder = std::env::temp_dir().join(format!("mosaic-gives-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let place = |name: &str| format!("{:?}", folder.join(name).to_str().unwrap());
    std::fs::write(folder.join("a b.txt"), "abc").unwrap();
    std::fs::write(folder.join("shot.png"), b"\x89PNG\r\n\x1a\n123").unwrap();
    let (notes, shot) = (place("a b.txt"), place("shot.png"));
    let states = |actions: &str| {
        let answer = tried(TAKES, actions).text(Default::default());
        assert!(!answer.contains("can't be done"), "{answer}");
        let lines = answer
            .lines()
            .filter_map(|line| line.strip_prefix("  App."));
        lines.map(str::to_owned).collect::<Vec<_>>()
    };
    let pasted = states(
        "paste \"Note\" \"Hello\"; select 0,4; paste \"J\"; select \"Note\" all; paste \"b\"",
    );
    assert_eq!(
        pasted,
        [
            "note: \"\" -> \"Hello\"",
            "note: \"Hello\" -> \"Jo\"",
            "note: \"Jo\" -> \"b\""
        ]
    );
    assert_eq!(
        states(&format!("paste picture {shot}")),
        ["got: [] -> [\"picture 11\"]"]
    );
    assert_eq!(
        states(&format!("drop #files file {notes}")),
        ["got: [] -> [\"file a b.txt 3b\"]"]
    );
    assert_eq!(states("drop #files \"x\""), ["got: [] -> [\"x\"]"]);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn what_other_programs_cannot_give() {
    let text = |actions: &str| tried(TAKES, actions).text(Default::default());
    let answer = text("drop #other \"x\"");
    assert!(
        answer.contains("nothing changed: neither it nor a view around it handles `drop`"),
        "{answer}"
    );
    let answer = text("select 0,1");
    assert!(answer.contains("`select \"Name\" 0,5`"), "{answer}");
    let answer = text("select #files 0,1");
    let fields = r#"There is text_field "Note", text_field "Password""#;
    let why = format!("#files is no text field. {fields}");
    assert!(answer.contains(&why), "{answer}");
    let answer = text("drop #files file /nowhere/a.txt");
    assert!(
        answer.contains("can't be done: `/nowhere/a.txt` can't be read"),
        "{answer}"
    );
    let answer = text(&format!("paste picture {:?}", file!()));
    assert!(answer.contains("can't be"), "{answer}");
}
