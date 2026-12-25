//! Checks made when the whole file is known: upper and lower case of names, and `{name}` in strings.

use std::collections::{HashMap, HashSet};

use mosaic_base::{Diagnostic, Edit, FixStatus, Severity};

use super::Parser;
use crate::ast::{Ident, Pattern, PatternKind};
use crate::token::{CommentKind, TokenKind as T};

/// How a name is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Case {
    /// `UpperCamelCase`
    Upper,
    /// `snake_case`
    Snake,
}

/// Keywords in front of names in `UpperCamelCase`.
const TYPES: &[T] = &[
    T::Struct,
    T::Enum,
    T::Trait,
    T::Type,
    T::Component,
    T::Template,
    T::Theme,
    T::Layout,
    T::Draw,
    T::Gesture,
    T::Platform,
];

/// Keywords in front of names in `snake_case`.
const VALUES: &[T] = &[
    T::Let,
    T::Var,
    T::For,
    T::Func,
    T::Const,
    T::Property,
    T::Event,
    T::State,
    T::Computed,
    T::Context,
];

/// Names to report at the end.
#[derive(Default)]
pub(super) struct State {
    wrong: Vec<(Ident, Case, &'static str)>,
    /// In `extern` blocks and for `intrinsic` types, names are given by others.
    pub(super) off: bool,
    /// Tokens that were read as names, and the keywords that they are.
    pub(super) keywords: Vec<(usize, T)>,
    /// Keywords that were reported because they are used as names, each with the index of its diagnostic.
    pub(super) reserved: Vec<(T, usize)>,
    /// Keywords whose other places as a name were looked for, which goes through all tokens, and whether this was behind
    /// dots.
    pub(super) looked: Vec<(T, bool)>,
}

impl State {
    /// True once for each keyword and kind of place.
    pub(super) fn may_look(&mut self, kind: T, behind_dots: bool) -> bool {
        let what = (kind, behind_dots);
        let is_new = !self.looked.contains(&what);
        if is_new {
            self.looked.push(what);
        }
        is_new
    }

    /// Drops what [`Parser::declare`] noted about `name` last, because it turned out to be no name.
    pub(super) fn forget(&mut self, name: Ident) {
        if self.wrong.last().is_some_and(|(n, ..)| n.span == name.span) {
            self.wrong.pop();
        }
    }
}

/// True when `name` is written as `case` asks. Leading underscores don't matter.
fn fits(name: &str, case: Case) -> bool {
    let name = name.trim_start_matches('_');
    match case {
        Case::Snake => {
            !name.bytes().any(|b| b.is_ascii_uppercase()) && !name.starts_with(char::is_uppercase)
        }
        Case::Upper => !name.starts_with(char::is_lowercase) && !name.contains('_'),
    }
}

/// `fetchTracks`, `FetchTracks` and `FETCH_TRACKS` → `fetch_tracks`.
pub(super) fn to_snake(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (i, c) in chars.iter().enumerate() {
        if c.is_uppercase() {
            let after_lower = i > 0 && (chars[i - 1].is_lowercase() || chars[i - 1].is_numeric());
            let word_ends = i > 0
                && chars[i - 1].is_uppercase()
                && chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if (after_lower || word_ends) && !out.ends_with('_') {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(*c);
        }
    }
    out
}

/// `track_row`, `trackRow` and `TRACK_ROW` → `TrackRow`.
pub(super) fn to_upper(name: &str) -> String {
    let shouting = !name.contains(char::is_lowercase);
    let mut out = String::with_capacity(name.len());
    let mut start = true;
    for c in name.chars() {
        if c == '_' {
            start = true;
        } else if start {
            out.extend(c.to_uppercase());
            start = false;
        } else if shouting {
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

impl Parser<'_> {
    /// Checks the case of a declared name. `what` completes "… names are written".
    #[inline]
    pub(super) fn declare(&mut self, name: Ident, case: Case, what: &'static str) {
        let text = self.slice(name.span);
        // Types of the library that are written like `float`. The checker keeps their names for them.
        let is_vector = case == Case::Upper && matches!(text, "float2" | "float3" | "float4");
        // `{ … }` can't follow a component whose name begins with `_`. Scripts without upper-case letters can't do better.
        let is_fine = fits(text, case) && !(what == "component" && text.starts_with('_'));
        if !is_fine && !self.naming.off && !is_vector {
            self.naming.wrong.push((name, case, what));
        }
    }

    /// The same for the names that a pattern binds where it stands for nothing else, as behind `let` and `for`.
    pub(super) fn declare_names(&mut self, pattern: &Pattern) {
        let span = pattern.span;
        match &pattern.kind {
            PatternKind::Name(name) => {
                self.declare(Ident { name: *name, span }, Case::Snake, "variable");
            }
            PatternKind::Tuple(parts) | PatternKind::Or(parts) => {
                parts.iter().for_each(|p| self.declare_names(p));
            }
            PatternKind::Case {
                args: Some(args), ..
            } => args.iter().for_each(|p| self.declare_names(p)),
            _ => {}
        }
    }

    /// Reports each wrongly written name once, with a fix that renames it everywhere in the file.
    pub(super) fn report_names(&mut self) {
        if self.naming.wrong.is_empty() {
            return;
        }
        let mut uses: HashMap<&str, Vec<Edit>> = HashMap::new();
        let mut places = HashSet::new();
        for (name, ..) in &self.naming.wrong {
            uses.entry(self.slice(name.span)).or_default();
            places.insert(name.span.start);
        }
        let mut taken = HashSet::new();
        // What else has such a name, as the parameter in `struct point { }  func f(point: point) { }`.
        let (mut types, mut values) = (HashSet::new(), HashSet::new());
        let mut before = T::Eof;
        for (i, token) in self.tokens.iter().enumerate() {
            let before = std::mem::replace(&mut before, token.kind);
            let (text, skip) = match token.kind {
                kind if kind.is_name() => (self.slice(token.span), 0),
                T::StrName => (&self.slice(token.span)[1..], 1),
                _ => continue,
            };
            taken.insert(text);
            if let Some(edits) = uses.get_mut(text) {
                edits.push(self.edit(token.span.start + skip, token.span.end, ""));
                let next = self.tokens.get(i + 1).map_or(T::Eof, |t| t.kind);
                if places.contains(&token.span.start) {
                } else if TYPES.contains(&before) {
                    types.insert(text);
                } else if VALUES.contains(&before) || matches!(next, T::Colon | T::FatArrow) {
                    values.insert(text);
                }
            }
        }
        for (name, case, what) in std::mem::take(&mut self.naming.wrong) {
            let text = self.slice(name.span);
            // Later declarations with the same name are fixed by the first fix.
            let Some(mut edits) = uses.remove(text) else {
                continue;
            };
            let (better, style, severity) = match case {
                Case::Snake if text.starts_with(char::is_uppercase) => {
                    (to_snake(text), "snake_case", Severity::Error)
                }
                Case::Snake => (to_snake(text), "snake_case", Severity::Warning),
                Case::Upper if text.starts_with(char::is_lowercase) => {
                    (to_upper(text), "UpperCamelCase", Severity::Error)
                }
                Case::Upper => (to_upper(text), "UpperCamelCase", Severity::Warning),
            };
            let mut diagnostic = Diagnostic::new(
                severity,
                "naming.case",
                name.span,
                format!("{what} names are written in {style}, unlike `{text}`"),
            );
            let is_shared = match case {
                Case::Upper => values.contains(text),
                Case::Snake => types.contains(text),
            };
            let usable = !better.is_empty()
                && !is_shared
                && fits(&better, case)
                && !taken.contains(better.as_str())
                && !T::of_word(&better).is_keyword();
            if usable {
                for edit in &mut edits {
                    edit.text.clone_from(&better);
                }
                diagnostic = diagnostic.fix_edits(
                    FixStatus::Likely,
                    format!("rename it to `{better}`"),
                    edits,
                );
            }
            self.report(diagnostic);
        }
    }

    /// Warns about `{name}` in strings when the file declares or uses `name`.
    pub(super) fn report_braces_in_strings(&mut self) {
        let found = std::mem::take(&mut self.braces_in_strings);
        if found.is_empty() {
            return;
        }
        let known: HashSet<&str> = self
            .tokens
            .iter()
            .filter(|t| t.kind.is_name())
            .map(|t| self.slice(t.span))
            .collect();
        for brace in found {
            if !known.contains(brace.name.as_str()) {
                continue;
            }
            let text = self.slice(brace.span);
            self.report(
                Diagnostic::warning(
                    "syntax.interpolation",
                    brace.span,
                    format!("`{text}` is plain text here; interpolation is `${text}`"),
                )
                .fix(FixStatus::Likely, "add `$`", brace.span.at_start(), "$"),
            );
        }
    }

    /// `//!` lines after the first declaration document nothing.
    pub(super) fn report_late_module_docs(&mut self) {
        let first = self.tokens[0].span.start;
        let mut late = self
            .comments
            .iter()
            .filter(|c| c.kind == CommentKind::ModuleDoc && c.span.start >= first);
        let Some(comment) = late.next() else {
            return;
        };
        let marker = |at: u32| self.edit(at, at + 3, "///");
        let mut edits = vec![marker(comment.span.start)];
        edits.extend(late.map(|c| marker(c.span.start)));
        self.report(
            Diagnostic::error(
                "syntax.module_doc",
                comment.span,
                "`//!` describes the whole file and is read only at its top",
            )
            .fix_edits(
                FixStatus::Likely,
                "write `///` to describe the next declaration",
                edits,
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions() {
        for (from, snake, upper) in [
            ("fetchTracks", "fetch_tracks", "FetchTracks"),
            ("FetchTracks", "fetch_tracks", "FetchTracks"),
            ("FETCH_TRACKS", "fetch_tracks", "FetchTracks"),
            ("fetch_tracks", "fetch_tracks", "FetchTracks"),
            ("HTTPError", "http_error", "HTTPError"),
            ("row2Height", "row2_height", "Row2Height"),
            ("x", "x", "X"),
            ("ID", "id", "Id"),
            ("élan", "élan", "Élan"),
        ] {
            assert_eq!(to_snake(from), snake);
            assert_eq!(to_upper(from), upper);
            assert!(fits(snake, Case::Snake) && fits(upper, Case::Upper));
        }
        assert!(fits("名前", Case::Snake) && fits("名前", Case::Upper));
        assert!(fits("_unused", Case::Snake) && !fits("_Unused", Case::Snake));
        assert!(!fits("Track_Row", Case::Upper) && !fits("Éa", Case::Snake));
    }
}
