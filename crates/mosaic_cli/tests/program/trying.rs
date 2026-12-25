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
        let step = steps.get(at).unwrap_or_else(|| panic!("no step {at} in {answer}"));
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
            &["click \"Ask\"", "App.asks: false -> true", "+ Dialog dialog \"Really?\"", "focus: button \"Yes\""],
            &["click \"Yes\"", "App.asks: true -> false", "App.count: 0 -> 1", "~ Text \"Count 0\" -> \"Count 1\"", "- dialog \"Really?\""],
        ],
    );
    assert!(answer.starts_with("App 390x844\n") && answer.ends_with("\nproblems: none\n"), "{answer}");
    // The same every time, and from a file or standard input too.
    folder.write("steps.txt", "// Somebody changes their mind.\nclick button \"Delete\" 2\nclick \"Ask\"\n\nclick \"Yes\"\n");
    assert_eq!(folder.run(&["try", "App", "--from", "steps.txt"]).ended(0), answer);
    assert_eq!(folder.run_with(&["try", "App", "-"], actions).ended(0), answer);
}

#[test]
fn says_why_not() {
    let folder = Folder::package(SHOP);
    let refusals = [
        ("click button \"Delete\"", "3 views are button \"Delete\". Say which one: button \"Delete\" 1 beside \"Milk\", button \"Delete\" 2 beside \"Bread\", button \"Delete\" 3 beside \"Eggs\""),
        ("click button \"Delete\" 5", "there is no number 5: only 3 views are button \"Delete\""),
        ("click button \"Asks\"", "there is no button \"Asks\". There is button \"Ask\""),
        ("click \"Save\"", "button \"Save\" is disabled"),
        ("click \"Under\"", "button \"Under\" is covered by Box at src/main.mos:24:7"),
        ("click #save", "nothing has the id `save`"),
        ("type \"Ask\" \"x\"", "button"),
        ("back", "there is no place to go back to: "),
        ("set count 3", "`App` has no property `count`, and no other"),
    ];
    for (action, why) in refusals {
        let actions = format!("{action}; click \"Ask\"");
        let answer = folder.run(&["try", "App", &actions]).ended(1);
        check(&answer, &[&[action, why]]);
        assert!(answer.contains("\nnot tried: click \"Ask\"\n"), "{answer}");
        assert!(!answer.contains("problems: none"), "{answer}");
        let answer = folder.run(&["try", "App", &actions, "--go-on"]).ended(1);
        check(&answer, &[&[action, why], &["click \"Ask\"", "App.asks: false -> true"]]);
        assert!(answer.contains("1 of 2 actions can't be done"), "{answer}");
    }
    let behind = folder.run(&["try", "App", "click \"Ask\"; click \"Delete\" 1"]).ended(1);
    assert!(behind.contains("is behind dialog \"Really?\", which has to be closed before"), "{behind}");
}

#[test]
fn says_when_nothing_happens() {
    let folder = Folder::package(SHOP);
    let actions = "click \"Milk\"; press a; focus \"Ask\"; wait 1s";
    let answer = folder.run(&["try", "App", actions]).ended(0);
    check(
        &answer,
        &[
            &["click \"Milk\"", "nothing changed: neither it nor a view around it handles a click"],
            &["press a", "nothing changed: nothing has the focus, and nothing listens to keys"],
            &["focus \"Ask\"", "focus: button \"Ask\""],
            &["wait 1000ms", "nothing changed"],
        ],
    );
}

#[test]
fn wrong_actions() {
    let folder = Folder::package(SHOP);
    let error = folder.run(&["try", "App", "clik \"Ask\""]).ended(2);
    assert!(error.starts_with("error: `clik` isn't an action. Is it `click`? There are: click, "), "{error}");
    folder.write("steps.txt", "click \"Ask\"\nwait long\n");
    let error = folder.run(&["try", "App", "--from", "steps.txt"]).ended(2);
    assert!(error.contains("in line 2: `wait` needs a time"), "{error}");
    let error = folder.run(&["try", "App", "wait 1s", "--dark", "both"]).ended(2);
    assert!(error.contains("a program is tried in one window"), "{error}");
}

#[test]
fn as_data() {
    let folder = Folder::package(SHOP);
    let answer = folder.run(&["try", "App", "click button \"Delete\" 1; click \"Save\"", "--json"]).json(1);
    let text = |path: &str| answer.at(path).unwrap_or_else(|| panic!("{path} in {answer}")).to_string();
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
    let answer = folder.run(&["try", "App", actions, "--render", "end"]).ended(0);
    assert!(answer.contains(".mosaic/App-tried.png  "), "{answer}");
    let answer = folder.run(&["try", "App", actions, "--render", "each", "-o", "all.png"]).ended(0);
    assert!(answer.contains("\nall.png  "), "{answer}");
    let answer = folder.run(&["try", "App", actions, "--render", "each", "-o", "each/"]).ended(0);
    for name in ["0-at-the-start.png", "1-click-Ask.png", "2-click-Yes.png"] {
        assert!(folder.path().join("each").join(name).exists(), "{name}: {answer}");
    }
}
