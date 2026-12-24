//! Imports from other languages, turned into `import a.b.{C}`.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::super::Parser;
use super::super::naming::to_snake;
use crate::ast::{ExprKind, Ident, Import, ImportName, StrPart};
use crate::token::TokenKind as T;

/// Packages that hold what the prelude gives here.
const FRAMEWORKS: &[&str] = &[
    "react",
    "react-dom",
    "react-native",
    "preact",
    "vue",
    "svelte",
    "solid-js",
    "lit",
    "mosaic",
    "mosaic/ui",
    "@mosaic/ui",
];

impl Parser<'_> {
    /// After `import`: `X from "…"` or `X, { Y } from "…"`.
    pub(in super::super) fn js_import(&self) -> bool {
        self.tok.kind.is_name()
            && ((self.nth(1) == T::Comma && matches!(self.nth(2), T::LBrace | T::Star))
                || (self.nth(1) == T::Ident && self.nth_word(1) == "from" && self.nth(2) == T::Str))
    }

    /// `import a, b`, from Python, at the `,`.
    #[cold]
    pub(in super::super) fn several_imports(&mut self) {
        let start = self.tok.span;
        let mut edits = Vec::new();
        while self.at(T::Comma) && self.same_line() && self.same_line_name(1) {
            let comma = self.tok.span;
            edits.push(self.edit(comma.start, comma.end, "\nimport"));
            self.bump();
            self.path();
        }
        let span = start.to(self.prev.span);
        self.report(
            Diagnostic::error("syntax.import", span, "each `import` names one module").fix_edits(
                FixStatus::Certain,
                "import each on a line of its own",
                edits,
            ),
        );
    }

    /// `import { A, B as C } from "a/b"` and the other forms of JavaScript, after `import`.
    #[cold]
    pub(in super::super) fn foreign_import(&mut self, start: u32) -> Option<Import> {
        let mut names = Vec::new();
        let mut whole = false;
        loop {
            match self.tok.kind {
                T::LBrace => names.extend(self.import_names()),
                T::Star => {
                    whole = true;
                    self.bump();
                    if self.eat(T::As) && self.tok.kind.is_name() {
                        self.bump();
                    }
                }
                T::Comma => self.bump(),
                T::Ident if self.word() == "from" => {
                    self.bump();
                    break;
                }
                kind if kind.is_name() && self.same_line() => names.push(ImportName {
                    name: self.ident(),
                    alias: None,
                }),
                _ => break,
            }
        }
        if !(self.at(T::Str) && self.same_line()) {
            self.expected("a module; imports are written `import a.b.{C}`");
            self.skip_line();
            return None;
        }
        let source = self.tok.span;
        let string = self.string();
        let module = match string.kind {
            ExprKind::Str(parts) => match parts.into_iter().next() {
                Some(StrPart::Text(text)) => text,
                _ => String::new(),
            },
            _ => String::new(),
        };
        self.imported(
            start,
            source,
            &module,
            '/',
            if whole { None } else { Some(names) },
        )
    }

    /// `from a.b import C, D`, from Python, at `from`.
    #[cold]
    pub(in super::super) fn python_import(&mut self) -> Option<Import> {
        let start = self.tok.span.start;
        self.bump();
        let first = self.tok.span;
        let path = self.path();
        let source = first.to(self.prev.span);
        if !self.eat(T::Import) {
            self.expected("`import`");
            self.skip_line();
            return None;
        }
        let mut names = Vec::new();
        let mut whole = false;
        if self.at(T::LParen) {
            names = self.list("a name", |p| {
                p.tok.kind.is_name().then(|| ImportName {
                    name: p.ident(),
                    alias: None,
                })
            });
        } else {
            while self.same_line() && (self.tok.kind.is_name() || self.at(T::Star)) {
                if self.eat(T::Star) {
                    whole = true;
                    break;
                }
                let name = self.ident();
                let alias = (self.eat(T::As) && self.tok.kind.is_name()).then(|| self.ident());
                names.push(ImportName { name, alias });
                if !self.eat(T::Comma) {
                    break;
                }
            }
        }
        let parts: Vec<&str> = path.parts.iter().map(|p| p.name.as_str()).collect();
        let module = parts.join(".");
        self.imported(
            start,
            source,
            &module,
            '.',
            if whole { None } else { Some(names) },
        )
    }

    /// Reports a whole foreign import and gives ours.
    fn imported(
        &mut self,
        start: u32,
        source: Span,
        module: &str,
        separator: char,
        names: Option<Vec<ImportName>>,
    ) -> Option<Import> {
        let span = self.span_from(start);
        if FRAMEWORKS.contains(&module) {
            let edit = self.edit(start, span.end, "");
            self.report(
                Diagnostic::error(
                    "syntax.import",
                    span,
                    "views and everything else in the prelude need no import",
                )
                .fix_edits(FixStatus::Likely, "remove it", vec![edit]),
            );
            return None;
        }
        let parts: Vec<String> = module
            .split(separator)
            .filter(|part| !matches!(*part, "" | "." | ".." | "@" | "~" | "src"))
            .map(|part| {
                let part = part.split('.').next().unwrap_or(part);
                to_snake(&part.replace('-', "_"))
                    .chars()
                    .filter(|c| c.is_alphanumeric() || *c == '_')
                    .collect::<String>()
            })
            .filter(|part| part.starts_with(|c: char| c.is_alphabetic() || c == '_'))
            .collect();
        let mut text = format!("import {}", parts.join("."));
        let names = names.filter(|n| !n.is_empty());
        if let Some(names) = &names {
            let list: Vec<String> = names
                .iter()
                .map(|n| match n.alias {
                    Some(alias) => format!("{} as {}", n.name.name, alias.name),
                    None => n.name.name.to_string(),
                })
                .collect();
            text = format!("{text}.{{{}}}", list.join(", "));
        }
        let mut diagnostic = Diagnostic::error(
            "syntax.import",
            span,
            "imports are written `import folder.file.{Name}`",
        );
        if !parts.is_empty() {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("write `{text}`"),
                span,
                text.clone(),
            );
        }
        self.report(diagnostic);
        Some(Import {
            path: parts
                .iter()
                .map(|part| Ident {
                    name: part.as_str().into(),
                    span: source,
                })
                .collect(),
            names,
        })
    }

    /// `import a.b.*`, at `*`.
    #[cold]
    pub(in super::super) fn import_all(&mut self) {
        let span = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.import",
                span,
                "imports list the names they bring in: `import a.b.{C, D}`",
            )
            .note("`import a.b` makes everything in it available as `b.C`."),
        );
        self.bump();
    }

    /// `use a::b`, from Rust, at `use`.
    #[cold]
    pub(in super::super) fn rust_use(&mut self) {
        let span = self.tok.span;
        self.grouped(
            self.recovery.item,
            Diagnostic::error(
                "syntax.import",
                span,
                "imports are written `import folder.file.{Name}`",
            )
            .fix(FixStatus::Certain, "write `import`", span, "import"),
        );
        self.tok.kind = T::Import;
    }

    /// `/` or `::` in the path of an import.
    #[cold]
    pub(in super::super) fn odd_import_separator(&mut self) {
        let mut span = self.tok.span;
        if self.at(T::Colon) && self.second_touches(T::Colon) {
            self.bump();
            span = span.to(self.tok.span);
        }
        self.grouped(
            self.recovery.item,
            Diagnostic::error(
                "syntax.import",
                span,
                "the parts of a module's path are joined with `.`",
            )
            .fix(FixStatus::Certain, "write `.`", span, "."),
        );
        self.bump();
    }

    /// `import a.b.C`, after `C`.
    #[cold]
    pub(in super::super) fn import_name_in_path(&mut self, name: Ident) {
        let edits = vec![
            self.edit(name.span.start, name.span.start, "{"),
            self.edit(name.span.end, name.span.end, "}"),
        ];
        self.grouped(
            self.recovery.item,
            Diagnostic::error(
                "syntax.import",
                name.span,
                "names from a module go in braces",
            )
            .fix_edits(FixStatus::Certain, "add braces", edits),
        );
    }
}
