//! `mosaic build`.

use std::path::PathBuf;

use mosaic_tools::build::Options;
use mosaic_tools::{Exit, Failure};

use crate::arguments::Call;
use crate::output::Output;

pub fn build(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let options = Options {
        target: call.value("target"),
        optimize: call.value("optimize"),
        out: call.value("out").map(PathBuf::from),
        develop: call.has("develop"),
    };
    output.answer(&mosaic_tools::build::build(&call.path(), &options)?)
}
