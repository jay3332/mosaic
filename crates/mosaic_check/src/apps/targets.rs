//! `targets { … }`

use mosaic_base::{Diagnostic, Symbol};
use mosaic_syntax::ast;

use super::{Once, or_similar};
use crate::checker::Checker;

/// What an app can be made for.
const TARGETS: [&str; 7] = [
    "web", "macos", "windows", "linux", "ios", "android", "terminal",
];

/// Other names for them.
const OTHERS: [(&str, &str); 13] = [
    ("iphone", "ios"),
    ("ipad", "ios"),
    ("iphoneos", "ios"),
    ("mac", "macos"),
    ("osx", "macos"),
    ("darwin", "macos"),
    ("win", "windows"),
    ("win32", "windows"),
    ("browser", "web"),
    ("html", "web"),
    ("tui", "terminal"),
    ("console", "terminal"),
    ("ubuntu", "linux"),
];

impl Checker<'_> {
    /// The names in `targets`, which are all if there are none.
    pub(super) fn targets(&mut self, ast: &ast::App) -> Vec<Symbol> {
        let mut found = Vec::with_capacity(ast.targets.len());
        let mut once = Once::default();
        for target in &ast.targets {
            if target.name == Symbol::EMPTY {
                continue;
            }
            if !TARGETS.contains(&target.name.as_str()) {
                let text = target.name.as_str().to_lowercase();
                let known = OTHERS.iter().find(|(other, _)| *other == text);
                let diagnostic = Diagnostic::error(
                    "app.target",
                    target.span,
                    format!("there is no target `{}`", target.name),
                )
                .note(format!(
                    "the targets are {}",
                    crate::text::list_of_names(TARGETS.iter())
                ));
                let diagnostic = match known {
                    Some((_, better)) => diagnostic.fix(
                        mosaic_base::FixStatus::Likely,
                        format!("use `{better}`"),
                        target.span,
                        *better,
                    ),
                    None => or_similar(diagnostic, *target, TARGETS),
                };
                self.report(diagnostic);
                continue;
            }
            match once.add(target.name, target.span, "app.target") {
                Ok(()) => found.push(target.name),
                Err(twice) => self.report(twice),
            }
        }
        found
    }
}
