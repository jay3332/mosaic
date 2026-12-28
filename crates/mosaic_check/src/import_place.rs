//! Where an import goes that a file lacks: the checker, the editor and `mosaic fix` all ask here.

use mosaic_base::{Edit, FileId, Span};
use mosaic_syntax::Parsed;
use mosaic_syntax::ast::{Import, ItemKind};
use mosaic_syntax::token::CommentKind;

/// A place for a line with an import, and what has to stand around the line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ImportPlace {
    /// Where the line goes, in bytes.
    pub at: u32,
    before: &'static str,
    after: &'static str,
}

impl ImportPlace {
    /// The change that puts an import there.
    pub fn edit(self, file: FileId, import: &str) -> Edit {
        Edit {
            span: Span::new(file, self.at, self.at),
            text: format!("{}{import}{}", self.before, self.after),
        }
    }
}

/// The place for a new import in a file: below the last import, or below what is said about the whole file at its top. That is `//!`,
/// and other comments with an empty line or `//!` behind them. A comment that touches the first item belongs to the item.
///
/// ```
/// # use mosaic_check::import_place;
/// let text = "// Copyright 2026.\n\n//! A clock.\n\nconst a = 1\n";
/// let parsed = mosaic_syntax::parse(Default::default(), text);
/// let edit = import_place(text, &parsed).edit(Default::default(), "import std.time.{Date}");
/// assert_eq!((edit.span.start, &*edit.text), (32, "\nimport std.time.{Date}\n"));
/// ```
pub fn import_place(text: &str, parsed: &Parsed) -> ImportPlace {
    let mut items = parsed.module.items.iter().rev();
    if let Some(last) = items.find(|item| matches!(item.kind, ItemKind::Import(_))) {
        return ImportPlace {
            at: last.span.end,
            before: "\n",
            after: "",
        };
    }
    let head = head(text, parsed);
    let is_apart = |rest: &str| rest.is_empty() || rest.starts_with(['\n', '\r']);
    let after = if is_apart(&text[head..]) {
        "\n"
    } else {
        "\n\n"
    };
    let before = match &text[..head] {
        "" => "",
        above if above.ends_with('\n') => "\n",
        _ => "\n\n",
    };
    ImportPlace {
        at: head as u32,
        before,
        after,
    }
}

/// The edit that makes `name` of the module at `path` known in a file. If an import of the module has braces, it goes in there.
pub fn add_import(text: &str, parsed: &Parsed, file: FileId, path: &str, name: &str) -> Edit {
    let mut names = imports(parsed).filter(|import| is_of(import, path));
    if let Some(last) = names.find_map(|import| import.names.as_ref()?.last()) {
        let end = last.alias.unwrap_or(last.name).span;
        return Edit {
            span: end.at_end(),
            text: format!(", {name}"),
        };
    }
    let import = format!("import {path}.{{{name}}}");
    import_place(text, parsed).edit(file, &import)
}

/// The imports of a file.
fn imports(parsed: &Parsed) -> impl Iterator<Item = &Import> {
    let items = parsed.module.items.iter();
    items.filter_map(|item| match &item.kind {
        ItemKind::Import(import) => Some(import),
        _ => None,
    })
}

/// Whether an import is about the module at a path.
fn is_of(import: &Import, path: &str) -> bool {
    let parts = import.path.iter().map(|part| part.name.as_str());
    parts.eq(path.split('.'))
}

/// The end of what is said about the whole file at its top, with the line break.
fn head(text: &str, parsed: &Parsed) -> usize {
    let start = text.len() - text.trim_start_matches('\u{feff}').len();
    let first = parsed.tokens.iter().find(|token| !token.span.is_empty());
    let first = first.map_or(text.len(), |token| token.span.start as usize);
    let mut end = start;
    let mut comments = parsed.comments.iter().peekable();
    while let Some(comment) = comments.next_if(|comment| (comment.span.start as usize) < first) {
        // Documentation belongs to what follows, even after an empty line.
        if comment.kind == CommentKind::Doc {
            break;
        }
        let from = comment.span.end as usize;
        let to = comments
            .peek()
            .map_or(first, |next| first.min(next.span.start as usize));
        let line = text[from..]
            .find('\n')
            .map_or(text.len(), |at| from + at + 1);
        let breaks = text[from..to].matches('\n').count();
        let is_last = to == text.len();
        if comment.kind == CommentKind::ModuleDoc || breaks > 1 || is_last {
            end = line;
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with `import a.{B}` in it.
    fn with_import(text: &str) -> String {
        let parsed = mosaic_syntax::parse(FileId(0), text);
        let edit = add_import(text, &parsed, FileId(0), "a", "B");
        let mut out = text.to_owned();
        out.insert_str(edit.span.start as usize, &edit.text);
        out
    }

    #[test]
    fn places() {
        for (text, expected) in [
            ("", "import a.{B}\n"),
            ("const c = 1\n", "import a.{B}\n\nconst c = 1\n"),
            ("\nconst c = 1\n", "import a.{B}\n\nconst c = 1\n"),
            // What touches the item belongs to it.
            (
                "// Few.\nconst c = 1\n",
                "import a.{B}\n\n// Few.\nconst c = 1\n",
            ),
            (
                "/* Few. */ const c = 1\n",
                "import a.{B}\n\n/* Few. */ const c = 1\n",
            ),
            (
                "/// Few.\n\nconst c = 1\n",
                "import a.{B}\n\n/// Few.\n\nconst c = 1\n",
            ),
            // What is about the file stays on top.
            (
                "//! Few.\nconst c = 1\n",
                "//! Few.\n\nimport a.{B}\n\nconst c = 1\n",
            ),
            (
                "//! Few.\n\n/// One.\nconst c = 1\n",
                "//! Few.\n\nimport a.{B}\n\n/// One.\nconst c = 1\n",
            ),
            (
                "// Mine.\n\nconst c = 1\n",
                "// Mine.\n\nimport a.{B}\n\nconst c = 1\n",
            ),
            (
                "// Mine.\n//! Few.\nconst c = 1\n",
                "// Mine.\n//! Few.\n\nimport a.{B}\n\nconst c = 1\n",
            ),
            (
                "// Mine.\n// All.\n\n//! Few.\n//! Two.\n\n// One.\nconst c = 1\n",
                "// Mine.\n// All.\n\n//! Few.\n//! Two.\n\nimport a.{B}\n\n// One.\nconst c = 1\n",
            ),
            (
                "/* Mine.\n\n   All. */\n\nconst c = 1\n",
                "/* Mine.\n\n   All. */\n\nimport a.{B}\n\nconst c = 1\n",
            ),
            (
                "#!/usr/bin/env mosaic\n\nconst c = 1\n",
                "#!/usr/bin/env mosaic\n\nimport a.{B}\n\nconst c = 1\n",
            ),
            // Nothing but what is about the file.
            ("//! Few.", "//! Few.\n\nimport a.{B}\n"),
            ("// Mine.\n", "// Mine.\n\nimport a.{B}\n"),
            // Imports that are there.
            (
                "import b.{C}\nconst c = 1\n",
                "import b.{C}\nimport a.{B}\nconst c = 1\n",
            ),
            ("import a.{C, D as E}\n", "import a.{C, D as E, B}\n"),
            ("import a\n", "import a\nimport a.{B}\n"),
            (
                "const c = 1\nimport b\n",
                "const c = 1\nimport b\nimport a.{B}\n",
            ),
        ] {
            assert_eq!(with_import(text), expected, "{text:?}");
        }
    }

    #[test]
    fn windows_lines() {
        assert_eq!(
            with_import("//! Few.\r\n\r\nconst c = 1\r\n"),
            "//! Few.\r\n\nimport a.{B}\n\r\nconst c = 1\r\n",
        );
    }
}
