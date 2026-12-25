//! What goes wrong, in words that say what to do.

use std::fmt;

/// Why there are no declarations, or what somebody should know about them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Problem {
    /// One sentence that says what is wrong, starting lower-case, without a final period.
    pub message: String,
    /// Where, if it is in a file.
    pub place: Option<Place>,
    /// What to do about it, one sentence each.
    pub hints: Vec<String>,
}

/// A place in a header or a declaration file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    /// The path of the file, as the compiler or the package names it.
    pub path: String,
    /// The line, from 1.
    pub line: u32,
    /// The column in characters, from 1. 0 if only the line is known.
    pub column: u32,
    /// The text of the line, if it could be read.
    pub text: String,
}

impl Problem {
    /// Makes one without a place.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            place: None,
            hints: Vec::new(),
        }
    }

    /// Says where.
    #[must_use]
    pub fn at(mut self, place: Place) -> Self {
        self.place = Some(place);
        self
    }

    /// Adds something to do about it.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hints.push(hint.into());
        self
    }
}

impl std::error::Error for Problem {}

impl fmt::Display for Problem {
    /// In the form of diagnostics: the message, the line with a mark below, and the hints.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)?;
        if let Some(place) = &self.place {
            let number = place.line.to_string();
            let space = " ".repeat(number.len());
            write!(f, "\n{space}--> {}:{}", place.path, place.line)?;
            if place.column > 0 {
                write!(f, ":{}", place.column)?;
            }
            if !place.text.is_empty() {
                write!(f, "\n{number} | {}", place.text.replace('\t', " "))?;
                if place.column > 0 {
                    write!(f, "\n{space} | {}^", " ".repeat(place.column as usize - 1))?;
                }
            }
        }
        self.hints
            .iter()
            .try_for_each(|hint| write!(f, "\n  {hint}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown() {
        let problem = Problem::new("`foo.h` can't be read")
            .hint("Say in which folder it is.")
            .at(Place {
                path: "a.h".into(),
                line: 12,
                column: 3,
                text: "\t foo".into(),
            });
        let wanted = "`foo.h` can't be read\n  --> a.h:12:3\n12 |   foo\n   |   ^\n  Say in which folder it is.";
        assert_eq!(problem.to_string(), wanted);
    }
}
