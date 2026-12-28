//! What stands between the name of a library and its declarations.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::ExternId;
use mosaic_syntax::ast::{self, Ident};

use super::Lang;
use crate::checker::Checker;
use crate::hash::Map;
use crate::text::similar;

/// The options, with the languages that have them and whether they can stand there several times.
const OPTIONS: [(&str, &[Lang], bool); 3] = [
    ("link", &[Lang::C], true),
    (
        "version",
        &[Lang::Js, Lang::Rust, Lang::Swift, Lang::Kotlin],
        false,
    ),
    ("features", &[Lang::Rust], true),
];

impl<'a> Checker<'a> {
    /// The language of a block, which is reported if there is none with this name.
    pub(super) fn language(&mut self, name: Ident) -> Option<Lang> {
        let found = Lang::from_word(name.name);
        if found.is_some() || name.name == Symbol::EMPTY {
            return found;
        }
        let text = name.name.as_str();
        let mut diagnostic = Diagnostic::error(
            "extern.language",
            name.span,
            format!("`{text}` isn't a language that a program can call"),
        );
        let other = match text.to_ascii_lowercase().as_str() {
            "javascript" | "typescript" | "ts" | "node" | "npm" => Some("js"),
            "rs" | "crate" => Some("rust"),
            "java" => Some("kotlin"),
            "webassembly" | "wat" => Some("wasm"),
            "objc" | "cpp" | "cxx" | "zig" => Some("c"),
            _ => None,
        };
        let words = Lang::ALL.map(Lang::word);
        match other.or_else(|| similar(text, words)) {
            Some(better) => {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `{better}`"),
                    name.span,
                    better,
                );
                if other == Some("c") {
                    diagnostic =
                        diagnostic.note("call it through functions with an interface for C");
                }
            }
            None => {
                diagnostic = diagnostic.note(
                    "there is `c`, `js`, `rust`, `swift`, `kotlin` and `wasm`; most other languages can make functions for C",
                );
            }
        }
        self.report(diagnostic);
        None
    }

    /// Checks the options of a block, and puts them into the program.
    pub(super) fn extern_options(&mut self, id: ExternId) {
        let info = &self.externs[id];
        let ast = info.ast;
        let Some(lang) = info.lang else {
            return;
        };
        let mut seen: Map<Symbol, Span> = Map::default();
        let mut options = Vec::new();
        for (name, value) in &ast.options {
            let Some((of, langs, repeats)) = self.known_option(*name, value, ast) else {
                continue;
            };
            if !langs.contains(&lang) {
                let has = langs.iter().map(|lang| lang.name());
                let has: Vec<&str> = has.collect();
                let has = match &has[..] {
                    [one] => (*one).to_string(),
                    [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                    [] => String::new(),
                };
                let whole = self.option_with_space(name.span, value.span);
                self.report(
                    Diagnostic::error(
                        "extern.option",
                        name.span,
                        format!("a library for {} has no `{of}`", lang.name()),
                    )
                    .note(format!("`{of}` is for {has}"))
                    .fix(FixStatus::Likely, "remove it", whole, ""),
                );
                continue;
            }
            if let Some(first) = seen.insert(name.name, name.span).filter(|_| !repeats) {
                let whole = self.option_with_space(name.span, value.span);
                self.report(
                    Diagnostic::error(
                        "extern.option",
                        name.span,
                        format!("a library has one `{of}`"),
                    )
                    .label(first, "the first one is here")
                    .fix(FixStatus::Likely, "remove this one", whole, ""),
                );
                continue;
            }
            match plain_text(value) {
                Some(text) => options.push((name.name, text)),
                None if matches!(value.kind, ast::ExprKind::Error) => {}
                None => {
                    let message = format!("`{of}` needs a text in quotes that is known here");
                    let mut diagnostic = Diagnostic::error("extern.option", value.span, message);
                    if let ast::ExprKind::Number(_) = value.kind {
                        let new = format!("\"{}\"", self.text(value.span));
                        let title = "put it in quotes";
                        diagnostic = diagnostic.fix(FixStatus::Certain, title, value.span, new);
                    }
                    self.report(diagnostic);
                }
            }
        }
        if !seen.contains_key(&Symbol::new("version")) {
            self.needs_version(ast, lang);
        }
        self.program.externs[id].options = options;
    }

    fn known_option(
        &mut self,
        name: Ident,
        value: &ast::Expr,
        ast: &ast::Extern,
    ) -> Option<(&'static str, &'static [Lang], bool)> {
        let text = name.name.as_str();
        let found = OPTIONS.iter().find(|(of, ..)| *of == text);
        if let Some(found) = found {
            return Some(*found);
        }
        let other = match text {
            "lib" | "library" | "links" => Some("link"),
            "feature" => Some("features"),
            _ => None,
        };
        let better = other.or_else(|| similar(text, OPTIONS.iter().map(|(of, ..)| *of)));
        let diagnostic = Diagnostic::error(
            "extern.option",
            name.span,
            format!("a library has no option `{text}`"),
        );
        let lang = Lang::from_word(ast.lang.name);
        let has = |of: &str| {
            let mut all = OPTIONS.iter();
            all.any(|(name, langs, _)| *name == of && lang.is_some_and(|l| langs.contains(&l)))
        };
        self.report(match better.filter(|of| has(of)) {
            Some(better) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            ),
            None => {
                let whole = self.option_with_space(name.span, value.span);
                diagnostic
                    .note("the options are `link`, `version` and `features`")
                    .fix(FixStatus::Likely, "remove it", whole, "")
            }
        });
        None
    }

    /// An option with the space before it.
    fn option_with_space(&self, name: Span, value: Span) -> Span {
        let text = &self.project.sources.file(name.file).text;
        let before = text[..name.start as usize].trim_end().len();
        Span::new(name.file, before as u32, value.end)
    }

    /// Reports a library that comes from elsewhere, where a version says which one is meant.
    fn needs_version(&mut self, ast: &ast::Extern, lang: Lang) {
        let source = ast.source.value.as_str();
        let is_file = source.starts_with("./") || source.starts_with("../");
        let comes_with_language = match lang {
            Lang::C | Lang::Wasm => true,
            // An address says itself what it leads to.
            Lang::Js => source.contains("://"),
            Lang::Rust => matches!(source, "std" | "core" | "alloc"),
            // A module without a version is one of the system.
            Lang::Swift => true,
            Lang::Kotlin => ["android.", "java.", "javax.", "kotlin."]
                .iter()
                .any(|own| source.starts_with(own)),
        };
        if is_file || comes_with_language || source.is_empty() {
            return;
        }
        let kind = match lang {
            Lang::Rust => "crate",
            _ => "package",
        };
        self.report(
            Diagnostic::error(
                "extern.version",
                ast.source.span,
                format!("nothing says which version of the {kind} `{source}` is meant"),
            )
            .note("write the one that you have tried after its name: `version \"1.2\"`"),
        );
    }
}

/// A text without anything in it that would have to be computed.
fn plain_text(e: &ast::Expr) -> Option<String> {
    match &e.kind {
        ast::ExprKind::Paren(inner) => plain_text(inner),
        ast::ExprKind::Str(parts) => match &parts[..] {
            [] => Some(String::new()),
            [ast::StrPart::Text(text)] => Some(text.to_string()),
            _ => None,
        },
        _ => None,
    }
}
