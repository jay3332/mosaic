//! Completing commands, in the shells that are installed.

use crate::left_out::left_out;
use std::path::Path;
use std::process::Command;

use crate::common::{Folder, MOSAIC};

fn complete(folder: &Folder, words: &[&str]) -> Vec<String> {
    let mut all = vec!["__complete"];
    all.extend(words);
    let text = folder.run(&all).ended(0);
    text.lines()
        .map(|line| line.split('\t').next().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn what_can_come_next() {
    let folder = Folder::new(&[]);
    assert_eq!(complete(&folder, &["f"]), ["fix", "fmt"]);
    assert_eq!(complete(&folder, &["check", "--li"]), ["--limit"]);
    assert_eq!(
        complete(&folder, &["check", "--color", ""]),
        ["auto", "always", "never"]
    );
    assert_eq!(
        complete(&folder, &["check", "--color=a"]),
        ["--color=auto", "--color=always"]
    );
    assert_eq!(complete(&folder, &["new", "x", "-t", "s"]), ["site"]);
    assert_eq!(
        complete(&folder, &["explain", "type.mism"]),
        ["type.mismatch"]
    );
    assert_eq!(complete(&folder, &["help", "do"]), ["docs", "doctor"]);
    assert_eq!(complete(&folder, &["check", ""]), ["\u{1}files"]);
    assert_eq!(complete(&folder, &["check", "--", "-"]), ["\u{1}files"]);
    assert!(complete(&folder, &["docs", "Butt"]).contains(&"Button".to_owned()));
    let all = complete(&folder, &["languages", "--add", "d"]);
    assert_eq!(all, ["da", "de", "dsb"]);
    assert!(complete(&folder, &["languages", ""]).is_empty());
    assert!(complete(&folder, &["nothing", ""]).is_empty());
    assert!(complete(&folder, &[]).is_empty());
}

/// Runs a script in a shell, with `mosaic` in the path. Gives nothing when there is no such shell.
fn shell(name: &str, folder: &Folder, arguments: &[&str]) -> Option<String> {
    let mut paths = vec![Path::new(MOSAIC).parent().unwrap().to_owned()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let output = Command::new(name)
        .args(arguments)
        .current_dir(folder.path())
        .env("PATH", std::env::join_paths(paths).unwrap())
        .output();
    let Ok(output) = output else {
        left_out(format_args!("there is no {name}"));
        return None;
    };
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && err.is_empty(), "{name}: {err}");
    Some(String::from_utf8(output.stdout).unwrap())
}

#[test]
fn in_bash() {
    let folder = Folder::new(&[("src/a b.mos", ""), ("src/c.txt", ""), ("examples/x", "")]);
    let completed = |words: &str, last: usize| {
        let script = format!(
            "eval \"$(mosaic completions bash)\"; COMP_WORDS=({words}); COMP_CWORD={last}; _mosaic; printf '%s|' \"${{COMPREPLY[@]}}\""
        );
        shell("bash", &folder, &["--norc", "-c", &script])
    };
    let Some(found) = completed("mosaic f", 1) else {
        return;
    };
    assert_eq!(found, "fix|fmt|");
    assert_eq!(
        completed("mosaic check --color = a", 4).unwrap(),
        "auto|always|"
    );
    assert_eq!(
        completed("mosaic check --color =", 3).unwrap(),
        "auto|always|never|"
    );
    assert_eq!(
        completed("mosaic new x --template ''", 4).unwrap(),
        "app|bare|phone|dashboard|site|terminal|tool|game|library|"
    );
    assert_eq!(
        completed("mosaic check src/", 2)
            .unwrap()
            .split('|')
            .count(),
        3
    );
    assert_eq!(completed("mosaic new e", 2).unwrap(), "examples|");
    // As in bash 3.2, which macOS has.
    let script =
        "enable -n compopt 2> /dev/null; eval \"$(mosaic completions bash)\"; complete -p mosaic";
    let without = shell("bash", &folder, &["--norc", "-c", script]);
    assert_eq!(
        without.unwrap(),
        "complete -o filenames -F _mosaic mosaic\n"
    );
}

#[test]
fn in_fish() {
    let folder = Folder::new(&[("src/a.mos", "")]);
    let completed = |line: &str| {
        let script = format!("mosaic completions fish | source; complete -C '{line}'");
        shell("fish", &folder, &["--no-config", "-c", &script])
    };
    let Some(found) = completed("mosaic f") else {
        return;
    };
    assert_eq!(
        found
            .lines()
            .filter_map(|l| l.split('\t').next())
            .collect::<Vec<_>>(),
        ["fix", "fmt"]
    );
    assert!(completed("mosaic check s").unwrap().starts_with("src/"));
    assert_eq!(completed("mosaic new x --template si").unwrap(), "site\n");
}

/// Zsh completes only in a real terminal, so this gives it one of its own.
#[test]
fn in_zsh() {
    let folder = Folder::new(&[]);
    let script = r#"zmodload zsh/zpty || exit 1
        # Reads until a text comes, for a minute at most.
        until_there() {
          local all part i
          for i in {1..600}; do
            while zpty -r z part 2> /dev/null; do all+=$part; done
            [[ $all == *$1* ]] && return
            sleep 0.1
          done
          print -r -- $all
          return 1
        }
        zpty -b z zsh -f -i
        # The usual prompt has the name of the computer. With a long one the line breaks in the middle of a word.
        zpty -w z 'PS1="> "; autoload -U compinit; compinit -u -D; source <(mosaic completions zsh); print READY$((40 + 2))'
        until_there READY42 || exit
        zpty -w -n z $'mosaic explain type.mism\t'
        until_there type.mismatch && print COMPLETED
        zpty -d z"#;
    let Some(found) = shell("zsh", &folder, &["-f", "-c", script]) else {
        return;
    };
    assert_eq!(found, "COMPLETED\n");
}
