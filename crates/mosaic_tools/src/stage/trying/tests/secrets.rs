//! What is typed into a field for a password is in no answer, wherever the program takes it.

use mosaic_live::{Program, Question};

use super::{ALL, far, stage, tried};
use crate::profile::Profile;
use crate::stage::{Attempt, Play, Stage, Steps, Subject, Surroundings};
use crate::why::{self, Updates, Why};
use crate::{Answer, Workspace};

const WORD: &str = "hunter2";

/// A program that gives a password to everybody it knows.
const PROGRAM: &str = include_str!("login.mos");

/// Everything that a program says about itself, as others read it.
fn everything(program: &mut impl Program) -> String {
    let question = Question {
        look: Some(ALL),
        state: Some(String::new()),
        notes: true,
        since: Some(0),
        ..Question::default()
    };
    program.ask(&question).unwrap().text().0
}

/// None of the password is there: neither all of it nor what was typed on the way.
fn is_clean(what: &str, text: &str) {
    for part in [WORD, "hunt", "\"hun\"", "\"h\"", "unter2", "2retnuh"] {
        assert!(!text.contains(part), "{what} has {part}: {text}");
    }
}

/// What `mosaic try` says, and all that can be asked after it.
fn after(actions: &str) -> (String, String) {
    let steps = Steps::read(actions).unwrap();
    let answer = tried(PROGRAM, actions);
    let text = answer.text(Default::default());
    is_clean("the answer", &text);
    is_clean("JSON", &answer.json().to_string());
    let mut far = far(PROGRAM);
    far.act_all(&steps, true);
    let mut stage = stage(PROGRAM);
    stage.session().trace();
    for told in &steps.all {
        let _ = stage.session().act(&told.action);
    }
    let all = everything(&mut stage);
    is_clean("the program", &all);
    is_clean("its tree", &format!("{:?}", stage.tree()));
    (text, all)
}

#[test]
fn a_password_that_is_typed_at_once() {
    let (text, all) = after("type \"Password\" \"hunter2\"");
    assert!(text.contains("> type \"Password\" •••\n"), "{text}");
    assert!(text.contains("form.word: \"\" -> •••"), "{text}");
    // Nor how long it is.
    assert!(!text.contains("before it"), "{text}");
    // What isn't secret is told as always.
    let (other, _) = after("type \"Name\" \"Ada\"");
    assert!(other.contains("> type \"Name\" \"Ada\"\n"), "{other}");
    assert!(all.contains("\"secret\""), "{all}");
}

#[test]
fn a_password_that_is_pasted() {
    let (text, _) = after("paste \"Password\" \"hunter2\"; focus \"Name\"; paste \"hunter2\"");
    assert!(text.contains("> paste \"Password\" •••\n"), "{text}");
    assert!(text.contains("> paste •••\n"), "{text}");
    let (text, _) = after("focus \"Password\"; paste \"hunter2\"; select 0,4");
    assert!(text.contains("> paste •••\n"), "{text}");
    let (text, _) = after("paste \"Name\" \"Ada\"");
    assert!(text.contains("> paste \"Name\" \"Ada\"\n"), "{text}");
}

#[test]
fn a_password_that_is_typed_key_by_key() {
    let keys: Vec<String> = WORD.chars().map(|key| format!("press {key}")).collect();
    let (text, _) = after(&format!("focus \"Password\"; {}", keys.join("; ")));
    assert_eq!(text.matches("> press •••\n").count(), WORD.len(), "{text}");
    // Keys that type nothing are told.
    let (text, _) = after("type \"Password\" \"hunter2\"; press left; press backspace");
    assert!(
        text.contains("> press left\n") && text.contains("> press backspace\n"),
        "{text}"
    );
    let (text, _) = after("focus \"Password\"; hold h; release h; hold left; release left");
    assert!(
        text.contains("> hold •••\n") && text.contains("> release •••\n"),
        "{text}"
    );
    assert!(text.contains("> hold left\n"), "{text}");
}

#[test]
fn a_password_that_somebody_looks_at() {
    let (text, _) = after(
        "type \"Password\" \"hunter2\"; click button \"Show the password\"; press end; press 3",
    );
    assert!(text.contains("> press •••\n"), "{text}");
}

/// The program keeps it, prints it, asks for it, shows it, and empties the field.
#[test]
fn a_password_that_goes_everywhere() {
    let (text, all) = after("type \"Password\" \"hunter2\"; click button \"Log in\"");
    assert!(text.contains("\"Welcome, •••!\""), "{text}");
    assert!(all.contains("logs in with •••"), "{all}");
    assert!(all.contains("https://example.com/login?word=•••"), "{all}");
    let (text, _) = after("type \"Password\" \"hunter2\"; press enter; click button \"Tell\"");
    assert!(text.contains("•••"), "{text}");
    let (text, _) = after("type \"Password\" \"hunter2\"; click button \"Break\"");
    assert!(text.contains("no user has •••"), "{text}");
}

/// Somebody selects it, and types it once more where everybody can see it.
#[test]
fn a_password_that_is_selected() {
    let (text, _) = after(
        "type \"Password\" \"hunter2\"; click button \"Show the password\"; focus \"Password\"; shortcut a; \
         press shift+left; type \"Copy\" \"hunter2\"",
    );
    assert!(text.contains("> type \"Copy\" •••\n"), "{text}");
    assert!(text.contains("App.copy: \"\" -> •••"), "{text}");
}

/// The program with what is selected in two fields: `chosen` in that for the password, which gets it through a component, and `marked`.
fn with_selections() -> String {
    let mut text = PROGRAM.to_owned();
    for (old, new) in [
        (
            "  event done(word: string)\n",
            "  event done(word: string)\n  property selection: TextRange? = none\n  \
             event selection_change?(selection: TextRange)\n",
        ),
        (
            "input: .password, on change,",
            "input: .password, selection: selection, on selection_change, on change,",
        ),
        (
            "  state copy = \"\"\n",
            "  state copy = \"\"\n  state chosen: TextRange? = TextRange()\n  \
             state marked: TextRange? = TextRange()\n",
        ),
        (
            "value: bind form.name)",
            "value: bind form.name, selection: bind marked)",
        ),
        (
            "Secret(value: bind form.word,",
            "Secret(value: bind form.word, selection: bind chosen,",
        ),
    ] {
        assert_eq!(text.matches(old).count(), 1, "{old}");
        text = text.replace(old, new);
    }
    text + "\nimport std.input.{TextRange}\n"
}

/// What is selected says how long it is, so nobody hears that either: in the state, in events and in the properties of the field.
#[test]
fn a_selection_in_a_password() {
    let program = with_selections();
    let tells_nothing = |what: &str, text: &str| {
        is_clean(what, text);
        for part in ["TextRange(", ".start:", ".end:"] {
            assert!(!text.contains(part), "{what} has {part}: {text}");
        }
    };
    let actions = "type \"Password\" \"hunter2\"; press shift+left";
    let steps = Steps::read(actions).unwrap();
    let answer = tried(&program, actions);
    let text = answer.text(Default::default());
    // That it has changed is told, also when the keyboard only selects.
    let changed = "App.chosen: ••• -> •••\n";
    assert_eq!(text.matches(changed).count(), 2, "{text}");
    // One line, and not one for each key.
    let sent = "Secret sent selection_change(•••)\n";
    let first = text.split("> press").next().unwrap();
    assert_eq!(first.matches(sent).count(), 1, "{text}");
    assert_eq!(
        first.matches("Secret sent change(•••)\n").count(),
        1,
        "{text}"
    );
    tells_nothing("the answer", &text);
    tells_nothing("JSON", &answer.json().to_string());

    let mut stage = stage(&program);
    stage.session().trace();
    for told in &steps.all {
        stage.session().act(&told.action).unwrap();
    }
    let all = everything(&mut stage);
    assert!(all.contains("•••"), "{all}");
    // In the other field, nothing is selected.
    let other = "TextRange(start: 0, end: 0, caret_first: false)";
    assert!(all.contains(other), "{all}");
    tells_nothing("the program", &all.replace(other, ""));

    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", &program)]);
    let subject = Subject::find(&workspace, "App").unwrap();
    let updates = Updates::of(&workspace, &subject, &Surroundings::default(), &steps).unwrap();
    let text = updates.text(Default::default());
    tells_nothing("why --updates", &text);
    assert!(text.contains("App.chosen"), "{text}");
    // Code runs once for each key.
    assert!(!text.contains("7 views"), "{text}");
    assert_eq!(text.matches("App.on_change").count(), 1, "{text}");
    let profile = Profile::of(&workspace, &subject, &Surroundings::default(), &steps).unwrap();
    tells_nothing("profile", &profile.text(Default::default()));
    let around = Surroundings {
        after: actions.to_owned(),
        ..Surroundings::default()
    };
    let view = Some("text_field \"Password\"");
    let question = why::Question::find(&workspace, "App", view, Some("selection")).unwrap();
    let why = Why::of(&workspace, &question, &around).unwrap();
    let text = why.text(Default::default());
    assert!(text.contains("•••"), "{text}");
    assert!(!text.contains("TextRange("), "{text}");

    // In any other field it is told.
    let text = tried(&program, "type \"Name\" \"Ada\"").text(Default::default());
    assert!(text.contains("App.marked.end: 0 -> 3"), "{text}");
}

/// Why something stops can have a password in it, also where that is all that is said.
#[test]
fn a_stop_that_tells_a_password() {
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", PROGRAM)]);
    let subject = Subject::find(&workspace, "App").unwrap();
    let around = Surroundings::default();
    let steps = Steps::read("type \"Password\" \"hunter2\"; click button \"Break\"").unwrap();
    let updates = Updates::of(&workspace, &subject, &around, &steps).unwrap();
    let text = updates.text(Default::default());
    assert!(text.contains("no user has •••"), "{text}");
    is_clean("why --updates", &text);
    is_clean("why --updates", &updates.json().to_string());
    let profile = Profile::of(&workspace, &subject, &around, &steps).unwrap();
    is_clean("profile", &profile.text(Default::default()));
    is_clean("profile", &profile.json().to_string());
    // The hint says what is on the screen.
    let around = Surroundings {
        after: "type \"Password\" \"hunter2\"; click button \"Tell\"; click \"Nowhere\"".to_owned(),
        ..Surroundings::default()
    };
    let play = Play::new(&workspace, &subject, &around).unwrap();
    let failure = Stage::of(play).err().expect("nothing is there to click");
    is_clean("render", &format!("{failure:?}"));
}

/// Nobody finds out what it is by asking whether something is it.
#[test]
fn waiting_says_nothing_about_a_password() {
    for guess in ["hunter2", "hunter3", "•••••••", "••••••", "hunt"] {
        let actions = format!(
            "type \"Password\" \"hunter2\"; click button \"Tell\"; wait text \"{guess}\" 100ms"
        );
        let answer = tried(PROGRAM, &actions);
        let refused = answer.steps[2].refused.as_deref().unwrap_or_default();
        assert!(refused.starts_with("nothing says"), "{guess}: {refused}");
    }
}

#[test]
fn a_state_that_gets_a_password() {
    let (text, _) =
        after("set App.form {\"name\": \"\", \"word\": \"hunter2\"}; click button \"Tell\"");
    assert!(text.contains("> set App.form •••\n"), "{text}");
    let (text, _) = after("set App.said \"hello\"");
    assert!(text.contains("> set App.said \"hello\"\n"), "{text}");
}

#[test]
fn an_action_that_nobody_gets_to() {
    let steps =
        Steps::read("click \"Nowhere\"; type \"Password\" \"hunter2\"; type \"Later\" \"hunter2\"");
    let mut attempt = Attempt::on(stage(PROGRAM));
    attempt.act_all(&steps.unwrap(), false);
    let answer = attempt.end();
    assert_eq!(answer.left, ["type \"Password\" •••", "type \"Later\" •••"]);
    is_clean("the answer", &answer.text(Default::default()));
}

/// `mosaic why --updates`, and commands that do something before anybody looks.
#[test]
fn other_commands_with_actions() {
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", PROGRAM)]);
    let subject = Subject::find(&workspace, "App").unwrap();
    let actions = "type \"Password\" \"hunter2\"; click button \"Log in\"";
    let steps = Steps::read(actions).unwrap();
    let updates = Updates::of(&workspace, &subject, &Surroundings::default(), &steps).unwrap();
    is_clean("why", &updates.text(Default::default()));
    is_clean("why", &updates.json().to_string());
    let profile = Profile::of(&workspace, &subject, &Surroundings::default(), &steps).unwrap();
    is_clean("profile", &profile.text(Default::default()));
    is_clean("profile", &profile.json().to_string());
    let around = Surroundings {
        after: actions.to_owned(),
        ..Surroundings::default()
    };
    let mut stage = Stage::of(Play::new(&workspace, &subject, &around).unwrap()).unwrap();
    is_clean("render", &stage.play().around.describe());
    is_clean("render", &everything(&mut stage));
}

/// `mosaic why` with `--after`: values of properties and states, and what was done before.
#[test]
fn why_a_view_is_as_it_is() {
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", PROGRAM)]);
    let around = Surroundings {
        after: "type \"Password\" \"hunter2\"; click button \"Tell\"".to_owned(),
        ..Surroundings::default()
    };
    let mut values = 0;
    for view in [
        "#input",
        "text_field \"Password\"",
        "\"It is •••\"",
        "a.mos:36:5",
        "a.mos:41:5",
    ] {
        for property in [None, Some("value"), Some("text"), Some("width")] {
            let place = view.starts_with("a.mos").then_some(view);
            let view = place.is_none().then_some(view);
            let question = why::Question::find(&workspace, place.unwrap_or("App"), view, property);
            let Ok(question) = question else { continue };
            let Ok(why) = Why::of(&workspace, &question, &around) else {
                continue;
            };
            let text = why.text(Default::default());
            is_clean("why", &text);
            is_clean("why", &why.json().to_string());
            assert!(text.contains("type \"Password\" •••; click"), "{text}");
            values += usize::from(text.matches("•••").count() > 1);
        }
    }
    assert!(values > 0, "none of them has shown it");
}

/// Another version of the program goes on, and a password from before is still one.
#[test]
fn a_password_outlives_an_edit() {
    let mut stage = stage(PROGRAM);
    let steps = Steps::read("type \"Password\" \"hunter2\"; click button \"Log in\"").unwrap();
    for told in &steps.all {
        stage.session().act(&told.action).unwrap();
    }
    let mut workspace = Workspace::in_memory("app");
    let text = PROGRAM
        .replace("\"Tell\"", "\"Say\"")
        .replace("input: .password, ", "");
    workspace.set_modules(&[("a.mos", &text)]);
    stage.reload(&workspace).unwrap();
    let all = everything(&mut stage);
    assert!(all.contains("Welcome, •••!"), "{all}");
    is_clean("the program", &all);
}

/// A token that the system keeps is hidden like a password: nobody has typed it.
#[test]
fn a_text_of_the_service_secrets() {
    let program = include_str!("keeps.mos");
    let is_clean = |what: &str, text: &str| assert!(!text.contains("4f9a81"), "{what}: {text}");
    let actions = "click button \"Keep\"; click button \"Ask\"; click button \"Tell\"";
    let steps = Steps::read(actions).unwrap();
    let answer = tried(program, actions);
    let text = answer.text(Default::default());
    is_clean("the answer", &text);
    is_clean("JSON", &answer.json().to_string());
    assert!(text.contains("App.token: \"\" -> •••"), "{text}");
    assert!(text.contains("\"Bearer •••\""), "{text}");

    let mut stage = stage(program);
    stage.session().trace();
    for told in &steps.all {
        stage.session().act(&told.action).unwrap();
    }
    let all = everything(&mut stage);
    is_clean("the program", &all);
    assert!(all.contains("goes on with •••"), "{all}");
    let kept = r#""kind":"kept","what":"the secret \"token\"""#;
    assert!(all.contains(kept), "{all}");
    assert!(all.contains("https://example.com/me?token=•••"), "{all}");
    is_clean("its tree", &format!("{:?}", stage.tree()));

    let steps =
        Steps::read("click button \"Keep\"; click button \"Ask\"; click button \"Break\"").unwrap();
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", program)]);
    let subject = Subject::find(&workspace, "App").unwrap();
    let updates = Updates::of(&workspace, &subject, &Surroundings::default(), &steps).unwrap();
    let text = updates.text(Default::default());
    assert!(text.contains("no user has •••"), "{text}");
    is_clean("why --updates", &text);
}

const ASKS: &str = r#"import std.http.{Request}

component App {
  consume http
  state asks = Request(
    "https://ana:pw-1234@example.com/rows?page=2",
    headers: ["Authorization": "Bearer tok-5678", "Accept": "text/csv"],
  )
  Column {
    Button("Change", on click => asks.headers["Authorization"] = "Bearer tok-9999")
    Button("Add", on click => asks.headers["cookie"] = "a=tok-1111")
    Button("Send", on click => send())
  }
  async func send() { let _ = await http.send(asks) }
}
import std.ui.{Button}
"#;

/// Nobody has typed these, but they are as good as a password.
#[test]
fn what_a_request_says_about_somebody() {
    let actions = "click \"Change\"; click \"Add\"; click \"Send\"; wait idle 1s";
    let answer = tried(ASKS, actions);
    let mut stage = stage(ASKS);
    stage.session().trace();
    for told in &Steps::read(actions).unwrap().all {
        let _ = stage.session().act(&told.action);
    }
    let all = everything(&mut stage);
    let text = answer.text(Default::default());
    for told in [&text, &answer.json().to_string(), &all] {
        for part in ["tok-", "pw-1234"] {
            assert!(!told.contains(part), "{part} is in {told}");
        }
    }
    assert!(
        all.contains("Authorization") && all.contains("text/csv"),
        "{all}"
    );
    for part in [
        "asks.headers[\"Authorization\"]: ••• -> •••",
        "GET https://ana:•••@example.com/rows?page=2",
    ] {
        assert!(text.contains(part), "no {part} in {text}");
    }
}
