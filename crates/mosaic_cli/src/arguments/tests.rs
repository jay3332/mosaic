use mosaic_tools::Answer;

use super::*;
use crate::commands::COMMANDS;

fn read(words: &str) -> Result<Call, Failure> {
    Call::read(COMMANDS, words.split_whitespace().map(OsString::from))
}

fn hint(words: &str) -> String {
    let failure = read(words).unwrap_err();
    assert_eq!(failure.exit, Exit::Usage, "{words}");
    format!("{}: {}", failure.message, failure.hints.join(" "))
}

#[test]
fn options_and_arguments_in_any_order() {
    let call = read("--json check --watch src --limit=3 --color never").unwrap();
    assert_eq!(call.command.unwrap().name, "check");
    assert!(call.json && call.has("watch") && !call.help);
    assert_eq!(call.color, Color::Never);
    assert_eq!(call.value("limit").as_deref(), Some("3"));
    assert_eq!(call.path(), PathBuf::from("src"));
    let call = read("check -w").unwrap();
    assert!(call.has("watch"));
    assert_eq!(call.path(), PathBuf::from("."));
    // The last one counts.
    let call = read("check --limit 3 --limit all").unwrap();
    assert_eq!(call.value("limit").as_deref(), Some("all"));
}

#[test]
fn everything_after_two_lines_is_an_argument() {
    let call = read("fmt -- --check -").unwrap();
    assert!(!call.has("check"));
    assert_eq!(call.paths(), [PathBuf::from("--check"), PathBuf::from("-")]);
    assert_eq!(read("docs pick a date").unwrap().words(), "pick a date");
}

#[test]
fn misspelled_words_give_the_right_ones() {
    for (words, expected) in [
        ("chek", "there is no command `chek`: Is it `mosaic check`?"),
        (
            "format src",
            "there is no command `format`: Is it `mosaic fmt`?",
        ),
        (
            "a/b.mos",
            "there is no command `a/b.mos`: `mosaic run a/b.mos` runs it, and `mosaic check a/b.mos` finds what is wrong with it.",
        ),
        (
            "qqqqqqq",
            "there is no command `qqqqqqq`: `mosaic help` shows what there is.",
        ),
        ("start", "there is no command `start`: Is it `mosaic run`?"),
        (
            "version",
            "there is no command `version`: `mosaic --version` shows it.",
        ),
        ("-v", "there is no option `-v`: Is it `--version`?"),
        (
            "check --wach",
            "`mosaic check` has no option `--wach`: Is it `--watch`?",
        ),
        (
            "check -watch",
            "`mosaic check` has no option `-watch`: Is it `--watch`?",
        ),
        (
            "check -x",
            "`mosaic check` has no option `-x`: `mosaic help check` shows its options.",
        ),
        (
            "--watch check",
            "there is no option `--watch`: Options stand after the command: `mosaic check --watch`.",
        ),
        (
            "new x --template ap",
            "`--template` can't be `ap`: Is it `app`? There are `app`, `bare`, `phone`, `dashboard`, `site`, `terminal`, `tool`, `game`, `library`.",
        ),
        (
            "completions tcsh",
            "<shell> can't be `tcsh`: There are `bash`, `zsh`, `fish`.",
        ),
        (
            "render a.mos --target terminal",
            "`--target` can't be `terminal`: There is only `device`.",
        ),
        (
            "render a.mos --component Hero",
            "`mosaic render` has no option `--component`: A component stands after its file: `app.mos:Hero`.",
        ),
    ] {
        assert_eq!(hint(words), expected, "{words}");
    }
}

#[test]
fn too_little_or_too_much() {
    for (words, expected) in [
        (
            "new",
            "`mosaic new` needs a <folder>: For example: `mosaic new garden --template app`.",
        ),
        (
            "icons",
            "`mosaic icons` needs some <words>: For example: `mosaic icons delete`.",
        ),
        (
            "check --limit",
            "`--limit` needs a value: Write `--limit <number>`.",
        ),
        (
            "check --watch=yes",
            "`--watch` takes no value: Write only `--watch`.",
        ),
        (
            "check my folder",
            "there is one thing too many for `mosaic check`: `folder`: A path with a space needs quotes: `\"my folder\"`.",
        ),
        (
            "doctor me",
            "`mosaic doctor` takes nothing after it, but there is `me`: For example: `mosaic doctor`.",
        ),
    ] {
        assert_eq!(hint(words), expected, "{words}");
    }
    // Whoever asks for help doesn't know yet what is needed.
    assert!(read("new --help").unwrap().help);
}

/// Every entry of the table is right about itself.
#[test]
fn the_table_is_complete() {
    let mut names = Vec::new();
    for command in COMMANDS {
        assert!(!names.contains(&command.name));
        names.push(command.name);
        // Examples are commands that work.
        let words = command.example.strip_prefix("mosaic ").unwrap();
        let call = read(words).unwrap();
        assert_eq!(call.command.unwrap().name, command.name);
        assert!(!command.about.ends_with('.'), "{}", command.about);
        let mut letters = Vec::new();
        for option in command.options.iter().chain(COMMON) {
            assert!(!option.name.starts_with('-'));
            letters.extend(option.letter);
        }
        let count = letters.len();
        letters.sort_unstable();
        letters.dedup();
        assert_eq!(
            letters.len(),
            count,
            "`mosaic {}` uses a letter twice",
            command.name
        );
        // Only the last argument can be there several times, and what follows one that can be left out can be left out, too.
        let arguments = command.arguments;
        assert!(
            arguments
                .iter()
                .rev()
                .skip(1)
                .all(|argument| !argument.many)
        );
        assert!(arguments.is_sorted_by_key(|argument| !argument.needed));
        let usage = crate::help::Usage(command);
        assert!(usage.text(Default::default()).contains(command.example));
    }
    for (other, name) in OTHER_NAMES {
        assert!(names.contains(name), "{name}");
        assert!(!names.contains(other), "{other} is a command");
    }
    // Whoever writes one of these commands takes its line away.
    for (name, _) in MISSING {
        assert!(!names.contains(name), "{name} is a command");
        assert!(!OTHER_NAMES.iter().any(|(other, _)| other == name));
    }
}
