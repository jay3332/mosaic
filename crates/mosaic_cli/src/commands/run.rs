//! `mosaic run`.

use mosaic_tools::{Answer, Exit, Failure, Style, Workspace};

use crate::arguments::Call;
use crate::output::Output;

/// Where programs can run, the usual place first.
pub const TARGETS: &[&str] = &["terminal"];

pub fn run(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let ended = mosaic_tools::run::in_terminal(Workspace::open(&call.path())?)?;
    if output.json {
        return output.answer(&ended);
    }
    // On standard output, there may be a picture of the program.
    eprint!("{}", ended.text(Style::for_stderr(call.color)));
    Ok(ended.exit())
}
