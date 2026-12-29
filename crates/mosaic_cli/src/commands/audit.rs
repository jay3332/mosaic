//! `mosaic audit`.

use std::io::ErrorKind;
use std::{fs, io};

use mosaic_tools::audit::{audit as look, is_ours, place as place_of};
use mosaic_tools::files::{describe, replace, shown};
use mosaic_tools::{Exit, Failure, Workspace};

use super::seeing::refused;
use crate::arguments::Call;
use crate::output::Output;

pub fn audit(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.show_progress();
    let workspace = Workspace::open(&call.path())?;
    // A file that belongs to no package gets no other files beside it.
    let place = place_of(&workspace);
    let given = match &place {
        Some(place) => match fs::read_to_string(place) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            Err(error) => return Err(failed("read", place, &error)),
        },
        None => String::new(),
    };
    if !given.is_empty() && !is_ours(&given) {
        let message = "`audit.md` is there already, and `mosaic audit` hasn't written it";
        return Err(Failure::usage(message).hint("Give that file another name."));
    }
    let mut known = match look(&workspace, &given, call.has("complete")) {
        Ok(known) => known,
        Err(refusal) => return refused(refusal, &workspace, output),
    };
    for (name, text) in known.files() {
        let Some(place) = place.as_ref().map(|page| page.with_file_name(name)) else {
            continue;
        };
        // Whoever keeps it in a repository sees only what has changed.
        if fs::read_to_string(&place).is_ok_and(|old| old == text) {
            continue;
        }
        let written = match place.exists() {
            true => replace(&place, text.as_bytes()),
            false => fs::write(&place, text),
        };
        written.map_err(|error| failed("written", &place, &error))?;
        known.written.push(name);
    }
    output.answer(&known)
}

fn failed(what: &str, place: &std::path::Path, error: &io::Error) -> Failure {
    Failure::tool(format!(
        "`{}` can't be {what}: {}",
        shown(place),
        describe(error)
    ))
}
