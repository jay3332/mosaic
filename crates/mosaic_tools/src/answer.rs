//! What a command gives: plain data with one form for people and one for programs.

use mosaic_base::{json::Json, obj};

use crate::style::Style;

/// The result of a command. Terminals show [`Answer::text`]; `--json`, agents and editors take [`Answer::json`].
pub trait Answer {
    /// The form for people, with a line break at the end, or nothing at all.
    fn text(&self, style: Style) -> String;

    /// The form for programs.
    fn json(&self) -> Json;

    /// How the program ends that gives this answer.
    fn exit(&self) -> Exit {
        Exit::Fine
    }
}

/// How the `mosaic` program ends.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Exit {
    /// Nothing is wrong.
    Fine,
    /// The program that was looked at has a problem.
    Problem,
    /// The tool was used in a way that makes no sense.
    Usage,
    /// The tool couldn't do its work.
    Failure,
    /// A program for the command line has given this code.
    Program(u8),
}

impl Exit {
    /// The number that the system gets.
    pub const fn code(self) -> u8 {
        match self {
            Self::Fine => 0,
            Self::Problem => 1,
            Self::Usage => 2,
            Self::Failure => 3,
            Self::Program(code) => code,
        }
    }
}

/// Why there is no answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Failure {
    /// Usually [`Exit::Usage`] or [`Exit::Failure`].
    pub exit: Exit,
    /// One sentence that says what is wrong, starting lower-case, without a final period.
    pub message: String,
    /// What to do about it, one sentence each.
    pub hints: Vec<String>,
}

impl Failure {
    /// The tool was asked for something that makes no sense.
    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            exit: Exit::Usage,
            message: message.into(),
            hints: Vec::new(),
        }
    }

    /// The tool couldn't do what it was asked for.
    pub fn tool(message: impl Into<String>) -> Self {
        Self {
            exit: Exit::Failure,
            ..Self::usage(message)
        }
    }

    /// Adds something to do about it.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hints.push(hint.into());
        self
    }
}

/// "There is `a`." or "There are `a`, `b`.", for whoever has named something else. `names` say what there is, and `count` how many.
pub(crate) fn there_are(count: usize, names: &str) -> String {
    let verb = if count == 1 { "is" } else { "are" };
    format!("There {verb} {names}.")
}

impl Answer for Failure {
    fn text(&self, style: Style) -> String {
        let mut out = format!(
            "{}: {}\n",
            style.error("error"),
            style.bold(&crate::style::printable(&self.message))
        );
        for hint in &self.hints {
            out.push_str("  ");
            out.push_str(&crate::style::printable(hint));
            out.push('\n');
        }
        out
    }

    fn json(&self) -> Json {
        obj! {
            "ok" => false,
            "error" => self.message.as_str(),
            "hints" => self.hints.iter().map(String::as_str).collect::<Vec<_>>(),
        }
    }

    fn exit(&self) -> Exit {
        self.exit
    }
}
