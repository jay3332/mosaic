//! Commands that show a program without a window: `tree`, and what `render` has in common with it.
//!
//! What they have in common is here too: finding what to show, and the options for what is around it. To add such a command, take
//! [`options`], [`WHAT`], [`open`] and [`surroundings`], and give a [`Refusal`] to [`refused`].

use mosaic_tools::stage::{self, Refusal, Seen, Setting, Subject, Surroundings};
use mosaic_tools::{Exit, Failure, Workspace};

use crate::arguments::{Argument, Call, Opt, Value};
use crate::complete;
use crate::output::Output;

/// What is shown.
pub const WHAT: Argument = Argument {
    name: "what",
    about: "A file, a component or `file.mos:Component`, or an address of the app such as `/users/1`. Without it, the app",
    value: Value::PathOr("what", complete::components),
    needed: false,
    many: false,
};

/// How many options there are for what is around a program.
pub const AROUND: usize = Setting::ALL.len();

/// The options of a command that shows a program: its own, and then those for what is around it. `M` is [`AROUND`] more than `N`.
pub const fn options<const N: usize, const M: usize>(own: [Opt; N]) -> [Opt; M] {
    assert!(M == N + AROUND, "the number of options is wrong");
    let mut all = [option(Setting::ALL[0]); M];
    let mut at = 0;
    while at < M {
        all[at] = if at < N {
            own[at]
        } else {
            option(Setting::ALL[at - N])
        };
        at += 1;
    }
    all
}

/// The option for one thing around a program.
pub const fn option(setting: Setting) -> Opt {
    let value = match setting.value {
        None if is(setting, Setting::DARK) => Some(Value::Maybe("both")),
        None => None,
        Some(name) if is(setting, Setting::AFTER) => Some(Value::Each(name)),
        Some(name) if is(setting, Setting::THEME) => Some(Value::Several(name, complete::themes)),
        Some(name) if is(setting, Setting::SIZE) => Some(Value::Several(name, complete::sizes)),
        Some(name) if is(setting, Setting::WITH) => Some(Value::Several(name, complete::stand_ins)),
        Some(name)
            if is(setting, Setting::PROPS)
                || is(setting, Setting::LOCALE)
                || is(setting, Setting::TEXT_SCALE) =>
        {
            Some(Value::Several(name, Vec::new))
        }
        Some(name) => Some(Value::Word(name, Vec::new)),
    };
    Opt {
        name: setting.name,
        letter: None,
        about: setting.about,
        value,
    }
}

/// Whether two settings are the same one. Texts can't be compared in a constant.
const fn is(a: Setting, b: Setting) -> bool {
    let (a, b) = (a.name.as_bytes(), b.name.as_bytes());
    let mut at = 0;
    while at < a.len() && at < b.len() {
        if a[at] != b[at] {
            return false;
        }
        at += 1;
    }
    a.len() == b.len()
}

/// The program and what to show of it.
pub fn open(call: &Call) -> Result<(Workspace, Subject), Failure> {
    stage::open(call.names().first().map(String::as_str))
}

/// What the options say about what is around the program: several for several sizes, or for light and dark.
pub fn surroundings(call: &Call) -> Result<Vec<Surroundings>, Failure> {
    let given = call
        .options()
        .filter(|(name, _)| Setting::ALL.iter().any(|s| s.name == *name));
    let given: Vec<(&str, String)> = given.collect();
    Surroundings::read(given.iter().map(|(name, value)| (*name, value.as_str())))
}

/// The same for a command that needs one window: `doing` is what it does there, for the message.
pub fn one_window(call: &Call, doing: &str) -> Result<Surroundings, Failure> {
    match &surroundings(call)?[..] {
        [one] => Ok(one.clone()),
        many => {
            let failure = Failure::usage(format!(
                "{doing} in one window, and these are {}",
                many.len()
            ));
            Err(failure.hint("Give one `--size`, and `--dark` without `both`."))
        }
    }
}

/// Says why something can't be shown.
pub fn refused(
    refusal: Refusal,
    workspace: &Workspace,
    output: &mut Output,
) -> Result<Exit, Failure> {
    match refusal {
        Refusal::Failure(failure) => Err(failure),
        Refusal::Errors(view) => output.answer(&workspace.report(view)),
    }
}

pub fn tree(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let all = surroundings(call)?;
    let (workspace, subject) = open(call)?;
    match Seen::look(&workspace, &subject, &all) {
        Ok(mut seen) => {
            seen.with_places = call.has("source");
            output.answer(&seen)
        }
        Err(refusal) => refused(refusal, &workspace, output),
    }
}
