//! Problems of a program, as text and as JSON.

mod change;
mod order;
mod snippet;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fmt::Write;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, FileId, Fix, FixStatus, Severity, SourceMap, Span, obj};
use mosaic_interp::Trap;

use crate::answer::{Answer, Exit};
use crate::position::line_col;
use crate::style::Style;

/// Where the program has stopped: in its own code if that has called the library, with what to say about the place in the library then.
pub fn stop_place(
    sources: &SourceMap,
    trap: &Trap,
    is_own: impl Fn(Span) -> bool,
) -> Option<(Span, Option<String>)> {
    let (span, inside) = trap.places(is_own)?;
    let inside = inside.filter(|inside| !is_of_program(sources, *inside));
    let inside = inside.map(|inside| {
        let place = sources.locate(inside);
        format!("this leads to {place} in the library, which stopped")
    });
    Some((span, inside))
}

/// Whether a place isn't in the library.
pub fn is_of_program(sources: &SourceMap, span: Span) -> bool {
    !sources.file(span.file).path.starts_with("std/")
}

/// As many problems as anybody reads at once.
pub const LIMIT: usize = 50;

/// Which problems a [`Report`] has, and in which order.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// How many are shown.
    pub limit: usize,
    /// A file whose problems come first, because somebody asked for it.
    pub first: Option<FileId>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            limit: LIMIT,
            first: None,
        }
    }
}

/// Problems, the most basic ones first: a mistake in how a file is written can cause any number of others.
#[derive(Clone, Debug)]
pub struct Report<'a> {
    /// The files that they are in.
    pub sources: &'a SourceMap,
    /// What is shown.
    pub problems: Vec<&'a Diagnostic>,
    /// How many others there are.
    pub omitted: usize,
    /// What shows those, too.
    pub shows_all: &'static str,
    /// How many errors there are, with those that aren't shown.
    pub errors: usize,
    /// How many warnings there are, with those that aren't shown.
    pub warnings: usize,
    /// How many problems have a fix that is certain, in a file that can be changed.
    pub fixable: usize,
    /// What was looked at, such as `mail, 5 files`. Without problems, that is all there is to say.
    pub subject: String,
}

impl<'a> Report<'a> {
    /// Orders problems and takes the first ones. `can_edit` tells which files belong to the user.
    pub fn new(
        sources: &'a SourceMap,
        subject: impl Into<String>,
        diagnostics: impl IntoIterator<Item = &'a Diagnostic>,
        can_edit: &dyn Fn(FileId) -> bool,
        view: View,
    ) -> Self {
        let mut problems: Vec<&Diagnostic> = diagnostics.into_iter().collect();
        order::sort(&mut problems, sources, view.first);
        let count = |severity| problems.iter().filter(|d| d.severity == severity).count();
        let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
        // Warnings are only fixed in files without errors, see `fix`.
        let has_fix = |d: &Diagnostic| certain_fix(d, can_edit).is_some();
        let stuck = problems.iter().filter(|d| d.is_error() && !has_fix(d));
        let stuck: HashSet<FileId> = stuck.map(|d| d.span.file).collect();
        let is_fixable =
            |d: &&&Diagnostic| has_fix(d) && (d.is_error() || !stuck.contains(&d.span.file));
        let fixable = problems.iter().filter(is_fixable).count();
        let omitted = problems.len().saturating_sub(view.limit);
        problems.truncate(view.limit);
        Self {
            sources,
            problems,
            omitted,
            shows_all: "mosaic check --limit all",
            errors,
            warnings,
            fixable,
            subject: subject.into(),
        }
    }

    /// For commands that have `--limit` themselves.
    #[must_use]
    pub fn with_limit(mut self) -> Self {
        self.shows_all = "--limit all";
        self
    }

    /// True when nothing is wrong enough to reject the program.
    pub fn is_ok(&self) -> bool {
        self.errors == 0
    }

    /// What the last line says: `2 errors, 1 warning`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.errors > 0 {
            parts.push(count(self.errors, "error"));
        }
        if self.warnings > 0 {
            parts.push(count(self.warnings, "warning"));
        }
        if parts.is_empty() {
            parts.push("no problems".into());
        }
        parts.join(", ")
    }
}

/// The best fix that is certain and only changes files that may be changed.
pub(crate) fn certain_fix<'a>(
    diagnostic: &'a Diagnostic,
    can_edit: &dyn Fn(FileId) -> bool,
) -> Option<&'a Fix> {
    let is_good = |fix: &&Fix| {
        fix.status != FixStatus::Likely && fix.edits.iter().all(|edit| can_edit(edit.span.file))
    };
    diagnostic.fixes.iter().find(is_good)
}

/// `1 error`, `2 errors`.
pub fn count(number: usize, what: &str) -> String {
    let ending = if number == 1 { "" } else { "s" };
    format!("{} {what}{ending}", thousands(number))
}

/// `1,234`
pub(crate) fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

impl Answer for Report<'_> {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for problem in &self.problems {
            out.push_str(&text(self.sources, problem, style));
            out.push('\n');
        }
        let summary = self.summary();
        let painted = match (self.errors, self.warnings) {
            (0, 0) => style.good(&summary),
            (0, _) => style.warning(&summary),
            _ => style.error(&summary),
        };
        let _ = write!(out, "{painted} in {}", self.subject);
        if self.omitted > 0 {
            let _ = write!(
                out,
                ", {} not shown (`{}` shows them)",
                thousands(self.omitted),
                self.shows_all
            );
        }
        out.push('\n');
        if self.fixable > 0 {
            let _ = writeln!(
                out,
                "{} repairs {}",
                style.name("mosaic fix"),
                thousands(self.fixable)
            );
        }
        out
    }

    fn json(&self) -> Json {
        let problems = self.problems.iter().map(|d| json(self.sources, d));
        let mut answer = obj! {
            "ok" => self.is_ok(),
            "errors" => self.errors,
            "warnings" => self.warnings,
            "diagnostics" => Json::Arr(problems.collect()),
        };
        if self.omitted > 0
            && let Json::Obj(fields) = &mut answer
        {
            fields.push(("omitted".into(), self.omitted.into()));
        }
        answer
    }

    fn exit(&self) -> Exit {
        if self.is_ok() {
            Exit::Fine
        } else {
            Exit::Problem
        }
    }
}

/// A problem for people: what is wrong, the line with the place, why, and what the best fix changes.
///
/// The first two lines have the form that editors look for: `error[code]: message` and `--> file:line:column`.
pub fn text(sources: &SourceMap, diagnostic: &Diagnostic, style: Style) -> String {
    snippet::text(sources, diagnostic, style)
}

/// A problem for programs, as described in `docs/design/tools.md`.
pub fn json(sources: &SourceMap, d: &Diagnostic) -> Json {
    let mut fields = place(sources, d.span);
    fields.push(("code".into(), d.code.into()));
    fields.push(("severity".into(), d.severity.name().into()));
    fields.push(("message".into(), d.message.as_str().into()));
    if !d.notes.is_empty() {
        let notes = d.notes.iter().map(|note| note.as_str().into());
        fields.push(("notes".into(), Json::Arr(notes.collect())));
    }
    if !d.labels.is_empty() {
        let labels = d.labels.iter().map(|label| {
            let mut fields = place(sources, label.span);
            fields.push(("message".into(), label.message.as_str().into()));
            Json::Obj(fields)
        });
        fields.push(("related".into(), Json::Arr(labels.collect())));
    }
    for (key, value) in &d.data {
        let value = Json::parse(value).unwrap_or_else(|_| value.as_str().into());
        fields.push(((*key).into(), value));
    }
    if !d.fixes.is_empty() {
        let fixes = d.fixes.iter().map(|fix| {
            let edits = fix.edits.iter().map(|edit| {
                obj! {
                    "file" => sources.file(edit.span.file).path.as_str(),
                    "start" => edit.span.start,
                    "end" => edit.span.end,
                    "text" => edit.text.as_str(),
                }
            });
            obj! {
                "title" => fix.title.as_str(),
                "certain" => fix.status != FixStatus::Likely,
                "edits" => Json::Arr(edits.collect()),
            }
        });
        fields.push(("fixes".into(), Json::Arr(fixes.collect())));
    }
    Json::Obj(fields)
}

fn place(sources: &SourceMap, span: Span) -> Vec<(String, Json)> {
    let file = sources.file(span.file);
    let (from, to) = (line_col(file, span.start), line_col(file, span.end));
    vec![
        ("file".into(), file.path.as_str().into()),
        ("line".into(), from.line.into()),
        ("column".into(), from.col.into()),
        ("end_line".into(), to.line.into()),
        ("end_column".into(), to.col.into()),
    ]
}
