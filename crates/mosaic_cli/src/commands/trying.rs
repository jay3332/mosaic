//! `mosaic try`: does things to a program and says what changed.

use std::io::{self, Read};

use mosaic_tools::stage::{self, Attempt, Steps};
use mosaic_tools::{Exit, Failure, files, format};

use super::seeing;
use crate::arguments::Call;
use crate::output::Output;

pub fn try_out(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let mut words = call.names();
    let what = match words.first() {
        Some(first) if !is_action(first) => Some(words.remove(0)),
        _ => None,
    };
    let mut text = match call.value("from") {
        Some(from) => read(&from)?,
        None => String::new(),
    };
    for word in &words {
        text.push('\n');
        text.push_str(&if word == "-" {
            read(word)?
        } else {
            word.clone()
        });
    }
    let steps = Steps::read(text.trim_start_matches('\n'))?;
    let around = match &seeing::surroundings(call)?[..] {
        [one] => one.clone(),
        many => {
            let message = format!(
                "a program is tried in one window, and these are {}",
                many.len()
            );
            return Err(
                Failure::usage(message).hint("Give one `--size`, and `--dark` without `both`.")
            );
        }
    };
    let (workspace, subject) = stage::open(what.as_deref())?;
    let mut attempt = match Attempt::begin(&workspace, &subject, &around) {
        Ok(attempt) => attempt,
        Err(refusal) => return seeing::refused(refusal, &workspace, output),
    };
    attempt.act_all(&steps, call.has("go-on"));
    let mut tried = attempt.end();
    tried.with_tree = call.has("tree");
    output.answer(&tried)
}

/// Whether a word is something to do and not the program to do it with.
fn is_action(word: &str) -> bool {
    word == "-" || Steps::is_action(word) && !std::path::Path::new(word).exists()
}

/// The text of a file, or of standard input for `-`.
fn read(from: &str) -> Result<String, Failure> {
    let failed = |error: io::Error| {
        let name = if from == "-" { "standard input" } else { from };
        Failure::usage(format!("{name} can't be read: {}", files::describe(&error)))
    };
    let mut bytes = Vec::new();
    match from {
        "-" => drop(io::stdin().read_to_end(&mut bytes).map_err(failed)?),
        path => bytes = std::fs::read(path).map_err(failed)?,
    }
    format::decode(&bytes).map(str::to_owned)
}
