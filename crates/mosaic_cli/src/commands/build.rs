//! `mosaic build`.

use std::io::{IsTerminal, stderr};
use std::path::PathBuf;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use mosaic_tools::build::{Ended, Options};
use mosaic_tools::{Exit, Failure};

use crate::arguments::Call;
use crate::output::Output;

/// After this time, people wonder whether anything happens.
const PATIENCE: Duration = Duration::from_secs(5);

/// The same where nobody looks at a terminal: whoever waits there, such as an agent, may give up at some time and has to know that
/// this is no mistake.
const LONG_PATIENCE: Duration = Duration::from_secs(20);

pub fn build(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let options = Options {
        keeps_state: false,
        target: call.value("target"),
        optimize: call.value("optimize"),
        out: call.value("out").map(PathBuf::from),
        develop: call.has("develop"),
        explain: call.has("explain-size"),
        base: call.value("base"),
        max_script: call.value("max-script"),
        offline: call.has("offline"),
        library: call.has("lib"),
        #[cfg(feature = "quick")]
        quick: call.has("quick"),
    };
    // Who sees each step doesn't need to be told.
    let is_shown = output.show_progress();
    let (done, wait) = channel::<()>();
    if !output.json && !output.quiet && !is_shown {
        let patience = match stderr().is_terminal() {
            true => PATIENCE,
            false => LONG_PATIENCE,
        };
        thread::spawn(move || {
            if wait.recv_timeout(patience) == Err(RecvTimeoutError::Timeout) {
                eprintln!(
                    "Still building. The first program for a system takes some minutes, because what all programs share is compiled."
                );
            }
        });
    }
    let ended = mosaic_tools::build::build(&call.path(), &options);
    drop(done);
    let ended = ended?;
    let exit = output.answer(&ended)?;
    if let Ended::Built(built) = &ended {
        output.summary(&built.steps);
    }
    Ok(exit)
}
