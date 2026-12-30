//! Commands about programs that are running: `apps`, `state` and `log`. `tree`, `render` and `try` take one where they take a component.

use mosaic_tools::live::{self, Meant, Running};
use mosaic_tools::stage::{Attempt, Lines, Play, Stage, States, Steps};
use mosaic_tools::{Exit, Failure};

use super::seeing;
use crate::arguments::Call;
use crate::output::Output;

pub fn apps(_: &Call, output: &mut Output) -> Result<Exit, Failure> {
    output.answer(&Running::look()?)
}

pub fn state(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let words = call.names();
    let what = words.first().map(String::as_str);
    let rest = words.get(1..).unwrap_or_default();
    let (sets, names): (Vec<&String>, Vec<&String>) =
        rest.iter().partition(|word| word.contains('='));
    let name = match names[..] {
        [] => None,
        [name] => Some(name.as_str()),
        [_, other, ..] => {
            let failure = Failure::usage(format!("`{other}` is one name too many"));
            return Err(failure.hint("Name one component, and write each state to set in quotes: `mosaic state 1 Board 'filter = .mine'`."));
        }
    };
    match live::open(what, call.has("live"))? {
        Meant::Running(mut program) => {
            seeing::has_its_own(call)?;
            if sets.is_empty() {
                return output.answer(&States::of(&mut program, name.unwrap_or_default())?);
            }
            let mut steps = Steps::default();
            for set in sets {
                steps.all.extend(States::set(&mut program, name, set)?.all);
            }
            let attempt = Attempt::running(program, None).map_err(live::failure)?;
            set(attempt, &steps, output)
        }
        Meant::Stage(workspace, subject) => {
            let around = seeing::one(call)?;
            let play = match Play::new(&workspace, &subject, &around) {
                Ok(play) => play,
                Err(refusal) => return seeing::refused(refusal, &workspace, output),
            };
            let mut stage = Stage::of(play)?;
            if sets.is_empty() {
                return output.answer(&States::of(&mut stage, name.unwrap_or_default())?);
            }
            let mut steps = Steps::default();
            for set in sets {
                steps.all.extend(States::set(&mut stage, name, set)?.all);
            }
            set(Attempt::on(stage), &steps, output)
        }
    }
}

pub fn log(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let since = call.value("since").map(|text| Lines::since(&text));
    let since = since.transpose()?;
    let names = call.names();
    let what = names.first().map(String::as_str);
    match live::open(what, call.has("live"))? {
        Meant::Running(mut program) => output.answer(&Lines::of(&mut program, since)?),
        Meant::Stage(..) => {
            let failure = Failure::usage("only a program that is running has a log");
            Err(failure.hint(
                "`mosaic apps` lists those, and `mosaic try` says what each action changes in one that isn't running.",
            ))
        }
    }
}

/// Sets states, and says what comes of it.
fn set<P: mosaic_live::Program>(
    mut attempt: Attempt<P>,
    steps: &Steps,
    output: &mut Output,
) -> Result<Exit, Failure> {
    attempt.act_all(steps, false);
    output.answer(&attempt.end())
}
