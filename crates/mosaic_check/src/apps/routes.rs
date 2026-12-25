//! `route "/notes/:id" => Note(id: route.id)`

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::CompId;
use mosaic_syntax::ast::{self, Ident, StrLit};

use super::constants::{Constant, Goal};
use crate::checker::Checker;
use crate::decl::ModuleId;

/// A part of a pattern, between two `/`.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Part<'p> {
    /// `notes`
    Fixed(&'p str),
    /// `:id`
    Name(&'p str),
    /// `*rest`
    Rest(&'p str),
}

impl<'a> Checker<'a> {
    pub(super) fn routes(&mut self, module: ModuleId, app: &'a ast::App) -> Vec<(String, CompId)> {
        let mut found = Vec::with_capacity(app.routes.len());
        let mut above: Vec<(Vec<Part<'a>>, Span)> = Vec::new();
        for (number, (pattern, view)) in app.routes.iter().enumerate() {
            let parts = match parts(pattern) {
                Ok(parts) => Some(parts),
                Err(wrong) => {
                    self.report(*wrong);
                    None
                }
            };
            let covering = parts.as_ref().and_then(|parts| {
                let mut above = above.iter();
                above.find(|(other, _)| covers(other, parts))
            });
            if let Some((_, first)) = covering {
                self.report(
                    Diagnostic::warning(
                        "route.unreachable",
                        pattern.span,
                        format!("no place gets to {:?}", pattern.value),
                    )
                    .label(*first, "this route fits every place that it would fit")
                    .note("the first route that fits is shown, so put special ones above general ones"),
                );
            }
            let names: Option<Vec<Symbol>> = parts
                .as_ref()
                .map(|parts| (parts.iter().filter_map(Part::name).map(Symbol::new)).collect());
            above.extend(parts.map(|parts| (parts, pattern.span)));
            let name = Ident {
                name: Symbol::new(&format!("route{}", number + 1)),
                span: pattern.span,
            };
            let comp = self.route_content(app.name.name, name, module, names.as_deref(), view);
            for noted in &self.comps[comp].codes {
                self.apps.constants.push(Constant {
                    effects: noted.effects.clone(),
                    what: "a route",
                    code: "const.not_pure",
                    goal: Goal::Nowhere,
                });
            }
            found.push((pattern.value.clone(), comp));
        }
        found
    }
}

impl<'p> Part<'p> {
    fn name(&self) -> Option<&'p str> {
        match self {
            Self::Fixed(_) => None,
            Self::Name(name) | Self::Rest(name) => Some(name),
        }
    }
}

/// Reads one part, whatever is wrong with it.
fn part(text: &str) -> Part<'_> {
    if let Some(name) = text.strip_prefix(':') {
        Part::Name(name)
    } else if let Some(name) = text.strip_prefix('*') {
        Part::Rest(name)
    } else {
        Part::Fixed(text)
    }
}

/// Splits a pattern at its `/`, or says what is wrong with it.
fn parts(pattern: &StrLit) -> Result<Vec<Part<'_>>, Box<Diagnostic>> {
    let text = pattern.value.as_str();
    let wrong = |message: String| Diagnostic::error("route.pattern", pattern.span, message);
    let fixed = |message: String, better: String| {
        let is_right = !better.is_empty() && is_fine(&better);
        let diagnostic = wrong(message);
        let literal = format!("{better:?}");
        Err(Box::new(match is_right {
            true => diagnostic.fix(
                FixStatus::Likely,
                format!("write `{better}`"),
                pattern.span,
                literal,
            ),
            false => diagnostic,
        }))
    };
    if text == "/" {
        return Ok(Vec::new());
    }
    if matches!(text, "*" | "**") {
        let message = "a pattern starts with `/`, and what `*` takes needs a name".to_owned();
        return fixed(message, "/*rest".to_owned());
    }
    let Some(rest) = text.strip_prefix('/') else {
        let better = format!("/{}", text.trim_end_matches('/'));
        return fixed("the pattern of a route starts with `/`".to_owned(), better);
    };
    if let Some(sign) = text.chars().find(|c| matches!(c, '?' | '#' | '%')) {
        let better = match sign {
            '%' => String::new(),
            _ => text[..text.find(sign).unwrap_or(0)].to_owned(),
        };
        let message = match sign {
            '%' => "a pattern has signs as people read them, and no `%` codes".to_owned(),
            _ => format!("a pattern ends before the `{sign}` of an address"),
        };
        return fixed(message, better);
    }
    let split: Vec<&str> = rest.split('/').collect();
    if split.contains(&"") {
        let parts: Vec<&str> = split.iter().copied().filter(|p| !p.is_empty()).collect();
        let better = format!("/{}", parts.join("/"));
        let message = match split.iter().position(|p| p.is_empty()) {
            Some(at) if at == split.len() - 1 => "a pattern doesn't end with `/`",
            _ => "there is nothing between two `/` of the pattern",
        };
        return fixed(message.to_owned(), better);
    }
    let mut parts: Vec<Part<'_>> = Vec::with_capacity(split.len());
    for (i, text) in split.iter().enumerate() {
        let part = part(text);
        let name = part.name().unwrap_or("");
        let inside = &text[usize::from(part.name().is_some())..];
        if matches!(*text, "*" | "**") {
            let message = "what `*` takes needs a name, as in `*rest`".to_owned();
            return fixed(message, format!("/{}", with_part(&split, i, "*rest")));
        }
        if let Some(at) = inside.find([':', '*']) {
            let (before, sign) = inside.split_at(at);
            let message = format!(
                "`{}` stands at the start of a part, for the whole of it, and not inside `{text}`",
                &sign[..1]
            );
            let better = match part {
                Part::Fixed(_) => format!("/{}", with_part(&split, i, &format!("{before}/{sign}"))),
                _ => String::new(),
            };
            return fixed(message, better);
        }
        if part.name().is_some() {
            if !is_name(name) {
                return Err(Box::new(wrong(format!(
                    "`{text}` has no name that code could use: letters, digits and `_`, with a lower-case letter first"
                ))));
            }
            if parts.iter().any(|p| p.name() == Some(name)) {
                return Err(Box::new(wrong(format!(
                    "the pattern has the name `{name}` twice"
                ))));
            }
        }
        if matches!(part, Part::Rest(_)) && i + 1 != split.len() {
            return Err(Box::new(wrong(format!(
                "`{text}` takes everything that follows, so it can only be the last part"
            ))));
        }
        parts.push(part);
    }
    Ok(parts)
}

fn is_fine(pattern: &str) -> bool {
    let pattern = StrLit {
        value: pattern.to_owned(),
        span: Span::default(),
    };
    parts(&pattern).is_ok()
}

fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The parts of a pattern with another one at a place.
fn with_part(parts: &[&str], at: usize, new: &str) -> String {
    let mut parts = parts.to_vec();
    parts[at] = new;
    parts.join("/")
}

/// Whether a pattern matches every place that another one matches.
fn covers(general: &[Part<'_>], special: &[Part<'_>]) -> bool {
    match (general, special) {
        ([Part::Rest(_)], _) => true,
        ([], []) => true,
        ([], _) | (_, []) => false,
        // It stands for any number of parts.
        (_, [Part::Rest(_)]) => false,
        ([Part::Name(_), general @ ..], [_, special @ ..]) => covers(general, special),
        ([Part::Fixed(a), general @ ..], [Part::Fixed(b), special @ ..]) => {
            a == b && covers(general, special)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pattern: &str) -> Vec<Part<'_>> {
        pattern[1..]
            .split('/')
            .filter(|p| !p.is_empty())
            .map(part)
            .collect()
    }

    #[test]
    fn what_a_pattern_covers() {
        let covered = |general, special| covers(&read(general), &read(special));
        assert!(covered("/", "/"));
        assert!(covered("/:id", "/home"));
        assert!(covered("/:id", "/:other"));
        assert!(covered("/*rest", "/"));
        assert!(covered("/*rest", "/a/:b"));
        assert!(covered("/a/*rest", "/a"));
        assert!(covered("/a/*rest", "/a/*more"));
        assert!(!covered("/:id", "/"));
        assert!(!covered("/:id", "/a/b"));
        assert!(!covered("/home", "/:id"));
        assert!(!covered("/a/*rest", "/b/c"));
        assert!(!covered("/:id", "/*rest"));
        assert!(!covered("/home", "/Home"));
    }

    #[test]
    fn what_a_pattern_can_be() {
        for right in [
            "/", "/a", "/a/:b", "/:a/:b", "/a/*rest", "/*rest", "/Größe", "/a.b",
        ] {
            assert!(is_fine(right), "{right}");
        }
        for wrong in [
            "", "a", "//", "/a/", "/a//b", "/a?b", "/a#b", "/a%20b", "/a:b", "/a*", "/*a/b",
            "/:a/:a", "/:", "/*", "/:a:b", "/:1",
        ] {
            assert!(!is_fine(wrong), "{wrong}");
        }
    }
}
