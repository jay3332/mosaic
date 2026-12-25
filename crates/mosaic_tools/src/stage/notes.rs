//! What somebody has to know about a program besides what is on its window.

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, SourceMap, Span};
use mosaic_interp::Code;
use mosaic_live::{Moment, Problem, Stop};

use crate::answer::Exit;
use crate::report;
use crate::style::{Style, printable};

/// The highest number of a line that a stop is shown with. A text with more lines isn't one that somebody has written.
const LINES: u32 = 1_000_000;

/// What is wrong with a program, and what isn't as it would be elsewhere. Every command that shows one ends its answer with this.
#[derive(Clone, Debug, Default)]
pub struct Notes {
    /// Why the program has stopped, if it has.
    pub stop: Option<Stop>,
    /// What people will have trouble with, and where the view is made.
    pub problems: Vec<Problem>,
    /// Properties that nobody gave, with the values that were made up for them.
    pub made_up: Vec<(String, String)>,
    /// What the program waits for, because it gets no answer on a stage: `GET https://example.com/people`.
    pub unanswered: Vec<String>,
    /// What the program has printed.
    pub printed: Vec<String>,
    /// Files with errors that don't matter for what is shown.
    pub left_out: Vec<String>,
}

impl Notes {
    /// Takes them out of an answer to a question for the notes.
    pub(super) fn of(moment: &mut Moment) -> Self {
        Self {
            stop: moment.stop.clone(),
            problems: std::mem::take(&mut moment.problems),
            made_up: std::mem::take(&mut moment.made_up),
            unanswered: std::mem::take(&mut moment.waits_for),
            printed: std::mem::take(&mut moment.printed),
            left_out: std::mem::take(&mut moment.left_out_files),
        }
    }

    /// How a program ends that shows this. Only a stop counts as a problem: the others may be right as they are.
    pub fn exit(&self) -> Exit {
        match &self.stop {
            Some(_) => Exit::Problem,
            None => Exit::Fine,
        }
    }

    /// What is wrong, as text.
    pub fn problems_text(&self, style: Style) -> String {
        let mut out = String::new();
        if let Some(stop) = &self.stop {
            out.push_str(&stop_text(stop, style));
        }
        match (&self.problems[..], &self.stop) {
            // A program that has stopped shows only a part.
            ([], Some(_)) => {}
            ([], None) => out.push_str("problems: none\n"),
            (problems, _) => {
                out.push_str("problems:\n");
                for problem in problems {
                    out.push_str(&problem_text(problem, style));
                }
            }
        }
        out
    }

    /// What isn't as it would be outside, as text. Usually nothing.
    pub fn rest_text(&self, style: Style) -> String {
        let made_up = self
            .made_up
            .iter()
            .map(|(name, value)| format!("{name} = {value}"));
        let parts = [
            ("made up", made_up.collect()),
            ("waits for", self.unanswered.clone()),
            ("printed", self.printed.clone()),
            ("left out for their errors", self.left_out.clone()),
        ];
        let mut out = String::new();
        for (name, lines) in parts {
            for line in lines {
                out.push_str(&format!("{}: {}\n", style.dim(name), printable(&line)));
            }
        }
        out
    }

    /// Everything for programs: the fields of an object. Lists that are empty are there too, and `stopped` only if it has.
    pub fn json(&self) -> Vec<(String, Json)> {
        let texts =
            |all: &[String]| Json::Arr(all.iter().map(|text| text.as_str().into()).collect());
        let made_up = self
            .made_up
            .iter()
            .map(|(name, value)| (name.clone(), value.as_str().into()));
        let mut fields = vec![
            ("problems".into(), problems_json(&self.problems)),
            ("made_up".into(), Json::Obj(made_up.collect())),
            ("unanswered".into(), texts(&self.unanswered)),
            ("printed".into(), texts(&self.printed)),
            ("left_out".into(), texts(&self.left_out)),
        ];
        if let Some(stop) = &self.stop {
            fields.push(("stopped".into(), stop_json(stop)));
        }
        fields
    }
}

/// A problem as a line.
pub(super) fn problem_text(problem: &Problem, style: Style) -> String {
    let place = problem.place.as_ref();
    let place = place.map(|place| style.dim(&format!("  at {place}")));
    let kind = style.warning(&problem.kind);
    let message = printable(&problem.message);
    format!("  {kind}: {message}{}\n", place.unwrap_or_default())
}

/// Problems for programs.
pub(super) fn problems_json(problems: &[Problem]) -> Json {
    let problems = problems.iter().map(|problem| {
        let mut fields = vec![
            ("kind".into(), problem.kind.as_str().into()),
            ("message".into(), problem.message.as_str().into()),
        ];
        let place = problem.place.as_ref();
        fields.extend(place.map(|place| ("source".into(), place.to_string().into())));
        Json::Obj(fields)
    });
    Json::Arr(problems.collect())
}

/// A stop in the form of what the checker finds, with a text that has nothing but the line that it is about. Nothing if that isn't
/// known.
fn found(stop: &Stop) -> Option<(SourceMap, Diagnostic)> {
    let place = stop.place.as_ref()?;
    let ((line, column), (last, end)) = (place.from, place.to);
    let is_order = line > 0 && end > 0 && (line, column) <= (last, end) && last <= LINES;
    if stop.line.is_empty() || !is_order {
        return None;
    }
    let mut text = "\n".repeat(line as usize - 1);
    let after = |text: &str, column: u32| {
        let characters = text.char_indices().nth(column.saturating_sub(1) as usize);
        characters.map_or(text.len(), |(at, _)| at)
    };
    let from = text.len() + after(&stop.line, column);
    let mut to = text.len() + after(&stop.line, end);
    text.push_str(&stop.line);
    if last > line {
        // Only where it ends is known of the other lines.
        text.push_str(&"\n".repeat((last - line) as usize));
        text.push_str(&" ".repeat(end.min(LINES) as usize - 1));
        to = text.len();
    }
    let mut sources = SourceMap::default();
    let file = sources.add(place.file.to_string(), text);
    let code = Code::from_name(&stop.code).map_or("program.stopped", Code::name);
    let span = Span {
        file,
        start: from as u32,
        end: to as u32,
    };
    let found = Diagnostic::error(code, span, stop.message.as_str());
    let found = match &stop.hint {
        Some(hint) => found.note(hint.as_str()),
        None => found,
    };
    Some((sources, found))
}

/// As `mosaic check` shows an error, with the text it is about.
pub(super) fn stop_text(stop: &Stop, style: Style) -> String {
    if let Some((sources, found)) = found(stop) {
        return report::text(&sources, &found, style);
    }
    let mut out = format!(
        "{}: {}\n",
        style.error(&format!("error[{}]", printable(&stop.code))),
        style.bold(&printable(&stop.message))
    );
    if let Some(place) = &stop.place {
        out.push_str(&style.dim(&format!("  at {place}")));
        out.push('\n');
    }
    if let Some(hint) = &stop.hint {
        out.push_str(&format!("  {}\n", printable(hint)));
    }
    out
}

/// For programs, in the form of a problem of `mosaic check`, as far as its place is known.
pub(super) fn stop_json(stop: &Stop) -> Json {
    if let Some((sources, found)) = found(stop) {
        return report::json(&sources, &found);
    }
    let mut fields = vec![
        ("code".into(), stop.code.as_str().into()),
        ("severity".into(), "error".into()),
        ("message".into(), stop.message.as_str().into()),
    ];
    if let Some(place) = &stop.place {
        fields.push(("file".into(), (&*place.file).into()));
        fields.push(("line".into(), place.from.0.into()));
        fields.push(("column".into(), place.from.1.into()));
    }
    if let Some(hint) = &stop.hint {
        fields.push(("notes".into(), Json::Arr(vec![hint.as_str().into()])));
    }
    Json::Obj(fields)
}
