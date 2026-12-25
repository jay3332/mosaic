//! What somebody has to know about a stage besides what is on it.

use std::rc::Rc;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, SourceMap, Span};
use mosaic_scene::Problem;

use crate::answer::Exit;
use crate::report;
use crate::style::{Style, printable};

/// What is wrong on a stage, and what isn't as it would be outside of it. Every command that shows a program ends its answer with
/// this.
#[derive(Clone, Debug)]
pub struct Notes {
    /// Why the program has stopped, if it has.
    pub stop: Option<Stop>,
    /// What people will have trouble with, and where the view is made.
    pub problems: Vec<(Problem, Option<Span>)>,
    /// Properties that nobody gave, with the values that were made up for them.
    pub made_up: Vec<(String, String)>,
    /// What the program waits for, because it gets no answer on a stage: `GET https://example.com/people`.
    pub unanswered: Vec<String>,
    /// What the program has printed.
    pub printed: Vec<String>,
    /// Files with errors that don't matter for what is shown.
    pub left_out: Vec<String>,
    /// The texts that all places are in.
    pub sources: Rc<SourceMap>,
}

/// Why a program on a stage has stopped.
#[derive(Clone, Debug)]
pub struct Stop {
    /// `int.overflow`
    pub code: &'static str,
    /// What happened, for people.
    pub message: String,
    /// What to do about it, if that isn't plain.
    pub hint: Option<String>,
    /// Where, if known.
    pub span: Option<Span>,
}

impl Notes {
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
            out.push_str(&stop.text(&self.sources, style));
        }
        match (&self.problems[..], &self.stop) {
            // A program that has stopped shows only a part.
            ([], Some(_)) => {}
            ([], None) => out.push_str("problems: none\n"),
            (problems, _) => {
                out.push_str("problems:\n");
                for problem in problems {
                    out.push_str(&self.problem_text(problem, style));
                }
            }
        }
        out
    }

    /// One of the problems as a line.
    pub(crate) fn problem_text(
        &self,
        (problem, span): &(Problem, Option<Span>),
        style: Style,
    ) -> String {
        let place = span.map(|span| style.dim(&format!("  at {}", self.sources.locate(span))));
        let kind = style.warning(problem.kind.name());
        let message = printable(&problem.message);
        format!("  {kind}: {message}{}\n", place.unwrap_or_default())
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
        let place = |span: Span| Json::from(self.sources.locate(span));
        let texts =
            |all: &[String]| Json::Arr(all.iter().map(|text| text.as_str().into()).collect());
        let problems = self.problems.iter().map(|(problem, span)| {
            let mut fields = vec![
                ("kind".into(), problem.kind.name().into()),
                ("message".into(), problem.message.as_str().into()),
            ];
            fields.extend(span.map(|span| ("source".into(), place(span))));
            Json::Obj(fields)
        });
        let made_up = self
            .made_up
            .iter()
            .map(|(name, value)| (name.clone(), value.as_str().into()));
        let mut fields = vec![
            ("problems".into(), Json::Arr(problems.collect())),
            ("made_up".into(), Json::Obj(made_up.collect())),
            ("unanswered".into(), texts(&self.unanswered)),
            ("printed".into(), texts(&self.printed)),
            ("left_out".into(), texts(&self.left_out)),
        ];
        if let Some(stop) = &self.stop {
            fields.push(("stopped".into(), stop.json(&self.sources)));
        }
        fields
    }
}

impl Stop {
    /// In the form of what the checker finds.
    pub fn diagnostic(&self) -> Diagnostic {
        let diagnostic = Diagnostic::error(
            self.code,
            self.span.unwrap_or_default(),
            self.message.as_str(),
        );
        match &self.hint {
            Some(hint) => diagnostic.note(hint.as_str()),
            None => diagnostic,
        }
    }

    /// As `mosaic check` shows an error, with the text it is about.
    pub fn text(&self, sources: &SourceMap, style: Style) -> String {
        if self.span.is_some() {
            return report::text(sources, &self.diagnostic(), style);
        }
        let mut out = format!(
            "{}: {}\n",
            style.error(&format!("error[{}]", self.code)),
            style.bold(&printable(&self.message))
        );
        if let Some(hint) = &self.hint {
            out.push_str(&format!("  {}\n", printable(hint)));
        }
        out
    }

    /// For programs, in the form of a problem of `mosaic check`. Without a place if there is none.
    pub fn json(&self, sources: &SourceMap) -> Json {
        if self.span.is_some() {
            return report::json(sources, &self.diagnostic());
        }
        let mut fields = vec![
            ("code".into(), self.code.into()),
            ("severity".into(), "error".into()),
            ("message".into(), self.message.as_str().into()),
        ];
        if let Some(hint) = &self.hint {
            fields.push(("notes".into(), Json::Arr(vec![hint.as_str().into()])));
        }
        Json::Obj(fields)
    }
}
