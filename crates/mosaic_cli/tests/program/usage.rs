//! How the program is used: help, options, wrong words.

use crate::common::Folder;

#[test]
fn help_and_version() {
    let folder = Folder::new(&[]);
    let overview = folder.run::<&str>(&[]).ended(0);
    assert_eq!(folder.run(&["help"]).ended(0), overview);
    assert_eq!(folder.run(&["--help"]).ended(0), overview);
    for name in [
        "new",
        "check",
        "test",
        "prove",
        "audit",
        "fix",
        "fmt",
        "tree",
        "search",
        "add",
        "remove",
        "update",
        "bind",
        "languages",
        "outline",
        "docs",
        "icons",
        "explain",
        "share",
        "doctor",
        "lsp",
        "completions",
    ] {
        assert!(
            overview.contains(&format!("\n  {name} ")),
            "{name} is missing in\n{overview}"
        );
        let usage = folder.run(&["help", name]).ended(0);
        assert_eq!(folder.run(&[name, "--help"]).ended(0), usage);
        assert!(
            usage.contains(&format!("\nFor example:\n  mosaic {name}")),
            "{usage}"
        );
        assert!(
            usage.lines().all(|line| line.chars().count() <= 100),
            "{usage}"
        );
    }
    let version = folder.run(&["--version"]).ended(0);
    assert_eq!(version, format!("mosaic {}\n", env!("CARGO_PKG_VERSION")));
    let json = folder.run(&["--version", "--json"]).json(0);
    assert_eq!(
        json.at("version").and_then(|v| v.as_str()),
        Some(env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn wrong_words_say_what_to_do() {
    let folder = Folder::new(&[]);
    let text = folder.run(&["chekc"]).ended(2);
    assert_eq!(
        text,
        "error: there is no command `chekc`\n  Is it `mosaic check`?\n"
    );
    let text = folder.run(&["check", "--jsn"]).ended(2);
    assert_eq!(
        text,
        "error: `mosaic check` has no option `--jsn`\n  Is it `--json`?\n"
    );
    let text = folder.run(&["check", "--limit", "many"]).ended(2);
    assert_eq!(
        text,
        "error: `--limit` can't be `many`\n  Give a number, or `all`.\n"
    );
    let json = folder.run(&["chekc", "--json"]).json(2);
    assert_eq!(json.at("ok").and_then(|ok| ok.as_bool()), Some(false));
    assert_eq!(
        json.at("error").and_then(|e| e.as_str()),
        Some("there is no command `chekc`")
    );
}

/// What people type who know another tool.
#[test]
fn commands_that_are_not_there_say_what_is() {
    let folder = Folder::new(&[]);
    let text = folder.run(&["publish"]).ended(2);
    assert!(text.contains("Others add it with `mosaic add`"), "{text}");
    let text = folder.run(&["dev"]).ended(2);
    assert!(text.contains("Is it `mosaic run`?"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_folder_that_somebody_took_away() {
    let folder = Folder::package("const a = 1\n");
    let run = |words: &str| {
        folder.write("gone/a.txt", "");
        let script = format!(
            "cd gone && rm -r ../gone && '{}' {words}",
            crate::common::MOSAIC
        );
        let output = std::process::Command::new("sh")
            .args(["-c", &script])
            .current_dir(folder.path())
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (
            output.status.code(),
            text(output.stdout) + &text(output.stderr),
        )
    };
    for words in ["check", "new garden", "fmt", "outline"] {
        let (code, text) = run(words);
        assert_eq!(code, Some(3), "{words}: {text}");
        assert!(text.contains("isn't there any more"), "{words}: {text}");
    }
    // What needs no folder works.
    let (code, text) = run("explain type.mismatch");
    assert_eq!(code, Some(0), "{text}");
}

/// Control characters in a name must not reach the terminal.
#[test]
fn words_cant_change_the_terminal() {
    let folder = Folder::new(&[]);
    let text = folder.run(&["\u{1b}[31mred"]).ended(2);
    assert!(!text.contains('\u{1b}'), "{text:?}");
}

#[test]
fn colors_only_where_they_are_wanted() {
    let folder = Folder::package("const a = b\n");
    let has_color = |words: &[&str], variables: &[(&str, &str)]| {
        let mut command = folder.command(words);
        let output = command.envs(variables.iter().copied()).output().unwrap();
        output.stdout.contains(&0x1b)
    };
    // This isn't a terminal.
    assert!(!has_color(&["check"], &[]));
    assert!(has_color(
        &["check", "--color", "always"],
        &[("NO_COLOR", "1")]
    ));
    assert!(has_color(&["check"], &[("CLICOLOR_FORCE", "1")]));
    assert!(!has_color(
        &["check"],
        &[("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")]
    ));
    assert!(!has_color(
        &["check", "--color=never"],
        &[("CLICOLOR_FORCE", "1")]
    ));
    assert!(!has_color(&["check", "--json", "--color", "always"], &[]));
}
