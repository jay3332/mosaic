//! The place where this computer keeps the secrets of programs, for real. Only on computers that are there for tests: elsewhere it is somebody's own.

use std::sync::mpsc::channel;

use mosaic_secrets::{Ask, Owner, Told, Vault};

fn owner(id: &str) -> Owner {
    Owner {
        id: format!("org.example.mosaic-test-{id}-{}", std::process::id()),
        name: "Mosaic test".into(),
        folder: std::env::temp_dir().join(format!("mosaic-test-{id}-{}", std::process::id())),
    }
}

fn ask(vault: &mut Vault, name: &str, ask: Ask) -> Told {
    let (tell, told) = channel();
    vault.ask(name, ask, move |answer| {
        tell.send(answer).expect("the test waits");
    });
    told.recv().expect("an answer")
}

/// Sets a text and looks at whether it is there. If not, says how long both are: even here, no secret gets into a log.
#[track_caller]
fn keep(vault: &mut Vault, name: &str, text: &str) {
    let what = format!("{name:?} with {} bytes", text.len());
    assert_eq!(
        ask(vault, name, Ask::Set(text.into())),
        Told::Done,
        "{what}"
    );
    is_kept(vault, name, text);
}

#[track_caller]
fn is_kept(vault: &mut Vault, name: &str, text: &str) {
    let found = match ask(vault, name, Ask::Get) {
        Told::Text(found) if found == text => return,
        Told::Text(found) => format!("another text with {} bytes", found.len()),
        other => format!("{other:?}"),
    };
    panic!("{name:?} has {} bytes, and get gives: {found}", text.len());
}

/// `MOSAIC_KEYRING=1` says that a keyring runs that is open. Without one, the runners for Linux have none.
#[test]
fn a_text_is_kept_replaced_and_removed() {
    let has = |name: &str| std::env::var_os(name).is_some();
    let is_there = match cfg!(any(windows, target_os = "macos")) {
        true => has("CI"),
        false => has("MOSAIC_KEYRING"),
    };
    if !is_there {
        eprintln!("left out: this computer is somebody's own, or has no keyring");
        return;
    }
    let long = format!("ü\n\"{}", "0123456789abcdef".repeat(1000));
    let owner = owner("kept");
    let folder = owner.folder.clone();
    let mut vault = Vault::new(owner.clone());
    assert_eq!(ask(&mut vault, "a", Ask::Get), Told::Nothing);
    assert_eq!(ask(&mut vault, "a", Ask::Remove), Told::Done);
    for text in ["tok_4f9a81", "", &long] {
        keep(&mut vault, "a", text);
    }
    // An empty one can also be the first.
    for text in ["", "other"] {
        keep(&mut vault, "b", text);
    }
    // As when the program starts again.
    let mut vault = Vault::new(owner);
    is_kept(&mut vault, "a", &long);
    // Another program finds nothing.
    let mut other = Vault::new(self::owner("other"));
    assert_eq!(ask(&mut other, "a", Ask::Get), Told::Nothing);
    for name in ["a", "b"] {
        assert_eq!(ask(&mut vault, name, Ask::Remove), Told::Done);
        assert_eq!(ask(&mut vault, name, Ask::Get), Told::Nothing);
    }
    let _ = std::fs::remove_dir_all(folder);
}
