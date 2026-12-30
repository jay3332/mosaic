//! `mosaic log`: what has happened, by a person and by a tool.

use mosaic_live::Logged;
use mosaic_tools::stage::Lines;

use super::*;

const PROGRAM: &str = "export component App {
  consume clock
  state text = \"\"
  state left = 0
  state name = \"\"

  async func save() {
    text = \"Saving\"
    await clock.sleep(340ms)
    text = \"Saved\"
    print(\"saved $name\")
  }
  async func count_down() {
    while left > 0 {
      await clock.sleep(1s)
      left -= 1
    }
  }

  Column(gap: 8px, pad: 8px) {
    Button(\"Save\", on click => save())
    Button(\"Count\", on click { left = 3; count_down() })
    Button(\"Break\", on click => panic(\"it is broken\"))
    TextField(label: \"Name\", value: bind name)
    Text(text)
    Text(\"$left\")
  }
}\nimport std.ui.{Button, TextField}
";

fn log(open: &mut Open, within: Option<f64>) -> Lines {
    let lines = open.with_tool(|mut program| Lines::of(&mut program, within));
    lines.expect("it answers")
}

/// The one line that begins with this.
fn line<'a>(lines: &'a Lines, what: &str) -> &'a Logged {
    let found: Vec<_> = lines
        .lines
        .iter()
        .filter(|line| line.what == what)
        .collect();
    let [line] = found[..] else {
        panic!(
            "{what} is there {} times in {:#?}",
            found.len(),
            lines.lines
        );
    };
    line
}

#[test]
fn what_people_and_tools_do_is_noted() {
    let folder = Folder::new("log", PROGRAM);
    let mut open = Open::new(&folder);
    // Nobody has asked yet, so nothing is noted.
    open.screen.click(Role::Button, "Save");
    let first = log(&mut open, None);
    assert!(first.lines.is_empty(), "{:#?}", first.lines);
    assert!(
        text(&first).contains("nothing has happened"),
        "{}",
        text(&first)
    );

    // The tool is gone while the person goes on.
    open.screen.click(Role::Button, "Save");
    open.screen.click(Role::TextField, "Name");
    for key in ["A", "d", "a"] {
        open.screen.key(NamedKey::Character, key);
    }
    open.screen.pass(1000.0);
    open.tried("click button \"Count\"; wait idle");
    let lines = log(&mut open, None);
    let save = line(&lines, "click button \"Save\"");
    assert!(!save.by_tool && save.updated > 0, "{save:#?}");
    assert_eq!(save.changed[0].name, "App.text");
    // Three keys are one line, from the first value to the last one.
    let typed = line(&lines, "change text_field \"Name\"");
    assert_eq!((typed.again, typed.data.as_str()), (2, "\"Ada\""));
    let shown = text(&lines);
    assert!(shown.contains("App.name: \"\" -> \"Ada\""), "{shown}");
    assert!(line(&lines, "click button \"Count\"").by_tool);
    // A clock that ticks is one line, too.
    assert!(shown.contains("App.left: 3 -> 0"), "{shown}");
    assert_eq!(lines.lines.iter().filter(|line| line.again == 2).count(), 2);
    assert!(shown.contains("printed saved"), "{shown}");
    assert!(shown.contains("by a tool"), "{shown}");
    // The times go on, and the last part is only that.
    assert!(
        lines.lines.is_sorted_by(|a, b| a.ago >= b.ago),
        "{:#?}",
        lines.lines
    );
    let last = log(&mut open, Some(1500.0));
    assert!(last.lines.len() < lines.lines.len());
    assert!(last.left_out > 0);
}

#[test]
fn stops_and_other_versions_are_noted() {
    let folder = Folder::new("log-stops", PROGRAM);
    let mut open = Open::new(&folder);
    open.tree();
    open.screen.click(Role::Button, "Save");
    folder.write(&PROGRAM.replace("\"Count\"", "\"Down\""));
    open.tree();
    open.screen.click(Role::Button, "Break");
    let lines = log(&mut open, None);
    line(&lines, "click button \"Save\"");
    line(&lines, "another version of the program");
    let stop = line(&lines, "click button \"Break\"");
    assert_eq!(stop.why.as_deref(), Some("it is broken"));
}

#[test]
fn late_frames_are_noted_with_what_took_so_long() {
    let folder = Folder::new("log-late", PROGRAM);
    let mut open = Open::new(&folder);
    let now = open.screen.now;
    open.screen.shown.took(40.0, 5.0, now);
    open.tree();
    let now = open.screen.now;
    open.screen.shown.took(4.0, 5.0, now);
    open.screen.shown.took(20.0, 11.0, now);
    let lines = log(&mut open, None);
    let late = line(&lines, "a late frame");
    assert_eq!((late.took, late.again), (31.0, 0));
    let why = late.why.as_deref().unwrap_or_default();
    assert!(
        why.starts_with("20ms for the code and the places of views, 11ms to paint"),
        "{why}"
    );
}

/// Ten minutes after the last tool, a program is as fast as without any.
#[test]
fn it_ends_some_time_after_the_last_tool() {
    let folder = Folder::new("log-ends", PROGRAM);
    let mut open = Open::new(&folder);
    open.tree();
    open.screen.now += 601_000.0;
    open.screen.click(Role::Button, "Save");
    let lines = log(&mut open, None);
    assert!(lines.lines.is_empty(), "{:#?}", lines.lines);
}
