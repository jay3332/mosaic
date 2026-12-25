//! Finding a short, real use of something: in the example programs, the package that is open, and the library itself.

use mosaic_base::FileId;
use mosaic_check::Project;
use mosaic_syntax::token::{Token, TokenKind as T};

use crate::declarations::{Kind, PartKind};

use super::{Library, Topic};

include!(concat!(env!("OUT_DIR"), "/examples.rs"));

/// A program with an example of each component that the example programs don't show well.
pub(super) const GALLERY: &str = include_str!("gallery.mos");

/// A use of something.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Example {
    /// The file and the line that it is from, when it is from a real program.
    pub place: Option<(String, u32)>,
    /// One or more lines without a line break at the end.
    pub text: String,
}

/// Longer examples aren't quoted.
const MOST_LINES: usize = 10;

/// What a use looks like.
enum Pattern {
    /// `Button(…) { … }`: the whole view.
    View(String),
    /// `clock.now()`: the line around the use of something from a service.
    Service(String),
    /// `use Primary`, `gradient(…)`, `Border(…)`: the line around it.
    Name(String),
    /// `files.read`, `color.accent`: the line around it. Without the first part, `.black` and `mood.happy` both are uses.
    Member(Option<String>, String),
    /// `names.sorted()`: the line around something that values of a type have.
    Method(String),
    /// `Font(size: 20px)`, and `font.size` if nothing else has this name: the line around it.
    Field {
        of: String,
        name: String,
        is_only: bool,
    },
    /// `Row(pad: space.md)`, `Box(on hover(inside) => …)`: the view that is given an argument or listens to an event. The
    /// second part has the names of the views that it can be.
    Argument(String, Vec<String>),
}

impl Library<'_> {
    /// The best use of a topic that there is.
    pub fn example(&self, topic: Topic) -> Option<Example> {
        let Some(page) = self.page(topic) else {
            let text = self.entry(topic)?.example?.to_owned();
            return Some(Example { place: None, text });
        };
        let first = &page.declarations[0];
        let is_of_library = self.project.is_std(first.file);
        if first.kind == Kind::Component && is_of_library && self.part(topic).is_none() {
            let text = in_gallery(&page.name);
            if let Some(text) = text {
                return Some(Example { place: None, text });
            }
        }
        let pattern = match self.part(topic) {
            None if first.kind == Kind::Component => Pattern::View(page.name.clone()),
            None if first.kind == Kind::Service => Pattern::Service(page.name.clone()),
            None => match page.name.split_once('.') {
                Some((first, second)) => Pattern::Member(Some(first.into()), second.into()),
                None => Pattern::Name(page.name.clone()),
            },
            Some((_, part)) if matches!(part.kind, PartKind::Property | PartKind::Event) => {
                let views = self.pages.iter().filter(|other| {
                    let is_view = other.declarations[0].kind == Kind::Component;
                    is_view && (page.is_view() || other.name == page.name)
                });
                let views = views.map(|page| page.name.clone()).collect();
                Pattern::Argument(part.name.clone(), views)
            }
            Some((_, part)) if part.kind == PartKind::Field => Pattern::Field {
                of: page.name.clone(),
                name: part.name.clone(),
                is_only: self.is_only(&part.name),
            },
            Some((_, part))
                if matches!(part.kind, PartKind::Func | PartKind::Computed)
                    && first.kind != Kind::Service =>
            {
                Pattern::Method(part.name.clone())
            }
            Some((_, part)) => {
                let name = part.name.rsplit('.').next().unwrap_or_default().to_owned();
                let owner = match (first.kind, part.kind) {
                    (_, PartKind::Token) => part.name.split_once('.').map(|(group, _)| group),
                    (Kind::Service, _) => Some(page.name.as_str()),
                    _ => None,
                };
                Pattern::Member(owner.map(str::to_owned), name)
            }
        };
        self.programs(&pattern)
    }

    /// Whether a single thing in the library has a part with this name.
    fn is_only(&self, name: &str) -> bool {
        let all = self.pages.iter().flat_map(|page| &page.declarations);
        let parts = all.flat_map(|declaration| &declaration.parts);
        parts.filter(|part| part.name == name).count() == 1
    }

    fn programs(&self, pattern: &Pattern) -> Option<Example> {
        let mut best = None;
        for (path, text) in EXAMPLES {
            let parsed = mosaic_syntax::parse(FileId::default(), text);
            find(path, text, &parsed.tokens, pattern, &mut best);
        }
        // Own programs are next, and the library is the last, because it uses what others don't have.
        if best.is_none() {
            self.files(pattern, &mut best, |project, file| !project.is_std(file));
        }
        if best.is_none() {
            self.files(pattern, &mut best, |project, file| {
                project.is_std(file) && !project.sources().file(file).path.starts_with("std/icons/")
            });
        }
        best.map(|(_, example)| example)
    }

    fn files(
        &self,
        pattern: &Pattern,
        best: &mut Option<(i64, Example)>,
        filter: fn(&Project, FileId) -> bool,
    ) {
        for file in self
            .project
            .files()
            .filter(|file| filter(self.project, *file))
        {
            let source = self.sources().file(file);
            find(
                &source.path,
                &source.text,
                &self.project.parsed(file).tokens,
                pattern,
                best,
            );
        }
    }
}

/// What stands under the name of a component in the gallery.
fn in_gallery(name: &str) -> Option<String> {
    let mut lines = GALLERY
        .lines()
        .map(|line| line.get(4..).unwrap_or_default());
    lines.find(|line| {
        let names = line.strip_prefix("// ");
        names.is_some_and(|names| names.split(", ").any(|other| other == name))
    })?;
    // An empty line ends it, or the end of the block around the last one.
    let lines = lines.take_while(|line| !line.is_empty());
    Some(lines.collect::<Vec<_>>().join("\n"))
}

/// Compares every use in a file with the best one so far.
fn find(
    path: &str,
    text: &str,
    tokens: &[Token],
    pattern: &Pattern,
    best: &mut Option<(i64, Example)>,
) {
    let word = |at: usize| {
        tokens
            .get(at)
            .map_or("", |t| &text[t.span.start as usize..t.span.end as usize])
    };
    let kind = |at: usize| tokens.get(at).map_or(T::Eof, |t| t.kind);
    for at in 0..tokens.len() {
        let before = at.checked_sub(1);
        let before_kind = before.map_or(T::Eof, &kind);
        let is_declared = matches!(
            before_kind,
            T::Component
                | T::Template
                | T::Func
                | T::Struct
                | T::Enum
                | T::Trait
                | T::Service
                | T::Context
        );
        let (start, end, richness) = match pattern {
            Pattern::View(name) => {
                let is_view = word(at) == name
                    && matches!(kind(at + 1), T::LParen | T::LBrace)
                    && !is_declared
                    // The names of a rule, a property and a test.
                    && !matches!(before_kind, T::For | T::Dot | T::Colon | T::Render | T::Explore);
                if !is_view {
                    continue;
                }
                let mut end = at;
                let mut names = 0;
                if kind(at + 1) == T::LParen {
                    end = matching(tokens, at + 1);
                    names = count_arguments(tokens, at + 1, end);
                }
                if kind(end + 1) == T::LBrace {
                    end = matching(tokens, end + 1);
                    names += 1;
                }
                (at, end, names.min(4))
            }
            Pattern::Name(name) if word(at) == name && !is_declared && before_kind != T::Dot => {
                let Some(line) = line_around(text, tokens, at) else {
                    continue;
                };
                // `Font(…)` and `Font.of(…)` say more than a type does, and that more than `-> Font`.
                let richness = match (kind(at + 1), before_kind) {
                    (T::LParen | T::Dot, _) => 2,
                    (_, T::Colon | T::Arrow | T::Lt) => 0,
                    _ => 1,
                };
                (line.0, line.1, richness)
            }
            Pattern::Service(name)
                if word(at) == name && kind(at + 1) == T::Dot && before_kind != T::Dot =>
            {
                let Some(line) = line_around(text, tokens, at) else {
                    continue;
                };
                (line.0, line.1, usize::from(kind(at + 3) == T::LParen))
            }
            Pattern::Member(owner, name)
                if word(at) == name
                    && matches!(before_kind, T::Dot | T::QuestionDot)
                    && owner
                        .as_ref()
                        .is_none_or(|owner| at >= 2 && word(at - 2) == owner) =>
            {
                let Some(line) = line_around(text, tokens, at) else {
                    continue;
                };
                (line.0, line.1, usize::from(kind(at + 1) == T::LParen))
            }
            Pattern::Method(name) if word(at) == name && is_of_value(tokens, at) => {
                let Some(line) = line_around(text, tokens, at) else {
                    continue;
                };
                (line.0, line.1, usize::from(kind(at + 1) == T::LParen))
            }
            Pattern::Field { of, name, is_only } if word(at) == name => {
                let is_given = matches!(before_kind, T::LParen | T::Comma)
                    && kind(at + 1) == T::Colon
                    && callee(tokens, at).is_some_and(|callee| word(callee) == of);
                if !is_given && !(*is_only && is_of_value(tokens, at)) {
                    continue;
                }
                let Some(line) = line_around(text, tokens, at) else {
                    continue;
                };
                (line.0, line.1, usize::from(is_given))
            }
            Pattern::Argument(name, views) if word(at) == name => {
                let is_argument =
                    matches!(before_kind, T::LParen | T::Comma) && kind(at + 1) == T::Colon;
                let is_event = before.is_some_and(|before| word(before) == "on");
                if !is_argument && !is_event {
                    continue;
                }
                // An argument on a line of its own doesn't show whose it is.
                let line = line_around(text, tokens, at);
                let Some(line) = line.filter(|line| views.iter().any(|v| v == word(line.0))) else {
                    continue;
                };
                (line.0, line.1, 1)
            }
            _ => continue,
        };
        let (from, to) = (
            tokens[start].span.start as usize,
            tokens[end].span.end as usize,
        );
        let quote = without_indent(text, from, to);
        let lines = quote.lines().count();
        if lines > MOST_LINES {
            continue;
        }
        // Many arguments teach more, and long lines are hard to read.
        let score = richness as i64 * 40 - quote.len() as i64 - lines as i64 * 10;
        if best.as_ref().is_none_or(|(best, _)| score > *best) {
            let line = text[..from].matches('\n').count() as u32 + 1;
            let example = Example {
                place: Some((path.to_owned(), line)),
                text: quote,
            };
            *best = Some((score, example));
        }
    }
}

/// Whether a name is that of a member of the value before it, as in `a.b`. In `case .b` and `f(.b)`, there is none.
fn is_of_value(tokens: &[Token], at: usize) -> bool {
    let Some([value, dot]) = at.checked_sub(2).map(|from| [tokens[from], tokens[from + 1]]) else {
        return false;
    };
    matches!(dot.kind, T::Dot | T::QuestionDot) && value.span.end == dot.span.start
}

/// What the brackets around a token belong to: `Font` for `size` in `Font(size: 20px)`.
fn callee(tokens: &[Token], at: usize) -> Option<usize> {
    let mut depth = 0;
    for before in (0..at).rev() {
        match tokens[before].kind {
            T::RParen | T::RBrace | T::RBracket | T::StrClose => depth += 1,
            T::LParen | T::LBrace | T::LBracket | T::StrOpen if depth > 0 => depth -= 1,
            T::LParen => return before.checked_sub(1),
            T::LBrace | T::LBracket | T::StrOpen => return None,
            _ => {}
        }
    }
    None
}

/// The token that closes the bracket at `open`.
fn matching(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0i32;
    for (at, token) in tokens.iter().enumerate().skip(open) {
        match token.kind {
            T::LParen | T::LBrace | T::LBracket | T::StrOpen => depth += 1,
            T::RParen | T::RBrace | T::RBracket | T::StrClose => depth -= 1,
            _ => {}
        }
        if depth <= 0 {
            return at;
        }
    }
    tokens.len().saturating_sub(1)
}

/// How many arguments there are between two brackets.
fn count_arguments(tokens: &[Token], open: usize, close: usize) -> usize {
    let mut at = open + 1;
    let mut count = usize::from(at < close);
    while at < close {
        match tokens[at].kind {
            T::LParen | T::LBrace | T::LBracket | T::StrOpen => at = matching(tokens, at),
            T::Comma if at + 1 < close => count += 1,
            _ => {}
        }
        at += 1;
    }
    count
}

/// The first and last token of the line around a token, with what is opened in it.
fn line_around(text: &str, tokens: &[Token], at: usize) -> Option<(usize, usize)> {
    let place = tokens[at].span.start as usize;
    let line = text[..place].rfind('\n').map_or(0, |at| at + 1);
    let first = tokens.partition_point(|token| (token.span.start as usize) < line);
    let line_end = text[place..]
        .find('\n')
        .map_or(text.len(), |end| place + end);
    let mut last = first;
    while last + 1 < tokens.len() && (tokens[last + 1].span.end as usize) <= line_end {
        if tokens[last + 1].kind == T::Eof {
            break;
        }
        last += 1;
    }
    // A line that is only a part of something can't be understood alone.
    let mut depth = 0i32;
    for token in &tokens[first..=last] {
        match token.kind {
            T::LParen | T::LBrace | T::LBracket => depth += 1,
            T::RParen | T::RBrace | T::RBracket => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    if depth > 0 {
        let open = (first..=last).find(|at| {
            matches!(tokens[*at].kind, T::LParen | T::LBrace | T::LBracket)
                && matching(tokens, *at) > last
        })?;
        last = matching(tokens, open);
    }
    // A line that goes on with the value before it, or isn't complete without the next one, can't be understood alone either.
    let before = first.checked_sub(1).map_or(T::Eof, |at| tokens[at].kind);
    let starts_value = matches!(
        before,
        T::LParen | T::LBracket | T::LBrace | T::Comma | T::Eq | T::FatArrow | T::Colon
    );
    let goes_on = matches!(tokens[first].kind, T::Dot | T::QuestionDot) && !starts_value;
    if goes_on || matches!(tokens[last].kind, T::Eq | T::FatArrow) {
        return None;
    }
    // `icon: .trash,` is an argument, and the comma belongs to the next one.
    if last > first && tokens[last].kind == T::Comma {
        last -= 1;
    }
    Some((first, last))
}

/// A part of a text whose lines all start as far to the left as possible.
fn without_indent(text: &str, from: usize, to: usize) -> String {
    let start = text[..from].rfind('\n').map_or(0, |at| at + 1);
    let indent = text[start..].len() - text[start..].trim_start_matches(' ').len();
    let quote = &text[from..to];
    let lines = quote.lines().map(|line| {
        let spaces = line.len() - line.trim_start_matches(' ').len();
        &line[spaces.min(indent)..]
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Which programs [`Library::example`] looks at first.
#[cfg(test)]
pub(super) fn programs() -> impl Iterator<Item = &'static str> {
    EXAMPLES.iter().map(|(path, _)| *path)
}
