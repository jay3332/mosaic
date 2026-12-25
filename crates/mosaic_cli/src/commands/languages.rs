//! `mosaic languages`.

use std::path::PathBuf;

use mosaic_tools::languages::{add, languages as all, missing, tidy};
use mosaic_tools::{Exit, Failure, Workspace};

use crate::arguments::Call;
use crate::output::Output;

pub fn languages(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let language = call.names().into_iter().next();
    let (new, is_tidy) = (call.value("add"), call.has("tidy"));
    if let Some(new) = &new
        && (is_tidy || language.is_some())
    {
        return Err(
            Failure::usage("`--add` does one thing, and there is something else with it")
                .hint(format!("Run `mosaic languages --add {new}` alone.")),
        );
    }
    let folder = call.value("in").map_or(".".into(), PathBuf::from);
    let mut workspace = Workspace::open(&folder)?;
    match (new, language) {
        (Some(new), _) => output.answer(&add(&mut workspace, &new)?),
        (None, language) if is_tidy => output.answer(&tidy(&mut workspace, language.as_deref())?),
        (None, Some(language)) => output.answer(&missing(&workspace, &language)?),
        (None, None) => output.answer(&all(&workspace)?),
    }
}
