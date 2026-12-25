//! `mosaic try`: does things to a program and says what changed.

use std::io::{self, Read};
use std::path::PathBuf;

use mosaic_tools::stage::{self, Attempt, File, Picture, Steps};
use mosaic_tools::{Exit, Failure, files, format};

use super::render::{self, Out, file_name};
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
    let each = call.value("render").is_some_and(|when| when == "each");
    let out = call.value("out").map(|out| Out::read(&out)).transpose()?;
    if matches!(out, Some(Out::Standard)) {
        let failure = Failure::usage("the answer goes to standard output, so a picture can't");
        return Err(failure.hint("Name a file for the picture: `--out out.png`."));
    }
    let has_picture = call.has("render") || out.is_some();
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
    let scale = call.has("scale").then_some(around.scale);
    if each {
        attempt.begin_film(&steps, scale);
    }
    attempt.act_all(&steps, call.has("go-on"));
    let mut files = Vec::new();
    let film = attempt.end_film();
    let name = file_name([&attempt.stage().name()[..], "tried"].into_iter()) + ".png";
    match (film, out) {
        (Some(film), Some(Out::Folder(folder))) => {
            for at in 0..film.count() {
                let label = match at {
                    0 => format!("0 {}", film.label(at)),
                    _ => film.label(at).to_owned(),
                };
                let name = file_name([&label[..]].into_iter()) + ".png";
                save(folder.join(name), &film.single(at), at, &mut files)?;
            }
        }
        (film, out) if has_picture => {
            let (picture, first) = match film {
                Some(mut film) => (film.sheet(), 0),
                None => (attempt.picture(scale), steps.all.len()),
            };
            let path = match out {
                Some(Out::File(path)) => path,
                Some(Out::Folder(folder)) => folder.join(name),
                _ => render::usual_folder(&workspace).join(name),
            };
            save(path, &picture, first, &mut files)?;
        }
        _ => {}
    }
    let mut tried = attempt.end();
    tried.files = files;
    tried.with_tree = call.has("tree");
    output.answer(&tried)
}

fn save(
    path: PathBuf,
    picture: &Picture,
    first: usize,
    files: &mut Vec<File>,
) -> Result<(), Failure> {
    render::write(&path, &picture.png())?;
    files.push(File::new(Some(path), picture, first));
    Ok(())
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
