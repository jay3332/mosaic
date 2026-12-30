//! `mosaic new` and `mosaic fmt`.

use std::io::{self, Read};

use mosaic_tools::format::{check_text, decode, files_of, format_files, format_text};
use mosaic_tools::{Exit, Failure};

use super::check::limit;
use crate::arguments::Call;
use crate::output::Output;

pub fn new(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let template = call.value("template");
    let template = template.as_deref().unwrap_or(mosaic_tools::new::NAMES[0]);
    output.answer(&mosaic_tools::new::new(&call.path(), template)?)
}

pub fn fmt(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let paths = call.paths();
    if paths.iter().any(|path| path.as_os_str() == "-") {
        if paths.len() > 1 {
            return Err(
                Failure::usage("`-` is standard input, and can't stand beside files")
                    .hint("Format them with two commands."),
            );
        }
        return fmt_input(call, output);
    }
    let limit = limit(call)?;
    let mut report = format_files(&files_of(&paths)?, call.has("check"));
    report.limit = Some(limit);
    output.answer(&report)
}

/// Reads a program and writes it formatted, as editors want it.
fn fmt_input(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    const NAME: &str = "<standard input>";
    let limit = limit(call)?;
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes).map_err(|error| {
        let reason = mosaic_tools::files::describe(&error);
        Failure::tool(format!("standard input can't be read: {reason}"))
    })?;
    let text = decode(&bytes)?;
    if !call.has("check")
        && !output.json
        && let Ok(formatted) = format_text(text)
    {
        output.write(&formatted)?;
        return Ok(Exit::Fine);
    }
    let mut report = check_text(NAME, text);
    if call.has("check") || output.json {
        report.limit = Some(limit);
        return output.answer(&report);
    }
    // Standard output is for the program, so nobody takes the messages for it.
    Err(report.into_failure())
}
