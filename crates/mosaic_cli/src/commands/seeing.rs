//! Commands that show a program: `tree`, and what others have in common with it.
//!
//! All of them take something that is shown by itself, without a window, or a program that is running. Finding which one is meant is here, and
//! the options for what is around it. To add such a command, take [`options`], [`WHAT`], [`open`] and [`surroundings`], give a [`Refusal`] to
//! [`refused`], and ask [`has_its_own`] for a program that is running.

use mosaic_tools::live::{self, Meant};
use mosaic_tools::stage::{self, Refusal, Seen, Setting, Surroundings};
use mosaic_tools::{Exit, Failure, Workspace};

use crate::arguments::{Argument, Call, Opt, Value};
use crate::complete;
use crate::output::Output;

/// What is shown.
pub const WHAT: Argument = Argument {
    name: "what",
    about: "A file, a component or `file.mos:Component`, or an address of the app such as `/users/1`. Without it, the app. A number or a \
            name of `mosaic apps` is a program that is running",
    value: Value::PathOr("what", complete::components),
    needed: false,
    many: false,
};

/// Says that a program is meant that is running.
pub const LIVE: Opt = Opt {
    name: "live",
    letter: None,
    about: "The program that is running and was started from this file or folder, or from here",
    value: None,
};

/// Says that a test is meant.
pub const TEST: Opt = Opt {
    name: "test",
    letter: None,
    about: "What this test has on the screen at its end, or where it fails: its name, or a part that no other has",
    value: Some(Value::Word("name", complete::tests)),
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

/// The program that is meant, or the test in it.
pub fn open(call: &Call) -> Result<Meant, Failure> {
    let words = call.names();
    let what = words.first().map(String::as_str);
    let Some(test) = call.value(TEST.name) else {
        return live::open(what, call.has(LIVE.name));
    };
    if call.has(LIVE.name) || what.is_some_and(live::is_number) {
        let message = "a test runs by itself, and not in a program that is running";
        return Err(Failure::usage(message).hint("Leave out what names the program."));
    }
    let (workspace, subject) = stage::open_test(what, &test)?;
    Ok(Meant::Stage(Box::new(workspace), subject))
}

/// A program that is running has its own window, colors and language, so nobody can ask for others.
pub fn has_its_own(call: &Call) -> Result<(), Failure> {
    let settings = Setting::ALL.iter().map(|setting| setting.name);
    let mut given = settings.filter(|name| call.has(name));
    let Some(name) = given.find(|name| *name != Setting::SCALE.name) else {
        return Ok(());
    };
    let failure = Failure::usage(format!(
        "`--{name}` is for something that is shown by itself, and this program is running"
    ));
    Err(failure.hint(match name {
        "after" => "`mosaic try` does something with it.",
        "size" => "`mosaic try 1 'resize 390x844'` makes its window that large.",
        _ => "`mosaic run` can start it with other surroundings.",
    }))
}

/// What the options say if there can be only one of each.
pub fn one(call: &Call) -> Result<Surroundings, Failure> {
    one_window(call, "a program is tried")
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
    let seen = match open(call)? {
        Meant::Running(mut program) => {
            has_its_own(call)?;
            Seen::running(&mut program, None).map_err(live::failure)
        }
        Meant::Stage(workspace, subject) => match Seen::look(&workspace, &subject, &all) {
            Ok(seen) => Ok(seen),
            Err(refusal) => return refused(refusal, &workspace, output),
        },
    };
    let mut seen = seen?;
    seen.with_places = call.has("source");
    output.answer(&seen)
}
