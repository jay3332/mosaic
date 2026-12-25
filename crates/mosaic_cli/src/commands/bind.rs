//! `mosaic bind`.

use mosaic_tools::{Answer, Exit, Failure, Style};

use crate::arguments::{Call, Opt, Value};
use crate::output::Output;

const fn several(name: &'static str, value: &'static str, about: &'static str) -> Opt {
    Opt {
        name,
        letter: None,
        about,
        value: Some(Value::Several(value, Vec::new)),
    }
}

/// They are read by [`mosaic_tools::bind`].
pub const OPTIONS: [Opt; 13] = [
    Opt {
        name: "out",
        letter: Some('o'),
        about: "A new file for the declarations",
        value: Some(Value::Path),
    },
    several("only", "names", "Only these, and the types that they need"),
    several("without", "names", "Not these"),
    several(
        "link",
        "library",
        "For C: what the program links, such as `z` for zlib",
    ),
    several("include", "folder", "For C: where headers are"),
    several(
        "define",
        "name=value",
        "For C: macros that are there before the header is read",
    ),
    several(
        "close",
        "type=function",
        "For C: what closes a handle, such as `sqlite3=sqlite3_close_v2`",
    ),
    Opt {
        name: "compiler",
        letter: None,
        about: "For C: the compiler, if it isn't the one of the system",
        value: Some(Value::Word("command", Vec::new)),
    },
    Opt {
        name: "target",
        letter: None,
        about: "For C: another system, such as `aarch64-linux-gnu`",
        value: Some(Value::Word("system", Vec::new)),
    },
    Opt {
        name: "project",
        letter: None,
        about: "For npm: the folder with `node_modules`. Without it, the current folder and those above it",
        value: Some(Value::Folder),
    },
    several(
        "pure",
        "names",
        "Promises that these functions change nothing and always give the same for the same arguments",
    ),
    several(
        "needs",
        "names=service",
        "The service that functions need, such as `sqlite3_open*=files`",
    ),
    Opt {
        name: "docs",
        letter: None,
        about: "How much of the documentation is taken over. Without it, `short`",
        value: Some(Value::Choice(&["none", "short", "full"])),
    },
];

pub fn bind(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let options = call.options();
    let options = options.map(|(name, value)| format!("--{name}={value}"));
    let declared = mosaic_tools::bind::bind(options.chain(call.names()))?;
    if output.json || declared.place.is_some() {
        return output.answer(&declared);
    }
    // Standard output is for the declarations, so that they can go into a file or another program.
    output.write(&declared.bound.text)?;
    eprint!("{}", declared.text(Style::for_stderr(call.color)));
    Ok(declared.exit())
}
