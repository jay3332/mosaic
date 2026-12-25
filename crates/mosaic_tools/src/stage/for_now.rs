//! Themes and the `app`, until the checker compiles them.
//!
//! The checker knows which tokens there are, but not their values, and nothing of what is in an `app`. So before the check, this
//! writes them behind the text of their files in another form: a function for each token, a component for each window, and one
//! called `Router`. After it, the program gets the themes and the app that these stand for. What the checker says about the
//! additions is left out.
//!
//! Once a test here says that the checker knows themes, all of this goes, with [`Added`] in `script.rs`.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

use mosaic_base::{Diagnostic, FileId, IndexVec, Span, Symbol};
use mosaic_check::{Checked, Project};
use mosaic_ir::{App, Expr, ExprKind, FuncBody, FuncId, Provided, Theme, ThemeId, TokenId, Window};
use mosaic_syntax::ast::{self, ArgKind, ItemKind, ThemeEntry};
use mosaic_syntax::token::TokenKind as T;

/// What the names of components for windows begin with.
const WINDOW: &str = "StageWindow";

/// What was written behind the files.
#[derive(Clone, Debug, Default)]
pub(crate) struct Added {
    /// The files, and where the additions begin.
    files: Vec<(FileId, u32)>,
    /// Themes by name, with the beginning of the names of their functions.
    themes: Vec<(String, String)>,
    /// What is needed of the library that nothing in the program mentions: functions, and implementations that the app provides.
    pub library: Vec<String>,
    app: Option<AddedApp>,
}

#[derive(Clone, Debug)]
struct AddedApp {
    name: Symbol,
    title: String,
    theme: String,
    dark_theme: String,
    /// Windows by name, and which arguments they have.
    windows: Vec<(Symbol, Vec<Symbol>)>,
    provides: Vec<(Symbol, Symbol)>,
    span: Span,
}

/// A theme as it is written.
struct Written<'a> {
    file: FileId,
    ast: &'a ast::Theme,
}

/// A token as a theme has it.
struct Value<'a> {
    file: FileId,
    value: Span,
    ty: Option<(FileId, &'a ast::Type)>,
}

type Values<'a> = BTreeMap<(Symbol, Symbol), Value<'a>>;

impl Added {
    /// Adds what the app of a program needs, and a theme that somebody wants in its place.
    pub fn to(project: &mut Project, theme: Option<&str>) -> Self {
        let before = project.clone();
        let themes: Vec<Written<'_>> = written(&before)
            .filter_map(|(file, item)| match &item.kind {
                ItemKind::Theme(ast) => Some(Written { file, ast }),
                _ => None,
            })
            .collect();
        let app = written(&before).find_map(|(file, item)| match &item.kind {
            ItemKind::App(app) if !before.is_std(file) => Some((file, item, app)),
            _ => None,
        });
        let mut added = Self::default();
        let mut texts: BTreeMap<FileId, String> = BTreeMap::new();
        let of_app = |setting: &str| {
            let (_, _, app) = app?;
            let (_, value) = app.settings.iter().find(|(name, _)| name.name == setting)?;
            Some(last_name(&before, value.span))
        };
        let usual = of_app("theme").unwrap_or_else(|| "Base".into());
        let dark = of_app("dark_theme").unwrap_or_else(|| usual.clone());
        for name in [Some(usual.as_str()), Some(&dark), theme]
            .into_iter()
            .flatten()
        {
            if !added.themes.iter().any(|(known, _)| known == name)
                && let Some(chain) = chain(&themes, name)
            {
                let prefix = format!("stage_{}_", added.themes.len());
                let file = chain.last().expect("a theme is based on itself").file;
                let text = texts.entry(file).or_default();
                write_theme(&before, &chain, &prefix, text, &mut added.library);
                added.themes.push((name.to_owned(), prefix));
            }
        }
        if let Some((file, item, app)) = app {
            let text = texts.entry(file).or_default();
            let app = write_app(&before, file, item, app, [usual, dark], text);
            added
                .library
                .extend(app.provides.iter().map(|(_, by)| by.to_string()));
            added.app = Some(app);
        }
        for (file, text) in texts {
            let old = &before.sources().file(file).text;
            added.files.push((file, old.len() as u32));
            project.set_file(file, format!("{old}\n{text}"));
        }
        added
    }

    /// Whether something that the checker has found is about the additions.
    pub fn has(&self, diagnostic: &Diagnostic) -> bool {
        self.is_in(diagnostic.span)
    }

    fn is_in(&self, span: Span) -> bool {
        self.files
            .iter()
            .any(|(file, from)| *file == span.file && *from <= span.start)
    }

    /// Gives the program its themes and its app.
    pub fn complete(&self, checked: &mut Checked) {
        let wrong: Vec<Span> = checked
            .diagnostics
            .iter()
            .filter(|d| d.is_error() && self.has(d))
            .map(|d| d.span)
            .collect();
        let is_wrong = |span: Span| {
            wrong
                .iter()
                .any(|at| at.file == span.file && span.start <= at.start && at.end <= span.end)
        };
        let program = &mut checked.program;
        let mut funcs: HashMap<String, FuncId> = HashMap::new();
        for (id, func) in program.funcs.iter_enumerated() {
            if self.is_in(func.span) && !is_wrong(func.span) {
                let name = func.name.as_str();
                funcs.insert(name.rsplit('.').next().unwrap_or(name).to_owned(), id);
            }
        }
        let call = |funcs: &IndexVec<FuncId, mosaic_ir::Func>, id: FuncId| {
            let func = &funcs[id];
            Expr::new(
                ExprKind::Call(id, Vec::new(), Vec::new()),
                func.ret,
                func.span,
            )
        };
        let nothing = |ty| Expr::new(ExprKind::Error, ty, Span::default());
        for (name, prefix) in &self.themes {
            let mut values: IndexVec<TokenId, Expr> = IndexVec::new();
            for (id, token) in program.tokens.iter_enumerated() {
                let of = |suffix: &str| {
                    let name = format!("{prefix}{}{suffix}", token.name.as_str().replace('.', "_"));
                    funcs.get(&name).copied()
                };
                let own = of("_value").or_else(|| of(""));
                values
                    .push(own.map_or_else(|| nothing(token.ty), |func| call(&program.funcs, func)));
                // It has another value where a part of a window is dark.
                if let (Some(_), Some(read)) = (of("_value"), of("")) {
                    let func = &mut program.funcs[read];
                    func.body = FuncBody::Expr(Expr::new(ExprKind::Token(id), token.ty, func.span));
                }
            }
            let spans = values.iter().map(|value| value.span).collect();
            program.themes.push(Theme {
                name: Symbol::new(name),
                values,
                spans,
                span: Span::default(),
            });
        }
        let Some(app) = &self.app else { return };
        let theme = |wanted: &str| {
            let at = self.themes.iter().position(|(name, _)| name == wanted);
            ThemeId(at.unwrap_or(0) as u32)
        };
        let mut windows = Vec::new();
        for (at, (name, args)) in app.windows.iter().enumerate() {
            let wanted = format!("{WINDOW}{at}");
            let mut comps = program.comps.iter_enumerated();
            let Some((comp, _)) = comps.find(|(_, c)| c.name.as_str() == wanted) else {
                continue;
            };
            let args = args.iter().filter_map(|arg| {
                let func = funcs.get(&format!("stage_window_{at}_{arg}"))?;
                Some((*arg, call(&program.funcs, *func)))
            });
            windows.push(Window {
                name: *name,
                comp,
                args: args.collect(),
            });
        }
        let provides = app.provides.iter().filter_map(|(service, by)| {
            let (service, _) = program
                .services
                .iter_enumerated()
                .find(|(_, s)| s.name == *service)?;
            let mut comps = program.comps.iter_enumerated();
            let (comp, _) = comps.find(|(_, c)| {
                c.name == *by && c.implements.as_ref().is_some_and(|i| i.service == service)
            })?;
            let props = Vec::new();
            Some((service, Provided { comp, props }))
        });
        program.app = Some(App {
            name: app.name,
            id: String::new(),
            title: app.title.clone(),
            version: String::new(),
            icon: None,
            targets: Vec::new(),
            theme: theme(&app.theme),
            dark_theme: theme(&app.dark_theme),
            terminal_theme: theme(&app.theme),
            fidelity: Default::default(),
            optimize: Default::default(),
            provides: provides.collect(),
            windows,
            routes: Vec::new(),
            span: app.span,
        });
    }
}

/// Whether a component is one of the additions, which nobody knows by its name.
pub(crate) fn is_added(comp: &mosaic_ir::Component) -> bool {
    comp.name.as_str().starts_with(WINDOW) || comp.name == "Router"
}

fn written(project: &Project) -> impl Iterator<Item = (FileId, &ast::Item)> {
    let files = project.files();
    files.flat_map(|file| {
        project
            .parsed(file)
            .module
            .items
            .iter()
            .map(move |item| (file, item))
    })
}

/// `Postcard` for `themes.Postcard`
fn last_name(project: &Project, span: Span) -> String {
    let text = project.sources().slice(span);
    text.rsplit('.').next().unwrap_or(text).trim().to_owned()
}

/// A theme after all that it is based on. Nothing if there is no such theme.
fn chain<'a, 'b>(themes: &'b [Written<'a>], name: &str) -> Option<Vec<&'b Written<'a>>> {
    let mut chain: Vec<&'b Written<'a>> = Vec::new();
    let mut name = Symbol::new(name);
    loop {
        // One of the program counts before one of the library.
        let theme = themes
            .iter()
            .rev()
            .find(|theme| theme.ast.name.name == name)?;
        if chain.iter().any(|other| std::ptr::eq(*other, theme)) {
            return None;
        }
        chain.push(theme);
        name = match &theme.ast.base {
            Some(base) => base.parts.last()?.name,
            None if name == "Base" => break,
            None => Symbol::new("Base"),
        };
    }
    chain.reverse();
    Some(chain)
}

/// Writes a function for each token of a theme, and those that it has itself.
fn write_theme(
    project: &Project,
    chain: &[&Written<'_>],
    prefix: &str,
    out: &mut String,
    all: &mut Vec<String>,
) {
    let mut values = Values::new();
    let mut funcs: BTreeMap<Symbol, (FileId, Span)> = BTreeMap::new();
    for theme in chain {
        for entry in &theme.ast.entries {
            match entry {
                ThemeEntry::Group(group, tokens) => {
                    for token in tokens {
                        let ThemeEntry::Token(token) = token else {
                            continue;
                        };
                        let key = (group.name, token.name.name);
                        let ty = token.ty.as_ref().map(|ty| (theme.file, ty));
                        let ty = ty.or_else(|| values.get(&key).and_then(|value| value.ty));
                        let (file, value) = (theme.file, token.value.span);
                        values.insert(key, Value { file, value, ty });
                    }
                }
                ThemeEntry::Func(func) => {
                    funcs.insert(func.name.name, (theme.file, func.span));
                }
                _ => {}
            }
        }
    }
    let change = |file: FileId, span: Span| {
        replaced(project, file, span, &mut |before, words| match words {
            [group, dot, token, ..] if *dot == "." && before != Some(T::Dot) => {
                let key = (Symbol::new(group), Symbol::new(token));
                values
                    .contains_key(&key)
                    .then(|| (3, format!("{prefix}{group}_{token}()")))
            }
            [name, open, ..] if *open == "(" && before != Some(T::Dot) => funcs
                .contains_key(&Symbol::new(name))
                .then(|| (1, format!("{prefix}{name}"))),
            _ => None,
        })
    };
    for (name, (file, span)) in &funcs {
        let _ = writeln!(out, "{}", change(*file, *span));
        all.push(format!("{prefix}{name}"));
    }
    for ((group, token), value) in &values {
        let Some((_, ty)) = &value.ty else { continue };
        let ty = project.sources().slice(ty.span);
        let text = change(value.file, value.value);
        let name = format!("{prefix}{group}_{token}");
        if (group.as_str(), token.as_str()) == ("look", "dark") {
            let _ = writeln!(out, "func {name}() -> {ty} = false");
            let _ = writeln!(out, "func {name}_value() -> {ty} = {text}");
            all.push(format!("{name}_value"));
        } else {
            let _ = writeln!(out, "func {name}() -> {ty} = {text}");
        }
        all.push(name);
    }
}

/// Writes a component for each window, and `Router` for the routes.
fn write_app(
    project: &Project,
    file: FileId,
    item: &ast::Item,
    app: &ast::App,
    themes: [String; 2],
    out: &mut String,
) -> AddedApp {
    let slice = |span: Span| project.sources().slice(span);
    let mut windows = Vec::new();
    for (at, window) in app.windows.iter().enumerate() {
        let _ = writeln!(out, "component {WINDOW}{at} {}", slice(window.body.span));
        let mut args = Vec::new();
        for arg in &window.args {
            let ArgKind::Value {
                name: Some(name),
                value,
                ..
            } = &arg.kind
            else {
                continue;
            };
            let ty = match name.name.as_str() {
                "title" => "string",
                "width" | "height" | "min_width" | "min_height" => "px",
                _ => continue,
            };
            let _ = writeln!(
                out,
                "func stage_window_{at}_{}() -> {ty} = {}",
                name.name,
                slice(value.span)
            );
            args.push(name.name);
        }
        windows.push((window.name.name, args));
    }
    if !app.routes.is_empty() || app.windows.is_empty() {
        write_router(project, file, app, out);
    }
    if app.windows.is_empty() {
        let _ = writeln!(out, "component {WINDOW}0 {{ Router() }}");
        windows.push((app.name.name, Vec::new()));
    }
    let [theme, dark_theme] = themes;
    let title = app.settings.iter().find(|(name, _)| name.name == "title");
    let title = title.map(|(_, value)| slice(value.span).trim_matches('"').to_owned());
    let provides = app.provides.iter().filter_map(|(service, value)| {
        let by = slice(value.span).split('(').next()?;
        Some((service.parts.last()?.name, Symbol::new(by.trim())))
    });
    AddedApp {
        name: app.name.name,
        title: title.unwrap_or_else(|| app.name.name.to_string()),
        theme,
        dark_theme,
        windows,
        provides: provides.collect(),
        span: item.span,
    }
}

fn write_router(project: &Project, file: FileId, app: &ast::App, out: &mut String) {
    out.push_str(
        "component Router {\n  consume router\n  computed stage_parts = (router.path.split(\"?\").first ?? \"\").split(\"/\").filter(part => part != \"\")\n",
    );
    for (at, (pattern, view)) in app.routes.iter().enumerate() {
        let parts: Vec<&str> = pattern
            .value
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        let mut tests = Vec::new();
        let mut names: Vec<(&str, String)> = Vec::new();
        for (n, part) in parts.iter().enumerate() {
            if let Some(rest) = part.strip_prefix('*') {
                names.push((rest, format!("stage_parts.slice({n}).join(\"/\")")));
            } else if let Some(name) = part.strip_prefix(':') {
                names.push((name, format!("stage_parts[{n}]")));
            } else {
                tests.push(format!("stage_parts[{n}] == \"{part}\""));
            }
        }
        let has_rest = parts.last().is_some_and(|part| part.starts_with('*'));
        let count = parts.len() - usize::from(has_rest);
        let compare = if has_rest { ">=" } else { "==" };
        tests.insert(0, format!("stage_parts.count {compare} {count}"));
        let text = replaced(project, file, view.span, &mut |_, words| match words {
            ["route", ".", name, ..] => {
                let found = names.iter().find(|(known, _)| known == name)?;
                Some((3, found.1.clone()))
            }
            _ => None,
        });
        let start = if at == 0 { "  if" } else { " else if" };
        let _ = write!(out, "{start} {} {{ {text} }}", tests.join(" && "));
    }
    out.push_str("\n}\n");
}

/// Gives what stands in the place of the next words, and how many.
type Change<'a> = &'a mut dyn FnMut(Option<T>, &[&str]) -> Option<(usize, String)>;

/// A part of a file with other words in some places. `change` gets what is before a word, the word and the two after it.
fn replaced(project: &Project, file: FileId, span: Span, change: Change<'_>) -> String {
    let source = &project.sources().file(file).text;
    let tokens = &project.parsed(file).tokens;
    let first = tokens.partition_point(|token| token.span.start < span.start);
    let rest = &tokens[first..];
    let inside = &rest[..rest.partition_point(|token| token.span.end <= span.end)];
    let mut out = String::new();
    let mut copied = span.start as usize;
    let mut at = 0;
    while at < inside.len() {
        let word = |token: &mosaic_syntax::token::Token| {
            &source[token.span.start as usize..token.span.end as usize]
        };
        let words: Vec<&str> = inside[at..].iter().take(3).map(word).collect();
        let before = at.checked_sub(1).map(|before| inside[before].kind);
        let Some((count, text)) = change(before, &words) else {
            at += 1;
            continue;
        };
        out.push_str(&source[copied..inside[at].span.start as usize]);
        out.push_str(&text);
        at += count;
        copied = inside[at - 1].span.end as usize;
    }
    out.push_str(&source[copied..span.end as usize]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checker_does_not_know_themes_yet() {
        let source =
            "theme Own { look { hue = 1.0 } }\napp A { theme = Own  window Main() { \"a\" } }\n";
        let checked = mosaic_check::check(&Project::single("a.mos", source));
        assert!(
            checked.program.themes.is_empty() && checked.program.app.is_none(),
            "remove `for_now.rs`, the checker does all of it now"
        );
    }

    #[test]
    fn additions_are_right() {
        let source = "\
theme Own: Quiet { look { hue = 1.0 }  color { mine: Color = color.accent.faded(50%) } }
theme Quiet { look { tint = 0.0 } }
app A {
  theme = Own
  route \"/\" => List()
  route \"/note/:id/*rest\" => Note(id: route.id, rest: route.rest)
  window Main(title: \"A\", width: 700px) { Router() }
}
component List { Text(\"list\", color: color.mine) }
component Note {
  property id: string
  property rest: string
  \"$id and $rest\"
}
";
        let mut project = Project::single("a.mos", source);
        let added = Added::to(&mut project, Some("TerminalTheme"));
        let funcs: Vec<&str> = added.library.iter().map(String::as_str).collect();
        let mut checked = mosaic_check::check_for(&project, &funcs);
        let found: Vec<_> = checked
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .collect();
        let shown = project.sources().iter().last().unwrap().1;
        assert!(found.is_empty(), "{found:#?}\n{}", shown.text);
        added.complete(&mut checked);
        let program = &checked.program;
        let names: Vec<_> = program
            .themes
            .iter()
            .map(|theme| theme.name.as_str())
            .collect();
        assert_eq!(names, ["Own", "TerminalTheme"]);
        for theme in &program.themes {
            for (token, value) in program.tokens.iter().zip(&theme.values) {
                // Another theme doesn't have the tokens of this one.
                let is_missing = matches!(value.kind, ExprKind::Error);
                assert_eq!(
                    is_missing,
                    theme.name == "TerminalTheme" && token.name == "color.mine",
                    "{}",
                    token.name
                );
            }
        }
        let app = program.app.as_ref().unwrap();
        assert_eq!((app.windows.len(), app.windows[0].args.len()), (1, 2));
    }
}
