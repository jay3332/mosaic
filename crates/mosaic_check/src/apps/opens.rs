//! What the system opens with an app: `schemes` and `file_types`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Const, Expr, ExprKind, FileType};

use crate::checker::Checker;
use crate::project::FileIx;

/// Beginnings of addresses that no app can have for itself: the system or every browser has them.
const TAKEN: [&str; 14] = [
    "about",
    "blob",
    "chrome",
    "content",
    "data",
    "file",
    "ftp",
    "http",
    "https",
    "intent",
    "javascript",
    "ms-settings",
    "ws",
    "wss",
];

/// What is wrong with a scheme, and the one that was most likely meant.
fn wrong_scheme(scheme: &str) -> Option<(String, Option<String>)> {
    let is_scheme = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c))
    };
    if !is_scheme(scheme) {
        let before = scheme.split(':').next().unwrap_or_default();
        let better = before.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        let better = is_scheme(&better).then_some(better);
        let why = if scheme.contains(':') {
            format!(
                "a scheme is what stands before the colon of an address, and {scheme:?} has one"
            )
        } else {
            format!(
                "a scheme has small letters, digits, `+`, `-` and `.`, and begins with a letter, unlike {scheme:?}"
            )
        };
        return Some((why, better));
    }
    // One letter is a drive on Windows.
    if scheme.len() == 1 {
        return Some((format!("the scheme {scheme:?} is too short"), None));
    }
    TAKEN.contains(&scheme).then(|| {
        (
            format!("`{scheme}:` belongs to the system and to browsers"),
            None,
        )
    })
}

/// What is wrong with a kind of file.
fn wrong_file_type(kind: &FileType) -> Option<String> {
    if kind.name.trim().is_empty() || kind.name.contains(char::is_control) {
        return Some("a `FileType` needs a name for people, in one line".to_owned());
    }
    if kind.endings.is_empty() {
        return Some(format!(
            "{:?} has no `endings`, so no file is of this kind",
            kind.name
        ));
    }
    let is_ending = |e: &String| !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric());
    if let Some(wrong) = kind.endings.iter().find(|e| !is_ending(e)) {
        return Some(match wrong.strip_prefix('.') {
            Some(_) => format!("an ending is written without the dot, unlike {wrong:?}"),
            None => format!("an ending has letters and digits, unlike {wrong:?}"),
        });
    }
    let is_part = |p: &str| {
        p.starts_with(|c: char| c.is_ascii_alphanumeric())
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || "!#$&-^_.+".contains(c))
    };
    let mut parts = kind.mime.split('/');
    let is_mime = matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if is_part(a) && is_part(b));
    (!is_mime).then(|| {
        format!(
            "{:?} needs its MIME type, such as `application/x-todo`, and has {:?}",
            kind.name, kind.mime
        )
    })
}

fn text(value: &Expr) -> String {
    match &value.kind {
        ExprKind::Const(Const::Str(text)) => text.to_string(),
        _ => String::new(),
    }
}

fn items(value: &Expr) -> &[Expr] {
    match &value.kind {
        ExprKind::List(items) => items,
        _ => &[],
    }
}

/// Where an item of a list stands. A constant with a name has no such places, and what has a value doesn't know them.
fn place_of(written: &Expr, at: usize) -> Span {
    let item = items(written).get(at).map(|item| item.span);
    item.filter(|place| !place.is_empty())
        .unwrap_or(written.span)
}

fn file_type(value: &Expr) -> Option<FileType> {
    let ExprKind::Struct(fields) = &value.kind else {
        return None;
    };
    let [name, endings, mime, is_own] = fields.as_slice() else {
        return None;
    };
    Some(FileType {
        name: text(name),
        endings: items(endings).iter().map(text).collect(),
        mime: text(mime),
        is_own: matches!(is_own.kind, ExprKind::Const(Const::Bool(true))),
    })
}

impl Checker<'_> {
    /// Puts `schemes` into the app.
    pub(super) fn set_schemes(&mut self, value: &Expr, written: &Expr) {
        let schemes: Vec<String> = items(value).iter().map(text).collect();
        for (at, scheme) in schemes.iter().enumerate() {
            let place = place_of(written, at);
            if let Some((why, better)) = wrong_scheme(scheme) {
                let mut diagnostic = Diagnostic::error("app.setting", place, why).note(
                    "for example `schemes = [\"todo\"]`, for addresses such as `todo:/lists/7`",
                );
                // Not in place of the whole list, or of a name.
                let is_text = items(written)
                    .get(at)
                    .is_some_and(|item| matches!(item.kind, ExprKind::Const(_)));
                if let Some(better) = better.filter(|_| is_text) {
                    let title = format!("use `{better}`");
                    diagnostic =
                        diagnostic.fix(FixStatus::Likely, title, place, format!("{better:?}"));
                }
                self.report(diagnostic);
                return;
            }
            if schemes[..at].contains(scheme) {
                let why = format!("`{scheme}` is there twice");
                self.report(Diagnostic::error("app.setting", place, why));
                return;
            }
        }
        if let Some(app) = &mut self.program.app {
            app.schemes = schemes;
        }
    }

    /// Puts `file_types` into the app.
    pub(super) fn set_file_types(&mut self, value: &Expr, written: &Expr) {
        let kinds: Vec<FileType> = items(value).iter().filter_map(file_type).collect();
        let mut known: Vec<String> = Vec::new();
        for (at, kind) in kinds.iter().enumerate() {
            let twice = kind.endings.iter().map(|e| e.to_ascii_lowercase());
            let twice: Vec<String> = twice.filter(|e| known.contains(e)).collect();
            let wrong = wrong_file_type(kind).or_else(|| {
                let ending = twice.first()?;
                Some(format!("the ending `{ending}` is there twice"))
            });
            if let Some(why) = wrong {
                self.report(Diagnostic::error("app.setting", place_of(written, at), why).note(
                    "for example `FileType(\"To-do list\", endings: [\"todo\"], mime: \"application/x-todo\", is_own: true)`",
                ));
                return;
            }
            known.extend(kind.endings.iter().map(|e| e.to_ascii_lowercase()));
        }
        if !kinds.is_empty() && !self.asks_for_files() {
            self.report(
                Diagnostic::warning(
                    "app.files_unasked",
                    written.span,
                    "the system opens these files with the program, and the program never asks for them",
                )
                .note("`await arrivals.opened()` gives them"),
            );
        }
        if let Some(app) = &mut self.program.app {
            app.file_types = kinds;
        }
    }

    /// Whether the code of the package mentions `arrivals.opened`.
    fn asks_for_files(&self) -> bool {
        let Some(root) = self.project.root() else {
            return true;
        };
        let opened = Symbol::new("arrivals.opened");
        let services = self.program.services.iter();
        let mut methods = services
            .filter(|service| service.is_library)
            .flat_map(|service| &service.methods);
        let Some(func) = methods.find(|func| self.program.funcs[**func].name == opened) else {
            return true;
        };
        let Some(def) = self.funcs[*func].def else {
            return true;
        };
        self.index
            .references
            .iter()
            .any(|(span, to)| *to == def && self.project.files[FileIx(span.file.0)].package == root)
    }
}
