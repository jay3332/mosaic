//! Problems found in a program, with enough structure for tools to act on them.

use crate::source::Span;

/// How serious a diagnostic is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Severity {
    /// The program is rejected.
    Error,
    /// The program is accepted but something is probably wrong.
    Warning,
    /// Extra information.
    Info,
}

impl Severity {
    /// Lower-case name used in output.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

/// A place related to a diagnostic, with a short message.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Label {
    /// Where.
    pub span: Span,
    /// What is there. Lower-case, no final period.
    pub message: String,
}

/// One text replacement.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Edit {
    /// What to replace. An empty span inserts.
    pub span: Span,
    /// The new text.
    pub text: String,
}

/// How sure the compiler is about a fix.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FixStatus {
    /// Applying it has been checked to satisfy every assertion involved.
    Proved,
    /// It resolves this diagnostic and keeps the evident intent.
    Certain,
    /// A guess worth trying.
    Likely,
}

impl FixStatus {
    /// Lower-case name used in output.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Proved => "proved",
            Self::Certain => "certain",
            Self::Likely => "likely",
        }
    }
}

/// A suggested change that resolves a diagnostic.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fix {
    /// What the change does, as an instruction: "add `key track.id`".
    pub title: String,
    /// The replacements, which don't overlap.
    pub edits: Vec<Edit>,
    /// Confidence.
    pub status: FixStatus,
}

/// One problem.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diagnostic {
    /// Stable identifier such as `type.mismatch`. `mosaic explain <code>` documents it.
    pub code: &'static str,
    /// Seriousness.
    pub severity: Severity,
    /// One sentence saying what is wrong, starting lower-case, no final period, naming the things involved in backticks.
    pub message: String,
    /// Where the problem is.
    pub span: Span,
    /// Other places that explain it.
    pub labels: Vec<Label>,
    /// Extra facts, one sentence each.
    pub notes: Vec<String>,
    /// Suggested changes, best first.
    pub fixes: Vec<Fix>,
    /// Structured details as key and JSON text, such as the counterexample of a failed proof.
    pub data: Vec<(&'static str, String)>,
}

impl Diagnostic {
    /// Makes a diagnostic.
    pub fn new(
        severity: Severity,
        code: &'static str,
        span: Span,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            severity,
            message: message.into(),
            span,
            labels: Vec::new(),
            notes: Vec::new(),
            fixes: Vec::new(),
            data: Vec::new(),
        }
    }
    /// Makes an error.
    pub fn error(code: &'static str, span: Span, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, span, message)
    }
    /// Makes a warning.
    pub fn warning(code: &'static str, span: Span, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, span, message)
    }
    /// Adds a related place.
    #[must_use]
    pub fn label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span,
            message: message.into(),
        });
        self
    }
    /// Adds a fact.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }
    /// Adds a one-replacement fix.
    #[must_use]
    pub fn fix(
        mut self,
        status: FixStatus,
        title: impl Into<String>,
        span: Span,
        text: impl Into<String>,
    ) -> Self {
        self.fixes.push(Fix {
            title: title.into(),
            edits: vec![Edit {
                span,
                text: text.into(),
            }],
            status,
        });
        self
    }
    /// Adds a fix with any number of replacements.
    #[must_use]
    pub fn fix_edits(
        mut self,
        status: FixStatus,
        title: impl Into<String>,
        edits: Vec<Edit>,
    ) -> Self {
        self.fixes.push(Fix {
            title: title.into(),
            edits,
            status,
        });
        self
    }
    /// Adds a structured detail. `json` must be valid JSON.
    #[must_use]
    pub fn with_data(mut self, key: &'static str, json: impl Into<String>) -> Self {
        self.data.push((key, json.into()));
        self
    }
    /// True for errors.
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

/// Finds the closest name to `name`, for "did you mean" fixes.
pub fn closest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (name.chars().count() / 3).max(1);
    candidates
        .into_iter()
        .filter(|c| *c != name)
        .map(|c| (distance(&name.to_lowercase(), &c.to_lowercase()), c))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, c)| (*d, *c))
        .map(|(_, c)| c)
}

/// Edit distance counting a swap of neighbors as one step.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in rows.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in rows[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (rows[i - 1][j] + 1)
                .min(rows[i][j - 1] + 1)
                .min(rows[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = best;
        }
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn did_you_mean() {
        assert_eq!(closest("widht", ["width", "height"]), Some("width"));
        assert_eq!(closest("Buton", ["Button", "Box"]), Some("Button"));
        assert_eq!(closest("zzz", ["width", "height"]), None);
    }
}
