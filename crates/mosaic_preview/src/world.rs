//! This computer, as programs see it: `mosaic_tools::run::system`, and what the window and the terminal add to it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mosaic_interp::platform::{Answer, Request, Sharing};
use mosaic_interp::{Code, Str};
use mosaic_ir::Program;
use mosaic_tools::run::system::{Around, Desk, System};

use crate::source::{Bell, ring};
use crate::tell;

/// Where programs run: what is the same for each one that starts here.
#[derive(Clone)]
pub struct Place {
    /// What `system.platform()` gives.
    pub name: &'static str,
    /// The language of the person.
    pub language: String,
    /// Where the paths of files begin, if not in the folder of the program.
    pub files_in: Option<PathBuf>,
    /// Whether nothing is heard.
    pub is_silent: bool,
    /// Rings when something has finished.
    pub bell: Bell,
}

impl Place {
    /// This computer for a program that keeps its things in `folder`.
    pub fn system(&self, program: &Program, folder: PathBuf, desk: Desk) -> System {
        let bell = self.bell.clone();
        let around = Around {
            name: self.name,
            language: self.language.clone(),
            utc_offset: mosaic_tui::utc_offset,
            folder,
            files_in: self.files_in.clone(),
            is_silent: self.is_silent,
            // The time of a session begins with it.
            ago: 0.0,
            wake: Arc::new(move || ring(&bell)),
        };
        System::new(around, program, desk)
    }
}

/// Files that the person chose or dropped: names, media types and contents.
pub fn read_all(paths: &[PathBuf]) -> Vec<(Str, Str, Vec<u8>)> {
    let read = |path: &PathBuf| match fs::read(path) {
        Ok(data) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            Some((Str::new(&name), Str::new(""), data))
        }
        Err(why) => {
            tell::note(&format!("{}: {why}", path.display()));
            None
        }
    };
    paths.iter().filter_map(read).collect()
}

/// Writes a file in one step: whoever reads it finds the old content or the new one.
pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    // A link stays one.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.new", std::process::id()));
    let new = path.with_file_name(name);
    let done = fs::write(&new, data).and_then(|()| {
        if let Ok(old) = fs::metadata(path) {
            fs::set_permissions(&new, old.permissions())?;
        }
        fs::rename(&new, path)
    });
    done.inspect_err(|_| drop(fs::remove_file(&new)))
}

/// What is shared, for a system that has no other way than the clipboard.
pub fn shared_text(text: &str, url: &str) -> String {
    match (text.is_empty(), url.is_empty()) {
        (false, false) => format!("{text}\n{url}"),
        (true, _) => url.to_owned(),
        (_, true) => text.to_owned(),
    }
}

/// The answer to something that nobody can do for a program that `mosaic run` shows. What is shared is on the clipboard.
pub fn refused(request: &Request) -> Answer {
    match request {
        Request::Share { .. } => Answer::Shared(Sharing::Copied),
        Request::ChooseFiles { .. } => {
            tell::note("A program in a terminal can't let anybody choose files.");
            Answer::Files(Vec::new())
        }
        Request::SaveAs(..) => {
            tell::note("A program in a terminal can't ask where to save.");
            Answer::Agreed(false)
        }
        Request::ReadClipboard | Request::ReadInput => Answer::Text(None),
        Request::Foreign { function, .. } => {
            Answer::Foreign(Err(function.missing(Code::Unsupported)))
        }
        _ => Answer::Agreed(false),
    }
}
