//! `mosaic search`, `mosaic add`, `mosaic remove` and `mosaic update`, and `mosaic publish-list` for whoever looks after a list.

use std::env;
use std::path::PathBuf;

use mosaic_tools::dependencies::Dependencies;
use mosaic_tools::packages::Found;
use mosaic_tools::publish::publish_list as publish;
use mosaic_tools::{Exit, Failure};

use crate::arguments::Call;
use crate::output::Output;

pub fn search(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.answer(&Found::of(&call.names())?)
}

pub fn add(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let name = call.value("name");
    output.answer(&dependencies(call)?.add(&call.words(), name.as_deref())?)
}

pub fn remove(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.answer(&dependencies(call)?.remove(&names(&call.names()))?)
}

pub fn update(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let newest = call.has("newest");
    output.answer(&dependencies(call)?.update(&names(&call.names()), newest)?)
}

pub fn publish_list(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let folders = call.paths();
    let mosaic = env::current_exe()
        .map_err(|error| Failure::tool(format!("this program can't be found: {error}")))?;
    output.answer(&publish(
        &folders[0],
        &folders[1],
        call.has("any-address"),
        &mosaic,
    )?)
}

/// Those of the package that `--in` names, or of the one around the current folder.
fn dependencies(call: &Call) -> Result<Dependencies, Failure> {
    let folder = call.value("in").map_or(".".into(), PathBuf::from);
    Dependencies::of(&folder)
}

fn names(names: &[String]) -> Vec<&str> {
    names.iter().map(String::as_str).collect()
}
