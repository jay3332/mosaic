//! `app A { … }`

use mosaic_base::{ASKS, Ask, Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{ContextId, Fidelity, FuncId, Optimize, ThemeId, TyId, TypeTable, Window};
use mosaic_syntax::ast::{self, ItemKind};

use super::constants::{Constant, Goal};
use super::{Once, or_similar};
use crate::checker::Checker;
use crate::decl::{Def, ModuleId, OtherId};
use crate::language::Titled;
use crate::members::Env;
use crate::types::Wanted;

/// The settings of an app.
const SETTINGS: [&str; 16] = [
    "id",
    "title",
    "version",
    "icon",
    "site",
    "theme",
    "dark_theme",
    "terminal_theme",
    "terminal_dark_theme",
    "text_scale",
    "fidelity",
    "optimize",
    "schemes",
    "file_types",
    "once",
    "run",
];

/// All of them, with the reasons for what people are asked for.
fn settings() -> impl Iterator<Item = &'static str> + Clone {
    SETTINGS
        .into_iter()
        .chain(ASKS.iter().map(|ask| ask.setting))
}

/// Names that are given to settings elsewhere.
const OTHER_SETTINGS: [(&str, &str); 22] = [
    ("name", "title"),
    ("identifier", "id"),
    ("bundle_id", "id"),
    ("package", "id"),
    ("logo", "icon"),
    ("dark", "dark_theme"),
    ("url", "site"),
    ("homepage", "site"),
    ("base_url", "site"),
    ("light_theme", "theme"),
    ("text_size", "text_scale"),
    ("font_scale", "text_scale"),
    ("main", "run"),
    ("scheme", "schemes"),
    ("url_schemes", "schemes"),
    ("protocols", "schemes"),
    ("files", "file_types"),
    ("documents", "file_types"),
    ("single_instance", "once"),
    ("camera", "camera_reason"),
    ("location", "location_reason"),
    ("microphone", "microphone_reason"),
];

/// The targets that have a command line.
const COMMANDS: [&str; 3] = ["linux", "macos", "windows"];

impl<'a> Checker<'a> {
    /// Finds the app of the package that is built, and checks it.
    pub(super) fn app(&mut self) {
        let root = self.project.root();
        let mut first: Option<Span> = None;
        for id in (0..self.others.len()).map(|i| OtherId(i as u32)) {
            let ItemKind::App(ast) = &self.others[id].item.kind else {
                continue;
            };
            let module = self.others[id].module;
            if root.is_some_and(|root| self.modules[module].package != root) {
                self.partial.insert(module);
                continue;
            }
            // Which one is the first doesn't depend on what somebody looks at.
            let earlier = first;
            first = first.or(Some(ast.name.span));
            let place = self.others[id].item.span;
            if !self.is_code_looked_at(module, Some(place)) {
                self.partial.insert(module);
                continue;
            }
            self.broken.unit(self.others[id].item.span);
            if let Some(first) = earlier {
                self.report(
                    Diagnostic::error(
                        "app.duplicate",
                        ast.name.span,
                        "a package has one `app`, and this is another one",
                    )
                    .label(first, "the first one is here"),
                );
                self.partial.insert(module);
                continue;
            }
            self.apps.ast = Some(ast);
            self.this_app(module, ast);
        }
    }

    fn this_app(&mut self, module: ModuleId, ast: &'a ast::App) {
        let package = &self.project.packages[self.modules[module].package];
        let name = ast.name.name;
        let base = self.usual_theme().unwrap_or(ThemeId(0));
        let app = mosaic_ir::App {
            name,
            id: usual_id(&package.name),
            title: name.to_string(),
            titles: Vec::new(),
            version: package.version.clone(),
            icon: None,
            targets: Vec::new(),
            theme: base,
            dark_theme: base,
            terminal_theme: self.std_theme("TerminalTheme").unwrap_or(base),
            terminal_dark_theme: base,
            follows_text_size: true,
            size_themes: 0,
            contrast_themes: Some(0),
            fidelity: Fidelity::default(),
            optimize: Optimize::default(),
            windows: Vec::new(),
            routes: Vec::new(),
            files: Vec::new(),
            own_answer: None,
            site: None,
            schemes: Vec::new(),
            file_types: Vec::new(),
            once: None,
            reasons: Vec::new(),
            provides: Vec::new(),
            contexts: Vec::new(),
            on_stop: None,
            is_command: false,
            span: ast.name.span,
        };
        self.program.app = Some(app);
        self.settings_of_app(module, ast);
        let targets = self.targets(ast);
        let provides = self.services_of_app(module, ast);
        let is_shown = !self.is_out_of_sight(module);
        let shows_routes = self.apps.router.is_some_and(|(comp, _)| self.is_used(comp));
        let routes = match is_shown || shows_routes {
            true => self.routes(module, ast),
            false => Vec::new(),
        };
        let mut windows = match is_shown {
            true => self.windows(module, ast),
            false => Vec::new(),
        };
        let mut settings = ast.settings.iter();
        let run = settings.find(|(name, _)| name.name == "run");
        if let Some((setting, value)) = run {
            self.is_alone(ast, setting.span);
            let comp = self.program_content(name, *setting, module, value);
            let window = |comp| Window {
                name: setting.name,
                comp,
                args: Vec::new(),
                titles: Vec::new(),
            };
            windows = comp.map(window).into_iter().collect();
            if self.apps.shows_below
                && let Some(comp) = self.of_cli("CliView")
            {
                // It opens when the program shows something below the prompt.
                self.uses_comp(comp);
                windows.push(Window {
                    name: setting.name,
                    comp,
                    args: Vec::new(),
                    titles: Vec::new(),
                });
            }
        }
        let on_stop = match is_shown {
            true => self.on_stop(module, ast),
            false => None,
        };
        if let Some(app) = &mut self.program.app {
            app.on_stop = on_stop;
            app.targets = targets;
            app.provides = provides;
            app.routes = routes;
            app.windows = windows;
            app.is_command = run.is_some();
        }
        if run.is_some() {
            return;
        }
        if ast.windows.is_empty() && ast.routes.is_empty() {
            self.report(
                Diagnostic::error(
                    "app.window",
                    ast.name.span,
                    format!("the app `{name}` has no window, so it shows nothing"),
                )
                .note("add a window with a component, as in `window Main { Home() }`"),
            );
        }
        if ast.windows.is_empty()
            && let Some((comp, _)) = self.apps.router
            && let Some(app) = &mut self.program.app
        {
            app.windows.push(Window {
                name,
                comp,
                args: Vec::new(),
                titles: Vec::new(),
            });
            // No view of the program mentions it.
            self.uses_comp(comp);
        }
    }

    /// Reports what a program for the command line, which has nothing on the screen, can't have.
    fn is_alone(&mut self, ast: &ast::App, run: Span) {
        let window = ast.windows.first().map(|w| ("a window", w.name.span));
        let route = ast.routes.first().map(|route| match route {
            ast::AppRoute::One(route) => ("a route", route.pattern.span),
            ast::AppRoute::Each(routes) => ("routes", routes.span),
        });
        if let Some((what, span)) = window.or(route) {
            self.report(
                Diagnostic::error(
                    "app.run",
                    span,
                    format!("this app runs a function, so it can't have {what} too"),
                )
                .label(
                    run,
                    "this is for programs of the command line, which show no views",
                ),
            );
        }
        if let Some(target) = ast
            .targets
            .iter()
            .find(|t| !COMMANDS.contains(&t.name.as_str()))
        {
            self.report(
                Diagnostic::error(
                    "app.run",
                    target.span,
                    format!(
                        "`{}` has no command line for a program with `run`",
                        target.name
                    ),
                )
                .note("it runs on `linux`, `macos` and `windows`, which need no `targets`"),
            );
        }
    }

    /// `on stop(problem) { … }`, the only event of an app.
    fn on_stop(&mut self, module: ModuleId, ast: &'a ast::App) -> Option<FuncId> {
        let mut found: Option<&ast::Handler> = None;
        for handler in &ast.handlers {
            let event = handler.event;
            if event.name == Symbol::EMPTY {
                continue;
            }
            if event.name != "stop" {
                let message = format!("an app has the event `stop`, and no `{}`", event.name);
                let diagnostic = Diagnostic::error("event.unknown", event.span, message);
                let diagnostic = match event.name.as_str() {
                    "open" | "open_files" | "open_url" => diagnostic.note(
                        "an address of the app goes to its route, and `await arrivals.opened()` gives the files that the system opens",
                    ),
                    "start" | "launch" => diagnostic.note(
                        "what is to happen at the start belongs into a `mount` of the component in the window, or of a service",
                    ),
                    "crash" | "error" | "panic" | "exception" | "fail" => {
                        diagnostic.fix(FixStatus::Likely, "write `stop`", event.span, "stop")
                    }
                    _ => super::or_similar(diagnostic, event, ["stop"]),
                };
                self.report(diagnostic);
            } else if let Some(first) = found {
                self.report(
                    Diagnostic::error(
                        "event.duplicate",
                        event.span,
                        "this app already has `on stop`",
                    )
                    .label(first.event.span, "the first one is here"),
                );
            } else {
                self.guard_of_other(handler);
                found = Some(handler);
            }
        }
        self.stop_code(module, found?)
    }

    /// The type of a setting.
    fn setting_type(&mut self, name: &str) -> Option<TyId> {
        match name {
            "id" | "title" | "version" | "icon" | "site" => Some(TypeTable::STR),
            "theme" | "dark_theme" | "terminal_theme" | "terminal_dark_theme" => self.theme_ty(),
            "fidelity" => self.enum_called("Fidelity"),
            "optimize" => self.enum_called("Optimize"),
            "schemes" => Some(self.list(TypeTable::STR)),
            "file_types" => {
                let kind = self.struct_called("FileType")?;
                Some(self.list(kind))
            }
            "once" => Some(TypeTable::BOOL),
            _ => Ask::of_setting(name).map(|_| TypeTable::STR),
        }
    }

    /// The type of an enum of the library.
    pub(crate) fn enum_called(&mut self, name: &str) -> Option<TyId> {
        let id = *self.lang.enums.get(&Symbol::new(name))?;
        Some(self.enum_type(id))
    }

    /// The type of a struct of the library.
    pub(crate) fn struct_called(&mut self, name: &str) -> Option<TyId> {
        let id = *self.lang.structs.get(&Symbol::new(name))?;
        Some(self.struct_type(id))
    }

    /// For `id = com.example.notes` and `icon = asset("icon.png")`, which are texts.
    fn meant_setting(&self, name: &str, value: &ast::Expr) -> Option<Diagnostic> {
        let text = self.text(value.span);
        let (message, title, new) = match name {
            "id" => {
                let mut parts = text.split('.');
                let is_word = |part: &str| {
                    !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                };
                if !text.contains('.') || !parts.all(is_word) {
                    return None;
                }
                (
                    "the `id` is a text",
                    "put it in quotes",
                    format!("\"{text}\""),
                )
            }
            "icon" => {
                let path = text.strip_prefix("asset(")?.strip_suffix(')')?;
                (
                    "the icon is given by its path",
                    "write the path alone",
                    path.into(),
                )
            }
            _ => return None,
        };
        let diagnostic = Diagnostic::error("app.setting", value.span, message);
        Some(diagnostic.fix(FixStatus::Certain, title, value.span, new))
    }

    /// `text_scale = 1`, for a program that stays as it is, or `system.text_scale`, as without the setting.
    fn text_scale(&mut self, value: &ast::Expr) {
        let written: String = self.text(value.span).split_whitespace().collect();
        let follows = written == "system.text_scale";
        if follows || matches!(written.as_str(), "1" | "1.0") {
            if let Some(app) = &mut self.program.app {
                app.follows_text_size = follows;
            }
            return;
        }
        let message = "`text_scale` can only be `1` or `system.text_scale`";
        let diagnostic = Diagnostic::error("app.setting", value.span, message)
            .note("texts and controls are as large as the person wants them in all programs, and with `1` they always have the size of the theme")
            .fix(FixStatus::Likely, "use `system.text_scale`", value.span, "system.text_scale");
        self.report(diagnostic);
    }

    fn settings_of_app(&mut self, module: ModuleId, ast: &'a ast::App) {
        let mut once = Once::default();
        for (name, value) in &ast.settings {
            if name.name == Symbol::EMPTY {
                continue;
            }
            let text = name.name.as_str();
            let is_known = settings().any(|known| known == text);
            if !is_known {
                let is_free = |name: &str| !ast.settings.iter().any(|(n, _)| n.name == name);
                let mut known = OTHER_SETTINGS.iter();
                let known = known.find(|(other, better)| *other == text && is_free(better));
                let diagnostic = Diagnostic::error(
                    "app.setting",
                    name.span,
                    format!("an app has no setting `{text}`"),
                );
                let list = match &value.kind {
                    ast::ExprKind::List(..) if text == "targets" => {
                        // Also `[.web]` and `["web"]`.
                        let names = self.text(value.span).trim_matches(['[', ']']).split(',');
                        let names = names.map(|name| name.trim().trim_matches(['.', '"']));
                        let names: Vec<&str> = names.filter(|name| !name.is_empty()).collect();
                        Some(names.join(", "))
                    }
                    _ => None,
                };
                let diagnostic = match known {
                    _ if let Some(list) = list => diagnostic.fix(
                        FixStatus::Likely,
                        "write the targets in braces",
                        name.span.to(value.span),
                        format!("targets {{ {list} }}"),
                    ),
                    Some((_, better)) => diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{better}`"),
                        name.span,
                        *better,
                    ),
                    // Not the next best one: `themes` beside a `theme` doesn't mean `schemes`.
                    None => match crate::text::similar(text, settings()) {
                        Some(better) if is_free(better) => or_similar(diagnostic, *name, [better]),
                        _ => diagnostic,
                    },
                };
                self.report(diagnostic.note(format!(
                    "the settings are {}",
                    crate::text::list_of_names(settings())
                )));
            } else if let Some(twice) = once.add(name.name, name.span, "app.setting") {
                self.report(twice);
                continue;
            }
            if text == "run" {
                // It isn't a constant, and is checked with the windows.
                continue;
            }
            if text == "text_scale" {
                self.text_scale(value);
                continue;
            }
            let ty = match is_known {
                true => self.setting_type(text),
                false => Some(TypeTable::ERROR),
            };
            let reported = self.diagnostics.len();
            let (code, effects, _) = self.constant_code(value, ty, Env::module(module), None);
            if !is_known {
                // Nobody knows what belongs there.
                self.diagnostics.truncate(reported);
            } else if let Some(meant) = self.meant_setting(text, value) {
                self.diagnostics.truncate(reported);
                self.report(meant);
            }
            // The themes are found with all themes that the program uses.
            let is_theme = text.ends_with("theme");
            if is_theme {
                self.apps.constants.push(Constant {
                    effects,
                    what: "a setting",
                    code: "app.setting",
                    goal: Goal::Nowhere,
                });
            } else if is_known && !crate::body::has_errors(&code.expr) {
                if text == "title" {
                    self.notes.title(&code, Titled::App);
                } else if let Some(ask) = Ask::of_setting(text) {
                    self.notes.title(&code, Titled::Reason(ask));
                }
                self.apps.constants.push(Constant {
                    effects,
                    what: "a setting",
                    code: "app.setting",
                    goal: Goal::Setting(name.name, code),
                });
            }
        }
    }

    /// Whether a context is the `locale` of the library. The window follows it too, with its fonts and the direction of its lines.
    fn is_locale(&self, id: ContextId) -> bool {
        self.program.contexts[id].name == "locale" && self.modules[self.contexts[id].module].is_std
    }

    fn services_of_app(
        &mut self,
        module: ModuleId,
        ast: &'a ast::App,
    ) -> Vec<(mosaic_ir::ServiceId, mosaic_ir::Provided)> {
        let mut found = Vec::new();
        let mut once = Once::default();
        for (path, value) in &ast.provides {
            let entry = self.path_entry(path, module, Wanted::Need);
            let Some(name) = path.parts.last().copied() else {
                continue;
            };
            let service = match entry.map(|e| e.def) {
                Some(Def::Service(service)) => service,
                Some(Def::Context(id)) if self.is_locale(id) => {
                    self.report(
                        Diagnostic::error(
                            "app.provide",
                            name.span,
                            "the app has the `locale` that fits the person best",
                        )
                        .note("a part of a window can have another one: `provide locale = … { … }` around its views"),
                    );
                    self.provided_for_nothing(value, module);
                    continue;
                }
                Some(Def::Context(id)) => {
                    let env = Env::module(module);
                    let (code, effects) = self.context_of_app(id, value, name.span, env);
                    self.apps.constants.push(Constant {
                        effects,
                        what: "the value of a context",
                        code: "const.not_pure",
                        goal: Goal::Nowhere,
                    });
                    if let Some(twice) = once.add(name.name, name.span, "app.provide") {
                        self.report(twice);
                    } else if let Some(app) = &mut self.program.app {
                        app.contexts.push((id, code));
                    }
                    continue;
                }
                other => {
                    if let Some(other) = other.filter(|def| *def != Def::Error) {
                        let what = self.what(other);
                        self.report(Diagnostic::error(
                            "app.provide",
                            name.span,
                            format!(
                                "`{}` is {what}, and an app provides services and contexts",
                                name.name
                            ),
                        ));
                    }
                    self.provided_for_nothing(value, module);
                    continue;
                }
            };
            let provided = self.provided_by_app(service, value, name.span, module);
            if provided.is_none() {
                self.apps.unclear.push(service);
            }
            if let Some(twice) = once.add(name.name, name.span, "app.provide") {
                self.report(twice);
            } else if let Some(provided) = provided {
                found.push((service, provided));
            }
        }
        found
    }
}

/// The `id` of an app that has none: the name of the package, with the signs that an `id` can have.
pub(super) fn usual_id(package: &str) -> String {
    let sign = |c: char| match c {
        c if c.is_ascii_alphanumeric() || c == '-' => c,
        _ => '-',
    };
    let name: String = package.chars().map(sign).collect();
    format!("app.{}", if name.is_empty() { "main" } else { &name })
}
