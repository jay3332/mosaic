//! `mosaic try`: using a program without a window.

use std::path::Path;

use crate::common::{Folder, MANIFEST};

const SHOP: &str = "\
component Entry {
  property name: string
  event remove()
  Row(gap: 8px) {
    Text(name)
    Button(\"Delete\", on click => remove())
  }
}
component App {
  state names = [\"Milk\", \"Bread\", \"Eggs\"]
  state asks = false
  state count = 0
  Column(gap: 8px, pad: 16px) {
    for name in names key name {
      Entry(name: name, on remove => names = names.filter(n => n != name))
    }
    Button(\"Save\", disabled: true, on click => count += 1)
    Button(\"Ask\", on click => asks = true)
    Text(\"Count $count\")
    Box {
      Button(\"Under\", on click => count += 1)
      Box(width: 200px, height: 60px, background: #203040)
    }
    if asks {
      Dialog(title: \"Really?\", on close => asks = false) {
        Button(\"Yes\", on click { asks = false; count += 1 })
      }
    }
  }
}
import std.ui.{Button, Dialog}
";

/// What an answer says after each action, without places, and without the heading and what follows the last action.
fn steps(answer: &str) -> Vec<Vec<String>> {
    let mut steps: Vec<Vec<String>> = Vec::new();
    for line in answer.lines().skip(1) {
        match (line.strip_prefix("> "), line.strip_prefix("  ")) {
            (Some(action), _) => steps.push(vec![action.to_owned()]),
            (_, Some(line)) if !steps.is_empty() => {
                steps.last_mut().unwrap().push(line.to_owned());
            }
            _ => {}
        }
    }
    steps
}

#[track_caller]
fn check(answer: &str, expected: &[&[&str]]) {
    let steps = steps(answer);
    for (at, expected) in expected.iter().enumerate() {
        let step = steps
            .get(at)
            .unwrap_or_else(|| panic!("no step {at} in {answer}"));
        let mut lines = step.iter();
        for expected in *expected {
            // In this order, with other lines between them.
            let is_there = lines.any(|line| line.contains(expected));
            assert!(is_there, "{expected:?} isn't in step {at} of\n{answer}");
        }
    }
    assert_eq!(steps.len(), expected.len(), "{answer}");
}

#[test]
fn says_what_changed() {
    let folder = Folder::package(SHOP);
    let actions = "click button \"Delete\" 2; click \"Ask\"; click \"Yes\"";
    let answer = folder.run(&["try", "App", actions]).ended(0);
    check(
        &answer,
        &[
            &[
                "click button \"Delete\" 2",
                "App.names[1]: - \"Bread\"",
                "Entry[\"Bread\"] sent remove",
                "- Entry with 2 views in it",
            ],
            &[
                "click \"Ask\"",
                "App.asks: false -> true",
                "+ Dialog dialog \"Really?\"",
                "focus: button \"Yes\"",
            ],
            &[
                "click \"Yes\"",
                "App.asks: true -> false",
                "App.count: 0 -> 1",
                "~ Text \"Count 0\" -> \"Count 1\"",
                "- dialog \"Really?\"",
            ],
        ],
    );
    assert!(
        answer.starts_with("App 390x844\n") && answer.ends_with("\nproblems: none\n"),
        "{answer}"
    );
    // The same every time, and from a file or standard input too.
    folder.write("steps.txt", "// Somebody changes their mind.\nclick button \"Delete\" 2\nclick \"Ask\"\n\nclick \"Yes\"\n");
    assert_eq!(
        folder.run(&["try", "App", "--from", "steps.txt"]).ended(0),
        answer
    );
    assert_eq!(
        folder.run_with(&["try", "App", "-"], actions).ended(0),
        answer
    );
}

#[test]
fn says_why_not() {
    let folder = Folder::package(SHOP);
    let refusals = [
        (
            "click button \"Delete\"",
            "3 views are button \"Delete\". Say which one: button \"Delete\" 1 beside \"Milk\", button \"Delete\" 2 beside \"Bread\", button \"Delete\" 3 beside \"Eggs\"",
        ),
        (
            "click button \"Delete\" 5",
            "there is no number 5: only 3 views are button \"Delete\"",
        ),
        (
            "click button \"Asks\"",
            "there is no button \"Asks\". There is button \"Ask\"",
        ),
        ("click \"Save\"", "button \"Save\" is disabled"),
        (
            "click \"Under\"",
            "button \"Under\" is covered by Box at src/main.mos:22:7",
        ),
        ("click #save", "nothing has the id `save`"),
        (
            "type \"Ask\" \"x\"",
            "button \"Ask\" is no text field. There is none",
        ),
        ("back", "there is no place to go back to: "),
        ("pad south", "nothing here listens to a gamepad"),
        ("set count 3", "`App` has no property `count`, and no other"),
    ];
    for (action, why) in refusals {
        let actions = format!("{action}; click \"Ask\"");
        let answer = folder.run(&["try", "App", &actions]).ended(1);
        check(&answer, &[&[action, why]]);
        assert!(answer.contains("\nnot tried: click \"Ask\"\n"), "{answer}");
        assert!(!answer.contains("problems: none"), "{answer}");
        let answer = folder.run(&["try", "App", &actions, "--go-on"]).ended(1);
        check(
            &answer,
            &[
                &[action, why],
                &["click \"Ask\"", "App.asks: false -> true"],
            ],
        );
        assert!(answer.contains("1 of 2 actions can't be done"), "{answer}");
    }
    let behind = folder
        .run(&["try", "App", "click \"Ask\"; click \"Delete\" 1"])
        .ended(1);
    assert!(
        behind.contains("is behind dialog \"Really?\", which has to be closed before"),
        "{behind}"
    );
}

#[test]
fn says_when_nothing_happens() {
    let folder = Folder::package(SHOP);
    let actions = "click \"Milk\"; context_menu \"Milk\"; press a; focus \"Ask\"; wait 1s";
    let answer = folder.run(&["try", "App", actions]).ended(0);
    check(
        &answer,
        &[
            &[
                "click \"Milk\"",
                "nothing changed: neither it nor a view around it handles a click",
            ],
            &[
                "context_menu \"Milk\"",
                "nothing changed: neither it nor a view around it handles `context_menu`",
            ],
            &[
                "press a",
                "nothing changed: nothing has the focus, and nothing listens to keys",
            ],
            &["focus \"Ask\"", "focus: button \"Ask\""],
            &["wait 1s", "nothing changed"],
        ],
    );
}

#[test]
fn presses_a_gamepad() {
    let folder = Folder::package(
        "import std.gamepad.{gamepad}

component Films {
  consume gamepad
  state chosen = \"\"
  mount { await gamepad.as_keys() }
  mount { await gamepad.listen(press => { if press.button == .north { chosen = \"nothing\" } }) }
  Column {
    for name in [\"Tides\", \"Salt\"] key name { Button(name, on click => chosen = name) }
    Text(\"${gamepad.pads.count} here, chosen: $chosen\")
  }
}
import std.ui.{Button}
",
    );
    let actions = "pad down; pad down; pad south; pad left_shoulder; pad north";
    let answer = folder.run(&["try", "Films", actions]).ended(0);
    check(
        &answer,
        &[
            &["pad down", "focus: button \"Tides\""],
            &["pad down", "focus: button \"Salt\""],
            &["pad south", "chosen: \"\" -> \"Salt\""],
            &["pad left_shoulder", "focus: button \"Tides\""],
            &["pad north", "-> \"nothing\""],
        ],
    );
    assert!(answer.contains("1 here"), "{answer}");
    let error = folder.run(&["try", "Films", "pad soth"]).ended(2);
    assert!(
        error.contains("`soth` is no button of a gamepad. Is it `south`? There are: south, east, "),
        "{error}"
    );
}

/// A game asks once for each picture how the gamepad is held.
#[test]
fn holds_a_button_of_a_gamepad() {
    let folder = Folder::package(
        "import std.gamepad.{gamepad}

component Ship {
  consume gamepad, clock
  state fuel = 0.0
  state is_firing = false
  mount {
    while true {
      await clock.frame()
      let pad = gamepad.read()
      is_firing = pad.holds(.south)
      fuel = pad.right_trigger
    }
  }
  Text(\"fuel ${fuel}, fires: $is_firing\")
}
",
    );
    let actions = "hold pad south; wait 100ms; hold pad right_trigger; wait 100ms; release pad south; wait 100ms";
    let answer = folder.run(&["try", "Ship", actions]).ended(0);
    assert_eq!(
        answer.matches("Ship.is_firing: false -> true").count(),
        1,
        "{answer}"
    );
    check(
        &answer,
        &[
            &["hold pad south"],
            &["wait 100ms", "is_firing: false -> true"],
            &["hold pad right_trigger"],
            &["wait 100ms", "Ship.fuel: "],
            &["release pad south"],
            &["wait 100ms", "is_firing: true -> false"],
        ],
    );
    let error = folder.run(&["try", "Ship", "hold pad soth"]).ended(2);
    assert!(
        error.contains("`soth` is no button of a gamepad. Is it `south`?"),
        "{error}"
    );
}

#[test]
fn wrong_actions() {
    let folder = Folder::package(SHOP);
    let error = folder.run(&["try", "App", "clik \"Ask\""]).ended(2);
    assert!(
        error.starts_with("error: `clik` isn't an action. Is it `click`? There are: click, "),
        "{error}"
    );
    folder.write("steps.txt", "click \"Ask\"\nwait long\n");
    let error = folder.run(&["try", "App", "--from", "steps.txt"]).ended(2);
    assert!(
        error.contains("in line 2: `wait` needs something to wait for"),
        "{error}"
    );
    folder.write("steps.txt", "wait 1s\n".repeat(1 << 18));
    let error = folder.run(&["try", "App", "--from", "steps.txt"]).ended(2);
    assert!(error.contains("steps.txt is too long"), "{error}");
    let error = folder
        .run(&["try", "App", "wait 1s", "--dark", "both"])
        .ended(2);
    assert!(
        error.contains("a program is tried in one window"),
        "{error}"
    );
}

#[test]
fn nothing_to_do() {
    let folder = Folder::package(SHOP);
    let answer = folder.run(&["try", "App"]).ended(0);
    let there = "\nthere is: button \"Delete\", button \"Save\" (disabled), button \"Ask\", button \"Under\"\n";
    assert!(answer.contains(there), "{answer}");
    let folder = Folder::package("component App { Text(\"Hello\") }\n");
    let answer = folder.run(&["try", "App"]).ended(0);
    assert!(answer.contains("\nthere is nothing to click, "), "{answer}");
}

#[test]
fn as_data() {
    let folder = Folder::package(SHOP);
    let answer = folder
        .run(&[
            "try",
            "App",
            "click button \"Delete\" 1; click \"Save\"",
            "--json",
        ])
        .json(1);
    let text = |path: &str| {
        answer
            .at(path)
            .unwrap_or_else(|| panic!("{path} in {answer}"))
            .to_string()
    };
    assert_eq!(text("ok"), "false");
    assert_eq!(text("steps.0.ok"), "true");
    assert_eq!(text("steps.0.states.0.name"), "\"App.names[0]\"");
    assert_eq!(text("steps.0.states.0.gone"), "[\"\\\"Milk\\\"\"]");
    assert_eq!(text("steps.0.sent.0.event"), "\"remove\"");
    assert_eq!(text("steps.1.error"), "\"button \\\"Save\\\" is disabled\"");
}

#[test]
fn pictures() {
    let folder = Folder::package(SHOP);
    let actions = "click \"Ask\"; click \"Yes\"";
    let answer = folder
        .run(&["try", "App", actions, "--render", "end"])
        .ended(0);
    assert!(answer.contains(".mosaic/App-tried.png  "), "{answer}");
    let answer = folder
        .run(&["try", "App", actions, "--render", "each", "-o", "all.png"])
        .ended(0);
    assert!(answer.contains("\nall.png  "), "{answer}");
    let answer = folder
        .run(&["try", "App", actions, "--render", "each", "-o", "each/"])
        .ended(0);
    for name in ["0-at-the-start.png", "1-click-Ask.png", "2-click-Yes.png"] {
        assert!(
            folder.path().join("each").join(name).exists(),
            "{name}: {answer}"
        );
    }
}

/// What a person would do in an example, and what the answer has to say about each step, in this order.
type Story = (
    &'static str,
    &'static str,
    &'static [&'static [&'static str]],
);

const STORIES: &[Story] = &[
    (
        "counter.mos",
        "click button \"More\"; click button \"Less\"",
        &[
            &[
                "count: 0 -> 1",
                "sent change(1)",
                "~ Text \"0\" -> \"1\"",
                "button \"Less\", no longer disabled",
            ],
            &["count: 1 -> 0", "button \"Less\", now disabled"],
        ],
    ),
    (
        "todo.mos",
        "type \"New item\" \"Buy milk\"; press enter; click checkbox \"Buy milk\"; click button \"Clear done\"",
        &[
            &[
                "App.draft: \"\" -> \"Buy milk\"",
                "button \"Add\", no longer disabled",
            ],
            &[
                "todos.items: [] -> [Todo(",
                "stored \"todos\" = ",
                "Text \"All done\" -> \"1 left\"",
                "checkbox \"Buy milk\"",
                "- EmptyState",
            ],
            &[
                "todos.items[0].done: false -> true",
                "sent toggle",
                "checkbox \"Buy milk\", unchecked -> checked",
            ],
            &[
                "todos.items[0]: - Todo(",
                "+ EmptyState",
                "Text \"Cleared 1 done\"",
                "- list",
            ],
        ],
    ),
    (
        "settings.mos",
        "type \"Name\" \"Ana\"; click switch \"Notify me\"; click button \"Save\"",
        &[
            &[
                "App.draft.name: \"\" -> \"Ana\"",
                "+ Button button \"Undo changes\"",
                "button \"Save\", no longer disabled",
            ],
            &[
                "App.draft.notify: true -> false",
                "switch \"Weekly summary\", now disabled",
            ],
            &[
                "App.checked: false -> true",
                "text_field \"Email\", hint \"Only used to sign in\" -> \"Enter your email address\"",
            ],
        ],
    ),
    (
        "settings.mos",
        "click button \"Delete account\"; click button \"Save\"",
        &[
            &[
                "App.leaving: false -> true",
                "+ Dialog dialog \"Delete your account?\"",
                "focus: button \"Cancel\"",
            ],
            &["can't be done: button \"Save\" is behind dialog \"Delete your account?\""],
        ],
    ),
    (
        "sketch.mos",
        "drag image 80,40; shortcut z; shortcut y",
        &[
            &[
                "App.drawing.value: [] -> [Line(",
                "and 9 before it",
                "\"Drawing with 0 lines\" -> \"Drawing with 1 lines\"",
                "- Text \"Draw something\"",
            ],
            &[
                "App.drawing.value",
                "App.drawing.future: [] -> [[Line(",
                "button \"Redo\", no longer disabled",
            ],
            &["App.drawing.value", "button \"Redo\", now disabled"],
        ],
    ),
    (
        "pomodoro.mos",
        "click button \"Start\"; wait 65s; click button \"Skip\"",
        &[
            &[
                "App.running: false -> true",
                "button \"Start\" -> \"Pause\"",
                "goes on by itself after 1s",
            ],
            &["\"Focus: 25:00 left\" -> \"Focus: 23:55 left\""],
            &["App.phase: .focus -> .rest", "\"Break: 5:00 left\""],
        ],
    ),
    (
        "chat.mos",
        "type \"Message\" \"Hello\"; press enter; wait 5s",
        &[
            &["button \"Send\", no longer disabled"],
            &[
                "App.answering: false -> true",
                "+ Message(",
                "+ Bubble \"Hello\"",
                "goes on by itself after 40ms",
            ],
            &[
                "App.messages[2].text: \"\" -> \"You said: Hello.",
                "App.answering: true -> false",
            ],
        ],
    ),
    (
        "mail",
        "click link \"Sent\"; back; click button \"Write\"; press escape",
        &[
            &[
                "went to /folder/sent",
                "link \"Sent\", now selected",
                "heading \"Sent\"",
            ],
            &[
                "went to /",
                "link \"Inbox 2\", now selected",
                "Text \"Mina Okafor\"",
            ],
            &[
                "Shell.writing: false -> true",
                "dialog \"New message\"",
                "focus: text_field \"To\"",
            ],
            &[
                "Shell.writing: true -> false",
                "Compose sent close",
                "- dialog \"New message\"",
                "focus: button \"Write\"",
            ],
        ],
    ),
    (
        "apps/board",
        "click button \"New card in Ideas\"; type \"Fix the roof\"; press enter",
        &[
            &[
                "Columns.adding: none -> .ideas",
                "text_field \"Title of the new card\"",
            ],
            &[
                "value \"\" -> \"Fix the roof\"",
                "button \"Add\", no longer disabled",
            ],
            &[
                "board.tasks[8]: + Task(",
                "sent added(\"Fix the roof\")",
                "stored \"tasks\"",
                "group \"Ideas, 3 cards\" -> \"Ideas, 4 cards\"",
            ],
        ],
    ),
    (
        "apps/sheet",
        "click #B2; type \"=A1\"; press enter; shortcut z",
        &[
            &["cell #B2 \"B2, €4.20\", now selected"],
            &[
                "Main.typing: none -> \"=A1\"",
                "text_field \"Contents of B2\", value \"4.20\" -> \"=A1\"",
            ],
            &[
                "sheet.history.value[Place(column: 1, row: 1)].text: \"4.20\" -> \"=A1\"",
                "button \"Undo\", no longer disabled",
            ],
            &[
                "sheet.history.value[Place(column: 1, row: 1)].text: \"=A1\" -> \"4.20\"",
                "button \"Undo\", now disabled",
            ],
        ],
    ),
    (
        "apps/player",
        "click button \"Low Tide by Marit Solheim\"; back",
        &[
            &[
                "sent open",
                "went to /album/low-tide",
                "heading \"Low Tide\"",
                "button \"Play Harbor at Five\"",
            ],
            &["went to /", "- AlbumPage"],
        ],
    ),
    (
        "apps/notes",
        "click button \"New note\"; click button \"New note\" 1",
        &[
            &["2 views are button \"New note\". Say which one: "],
            &["+ "],
        ],
    ),
];

#[test]
fn what_people_do_in_examples() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let folder = Folder::new(&[("mosaic.toml", MANIFEST)]);
    for (name, actions, expected) in STORIES {
        let path = examples.join(name);
        let ran = folder.run(&["try", &path.to_string_lossy(), actions, "--go-on"]);
        assert_eq!(ran.err, "", "{name}");
        check(&ran.out, expected);
    }
}
