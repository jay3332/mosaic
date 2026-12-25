//! `/** … */`: words for people, and tags for tools.

use crate::docs::{Docs, inside, tidy};

/// A comment above a declaration.
pub(super) struct Comment {
    /// What stands before the first tag.
    words: String,
    /// `@deprecated Use …`, each with everything up to the next one.
    tags: Vec<String>,
}

impl Comment {
    /// Reads a comment with its signs, or an empty text.
    pub fn new(comment: &str) -> Self {
        if comment.is_empty() {
            return Self {
                words: String::new(),
                tags: Vec::new(),
            };
        }
        let text = inside(comment);
        let mut words = String::new();
        let mut tags: Vec<String> = Vec::new();
        let mut is_code = false;
        for line in text.lines() {
            let start = line.trim_start();
            is_code ^= start.starts_with("```");
            let is_tag = !is_code
                && start.starts_with('@')
                && start[1..].starts_with(|c: char| c.is_ascii_alphabetic());
            if is_tag {
                tags.push(start[1..].to_owned());
                continue;
            }
            let to = tags.last_mut().unwrap_or(&mut words);
            to.push('\n');
            to.push_str(line);
        }
        Self { words, tags }
    }

    fn tag(&self, name: &str) -> Option<&str> {
        let mut tags = self.tags.iter().filter_map(|tag| tag.strip_prefix(name));
        tags.find(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
    }

    pub fn is_deprecated(&self) -> bool {
        self.tag("deprecated").is_some()
    }

    /// Whether it isn't meant for people who use the package.
    pub fn is_hidden(&self) -> bool {
        ["internal", "private", "hidden", "ignore"]
            .iter()
            .any(|name| self.tag(name).is_some())
    }

    pub fn can_throw(&self) -> bool {
        ["throws", "throw", "exception"]
            .iter()
            .any(|name| self.tag(name).is_some())
    }

    /// The words, in the form of the model.
    pub fn text(&self, docs: Docs) -> String {
        if docs == Docs::None {
            return String::new();
        }
        let has_words = !self.words.trim().is_empty();
        // Some write `@description` or `@summary` above everything.
        let words = if has_words {
            &self.words
        } else {
            ["description", "summary", "desc"]
                .iter()
                .find_map(|name| self.tag(name))
                .unwrap_or("")
        };
        let words = words.trim_start_matches(|c: char| c == '-' || c.is_whitespace());
        tidy(&plain(&unlinked(words)), docs)
    }
}

/// `{@link Map | a map}` is `a map`, and `{@link Map}` is `Map` as code.
fn unlinked(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, link)) = rest.split_once("{@link") {
        let Some((inside, after)) = link.split_once('}') else {
            break;
        };
        out.push_str(before);
        // `{@linkcode Map}`
        let inside = inside
            .trim_start_matches(|c: char| c.is_ascii_lowercase())
            .trim();
        match inside.split_once(['|', ' ']) {
            Some((_, words)) => out.push_str(words.trim_start_matches('|').trim()),
            None if inside.contains("://") => out.push_str(inside),
            None => {
                out.push('`');
                out.push_str(inside);
                out.push('`');
            }
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Without the tags of HTML that some texts have. What stands between backticks stays.
fn plain(text: &str) -> String {
    const TAGS: &[&str] = &[
        "p", "br", "b", "i", "em", "strong", "code", "a", "ul", "ol", "li", "div", "span", "h1",
        "h2", "h3",
    ];
    let mut out = String::new();
    let mut rest = text;
    let mut is_code = false;
    while let Some(i) = rest.find(['<', '`']) {
        out.push_str(&rest[..i]);
        if rest[i..].starts_with('`') {
            is_code = !is_code;
            out.push('`');
            rest = &rest[i + 1..];
            continue;
        }
        let inner = rest[i + 1..].split_once('>').map(|(inner, _)| inner);
        let tag = inner.map(|inner| {
            inner
                .trim_start_matches('/')
                .split([' ', '/'])
                .next()
                .unwrap_or("")
                .to_lowercase()
        });
        match (inner, tag) {
            (Some(inner), Some(tag)) if !is_code && TAGS.contains(&tag.as_str()) => {
                match tag.as_str() {
                    "code" => out.push('`'),
                    "li" if !inner.starts_with('/') => out.push_str("\n- "),
                    "p" | "br" | "div" => out.push(' '),
                    _ => {}
                }
                rest = &rest[i + 1 + inner.len() + 1..];
            }
            _ => {
                out.push('<');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_tags() {
        let it = Comment::new(
            "/**\n * Draws a {@link Shape}, with {@link Look | a look}.\n *\n * More.\n * @throws {Error} never\n * @deprecated\n */",
        );
        assert_eq!(it.text(Docs::Short), "Draws a `Shape`, with a look.");
        assert!(it.is_deprecated() && it.can_throw() && !it.is_hidden());
        let it = Comment::new(
            "/** @description <p>Has <code>a &lt; b</code>, `<p>` and a < b.</p>\n * @internalLink x */",
        );
        assert_eq!(it.text(Docs::Short), "Has `a &lt; b`, `<p>` and a < b.");
        assert!(!it.is_hidden());
        assert_eq!(Comment::new("").text(Docs::Full), "");
    }
}
