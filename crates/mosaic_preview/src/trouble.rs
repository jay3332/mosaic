//! Why there is no program, or why it has stopped, in words for a window or a terminal.

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, SourceMap, Span, obj};
use mosaic_tools::{Failure, Style};

/// Mistakes that somebody has to correct before the program goes on.
#[derive(Clone, Debug, Default)]
pub struct Trouble {
    /// The first ones.
    pub problems: Vec<Diagnostic>,
    /// The files that they are in.
    pub sources: SourceMap,
    /// How many there are besides.
    pub others: usize,
    /// How many can be fixed with certainty.
    pub fixable: usize,
    /// The program has stopped, in place of not being made at all.
    pub is_stop: bool,
}

impl Trouble {
    /// Something without a place in a file.
    pub fn failure(failure: &Failure) -> Self {
        let mut problem = Diagnostic::error("failure", Span::default(), &failure.message);
        problem.notes = failure.hints.clone();
        Self {
            problems: vec![problem],
            ..Self::default()
        }
    }

    /// The property `problems` of `problems.mos`, with lines of code that are as long as this many letters.
    pub fn words(&self, columns: usize) -> Json {
        let words = |problem| self.words_of(problem, columns);
        Json::Arr(self.problems.iter().map(words).collect())
    }

    fn words_of(&self, problem: &Diagnostic, columns: usize) -> Json {
        let has_place = problem.span != Span::default();
        let mut code = Vec::new();
        let mut fix = Vec::new();
        if has_place {
            // What the command prints, without the message and the place, which are shown by themselves.
            let style = Style {
                width: Some(columns),
                ..Style::default()
            };
            let printed = |problem: &Diagnostic| {
                let text = mosaic_tools::report::text(&self.sources, problem, style);
                // A long message has several lines.
                let mut lines = text.lines();
                lines.find(|line| line.trim_start().starts_with("-->"));
                lines.map(line).collect::<Vec<_>>()
            };
            let mut bare = problem.clone();
            bare.notes.clear();
            let with_fix = printed(&bare);
            bare.fixes.clear();
            code = printed(&bare);
            fix = with_fix[code.len().min(with_fix.len())..].to_vec();
        }
        let title = match fix.is_empty() {
            true => String::new(),
            false => {
                let Line { gutter, text, .. } = fix.remove(0);
                sentence(&format!("{gutter}{text}"))
            }
        };
        let lines = |lines: Vec<Line>| Json::Arr(lines.into_iter().map(Line::json).collect());
        obj! {
            "text" => sentence(&problem.message),
            "place" => if has_place { self.sources.locate(problem.span) } else { String::new() },
            "code" => lines(code),
            "notes" => problem.notes.iter().map(|note| sentence(note)).collect::<Vec<_>>(),
            "fix" => title,
            "fixed" => lines(fix),
        }
    }
}

/// A line of what the command prints about code.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    /// The number of the line, and what is between it and the code.
    gutter: String,
    text: String,
    /// It marks something in the line above.
    is_mark: bool,
}

impl Line {
    fn json(self) -> Json {
        obj! { "gutter" => self.gutter, "text" => self.text, "mark" => self.is_mark }
    }
}

/// Finds where the code of a line begins.
fn line(text: &str) -> Line {
    let number = text.trim_start_matches(|c: char| c.is_ascii_digit() || c == ' ');
    let has_bar = number.starts_with(['|', '+', '-', '~']);
    let end = match has_bar {
        true => (text.len() - number.len() + 2).min(text.len()),
        false => 0,
    };
    let (gutter, rest) = text.split_at_checked(end).unwrap_or(("", text));
    Line {
        gutter: gutter.to_owned(),
        text: rest.to_owned(),
        is_mark: has_bar && !gutter.contains(|c: char| c.is_ascii_digit()),
    }
}

/// With a capital letter at the start. Names of the program stay as they are, because they are in marks.
fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_said_once() {
        let mut sources = SourceMap::default();
        let file = sources.add("main.mos", "let a = 1\nlet b = a - \"2\"\n");
        let message = "`-` doesn't work between an `int` and a `string`, however long it is said";
        let problem = Diagnostic::error("type.operator", Span::new(file, 18, 25), message);
        let trouble = Trouble {
            problems: vec![problem],
            sources,
            ..Trouble::default()
        };
        for columns in [30, 200] {
            let words = trouble.words(columns).to_string();
            assert!(!words.contains("-->"), "{words}");
            assert!(words.contains("main.mos:2:9"), "{words}");
            assert!(words.contains(r#""gutter":"2 | ""#), "{words}");
        }
    }
}
