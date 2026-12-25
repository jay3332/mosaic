//! `mosaic lsp`

use std::io::{self, ErrorKind, IsTerminal};

use mosaic_tools::{Exit, Failure};

use crate::arguments::Call;
use crate::output::Output;

/// Serves an editor until it is done. The protocol wants another code if nobody has asked the server to end.
pub fn lsp(_: &Call, output: &mut Output) -> Result<Exit, Failure> {
    if io::stdin().is_terminal() {
        output.note(
            "This waits for an editor, which starts it by itself. `mosaic help lsp` says more. Ctrl+C stops it.",
        );
    }
    match mosaic_lsp::run(mosaic_preview::memory::give_back) {
        Ok(true) => Ok(Exit::Fine),
        Ok(false) => Ok(Exit::Problem),
        // The editor is gone.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(Exit::Problem),
        Err(error) => {
            let reason = mosaic_tools::files::describe(&error);
            Err(Failure::tool(format!(
                "the connection to the editor is broken: {reason}"
            )))
        }
    }
}
