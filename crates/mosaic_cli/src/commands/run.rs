//! `mosaic run`.

use mosaic_preview::{Run, Target};
use mosaic_tools::stage::{Setting, Surroundings};
use mosaic_tools::{Exit, Failure};

use super::seeing;
use crate::arguments::{Call, Opt, Value};
use crate::output::Output;

/// Its options. Of those for what is around a program, it has the ones that make sense for a real window.
pub const OPTIONS: [Opt; 11] = [
    Opt {
        name: "target",
        letter: Some('t'),
        about: "Where it runs. Without it, in a window, or in the terminal if the program is only made for that. `device` shows it in a window as the display of a small device does",
        value: Some(Value::Choice(Target::NAMES)),
    },
    Opt {
        name: "port",
        letter: None,
        about: "The port for `--target web`. Without it, a free one from 4400 on",
        value: Some(Value::Word("number", Vec::new)),
    },
    Opt {
        name: "hidden",
        letter: None,
        about: "Shows it to nobody but tools: `mosaic tree`, `try`, `render` and `state`. It needs no display then",
        value: None,
    },
    Opt {
        about: "Values for properties: '{\"count\": 3}'. The others get samples",
        ..seeing::option(Setting::PROPS)
    },
    Opt {
        about: "Width and height of the window in px: `390x844`. With `--target device`, those of the display, usually 320x240",
        value: Some(Value::Word("size", crate::complete::sizes)),
        ..seeing::option(Setting::SIZE)
    },
    Opt {
        about: "With dark colors, whatever the system prefers",
        value: None,
        ..seeing::option(Setting::DARK)
    },
    Opt {
        about: "A theme in place of that of the app",
        ..seeing::option(Setting::THEME)
    },
    Opt {
        about: "The language of the person: `de`, `pt-BR`",
        ..seeing::option(Setting::LOCALE)
    },
    seeing::option(Setting::RTL),
    seeing::option(Setting::REDUCED_MOTION),
    seeing::option(Setting::WITH),
];

pub fn run(call: &Call, _: &mut Output) -> Result<Exit, Failure> {
    let given = call
        .options()
        .filter(|(name, _)| Setting::ALL.iter().any(|s| s.name == *name));
    let given: Vec<(&str, String)> = given.collect();
    let mut all = Surroundings::read(given.iter().map(|(name, value)| (*name, value.as_str())))?;
    let around = all.remove(0);
    if !all.is_empty() {
        return Err(Failure::usage(
            "a window has one size, one theme and one language at a time",
        ));
    }
    let port = call.value("port").map(|text| {
        text.parse().map_err(|_| {
            Failure::usage("`--port` has to be a number from 0 to 65535")
                .hint("Without it, a free one is taken, from 4400 on.")
        })
    });
    let run = Run {
        port: port.transpose()?,
        what: call.names().into_iter().next(),
        target: call.value("target").and_then(|name| Target::named(&name)),
        dark: call.has("dark").then_some(true),
        language: call.has("locale").then(|| around.language.clone()),
        around,
        json: call.json,
        color: call.color,
        is_hidden: call.has("hidden"),
        arguments: call.for_program(),
    };
    crate::on_main_thread(move || mosaic_preview::run(run))
}
