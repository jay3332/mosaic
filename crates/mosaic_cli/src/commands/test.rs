//! `mosaic test`.

use std::path::{Path, PathBuf};

use mosaic_base::source::is_code;
use mosaic_tools::{Exit, Failure, Workspace, test as tests};

use super::check::again;
use super::seeing::refused;
use crate::arguments::Call;
use crate::output::Output;

pub fn test(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let (place, filter) = meant(&call.names())?;
    output.show_progress();
    let mut workspace = Workspace::open(place.as_deref().unwrap_or(".".as_ref()))?;
    again(call, output, &mut workspace, |workspace, output| {
        let tested = tests::run(workspace, place.as_deref(), filter.as_deref());
        match tested {
            Ok(tested) => output.answer(&tested),
            Err(refusal) => refused(refusal, workspace, output),
        }
    })
}

/// The place and the filter. One word alone can be either.
fn meant(words: &[String]) -> Result<(Option<PathBuf>, Option<String>), Failure> {
    match words {
        [] => Ok((None, None)),
        [only] if is_place(only) => Ok((Some(only.into()), None)),
        [only] => Ok((None, Some(only.clone()))),
        [place, filter, ..] if is_place(place) => Ok((Some(place.into()), Some(filter.clone()))),
        [first, second, ..] => Err(
            Failure::usage(format!("there is no file or folder `{first}`")).hint(format!(
                "A filter with spaces needs quotes: `mosaic test \"{first} {second}\"`."
            )),
        ),
    }
}

/// Whether a word is a path, or was meant as one.
fn is_place(word: &str) -> bool {
    Path::new(word).exists() || is_code(word) || word.contains(['/', '\\']) && !word.contains(' ')
}
