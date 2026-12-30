//! `targets { … }`

use mosaic_base::{Diagnostic, Symbol};
use mosaic_syntax::ast;

use super::{Once, or_similar};
use crate::checker::Checker;

/// What an app is made for if it names nothing.
pub(crate) const TARGETS: [&str; 7] = [
    "web", "macos", "windows", "linux", "ios", "android", "terminal",
];

/// What an app can also be made for, but only if somebody asks for it, because most programs use something that isn't there.
const DEVICE: &str = "device";

/// Other names for them.
const OTHERS: [(&str, &str); 18] = [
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
    ("chip", DEVICE),
    ("board", DEVICE),
    ("embedded", DEVICE),
    ("firmware", DEVICE),
    ("microcontroller", DEVICE),
];

/// The target that somebody means with another name for it.
pub(crate) fn known_as(text: &str) -> Option<&'static str> {
    let found = OTHERS.iter().find(|(other, _)| *other == text);
    found.map(|(_, target)| *target)
}

/// Whether apps can be made for something with this name.
pub(crate) fn is_target(name: Symbol) -> bool {
    all().any(|target| name == target)
}

/// Everything that can stand in `targets`.
fn all() -> impl Iterator<Item = &'static str> + Clone {
    TARGETS.into_iter().chain([DEVICE])
}

/// Whether views of the system can't be shown there.
pub(crate) fn has_no_views(target: Symbol) -> bool {
    target == "terminal" || target == DEVICE
}

impl Checker<'_> {
    /// The names in `targets`, which are all if there are none.
    pub(super) fn targets(&mut self, ast: &ast::App) -> Vec<Symbol> {
        let mut found = Vec::with_capacity(ast.targets.len());
        let mut once = Once::default();
        for target in &ast.targets {
            if target.name == Symbol::EMPTY {
                continue;
            }
            if !is_target(target.name) {
                let text = target.name.as_str().to_lowercase();
                let known = known_as(&text);
                let diagnostic = Diagnostic::error(
                    "app.target",
                    target.span,
                    format!("there is no target `{}`", target.name),
                )
                .note(format!(
                    "the targets are {}",
                    crate::text::list_of_names(all())
                ));
                let diagnostic = match known {
                    Some(better) => diagnostic.fix(
                        mosaic_base::FixStatus::Likely,
                        format!("use `{better}`"),
                        target.span,
                        better,
                    ),
                    None => or_similar(diagnostic, *target, all()),
                };
                self.report(diagnostic);
                continue;
            }
            match once.add(target.name, target.span, "app.target") {
                None => found.push(target.name),
                Some(twice) => self.report(twice),
            }
        }
        found
    }
}
