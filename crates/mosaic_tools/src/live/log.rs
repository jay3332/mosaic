//! What has happened in a program that is running, one line after another, for `mosaic log`.
//!
//! The [`Journal`](super::Journal) can say what is different since a moment, and keeps the values for that. This keeps only words, so it can go
//! on for a long time.

use std::collections::VecDeque;

use mosaic_interp::tools::{Seen, Turn};
use mosaic_live::{Difference, Happened, Logged};

use super::Origin;
use super::journal::told;
use mosaic_ir::Program;

/// So many lines are kept.
const MOST: usize = 4096;

/// The longest text of an event, in letters.
const LONG: usize = 200;

/// What somebody types into a field is one line, unless they stop for so long, in ms.
const PAUSE: f64 = 5000.0;

/// What people do. Other events, such as the pointer that comes to a view, are only told if something comes of them.
const DONE: [&str; 7] = [
    "click",
    "double_click",
    "context_menu",
    "change",
    "submit",
    "drop",
    "paste",
];

/// See the [module](self). Times are those of whoever runs the program, in ms.
#[derive(Default)]
pub struct Log {
    lines: VecDeque<(f64, Logged)>,
    /// Since when it is kept, and how many lines there were before those that are here.
    since: f64,
    left_out: u64,
}

impl Log {
    /// Begins anew.
    pub fn begin(&mut self, now: f64) {
        *self = Self {
            since: now,
            ..Self::default()
        };
    }

    /// Adds what has happened in a program whose time began at `start`. `by_tool` says who did it.
    pub fn add(
        &mut self,
        turns: &[Turn],
        program: &Program,
        origin: Origin<'_>,
        start: f64,
        by_tool: bool,
    ) {
        for turn in turns {
            if let Some(line) = line(turn, program, origin, by_tool) {
                self.push(start + turn.at, line);
            }
        }
    }

    /// Adds what went out of the program.
    pub fn went_out(&mut self, happened: &[Happened], at: f64) {
        for Happened { kind, what } in happened {
            self.say(at, format!("{kind} {}", cut(what)));
        }
    }

    /// Adds something that isn't from the code of the program.
    pub fn say(&mut self, at: f64, what: impl Into<String>) {
        let what = what.into();
        self.push(
            at,
            Logged {
                what,
                ..Logged::default()
            },
        );
    }

    /// Adds a frame that came late: how long it took, and why.
    pub fn late(&mut self, at: f64, took: f64, why: String) {
        self.push(
            at,
            Logged {
                what: "a late frame".to_owned(),
                took,
                why: Some(why),
                ..Logged::default()
            },
        );
    }

    fn push(&mut self, at: f64, line: Logged) {
        if let Some((began, last)) = self.lines.back_mut()
            && goes_on(last, &line, at - (*began + last.lasted))
        {
            last.lasted = at - *began;
            join(last, line);
            return;
        }
        if self.lines.len() == MOST {
            self.lines.pop_front();
            self.left_out += 1;
        }
        self.lines.push_back((at, line));
    }

    /// What has happened in the last so many ms, how many lines before that aren't told, and for how long everything is noted.
    pub fn tell(&self, within: f64, now: f64) -> (Vec<Logged>, u64, f64) {
        let is_new = |(at, line): &&(f64, Logged)| now - (at + line.lasted) <= within;
        let new = self.lines.iter().filter(is_new).map(|(at, line)| Logged {
            ago: now - at,
            ..line.clone()
        });
        let new: Vec<Logged> = new.collect();
        let left_out = self.left_out + (self.lines.len() - new.len()) as u64;
        (new, left_out, now - self.since)
    }
}

fn line(turn: &Turn, program: &Program, origin: Origin<'_>, by_tool: bool) -> Option<Logged> {
    let done = |seen: &&Seen| DONE.contains(&seen.event);
    let event = turn.events.iter().find(done);
    let (changed, sent) = told(&[turn], program, origin);
    let is_quiet = changed.is_empty() && sent.is_empty() && turn.stopped.is_none();
    if event.is_none() && is_quiet {
        return None;
    }
    let is_used = event.is_some() || !turn.events.is_empty();
    let (what, data) = match event.or(turn.events.first()) {
        Some(seen) => (format!("{} {}", seen.event, seen.view), cut(&seen.data)),
        None => (turn.cause.clone(), String::new()),
    };
    Some(Logged {
        what,
        data,
        by_tool: by_tool && is_used,
        took: turn.took,
        updated: turn.updated.len() as u32,
        changed,
        sent,
        why: turn.stopped.as_ref().map(|trap| origin.stop(trap).message),
        ..Logged::default()
    })
}

/// Whether a line is the same as the one before it, so that both are one: a key more in a field, or a clock that ticks. `pause` is the time
/// between them.
fn goes_on(last: &Logged, new: &Logged, pause: f64) -> bool {
    let is_done = DONE.iter().find(|event| {
        let rest = new.what.strip_prefix(**event);
        rest.is_some_and(|rest| rest.starts_with(' '))
    });
    let may_repeat = match is_done {
        Some(&"change") => pause <= PAUSE,
        Some(_) => false,
        None => true,
    };
    let is_same = last.changed.len() == new.changed.len()
        && last
            .changed
            .iter()
            .zip(&new.changed)
            .all(|(a, b)| a.path == b.path && a.name == b.name)
        && last.sent.len() == new.sent.len()
        && last
            .sent
            .iter()
            .zip(&new.sent)
            .all(|(a, b)| a.path == b.path);
    let is_stop = |line: &Logged| line.why.is_some() && line.what != "a late frame";
    may_repeat
        && last.what == new.what
        && last.by_tool == new.by_tool
        && is_same
        && !is_stop(last)
        && !is_stop(new)
}

fn join(last: &mut Logged, new: Logged) {
    last.again += 1;
    last.data = new.data;
    if new.took > last.took {
        (last.took, last.why) = (new.took, new.why);
    }
    last.updated = last.updated.max(new.updated);
    for (last, new) in last.changed.iter_mut().zip(new.changed) {
        match (&mut last.parts[..], &new.parts[..]) {
            ([one], [other]) if one.at == other.at => match (&mut one.kind, &other.kind) {
                // The first value and the last one count.
                (Difference::Other { to, .. }, Difference::Other { to: now, .. }) => {
                    to.clone_from(now);
                }
                _ => last.parts = new.parts,
            },
            _ => last.parts = new.parts,
        }
    }
    for (last, new) in last.sent.iter_mut().zip(new.sent) {
        last.before += new.before + 1;
        last.event = new.event;
    }
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(LONG) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}
