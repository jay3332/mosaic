//! What tools find out about views with commands of the library.

use mosaic_check::{Project, imports_for};
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_scene::{ProblemKind, Size};

fn start(mut source: String) -> Session {
    source += &imports_for(&source);
    let project = Project::single("main.mos", source);
    let program = super::compile(&project);
    let setup = Setup {
        component: Some("Buttons".to_owned()),
        size: Size::new(400.0, 400.0),
        tokens: super::theme::tokens(&program, false),
        ..Setup::default()
    };
    let memory = Box::new(Memory::default());
    let session = Session::start(program, memory, setup, super::options());
    session.expect("the setup is right")
}

/// The keys of two commands on one screen. One command on two buttons is fine, whatever they are called, and so is one in each row with a focus.
#[test]
fn two_with_the_same_keys() {
    let clash = |views: &str| {
        let mut session = start(format!(
            r#"
component Buttons {{
  state log = ""
  computed save = Command("Save", keys: Shortcut("s"), run: () => log += "save ")
  computed other = Command("Save", keys: Shortcut("s"), run: () => log += "other ")
  Column(pad: 16px, gap: 8px) {{
    {views}
    Text(log)
  }}
  func for_row(name: string) -> Command =
    Command("Delete", keys: Shortcut.types("e"), run: () => log += "$name ")
}}
"#
        ));
        let problems = session.each_problem();
        let same = problems.iter().filter(|p| p.kind == ProblemKind::Shortcut);
        same.count()
    };
    for (views, count) in [
        (
            "Button(command: save); Button(command: save) { \"Save changes\" }",
            0,
        ),
        ("Button(command: save); Row(command: save) { \"All\" }", 0),
        ("Button(command: save); Button(command: other)", 1),
    ] {
        assert_eq!(clash(views), count, "{views}");
    }
    let rows = |more: &str| {
        format!(
            "for name in [\"One\", \"Two\"] key name {{ Row(label: name{more}) {{ Text(name); Button(command: for_row(name)) }} }}"
        )
    };
    assert_eq!(clash(&rows(", role: .group")), 1);
    assert_eq!(clash(&rows(", role: .group, focusable: true")), 0);
}

#[test]
fn an_icon_button_shows_the_keys() {
    let source = r#"
component Buttons {
  IconButton(command: Command("Star", icon: .star, keys: Shortcut("j"), run: () => print("star")))
}
import std.input.{Command, Shortcut}
import std.ui.{IconButton}
"#;
    let mut session = start(source.to_owned());
    for action in Action::parse_all("hover button \"Star\"; wait 1s").expect("actions") {
        session.act(&action).expect("nothing stops");
    }
    let tree = session.tree();
    assert!(tree.contains("+J\"") || tree.contains("⌘J\""), "{tree}");
}
