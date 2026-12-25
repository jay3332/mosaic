//! `mosaic render`: pictures of a program.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use mosaic_tools::stage::{File, Rendered, Shots};
use mosaic_tools::{Exit, Failure, Workspace, files};

use super::seeing;
use crate::arguments::Call;
use crate::output::Output;

/// Where pictures go.
pub(super) enum Out {
    /// All in one, in this file.
    File(PathBuf),
    /// Each in a file of its own, in this folder.
    Folder(PathBuf),
    /// All in one, to standard output.
    Standard,
}

impl Out {
    pub(super) fn read(text: &str) -> Result<Self, Failure> {
        let path = PathBuf::from(text);
        let ending = path.extension().map(|ending| ending.to_ascii_lowercase());
        if text == "-" {
            Ok(Self::Standard)
        } else if path.is_dir() || text.ends_with(['/', std::path::MAIN_SEPARATOR]) {
            Ok(Self::Folder(path))
        } else if ending.as_ref().is_some_and(|ending| ending == "png") {
            Ok(Self::File(path))
        } else if ending.is_none() {
            Ok(Self::Folder(path))
        } else {
            let failure = Failure::usage(format!("`{text}` isn't a name for a PNG file"));
            Err(failure.hint("Write `out.png` for one picture, or `pictures/` for a folder with one file for each."))
        }
    }
}

pub fn render(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let out = call.value("out").map(|out| Out::read(&out)).transpose()?;
    if output.json && matches!(out, Some(Out::Standard)) {
        let failure = Failure::usage("a picture and JSON can't both go to standard output");
        return Err(failure.hint("Name a file for the picture: `--out out.png`."));
    }
    let around = seeing::surroundings(call)?;
    let scale = call.has("scale").then(|| around[0].scale);
    let (workspace, subject) = seeing::open(call)?;
    let mut shots = match Shots::take(&workspace, &subject, &around) {
        Ok(shots) => shots,
        Err(refusal) => return seeing::refused(refusal, &workspace, output),
    };
    let name = file_name(shots.all.iter().map(|shot| &shot.name[..]).take(1));
    let out = out.unwrap_or_else(|| Out::File(usual_folder(&workspace).join(name + ".png")));
    let mut made = Vec::new();
    match out {
        Out::Standard => {
            let picture = shots.sheet(scale).png();
            let mut output = io::stdout().lock();
            return match output.write_all(&picture).and_then(|()| output.flush()) {
                Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
                    let reason = files::describe(&error);
                    Err(Failure::tool(format!(
                        "the picture can't be written: {reason}"
                    )))
                }
                _ => Ok(Exit::Fine),
            };
        }
        Out::File(path) => {
            let picture = shots.sheet(scale);
            write(&path, &picture.png())?;
            made.push(File::new(Some(path), &picture, 0));
        }
        Out::Folder(folder) => {
            for shot in 0..shots.all.len() {
                let label = shots.label(shot);
                let name = file_name([&shots.all[shot].name[..], &label].into_iter());
                let mut path = folder.join(format!("{name}.png"));
                // Different labels can have the same letters in them, and long ones the same beginning.
                let mut count = 1;
                while made
                    .iter()
                    .any(|file: &File| file.path.as_ref() == Some(&path))
                {
                    count += 1;
                    path = folder.join(format!("{name}-{count}.png"));
                }
                let picture = shots.single(shot, scale);
                write(&path, &picture.png())?;
                made.push(File::new(Some(path), &picture, shot));
            }
        }
    }
    output.answer(&Rendered::new(&shots, made))
}

/// Where pictures go that nobody has named: a folder of the package that Git leaves alone.
pub(super) fn usual_folder(workspace: &Workspace) -> PathBuf {
    let package = workspace.package();
    match package.manifest {
        Some(_) => package.folder.join(".mosaic"),
        None => std::env::temp_dir().join("mosaic"),
    }
}

/// The most bytes that a name for a file gets from what is on it.
const LONG: usize = 120;

/// `Mail-message-1`: a name for a file on every system.
pub(super) fn file_name<'a>(parts: impl Iterator<Item = &'a str>) -> String {
    let mut name = String::new();
    for part in parts.flat_map(|part| part.split(|c: char| !c.is_alphanumeric() && c != '.')) {
        if !name.is_empty() && !part.is_empty() {
            name.push('-');
        }
        name.push_str(part);
    }
    // Systems have at most 255 bytes for a name.
    while name.len() > LONG {
        name.pop();
    }
    name
}

/// Writes a picture at once: whoever looks at it sees the old one or the new one.
pub(super) fn write(path: &Path, picture: &[u8]) -> Result<(), Failure> {
    let failed = |error: io::Error| {
        let reason = files::describe(&error);
        Failure::tool(format!("{} can't be written: {reason}", files::shown(path)))
    };
    if let Some(folder) = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        && !folder.is_dir()
    {
        fs::create_dir_all(folder).map_err(failed)?;
        if folder.ends_with(".mosaic") {
            fs::write(folder.join(".gitignore"), "*\n").map_err(failed)?;
        }
    }
    let new = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = fs::write(&new, picture).and_then(|()| fs::rename(&new, path));
    result.map_err(|error| {
        let _ = fs::remove_file(&new);
        failed(error)
    })
}
