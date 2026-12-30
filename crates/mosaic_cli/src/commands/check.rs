//! `mosaic check` and `mosaic fix`.

use std::path::Path;
use std::time::Duration;
use std::{env, io};

use mosaic_tools::files::describe;
use mosaic_tools::fix::{FixReport, fix as fix_all};
use mosaic_tools::watch::Watcher;
use mosaic_tools::{Exit, Failure, View, Workspace};

use crate::arguments::Call;
use crate::output::Output;

/// Clears the screen and what was above it, so that the first problem is always in the same place.
const CLEAR: &str = "\x1b[H\x1b[2J\x1b[3J";

pub fn check(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    if call.has("edited") {
        return edited(output);
    }
    let limit = limit(call)?;
    let path = call.path();
    output.show_progress();
    let mut workspace = Workspace::open(&path)?;
    again(call, output, &mut workspace, |workspace, output| {
        output.answer(&workspace.report(view(workspace, &path, limit)).with_limit())
    })
}

/// Gives an answer, and with `--watch` another one after each change of the files.
pub fn again(
    call: &Call,
    output: &mut Output,
    workspace: &mut Workspace,
    answer: impl Fn(&Workspace, &mut Output) -> Result<Exit, Failure>,
) -> Result<Exit, Failure> {
    let mut watcher = call.has("watch").then(|| Watcher::for_workspace(workspace));
    let mut is_first = true;
    loop {
        let exit = match answer(workspace, output) {
            // What was asked for can be gone for a while, such as a test that gets another name.
            Err(failure) if !is_first => output.failure(&failure),
            answered => answered?,
        };
        is_first = false;
        let Some(watcher) = &mut watcher else {
            return Ok(exit);
        };
        if !output.json {
            let stop = output.style.dim(&format!(
                "{} again when a file changes. Ctrl+C stops it.",
                match call.command {
                    Some(command) if command.name == "test" => "Tests",
                    Some(command) if command.name == "prove" => "Proves",
                    _ => "Checks",
                }
            ));
            output.write(&format!("\n{stop}\n"))?;
        }
        if output.closed {
            return Ok(exit);
        }
        while !wait(workspace, watcher, output)? {}
        if output.style.width.is_some() && !output.json {
            output.write(CLEAR)?;
        }
        output.show_progress();
    }
}

/// Answers a program for agents, which has changed a file. Problems are no failure of its hook.
fn edited(output: &mut Output) -> Result<Exit, Failure> {
    let failed = |error| {
        Failure::tool(format!(
            "standard input can't be read: {}",
            describe(&error)
        ))
    };
    let event = io::read_to_string(io::stdin()).map_err(failed)?;
    let folder = env::current_dir().map_err(failed)?;
    output.write(&mosaic_mcp::edited(&event, &folder)?)?;
    Ok(Exit::Fine)
}

/// Waits for a change, and gives whether something is different now.
fn wait(
    workspace: &mut Workspace,
    watcher: &mut Watcher,
    output: &mut Output,
) -> Result<bool, Failure> {
    if watcher
        .wait(Some(Duration::from_secs(3600)), &|| true)
        .is_empty()
    {
        return Ok(false);
    }
    match workspace.refresh() {
        Ok(has_changed) => {
            watcher.follow(workspace);
            Ok(has_changed)
        }
        // The package is gone. It may come back, as it does when somebody goes to another commit.
        Err(failure) => {
            output.failure(&failure);
            Ok(false)
        }
    }
}

pub fn fix(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let limit = limit(call)?;
    let path = call.path();
    output.show_progress();
    let mut workspace = Workspace::open(&path)?;
    let fixes = fix_all(&mut workspace, call.has("all"))?;
    let rest = workspace
        .report(view(&workspace, &path, limit))
        .with_limit();
    output.answer(&FixReport { fixes, rest, limit })
}

/// What was asked for comes first.
fn view(workspace: &Workspace, path: &Path, limit: usize) -> View {
    let first = if path.is_file() {
        workspace.file_at(path)
    } else {
        None
    };
    View { limit, first }
}

/// How many problems somebody wants to see.
pub fn limit(call: &Call) -> Result<usize, Failure> {
    match call.value("limit") {
        None => Ok(View::default().limit),
        Some(all) if all == "all" => Ok(usize::MAX),
        Some(number) => number.parse().map_err(|_| {
            Failure::usage(format!("`--limit` can't be `{number}`"))
                .hint("Give a number, or `all`.")
        }),
    }
}
