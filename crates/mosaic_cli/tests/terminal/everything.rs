//! Every example in a terminal, with somebody who presses anything. No program may stop, and all have to give the terminal back.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::play::{KINDS, Play, examples};
use super::random::Random;

/// What there is no program in, and what can't run here, with a word of what the command says about it.
const OTHERS: &[(&str, &str)] = &[
    ("checkout.mos", "--with payments=Bank"),
    ("kernels.mos", "has no component to show"),
    // Its database is a library in C, which only compiled programs have.
    ("ports/sqlime", "is a C function"),
];

/// Files that some of them read.
const FILES: &[(&str, &str)] = &[
    (
        "readme.md",
        "# A title\n\nSome *text* with a [link](https://example.com).\n\n- one\n- two\n",
    ),
    (
        "data.json",
        "{\"name\": \"Ana\", \"trips\": [1, 2, {\"to\": \"Lisbon\"}], \"none\": null}\n",
    ),
    (
        "main.c",
        "#include <stdio.h>\n\nint main(void) {\n\tputs(\"hello\"); // says it\n\treturn 0;\n}\n",
    ),
    ("photos/list.txt", "a\nb\nc\n"),
];

/// `counter.mos`, `mail`, `apps/board`, …
fn all() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    for folder in ["", "apps/", "ports/"] {
        for entry in std::fs::read_dir(examples().join(folder)).expect("a folder") {
            let entry = entry.expect("an entry");
            let name = format!("{folder}{}", entry.file_name().to_string_lossy());
            let is_package = entry.path().join("mosaic.toml").exists();
            if is_package || name.ends_with(".mos") {
                found.push((name, entry.path()));
            }
        }
    }
    found.sort();
    assert!(found.len() > 30, "where are the examples?");
    found
}

/// Does things until the program ends or has seen enough of them.
fn torment(play: &mut Play, random: &mut Random) -> Vec<String> {
    const KEYS: &[&str] = &[
        "Tab",
        "Tab",
        "Tab",
        "Shift+Tab",
        "Enter",
        "Enter",
        "Space",
        "Escape",
        "Up",
        "Down",
        "Down",
        "Left",
        "Right",
        "Home",
        "End",
        "PageUp",
        "PageDown",
        "Backspace",
        "Delete",
        "a",
        "j",
        "k",
        "n",
        "x",
        "1",
        "9",
        "?",
        "/",
        ":",
        "Ctrl+A",
        "Ctrl+F",
        "Ctrl+K",
        "Ctrl+S",
        "Ctrl+Z",
        "Ctrl+Right",
        "Shift+Down",
        "F2",
        "Alt+Up",
        "\"日本 é\"",
    ];
    let mut done = Vec::new();
    let mut size = (100, 30);
    for _ in 0..70 {
        if play.has_ended() {
            break;
        }
        let at = (random.below(size.0), random.below(size.1));
        let what = match random.below(12) {
            0 => {
                size = (2 + random.below(140), 1 + random.below(45));
                play.resize((size.0 as u16, size.1 as u16));
                format!("resize {} {}", size.0, size.1)
            }
            1 | 2 => {
                play.click_at(at);
                format!("click at {at:?}")
            }
            3 => {
                let to = (random.below(size.0), random.below(size.1));
                play.drag(at, to);
                format!("drag from {at:?} to {to:?}")
            }
            4 => {
                let steps = random.below(9) as i32 - 4;
                play.wheel(at, steps);
                format!("wheel {steps} at {at:?}")
            }
            5 => {
                play.paste("some\npasted text");
                "paste".to_owned()
            }
            _ => {
                let key = random.pick(KEYS);
                play.press(key);
                format!("press {key}")
            }
        };
        done.push(what);
        // Ctrl+Z puts it in the background. There is no shell that could bring it back, so it comes back by itself.
        for _ in 0..100 {
            if play.screen().is_on_other_page() || play.has_ended() {
                break;
            }
            play.rest(50);
        }
        let screen = play.screen().text();
        // What the sheet over a program that has stopped says, as far as it fits.
        assert!(
            !screen.contains("has stopped") && !screen.contains("press r"),
            "it stopped after\n{}\n{screen}",
            done.join("\n")
        );
    }
    done
}

#[test]
fn every_example_runs() {
    let only = std::env::var("MOSAIC_EXAMPLE").ok();
    let seed = std::env::var("MOSAIC_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok());
    let examples: Vec<_> = all()
        .into_iter()
        .filter(|(name, _)| only.as_ref().is_none_or(|only| only == name))
        .collect();
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(Vec::new());
    let work = || {
        while let Some((name, path)) = examples.get(next.fetch_add(1, Ordering::Relaxed)) {
            let at = name.len() + usize::from(name.as_bytes()[0]);
            let run = || {
                let mut play = Play::with_files(path, KINDS[at % 4], (100, 30), FILES);
                if let Some((_, why)) = OTHERS.iter().find(|(other, _)| other == name) {
                    play.wait_for(why);
                    return;
                }
                play.session.wait_until("a picture", |t| {
                    t.is_on_other_page() && !t.text().is_empty()
                });
                play.rest(300);
                // The size changes again and again, and what was written for the last one arrives later.
                play.session.terminal.is_changing = true;
                let first = play.screen().text();
                assert!(!first.contains("The program starts when"), "{first}");
                torment(&mut play, &mut Random::new(seed.unwrap_or(at as u64)));
                if !play.has_ended() {
                    // After Ctrl+Z it is away for a moment. No shell is here to stop it for longer.
                    play.session
                        .wait_until("the program again", |t| t.is_on_other_page());
                }
                play.quit();
            };
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).is_err() {
                failed
                    .lock()
                    .expect("nobody panics with it")
                    .push(name.clone());
            }
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(work);
        }
    });
    let failed = failed.into_inner().expect("nobody panics with it");
    assert!(failed.is_empty(), "these failed: {failed:?}");
}
