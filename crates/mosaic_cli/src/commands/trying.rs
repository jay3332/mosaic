//! `mosaic try`: does things to a program and says what changed.

use std::io::{self, Read};
use std::path::PathBuf;

use mosaic_live::Program;
use mosaic_tools::live::{self, Meant};
use mosaic_tools::stage::{Attempt, File, Picture, Steps};
use mosaic_tools::{Exit, Failure, files, format};

use super::render::{self, Out, file_name};
use super::seeing;
use crate::arguments::Call;
use crate::output::Output;

/// What is meant and what somebody does with it, from the words and `--from`.
pub fn told(call: &Call) -> Result<(Option<String>, Steps), Failure> {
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
    Ok((what, Steps::read(text.trim_start_matches('\n'))?))
}

pub fn try_out(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let each = call.value("render").is_some_and(|when| when == "each");
    let out = call.value("out").map(|out| Out::read(&out)).transpose()?;
    if matches!(out, Some(Out::Standard)) {
        let failure = Failure::usage("the answer goes to standard output, so a picture can't");
        return Err(failure.hint("Name a file for the picture: `--out out.png`."));
    }
    let (what, steps) = told(call)?;
    let around = seeing::one(call)?;
    let what = live::open(what.as_deref(), call.has("live"))?;
    let pictures = Pictures {
        out,
        each,
        is_wanted: call.has("render"),
        scale: call.has("scale").then_some(around.scale),
    };
    match what {
        Meant::Running(program) => {
            seeing::has_its_own(call)?;
            let folder = render::folder_of(program.hello());
            let attempt = Attempt::running(program, None).map_err(live::failure)?;
            go(attempt, &steps, pictures, folder, call, output)
        }
        Meant::Stage(workspace, subject) => {
            let attempt = match Attempt::begin(&workspace, &subject, &around) {
                Ok(attempt) => attempt,
                Err(refusal) => return seeing::refused(refusal, &workspace, output),
            };
            go(
                attempt,
                &steps,
                pictures,
                render::usual_folder(&workspace),
                call,
                output,
            )
        }
    }
}

/// Which pictures somebody wants.
struct Pictures {
    out: Option<Out>,
    /// One after each action.
    each: bool,
    is_wanted: bool,
    scale: Option<f32>,
}

/// Does everything with a program, and takes pictures. Those without a name go into `usual`.
fn go<P: Program>(
    mut attempt: Attempt<P>,
    steps: &Steps,
    pictures: Pictures,
    usual: PathBuf,
    call: &Call,
    output: &mut Output,
) -> Result<Exit, Failure> {
    let Pictures {
        out,
        each,
        is_wanted,
        scale,
    } = pictures;
    let goes_on = call.has("go-on");
    let mut files = Vec::new();
    match out {
        Some(Out::Folder(folder)) if each => {
            let mut take = |attempt: &mut Attempt<P>| {
                let steps = &attempt.tried().steps;
                let label = match steps.last() {
                    Some(step) => format!("{} {}", steps.len(), step.action),
                    None => "0 at the start".to_owned(),
                };
                let number = steps.len();
                let name = file_name([&label[..]].into_iter()) + ".png";
                let picture = attempt.picture(scale).map_err(live::failure)?;
                save(folder.join(name), &picture, number, &mut files)
            };
            take(&mut attempt)?;
            attempt.act_each(steps, goes_on, &mut take)?;
        }
        out => {
            if each {
                attempt.begin_film(steps, scale).map_err(live::failure)?;
            }
            attempt.act_all(steps, goes_on);
            if is_wanted || out.is_some() {
                let (picture, first) = match attempt.end_film() {
                    Some(mut film) => (film.sheet(), 0),
                    None => {
                        let picture = attempt.picture(scale).map_err(live::failure)?;
                        (picture, attempt.tried().steps.len())
                    }
                };
                let name = file_name([&attempt.tried().name[..], "tried"].into_iter()) + ".png";
                let path = match out {
                    Some(Out::File(path)) => path,
                    Some(Out::Folder(folder)) => folder.join(name),
                    _ => usual.join(name),
                };
                save(path, &picture, first, &mut files)?;
            }
        }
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

/// As many bytes of actions as are read. Nobody writes so many.
const LONGEST: u64 = 1 << 20;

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
    // Some files have no end, such as `/dev/zero`.
    let read = match from {
        "-" => io::stdin().take(LONGEST + 1).read_to_end(&mut bytes),
        path => std::fs::File::open(path)
            .and_then(|file| file.take(LONGEST + 1).read_to_end(&mut bytes)),
    };
    if read.map_err(failed)? as u64 > LONGEST {
        let name = if from == "-" { "standard input" } else { from };
        return Err(Failure::usage(format!(
            "{name} is too long for actions: it has more than {} MB",
            LONGEST >> 20
        )));
    }
    format::decode(&bytes).map(str::to_owned)
}
