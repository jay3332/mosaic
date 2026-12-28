//! `mosaic states`.

use mosaic_tools::states::States;
use mosaic_tools::{Exit, Failure, stage};

use super::seeing;
use crate::arguments::Call;
use crate::output::Output;

pub fn states(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let form = call.value("as");
    if output.json && form.is_some() {
        let failure = Failure::usage("the answer can't be a drawing and JSON");
        return Err(failure.hint("Leave out `--as` or `--json`."));
    }
    let (workspace, subject) = stage::open(call.names().first().map(String::as_str))?;
    let states = match States::of(&workspace, &subject) {
        Ok(states) => states,
        Err(refusal) => return seeing::refused(refusal, &workspace, output),
    };
    match form.as_deref() {
        // An empty drawing would tell nobody why it is empty.
        _ if states.graph.states.is_empty() => return output.answer(&states),
        None => return output.answer(&states),
        Some("dot") => output.write(&states.graph.to_dot())?,
        Some(_) => output.write(&states.graph.to_mermaid())?,
    }
    Ok(Exit::Fine)
}
