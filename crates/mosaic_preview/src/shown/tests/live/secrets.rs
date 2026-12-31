//! What a person types into a field for a password never comes to a tool.

use mosaic_live::Moment;
use mosaic_shell::{Ime, Modifiers};

use super::*;

/// The same program as on a stage.
const PROGRAM: &str = include_str!("../../../../../mosaic_tools/src/stage/trying/tests/login.mos");

const WORD: &str = "hunter2";

/// Every word that can be asked for, as it goes over the line.
fn everything(open: &mut Open) -> Moment {
    let question = Question {
        look: Some(Look::default()),
        state: Some(String::new()),
        notes: true,
        since: Some(0),
        log: Some(1e15),
        ..Question::default()
    };
    let moment = open.with_tool(|mut program| program.ask(&question));
    moment.expect("it answers")
}

fn is_clean(moment: &Moment) {
    let (text, _) = moment.text();
    for part in [
        WORD,
        "hunt",
        "\"hun\"",
        "\\\"hu\\\"",
        "\\\"h\\\"",
        "unter2",
        "•••••••",
    ] {
        assert!(!text.contains(part), "{part} is in {text}");
    }
}

fn type_it(open: &mut Open) {
    open.screen.click(Role::TextField, "Password");
    for key in WORD.chars() {
        open.screen.key(NamedKey::Character, &key.to_string());
        // At every moment.
        is_clean(&everything(open));
    }
}

fn shortcut(open: &mut Open, key: &str) -> Vec<Ask> {
    open.screen.event(Event::Key(Key {
        pressed: true,
        named: NamedKey::Character,
        character: key.to_owned(),
        base: key.to_owned(),
        shortcut: true,
        modifiers: Modifiers {
            control: true,
            ..Modifiers::default()
        },
        time: open.screen.now,
        ..Key::default()
    }));
    open.screen.shown.asks()
}

#[test]
fn a_person_types_a_password() {
    let folder = Folder::new("secret", PROGRAM);
    let mut open = Open::new(&folder);
    open.tree();
    type_it(&mut open);
    let moment = everything(&mut open);
    let mut views = moment.views.iter();
    let field = views.find(|view| view.states.contains(&"secret"));
    assert_eq!(field.expect("the field is there").value, "•••");
    let log = moment
        .log
        .iter()
        .find(|line| line.what.starts_with("change"));
    let log = log.expect("it is noted");
    // Nor how many keys there were.
    assert_eq!((log.data.as_str(), log.again), ("•••", 0));
    // The program uses it for everything that it can.
    open.screen.click(Role::Button, "Log in");
    let moment = everything(&mut open);
    is_clean(&moment);
    let logged: Vec<&str> = moment.log.iter().map(|line| line.what.as_str()).collect();
    assert!(
        logged.iter().any(|line| line.contains("logs in with •••")),
        "{logged:?}"
    );
    assert!(moment.views.iter().any(|view| view.text == "Welcome, •••!"));
    let tree = open.tree();
    assert!(!tree.contains(WORD), "{tree}");
}

/// A field that the program selects in tells its text together with the selection.
#[test]
fn a_password_with_a_selection() {
    let done = "  event done(word: string)\n";
    let program = PROGRAM
        .replace(
            done,
            &format!("{done}  state chosen: TextRange? = TextRange()\n"),
        )
        .replace(".password, ", ".password, selection: bind chosen, ")
        + "\nimport std.input.{TextRange}\n";
    assert_eq!(program.matches("chosen").count(), 2);
    let folder = Folder::new("secret-selection", &program);
    let mut open = Open::new(&folder);
    open.tree();
    type_it(&mut open);
    shortcut(&mut open, "a");
    let moment = everything(&mut open);
    is_clean(&moment);
    let lines: Vec<&str> = moment.log.iter().map(|line| line.what.as_str()).collect();
    for what in ["change ", "selection_change "] {
        assert!(lines.iter().any(|line| line.starts_with(what)), "{lines:?}");
    }
    let mut selected = (moment.log.iter()).filter(|line| line.what.starts_with("selection_change"));
    // Nor where the caret is, which says how long it is.
    assert!(selected.all(|line| line.data == "•••"));
    let (text, _) = moment.text();
    assert!(!text.contains("TextRange("), "{text}");
}

/// A handler on the field hears each key before the field does. What is around it hears none that types.
#[test]
fn a_handler_on_a_password_hears_its_keys() {
    let program = PROGRAM
        .replace("  state copy = ", "  state keys = 0\n  state copy = ")
        .replace(
            "  property value: string",
            "  property value: string\n  state keys = 0",
        )
        .replace(
            "TextField(",
            "TextField(on key(_) { keys += 1; return false }, ",
        );
    assert!(program.matches("keys").count() > 2);
    let folder = Folder::new("secret-keys", &program);
    let mut open = Open::new(&folder);
    open.tree();
    type_it(&mut open);
    let moment = everything(&mut open);
    is_clean(&moment);
    let mut keys = (moment.log.iter()).filter(|line| line.what.starts_with("key "));
    assert_eq!(keys.next().expect("it is noted").data, "•••");
    assert!(keys.all(|line| line.data == "•••"));
    // Those for another field are told.
    open.screen.click(Role::TextField, "Name");
    open.screen.key(NamedKey::Character, "q");
    let moment = everything(&mut open);
    let mut keys = (moment.log.iter()).filter(|line| line.what.starts_with("key "));
    assert_eq!(keys.next_back().expect("it is noted").data, "\"q\"");
}

/// The person looks at it, selects it, copies it, and pastes it where everybody can read it.
#[test]
fn a_person_selects_and_copies_a_password() {
    let folder = Folder::new("secret-copy", PROGRAM);
    let mut open = Open::new(&folder);
    open.tree();
    type_it(&mut open);
    open.screen.click(Role::Button, "Show the password");
    is_clean(&everything(&mut open));
    open.screen.click(Role::TextField, "Password");
    let mut asks = shortcut(&mut open, "a");
    is_clean(&everything(&mut open));
    asks.extend(shortcut(&mut open, "c"));
    let copied = asks.iter().find_map(|ask| match ask {
        Ask::Copy(text) => Some(text.to_string()),
        _ => None,
    });
    assert_eq!(copied.as_deref(), Some(WORD));
    is_clean(&everything(&mut open));
    open.screen.click(Role::TextField, "Copy");
    open.screen.event(Event::Ime(Ime::Commit {
        text: WORD.to_owned(),
        replace: None,
    }));
    let moment = everything(&mut open);
    is_clean(&moment);
    let states = moment.state.iter().flat_map(|one| &one.cells);
    let mut copies = states.filter(|cell| cell.name == "copy");
    assert_eq!(copies.next().map(|cell| cell.value.as_str()), Some("•••"));
}

/// An edit keeps the state, and what was a password stays one, even if its field says so no longer.
#[test]
fn a_password_outlives_an_edit() {
    let folder = Folder::new("secret-edit", PROGRAM);
    let mut open = Open::new(&folder);
    open.tree();
    type_it(&mut open);
    folder.write(&PROGRAM.replace("input: .password, ", ""));
    let moment = everything(&mut open);
    is_clean(&moment);
    let values = moment.views.iter().map(|view| view.value.as_str());
    assert!(values.into_iter().any(|value| value == "•••"));
}
