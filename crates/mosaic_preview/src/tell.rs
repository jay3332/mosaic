//! Tells whoever started the command what happens: people on standard error, and programs in lines of JSON on standard output, where the program
//! itself prints.
//!
//! In a terminal, standard output is the picture of the program, so the rest goes to standard error. It waits for the end if that is the same
//! terminal.

use std::collections::VecDeque;
use std::io::{self, IsTerminal, Write};
use std::sync::{Mutex, MutexGuard, PoisonError};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_tools::{Answer, Color, Failure, Style};

/// How much is kept for the end. A program that prints in each frame would need more and more memory otherwise.
const KEPT: usize = 1000;

struct Teller {
    is_json: bool,
    style: Style,
    /// What waits, with whether it goes to standard output, and how much more there was before it.
    held: Option<(VecDeque<(bool, String)>, usize)>,
    /// Standard output is for the picture of the program.
    is_picture: bool,
    /// The last thing that was said, and how often it was said since then.
    last: (String, usize),
}

static TELLER: Mutex<Option<Teller>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Teller) -> R) -> R {
    // A thread that has panicked ends the whole command.
    let mut teller: MutexGuard<'_, Option<Teller>> =
        TELLER.lock().unwrap_or_else(PoisonError::into_inner);
    f(teller.get_or_insert_with(|| Teller {
        is_json: false,
        style: Style::default(),
        held: None,
        is_picture: false,
        last: (String::new(), 0),
    }))
}

/// Says in which form everything is told.
pub fn begin(is_json: bool, color: Color) {
    with(|teller| {
        teller.is_json = is_json;
        teller.style = Style::for_stderr(color);
    });
}

/// Standard output is for the picture of the program from now on. If the program `has_terminal`, what goes there waits until [`release`].
pub fn leave_screen(has_terminal: bool) {
    with(|teller| {
        teller.is_picture = true;
        if has_terminal && io::stderr().is_terminal() {
            teller.held.get_or_insert_default();
        }
    });
}

/// The terminal is free again.
pub fn release() {
    with(|teller| {
        let Some((lines, omitted)) = teller.held.take() else {
            return;
        };
        if omitted > 0 {
            let text = format!("{omitted} earlier lines were left out\n");
            write(false, &teller.style.dim(&text));
        }
        for (is_output, line) in lines {
            write(is_output, &line);
        }
    });
}

fn write(is_output: bool, text: &str) {
    // Nobody may be there to read it.
    let _ = match is_output {
        true => {
            let mut output = io::stdout().lock();
            output
                .write_all(text.as_bytes())
                .and_then(|()| output.flush())
        }
        false => io::stderr().write_all(text.as_bytes()),
    };
}

impl Teller {
    fn tell(&mut self, is_output: bool, text: String) {
        let is_output = is_output && !self.is_picture;
        match &mut self.held {
            None => write(is_output, &text),
            Some((lines, omitted)) => {
                if lines.len() == KEPT {
                    lines.pop_front();
                    *omitted += 1;
                }
                lines.push_back((is_output, text));
            }
        }
    }
}

/// Something happened. People get the text, which ends with a line break if there is one, and programs the fields.
pub fn event(name: &str, fields: Json, text: impl FnOnce(Style) -> String) {
    with(|teller| {
        if teller.is_json {
            let mut all = vec![("event".to_owned(), Json::Str(name.to_owned()))];
            if let Json::Obj(fields) = fields {
                all.extend(fields);
            }
            teller.tell(true, format!("{}\n", Json::Obj(all)));
            return;
        }
        let text = text(teller.style);
        if !text.is_empty() {
            teller.tell(false, text);
        }
    });
}

/// Something that is good to know. When it happens again and again, it is said once.
pub fn note(text: &str) {
    let is_new = with(|teller| {
        let is_new = teller.last.0 != text;
        match is_new {
            true => teller.last = (text.to_owned(), 1),
            false => teller.last.1 += 1,
        }
        is_new
    });
    if is_new {
        event("note", obj! { "text" => text }, |style| {
            format!("{}\n", style.dim(text))
        });
    }
}

/// Something didn't work, and the command goes on.
pub fn failed(failure: &Failure) {
    event("failure", failure.json(), |style| failure.text(style));
}

/// The program has printed a line.
pub fn printed(line: &str) {
    with(|teller| {
        let line = match teller.is_json {
            true => obj! { "event" => "print", "text" => line }.to_string(),
            false => line.to_owned(),
        };
        teller.tell(true, format!("{line}\n"));
    });
}
