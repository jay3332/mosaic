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
        assert_eq!(ask(&mut vault, "a", Ask::Set(text.into())), Told::Done);
        assert!(ask(&mut vault, "a", Ask::Get) == Told::Text(text.into()));
    }
    assert_eq!(ask(&mut vault, "b", Ask::Set("other".into())), Told::Done);
    // As when the program starts again.
    let mut vault = Vault::new(owner);
    assert!(ask(&mut vault, "a", Ask::Get) == Told::Text(long));
    // Another program finds nothing.
    let mut other = Vault::new(self::owner("other"));
    assert_eq!(ask(&mut other, "a", Ask::Get), Told::Nothing);
    for name in ["a", "b"] {
        assert_eq!(ask(&mut vault, name, Ask::Remove), Told::Done);
        assert_eq!(ask(&mut vault, name, Ask::Get), Told::Nothing);
    }
    let _ = std::fs::remove_dir_all(folder);
}
