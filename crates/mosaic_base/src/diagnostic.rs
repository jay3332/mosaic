//! Problems found in a program, with enough structure for tools to act on them.

use crate::source::{SourceFile, SourceMap, Span};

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

impl Edit {
    /// What it replaces in its file. If it takes out what is on some lines with the line break, the spaces before that go too, because they would come
    /// before the next line.
    pub fn place(&self, file: &SourceFile) -> Span {
        let span = self.span;
        let before = &file.text[..span.start as usize];
        let start = before.trim_end_matches([' ', '\t']).len();
        let is_line = file.text[..span.end as usize].ends_with('\n') && !span.is_empty();
        let is_whole = is_line && !before[..start].ends_with(|c| c != '\n');
        match self.text.is_empty() && is_whole {
            true => Span::new(span.file, start as u32, span.end),
            false => span,
        }
    }
}

/// How sure the compiler is about a fix.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum FixStatus {
    /// Applying it has been checked to satisfy every assertion involved.
    Proved,
    /// Whoever wrote the line would make it without thinking. `mosaic fix` makes it without anybody looking.
    ///
    /// Never certain is a fix that takes away something that was written and has a meaning, one that adds a unit or
    /// converts a number, one that makes public what was hidden, one that chooses a name because it sounds like that of
    /// another library, and one of two for the same place.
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
    /// Where the code is that this is about. What is wrong in a file with data, such as `dishes.json`, has its last label at the code that reads it.
    pub fn place_in_code(&self) -> Span {
        let label = self.labels.last();
        match label.filter(|_| SourceMap::is_found(self.span.file)) {
            Some(label) => label.span,
            None => self.span,
        }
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
///
/// Programs with thousands of wrong names look among thousands of known ones for each, so most candidates are left out
/// without comparing them letter by letter.
pub fn closest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut limit = (name.chars().count() / 3).max(1);
    let wanted: Vec<char> = name.to_lowercase().chars().collect();
    let wanted_kinds = kinds(name);
    let mut letters = Vec::new();
    let mut rows = Default::default();
    let mut best: Option<(usize, &str)> = None;
    for candidate in candidates {
        // One that comes later in the alphabet has to be closer than the best so far.
        let limit_here = match best {
            Some((distance, best)) if candidate > best => match distance.checked_sub(1) {
                Some(less) => less,
                None => continue,
            },
            _ => limit,
        };
        if let (Some(a), Some(b)) = (wanted_kinds, kinds(candidate)) {
            // Every step takes away at most one letter and brings at most one.
            let is_far = |from: u64, to: u64| (from & !to).count_ones() as usize > limit_here;
            if name.len().abs_diff(candidate.len()) > limit_here || is_far(a, b) || is_far(b, a) {
                continue;
            }
        }
        if candidate == name {
            continue;
        }
        letters.clear();
        if candidate.is_ascii() {
            letters.extend(candidate.chars().map(|c| c.to_ascii_lowercase()));
        } else {
            letters.extend(candidate.to_lowercase().chars());
        }
        if let Some(distance) = distance(&wanted, &letters, limit_here, &mut rows)
            && best.is_none_or(|best| (distance, candidate) < best)
        {
            best = Some((distance, candidate));
            limit = distance;
        }
    }
    best.map(|(_, name)| name)
}

/// Whether one letter too many, too few or a wrong one makes the difference, or two that changed places. Then it is a typing
/// mistake, and not a word of its own.
pub fn one_letter_apart(a: &str, b: &str) -> bool {
    let letters = |text: &str| text.to_lowercase().chars().collect::<Vec<char>>();
    distance(&letters(a), &letters(b), 1, &mut Default::default()).is_some()
}

/// Which letters, digits and signs a name has, as one bit for each, or for a few that share it. Lower and upper case are the same.
/// Nothing for names with other letters, whose lower case can be longer.
fn kinds(name: &str) -> Option<u64> {
    let bit = |byte: u8| 1 << (byte & 31 | if byte < 64 { 32 } else { 0 });
    let all = |kinds: u64, byte: u8| byte.is_ascii().then(|| kinds | bit(byte));
    name.bytes().try_fold(0, all)
}

/// Edit distance counting a swap of neighbors as one step, if it is at most `limit`. `rows` is room to work in.
fn distance(a: &[char], b: &[char], limit: usize, rows: &mut [Vec<usize>; 3]) -> Option<usize> {
    // Every step adds or removes at most one character.
    if a.len().abs_diff(b.len()) > limit {
        return None;
    }
    let [before, last, row] = rows;
    last.clear();
    last.extend(0..=b.len());
    let mut least_before = 0;
    for i in 1..=a.len() {
        row.clear();
        row.push(i);
        let mut least = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            row.push(best);
            least = least.min(best);
        }
        // The next row comes from this one, or by a swap from the one before.
        if least > limit && least_before >= limit {
            return None;
        }
        least_before = least;
        std::mem::swap(before, last);
        std::mem::swap(last, row);
    }
    Some(last[b.len()]).filter(|distance| *distance <= limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn did_you_mean() {
        assert_eq!(closest("widht", ["width", "height"]), Some("width"));
        assert_eq!(closest("Buton", ["Button", "Box"]), Some("Button"));
        assert_eq!(closest("zzz", ["width", "height"]), None);
        assert_eq!(closest("width", ["width"]), None);
        assert_eq!(closest("größe", ["GRÖSSE", "groß", "Grüße"]), Some("Grüße"));
        // Of two that are as close, the first by the alphabet, in any order.
        assert_eq!(closest("lina", ["lisa", "line"]), Some("line"));
        assert_eq!(closest("lina", ["line", "lisa"]), Some("line"));
    }

    #[test]
    fn typing_mistakes() {
        for (typed, word) in [
            ("stat", "state"),
            ("retrun", "return"),
            ("typo", "type"),
            ("If", "if"),
        ] {
            assert!(one_letter_apart(typed, word), "{typed}");
        }
        assert!(!one_letter_apart("constexpr", "context"));
        assert!(!one_letter_apart("device", "service"));
    }

    /// Leaving out candidates must not change what is found.
    #[test]
    fn the_closest_of_all() {
        let parts = ["", "a", "A", "b", "_", "1", "9", "ß", "İ", "ab", "ba"];
        let names: Vec<String> = parts
            .iter()
            .flat_map(|a| parts.map(|b| format!("{a}{b}")))
            .flat_map(|name| [format!("{name}cd"), name])
            .collect();
        let letters = |name: &str| name.to_lowercase().chars().collect::<Vec<char>>();
        for name in &names {
            let limit = (name.chars().count() / 3).max(1);
            let compared = names.iter().filter(|other| *other != name).map(|other| {
                let found = distance(
                    &letters(name),
                    &letters(other),
                    limit,
                    &mut Default::default(),
                );
                (found, other.as_str())
            });
            let first = compared.filter(|(found, _)| found.is_some()).min();
            let found = closest(name, names.iter().map(String::as_str));
            assert_eq!(found, first.map(|(_, other)| other), "for {name}");
        }
    }

    /// Stopping early must not change what is found.
    #[test]
    fn distances_with_a_limit() {
        let mut names = vec![String::new()];
        for _ in 0..5 {
            let longer = names
                .iter()
                .flat_map(|name| ["a", "b"].map(|letter| format!("{name}{letter}")));
            names = longer.chain([String::new()]).collect();
        }
        names.extend(["abcde", "badce", "xabcde", "abxde", "bcdea"].map(String::from));
        let names: Vec<Vec<char>> = names.iter().map(|name| name.chars().collect()).collect();
        let mut rows = Default::default();
        for a in &names {
            for b in &names {
                let all = distance(a, b, usize::MAX, &mut rows).expect("there is no limit");
                assert_eq!(all, slow_distance(a, b), "{a:?} {b:?}");
                for limit in 0..4 {
                    let found = distance(a, b, limit, &mut rows);
                    assert_eq!(
                        found,
                        Some(all).filter(|all| *all <= limit),
                        "{a:?} {b:?} {limit}"
                    );
                }
            }
        }
    }

    fn slow_distance(a: &[char], b: &[char]) -> usize {
        let ([.., x], [.., y]) = (a, b) else {
            return a.len().max(b.len());
        };
        let (a_rest, b_rest) = (&a[..a.len() - 1], &b[..b.len() - 1]);
        let mut best = (slow_distance(a_rest, b) + 1)
            .min(slow_distance(a, b_rest) + 1)
            .min(slow_distance(a_rest, b_rest) + usize::from(x != y));
        if let ([a_rest @ .., v, w], [b_rest @ .., x, y]) = (a, b)
            && (v, w) == (y, x)
        {
            best = best.min(slow_distance(a_rest, b_rest) + 1);
        }
        best
    }
}
