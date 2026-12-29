//! `mosaic prove`.

use mosaic_tools::{Exit, Failure, Workspace};

use super::check::again;
use super::seeing::refused;
use crate::arguments::Call;
use crate::output::Output;

pub fn prove(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let place = call.paths().into_iter().next();
    output.show_progress();
    let mut workspace = Workspace::open(&call.path())?;
    again(
        call,
        output,
        &mut workspace,
        |workspace, output| match mosaic_tools::prove::prove(workspace, place.as_deref()) {
            Ok(proven) => output.answer(&proven),
            Err(refusal) => refused(refusal, workspace, output),
        },
    )
}
