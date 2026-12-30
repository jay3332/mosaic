//! This computer, as programs see it: `mosaic_tools::run::system`, and what the window and the terminal add to it.

use std::path::PathBuf;
use std::sync::Arc;

use mosaic_interp::Code;
use mosaic_interp::platform::{
    Answer, FileFailure, Located, NoLocation, NotAwake, Request, Sharing,
};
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
    /// Whether whoever shows the program shows its messages, too.
    pub shows_messages: bool,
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
            shows_messages: self.shows_messages,
            wake: Arc::new(move || ring(&bell)),
        };
        System::new(around, program, desk)
    }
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
        Request::Location(_) => Answer::Location(Located::Not(NoLocation::Unsupported)),
        Request::KeepAwake { .. } => Answer::NotAwake(NotAwake::Unsupported),
        Request::ChooseFiles { .. } => {
            tell::note("A program in a terminal can't let anybody choose files.");
            Answer::Files(Vec::new())
        }
        Request::ChooseFolder | Request::ChoosePlace(_) => {
            tell::note("A program in a terminal can't let anybody choose a folder or a place.");
            Answer::Files(Vec::new())
        }
        Request::SaveAs(..) => {
            tell::note("A program in a terminal can't ask where to save.");
            Answer::Agreed(false)
        }
        Request::ReadPicture => Answer::Bytes(Err(FileFailure::NotFound)),
        Request::ReadClipboard | Request::ReadInput | Request::MenuChoice { .. } => {
            Answer::Text(None)
        }
        Request::Foreign { function, .. } => {
            Answer::Foreign(Err(function.missing(Code::Unsupported)))
        }
        _ => Answer::Agreed(false),
    }
}
