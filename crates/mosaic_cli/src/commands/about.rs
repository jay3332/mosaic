//! Commands that tell something: `outline`, `docs`, `icons`, `explain`, `share`, `doctor` and `help`.

use std::ffi::OsStr;

use mosaic_tools::docs::Library;
use mosaic_tools::doctor::System;
use mosaic_tools::{Exit, Failure, Project, Workspace};

use crate::arguments::{Call, command};
use crate::commands::COMMANDS;
use crate::help::{Overview, Usage};
use crate::output::Output;

pub fn outline(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let path = call.path();
    let workspace = Workspace::open(&path)?;
    let only = if path.is_file() {
        workspace.file_at(&path)
    } else {
        None
    };
    output.answer(&mosaic_tools::outline::outline(&workspace, only))
}

pub fn docs(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let words = call.words();
    // An agent that may run this program often may not open the files of its guides.
    if let Some(guide) = mosaic_mcp::guide(&words)? {
        return output.answer(&guide);
    }
    // Outside of a package, the library is all there is.
    match Workspace::open(".".as_ref()) {
        Ok(workspace) => output.answer(&Library::of(&workspace).answer(&words)?),
        Err(_) => output.answer(&Library::new(&Project::new()).answer(&words)?),
    }
}

pub fn icons(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.answer(&mosaic_tools::icons::icons(&Project::new(), &call.words())?)
}

pub fn explain(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.answer(&mosaic_tools::explain::explain(&call.words())?)
}

pub fn share(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.answer(&mosaic_tools::share::share(&call.path())?)
}

pub fn doctor(_: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.answer(&mosaic_tools::doctor::doctor(&System::here()))
}

pub fn help(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    match call.words().as_str() {
        "" => output.answer(&Overview(COMMANDS)),
        name => output.answer(&Usage(command(COMMANDS, OsStr::new(name))?)),
    }
}
