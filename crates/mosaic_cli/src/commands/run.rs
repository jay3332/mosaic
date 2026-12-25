//! `mosaic run`.

use mosaic_tools::run::Turn;
use mosaic_tools::{Answer, Exit, Failure, Style, Workspace};

use crate::arguments::Call;
use crate::output::Output;

/// Where programs can run, the usual place first.
pub const TARGETS: &[&str] = &["terminal", "web"];

pub fn run(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let workspace = Workspace::open(&call.path())?;
    if call.value("target").as_deref() == Some("web") {
        return in_browser(call, workspace);
    }
    if call.has("port") {
        return Err(Failure::usage("`--port` is for pages").hint("Add `--target web`."));
    }
    let ended = mosaic_tools::run::in_terminal(workspace)?;
    if output.json {
        return output.answer(&ended);
    }
    // On standard output, there may be a picture of the program.
    eprint!("{}", ended.text(Style::for_stderr(call.color)));
    Ok(ended.exit())
}

/// Gives a page to browsers until somebody ends the tool.
fn in_browser(call: &Call, workspace: Workspace) -> Result<Exit, Failure> {
    let port = match call.value("port") {
        None => None,
        Some(text) => Some(text.parse().map_err(|_| {
            Failure::usage("`--port` has to be a number from 0 to 65535")
                .hint("Without it, a free one is taken, from 4400 on.")
        })?),
    };
    let style = Style::for_stderr(call.color);
    let tell = |turn| match turn {
        Turn::Open(address) => {
            eprintln!("{} {address}", style.good("Open"));
            eprintln!("{}", style.dim("It follows your changes. Ctrl+C ends it."));
        }
        Turn::New(time) => eprintln!("{} in {:.2} s", style.good("Changed"), time.as_secs_f64()),
        Turn::Same => {}
        Turn::Wrong(text) => eprint!("{text}"),
    };
    match mosaic_tools::run::in_browser(workspace, port, style, tell)? {}
}
