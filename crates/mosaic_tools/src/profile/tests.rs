use super::*;
use crate::answer::Answer;
use crate::style::Style;

const SOURCE: &str = r#"component App {
  state chosen = 0
  state items: List<int> = [1, 2, 3, 4]
  computed total = sum(items)
  Column {
    Button(on click => chosen += 1) { "Next" }
    Button(on click => items = items.map(i => twice(i))) { "Twice" }
    Text("$total")
    Text(word(chosen))
  }
}

func sum(items: List<int>) -> int {
  var sum = 0
  for item in items { sum += item }
  return sum
}

func twice(i: int) -> int = i * 2

func word(count: int) -> string = if count < 5 { "few" } else { "many" }
import std.ui.{Button}
"#;

fn profile(actions: &str) -> Profile {
    let mut workspace = Workspace::in_memory("sums");
    workspace.set_modules(&[("sums.mos", SOURCE)]);
    let subject = Subject::find(&workspace, "App").unwrap();
    let steps = Steps::read(actions).unwrap();
    let profile = Profile::of(&workspace, &subject, &Surroundings::default(), &steps);
    profile.unwrap_or_else(|_| panic!("the program is right"))
}

fn steps_of(cost: &Cost, function: &str) -> u64 {
    let mut all = cost.code.functions.iter();
    let found = all.find(|(name, _, _)| name.ends_with(function));
    found.map_or(0, |(_, _, took)| took.steps)
}

/// Each action has its own steps, and they are the same each time.
#[test]
fn steps_are_counted() {
    let actions = "click button \"Twice\"; click button \"Next\"";
    let first = profile(actions);
    let [start, twice, next] = &first.actions[..] else {
        panic!("there is the start and two actions: {first:?}");
    };
    assert!(steps_of(start, "sum") >= 4, "{start:?}");
    assert!(steps_of(twice, "twice") >= 4, "{twice:?}");
    assert!(steps_of(twice, "sum") >= 4, "{twice:?}");
    assert_eq!(steps_of(next, "sum"), 0, "{next:?}");
    assert!(next.code.all.steps < twice.code.all.steps);
    let again = profile(actions);
    let steps = |profile: &Profile| -> Vec<u64> {
        let all = profile.actions.iter();
        all.map(|cost| cost.code.all.steps).collect()
    };
    assert_eq!(steps(&first), steps(&again));
}

/// The text of the second one is worked out again, and is what it was.
#[test]
fn what_runs_for_nothing_is_told() {
    let profile = profile("click button \"Next\"");
    let text = profile.text(Style::default());
    assert!(
        text.contains("ran again and gave the same as before"),
        "{text}"
    );
    assert!(text.contains("because of chosen"), "{text}");
    let json = profile.json().to_string();
    assert!(json.contains("\"seen\":false"), "{json}");
}

/// An action that can't be done is the last one.
#[test]
fn an_action_that_is_not_possible() {
    let profile = profile("click button \"Gone\"; click button \"Next\"");
    assert_eq!(profile.actions.len(), 2);
    assert!(profile.actions[1].update.refused.is_some());
    assert_eq!(profile.exit(), crate::answer::Exit::Problem);
}
