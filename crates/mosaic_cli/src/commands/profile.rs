//! `mosaic profile`.

use mosaic_tools::profile::Profile;
use mosaic_tools::{Exit, Failure, stage};

use super::{seeing, trying};
use crate::arguments::Call;
use crate::output::Output;

pub fn profile(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let (what, steps) = trying::told(call)?;
    let around = seeing::one_window(call, "a program is measured")?;
    let (workspace, subject) = stage::open(what.as_deref())?;
    match Profile::of(&workspace, &subject, &around, &steps) {
        Ok(mut profile) => {
            profile.shows_all = call.has("all");
            output.answer(&profile)
        }
        Err(refusal) => seeing::refused(refusal, &workspace, output),
    }
}
