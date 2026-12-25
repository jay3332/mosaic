//! `mosaic why`.

use mosaic_tools::stage::Steps;
use mosaic_tools::why::{Question, Updates, Why};
use mosaic_tools::{Exit, Failure, stage};

use super::seeing;
use crate::arguments::Call;
use crate::output::Output;

pub fn why(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let words = call.names();
    let around = seeing::one_window(call, "a view is looked at")?;
    if let Some(actions) = call.value("updates") {
        let steps = Steps::read(&actions)?;
        if let Some(word) = words.get(1) {
            let failure = Failure::usage(format!("`{word}` is one word too many for `--updates`"));
            return Err(failure.hint("It is about all views. Name only what is shown."));
        }
        let (workspace, subject) = stage::open(words.first().map(String::as_str))?;
        return match Updates::of(&workspace, &subject, &around, &steps) {
            Ok(updates) => output.answer(&updates),
            Err(refusal) => seeing::refused(refusal, &workspace, output),
        };
    }
    let (workspace, question) = Question::open(&words)?;
    match Why::of(&workspace, &question, &around) {
        Ok(why) => output.answer(&why),
        Err(refusal) => seeing::refused(refusal, &workspace, output),
    }
}
