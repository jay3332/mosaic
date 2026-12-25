//! For looking at a program while working on it: plays a script, and writes pictures.
//!
//! ```sh
//! MOSAIC_PICTURES=/tmp/pictures MOSAIC_SCRIPT=script.txt cargo test -p mosaic_cli --test terminal -- --ignored stage --nocapture
//! ```
//!
//! Each line of the script is something to do:
//!
//! ```text
//! kinds dark24 light4         how the terminals look, or `all`
//! size 100 30
//! file notes.txt some text    for the program to find
//! run examples/files.mos      from the root of the repository
//! start target/todo           a compiled program, instead of that
//! wait Some words
//! press Down Down Enter "text" Ctrl+S
//! click Some words
//! point Some words
//! drag 10 5 20 5              from a column and line to another
//! paste some text
//! wheel 10 5 3
//! resize 60 20
//! rest 500
//! text                        prints the screen
//! save name
//! ```

use std::path::Path;

use super::common::Folder;
use super::play::{KINDS, Play};

#[test]
#[ignore = "it needs a script"]
fn stage() {
    let script = std::env::var("MOSAIC_SCRIPT").expect("MOSAIC_SCRIPT names a file");
    let script = std::fs::read_to_string(script).expect("the script can be read");
    let kinds = script.lines().find_map(|line| line.strip_prefix("kinds "));
    let kinds = kinds.unwrap_or("all");
    let wanted = KINDS
        .iter()
        .filter(|kind| kinds == "all" || kinds.split(' ').any(|name| name == kind.name()));
    std::thread::scope(|scope| {
        for kind in wanted {
            scope.spawn(|| perform(&script, *kind));
        }
    });
}

fn perform(script: &str, kind: super::play::Kind) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut size = (100, 30);
    let mut files = Vec::new();
    let mut play: Option<Play> = None;
    let numbers = |words: &str| -> Vec<i32> {
        words
            .split(' ')
            .map(|word| word.parse().expect("a number"))
            .collect()
    };
    for line in script
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let (what, words) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "#" | "kinds" => continue,
            "size" => {
                let numbers = numbers(words);
                size = (numbers[0] as u16, numbers[1] as u16);
                continue;
            }
            "file" => {
                let (name, text) = words.split_once(' ').unwrap_or((words, ""));
                files.push((name, text.replace("\\n", "\n")));
                continue;
            }
            "start" => {
                let data = Folder::new(&[]);
                play = Some(Play::start(words, &[], kind, size, data));
                continue;
            }
            "run" => {
                let files: Vec<_> = files
                    .iter()
                    .map(|(name, text)| (*name, text.as_str()))
                    .collect();
                play = Some(Play::with_files(&root.join(words), kind, size, &files));
                continue;
            }
            _ => {}
        }
        let play = play.as_mut().expect("something runs");
        match what {
            "wait" => play.wait_for(words),
            "press" => play.press(words),
            "click" => play.click(words, 0),
            "point" => play.point(words),
            "paste" => play.paste(words),
            "wheel" => {
                let numbers = numbers(words);
                play.wheel((numbers[0] as usize, numbers[1] as usize), numbers[2]);
            }
            "drag" => {
                let n: Vec<usize> = numbers(words).iter().map(|n| *n as usize).collect();
                play.drag((n[0], n[1]), (n[2], n[3]));
            }
            "resize" => {
                let numbers = numbers(words);
                play.resize((numbers[0] as u16, numbers[1] as u16));
            }
            "rest" => play.rest(numbers(words)[0] as u64),
            "text" => println!("{}", play.screen().text()),
            "save" => play.save(words),
            _ => panic!("nobody knows how to {what:?}"),
        }
    }
    if let Some(play) = play {
        let after = play.quit();
        println!("{}: at the end\n{after}", kind.name());
    }
}
