//! Waiting for a text, for its end, and for nothing to go on.

use super::tried;
use crate::Answer;

/// A program that saves, with a request that nobody answers, a clock and a hint.
const PROGRAM: &str = "\
component App {
  consume clock
  consume http
  state text = \"\"
  state left = 0
  state rows: int? = none

  async func save() {
    text = \"Saving\"
    await clock.sleep(340ms)
    text = \"Saved at 12:40\"
  }
  async func count_down() {
    while left > 0 {
      await clock.sleep(1s)
      left -= 1
    }
  }
  async func load() {
    if let .ok(answer) = await http.get(\"https://example.com/rows\") { rows = answer.status }
  }

  Column {
    Button(\"Save\", on click => save())
    Button(\"Count\", on click { left = 3; count_down() })
    Button(\"Load\", on click => load())
    Text(text)
    Text(\"$left seconds\")
    if let number = rows { Text(\"$number rows\") }
  }
}\nimport std.ui.{Button}
";

/// The lines about each action.
fn lines(text: &str, actions: &str) -> Vec<Vec<String>> {
    let answer = tried(text, actions).text(Default::default());
    let mut steps: Vec<Vec<String>> = Vec::new();
    for line in answer.lines() {
        match line.strip_prefix("  ") {
            None if line.starts_with("> ") => steps.push(Vec::new()),
            Some(line) if !steps.is_empty() => steps.last_mut().unwrap().push(line.to_owned()),
            _ => {}
        }
    }
    steps
}

/// The first line about the last action.
fn last(text: &str, actions: &str) -> String {
    let steps = lines(text, actions);
    steps.last().unwrap().first().cloned().unwrap_or_default()
}

#[test]
fn a_text_comes_and_goes() {
    let came = last(PROGRAM, "click \"Save\"; wait text \"Saved\"");
    assert_eq!(came, "\"Saved\" came after 340ms: Text \"Saved at 12:40\"");
    let there = last(PROGRAM, "click \"Save\"; wait text \"Saving\"");
    assert_eq!(there, "\"Saving\" is there already");
    let gone = last(PROGRAM, "click \"Save\"; wait gone \"Saving\"");
    assert_eq!(gone, "\"Saving\" is gone after 340ms");
    let never = last(PROGRAM, "wait gone \"Loading\"");
    assert_eq!(never, "nothing said \"Loading\" when this began");
    // What several views say together counts too.
    let together = last(PROGRAM, "click \"Save\"; wait text \"0 seconds\"");
    assert_eq!(together, "\"0 seconds\" is there already");
}

#[test]
fn a_text_that_does_not_come() {
    // Nothing goes on, so nobody waits for ten seconds.
    let never = tried(PROGRAM, "wait text \"Save it\"; click \"Save\"");
    assert_eq!(
        never.steps[0].refused.as_deref(),
        Some(
            "nothing says \"Save it\", and nothing goes on that could change it. There is button \"Save\""
        )
    );
    // It comes later than somebody wants to wait for it.
    let late = last(PROGRAM, "click \"Save\"; wait text \"Saved\" 200ms");
    assert_eq!(
        late,
        "can't be done: nothing says \"Saved\" after 200ms. There is button \"Save\". What goes on is a timer of 340ms with 140ms \
         left at a.mos:10:11"
    );
    let stays = last(PROGRAM, "wait gone \"Save\"");
    assert_eq!(
        stays,
        "can't be done: button \"Save\" still says \"Save\", and nothing goes on that could change it"
    );
    // Nobody answers on a stage, and whoever waits has to know that.
    let asked = last(PROGRAM, "click \"Load\"; wait text \"rows\"");
    assert_eq!(
        asked,
        "can't be done: nothing says \"rows\", and nothing goes on that could change it. Nobody answers on a stage \
         `GET https://example.com/rows` at a.mos:20:32"
    );
}

#[test]
fn nothing_goes_on() {
    assert_eq!(last(PROGRAM, "wait idle"), "idle already");
    assert_eq!(last(PROGRAM, "click \"Count\"; wait idle"), "idle after 3s");
    // Code that can end is waited for, and somebody who can't wait so long hears of it.
    assert_eq!(
        last(PROGRAM, "click \"Count\"; wait idle 2500ms"),
        "can't be done: the program isn't idle after 2.5s. What goes on is a timer every 1s at a.mos:15:13"
    );
    // On a stage nothing else can happen, so a request that nobody answers is no reason to wait.
    let steps = lines(PROGRAM, "click \"Load\"; wait idle");
    assert_eq!(
        steps[1][..2],
        [
            "idle already",
            "has no answer on a stage: `GET https://example.com/rows` at a.mos:20:32"
        ]
    );
}

/// Some programs never rest. Nobody waits for that, but it is said.
#[test]
fn a_program_that_never_rests() {
    let text = "\
component App {
  consume clock
  state seconds = 0
  mount {
    while true {
      await clock.sleep(1s)
      seconds += 1
    }
  }
  Column {
    Spinner(label: \"Loading\")
    Text(\"$seconds seconds\")
  }
}\nimport std.ui.{Spinner}
";
    let steps = lines(text, "wait 300ms; wait idle; wait text \"4 seconds\"");
    assert_eq!(steps[1][0], "idle already");
    assert_eq!(steps[1][1], "never ends: a timer every 1s at a.mos:6:13");
    // Nothing moves on a stage, so the spinner isn't named.
    assert_eq!(steps[1].len(), 2, "{:?}", steps[1]);
    assert_eq!(steps[2][0], "\"4 seconds\" came after 3.7s");
    // What comes later than somebody waits isn't waited for either.
    let text = text
        .replace("while true", "for _ in 0..<3")
        .replace("1s", "30s");
    let steps = lines(&text, "wait idle");
    assert_eq!(
        steps[0][..2],
        [
            "idle already",
            "comes later: a timer of 30s with 30s left at a.mos:6:13"
        ]
    );
}
