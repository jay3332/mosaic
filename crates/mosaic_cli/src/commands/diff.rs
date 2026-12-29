//! `mosaic diff`.

use std::path::PathBuf;

use mosaic_tools::diff::{Diff, Options};
use mosaic_tools::{Exit, Failure, Workspace};

use super::seeing;
use crate::arguments::Call;
use crate::output::Output;

pub fn diff(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let place = call.value("in").map_or(".".into(), PathBuf::from);
    output.show_progress();
    let workspace = Workspace::open(&place)?;
    let mut options = Options {
        component: call.value("component"),
        ..Options::default()
    };
    if let Some(since) = call.names().first() {
        options.since.clone_from(since);
    }
    match Diff::of(&workspace, &options) {
        Ok(diff) => output.answer(&diff),
        Err(refusal) => seeing::refused(refusal, &workspace, output),
    }
}
