//! The themes of the app, and which others the program uses.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::{Const, Expr, ExprKind, GlobalId, ThemeId, Usual};
use mosaic_syntax::ast::{self, ItemKind, ThemeEntry};

use crate::checker::Checker;
use crate::consts::STEPS;
use crate::decl::OtherId;
use crate::hash::Map;

/// The themes that an app starts with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AppThemes {
    pub light: ThemeId,
    /// What stands in the `app`, or the dark form of `light`.
    pub dark: ThemeId,
    /// For terminals.
    pub terminal: ThemeId,
    /// Its dark form, for terminals with a dark background.
    pub terminal_dark: ThemeId,
    /// The app has a terminal among its targets, or says which theme it has there.
    pub has_terminal: bool,
    /// Where `theme` is set, or the name of the app.
    pub place: Span,
    /// `theme` is set.
    pub is_set: bool,
}

/// A theme that the program uses, with where it says so.
#[derive(Clone, Copy, Debug)]
pub(super) struct UsedTheme {
    pub id: ThemeId,
    /// Its name in an expression, or the app.
    pub place: Option<Span>,
    /// The app uses it without saying so.
    pub is_implied: bool,
}

impl<'a> Checker<'a> {
    /// Finds the themes of the app, if there is one, and those that a program without one is shown in.
    pub fn find_app_themes(&mut self) {
        // A package that this one uses can have an app too, which isn't the one that is built.
        let root = self.project.root();
        let apps = self.others.iter_enumerated();
        let app = apps
            .filter(|(_, other)| matches!(other.item.kind, ItemKind::App(_)))
            .find(|(_, other)| root.is_none_or(|root| self.modules[other.module].package == root));
        let Some((id, _)) = app else {
            self.usual_themes();
            return;
        };
        self.themes.app = self.app_themes(id);
        let (Some(found), Some(app)) = (self.themes.app, &mut self.program.app) else {
            return;
        };
        (app.theme, app.dark_theme) = (found.light, found.dark);
        (app.terminal_theme, app.terminal_dark_theme) = (found.terminal, found.terminal_dark);
    }

    /// The themes of a program without an app: that of the library with its dark one, and those for terminals.
    fn usual_themes(&mut self) {
        let Some(light) = self.usual_theme() else {
            return;
        };
        let dark = self.theme_form(light, true);
        let terminal = self.std_theme("TerminalTheme");
        let terminal_dark = terminal.map(|terminal| self.theme_form(terminal, true));
        self.program.usual = Usual {
            light,
            dark,
            terminal: terminal.unwrap_or(light),
            terminal_dark: terminal_dark.unwrap_or(light),
            contrast_themes: None,
        };
    }

    /// The theme of a program that names none.
    pub fn usual_theme(&self) -> Option<ThemeId> {
        self.std_theme("Plain")
    }

    fn app_themes(&mut self, id: OtherId) -> Option<AppThemes> {
        let ItemKind::App(ast) = &self.others[id].item.kind else {
            return None;
        };
        let setting = |name: &str| {
            let mut settings = ast.settings.iter();
            settings
                .find(|(n, _)| n.name == name)
                .map(|(_, value)| value)
        };
        let base = self.usual_theme()?;
        let light = setting("theme").map(|value| (value.span, self.theme_setting(id, value)));
        let dark = setting("dark_theme").and_then(|value| self.theme_setting(id, value));
        let terminal = setting("terminal_theme");
        let has_terminal = terminal.is_some()
            || setting("terminal_dark_theme").is_some()
            || ast.targets.iter().any(|t| t.name == "terminal");
        let terminal = terminal.and_then(|value| self.theme_setting(id, value));
        let terminal_dark = setting("terminal_dark_theme");
        let terminal_dark = terminal_dark.and_then(|value| self.theme_setting(id, value));
        let pairs = [
            ("dark_theme", dark, light.and_then(|(_, theme)| theme)),
            ("terminal_dark_theme", terminal_dark, terminal),
        ];
        for (name, dark, light) in pairs {
            // The same theme for both is meant to be the same in the dark.
            if let (Some(theme), Some(value)) = (dark, setting(name))
                && dark != light
                && !self.says_dark(theme)
            {
                self.light_as_dark(name, value.span, theme);
            }
        }
        let of_app = light.and_then(|(_, theme)| theme).unwrap_or(base);
        let dark = dark.or_else(|| self.says_dark(of_app).then_some(of_app));
        let terminal = match terminal {
            Some(terminal) => terminal,
            None => self.std_theme("TerminalTheme").unwrap_or(base),
        };
        Some(AppThemes {
            light: of_app,
            dark: match dark {
                Some(dark) => dark,
                None => self.theme_form(of_app, true),
            },
            terminal,
            terminal_dark: terminal_dark.unwrap_or_else(|| self.theme_form(terminal, true)),
            has_terminal,
            place: light.map_or(ast.name.span, |(span, _)| span),
            is_set: light.is_some(),
        })
    }

    /// Whether a theme, or one that it extends, says itself whether it is dark. Then this is so whatever the system asks for.
    fn says_dark(&self, theme: ThemeId) -> bool {
        let Some(dark) = self.dark_token() else {
            return false;
        };
        let mut info = &self.themes.infos[theme];
        let mut of = theme;
        // `Plain` and `Base` only declare it.
        while let Some(base) = info.base
            && Some(of) != self.base_theme()
        {
            if info.is_dark.is_some() || info.tokens.contains_key(&dark) {
                return true;
            }
            info = &self.themes.infos[base];
            of = base;
        }
        false
    }

    /// Whether a theme is there for the dark, and has the light form of all that it doesn't set itself.
    pub fn is_light_in_the_dark(&self, theme: ThemeId) -> bool {
        self.themes.app.as_ref().is_some_and(|app| {
            let is_dark = theme == app.dark && theme != app.light;
            (is_dark || theme == app.terminal_dark && theme != app.terminal)
                && !self.says_dark(theme)
        })
    }

    /// Warns about such a theme.
    fn light_as_dark(&mut self, setting: &str, place: Span, theme: ThemeId) {
        let name = self.program.themes[theme].name;
        let info = &self.themes.infos[theme];
        let mut diagnostic = Diagnostic::warning(
            "theme.not_dark",
            place,
            format!("nothing in `{name}` says that it is dark, so it is a light theme"),
        )
        .note(format!(
            "`{setting}` is shown where dark colors are asked for, and `look.dark` decides which form the colors have that `{name}` doesn't set"
        ));
        let declared = info.item.map(|item| self.others[item].item);
        if let Some(ast::Item {
            kind: ItemKind::Theme(ast),
            ..
        }) = declared
            && self.is_own_theme(theme)
        {
            let (at, text) = self.with_dark(ast);
            diagnostic = diagnostic.label(ast.name.span, "declared here").fix(
                FixStatus::Likely,
                "say that it is dark",
                at,
                text,
            );
        }
        self.report(diagnostic);
    }

    /// Where `dark = true` goes in a theme, and how it is written there.
    fn with_dark(&self, theme: &ast::Theme) -> (Span, String) {
        let file = theme.name.span.file;
        let text = &self.project.sources.file(file).text;
        let after = |at: u32, what: char| {
            let found = text[at as usize..].find(what);
            found.map_or(at, |found| at + found as u32 + 1)
        };
        // As the entry that it stands in front of: on a line of its own, or beside it.
        let before = |from: u32, first: Option<u32>, new: &str, sign: &str| {
            let inside = after(from, '{');
            let space = first.and_then(|first| text.get(inside as usize..first as usize));
            let space = space.filter(|space| space.trim().is_empty());
            let new = match space {
                Some(space) if space.contains('\n') => format!("{space}{new}"),
                Some(_) => format!(" {new}{sign}"),
                None => format!(" {new}"),
            };
            (Span::new(file, inside, inside), new)
        };
        let start = |entry: &ThemeEntry| match entry {
            ThemeEntry::Group(name, _) => Some(name.span.start),
            ThemeEntry::Token(token) if token.docs.is_none() => Some(token.name.span.start),
            _ => None,
        };
        let look = theme.entries.iter().find_map(|entry| match entry {
            ThemeEntry::Group(name, tokens) if name.name == "look" => Some((name, tokens)),
            _ => None,
        });
        match look {
            Some((name, tokens)) => {
                let first = tokens.first().and_then(start);
                before(name.span.end, first, "dark = true", ",")
            }
            None => before(
                theme.name.span.end,
                theme.entries.first().and_then(start),
                "look { dark = true }",
                ";",
            ),
        }
    }

    /// A theme of the library.
    pub fn std_theme(&self, name: &str) -> Option<ThemeId> {
        let themes = self.themes.infos.iter_enumerated();
        let mut themes = themes.filter(|(_, info)| self.modules[info.module].is_std);
        themes
            .find(|(id, _)| self.program.themes[*id].name == name)
            .map(|(id, _)| id)
    }

    /// The theme that a setting of the app names. What is wrong with it is reported with the other settings.
    fn theme_setting(&mut self, app: OtherId, value: &'a ast::Expr) -> Option<ThemeId> {
        let ty = self.theme_ty()?;
        let env = crate::members::Env::module(self.others[app].module);
        let before = self.before();
        let (code, ..) = self.constant_code(value, Some(ty), env, None);
        self.take_back(before, value.span);
        self.theme_number(&code.expr)
    }

    /// The theme that a constant expression gives.
    fn theme_number(&self, e: &Expr) -> Option<ThemeId> {
        if let ExprKind::Const(Const::Int(number)) = e.kind {
            return u32::try_from(number).ok().map(ThemeId);
        }
        let mut evaluator = Evaluator::new(&self.program, STEPS);
        evaluator.globals((0..self.globals.len()).map(|i| GlobalId(i as u32)));
        let none = evaluator.tokens(|_| None);
        match evaluator.in_theme(&none, e).1?.kind {
            ExprKind::Const(Const::Int(number)) => u32::try_from(number).ok().map(ThemeId),
            _ => None,
        }
    }

    /// Makes the dark and light forms that the running program can ask for.
    pub fn asked_forms(&mut self) {
        for dark in [false, true] {
            if !self.themes.turned[usize::from(dark)] {
                continue;
            }
            for used in self.used_themes() {
                let form = self.theme_form(used.id, dark);
                if let Some(place) = used.place {
                    self.themes.named.entry(form).or_insert(place);
                }
            }
        }
    }

    /// Themes of the project that say something about the dark form are checked in it too, also before a program uses them.
    pub fn own_forms(&mut self) {
        let Some(dark) = self.dark_token() else {
            return;
        };
        let has_dark = |info: &super::ThemeInfo<'_>| {
            let mut values = info.values.values();
            values.any(|value| self.tokens_of(value).contains(&dark))
        };
        let themes = self.themes.infos.iter_enumerated();
        let themes: Vec<ThemeId> = themes
            .filter(|(id, info)| {
                info.item.is_some()
                    && self.is_own_theme(*id)
                    && !info.tokens.contains_key(&dark)
                    && has_dark(info)
            })
            .map(|(id, _)| id)
            .collect();
        for theme in themes {
            self.theme_form(theme, true);
        }
    }

    /// The themes that can be in force, each once: those of the app, and those that are named.
    pub(super) fn used_themes(&self) -> Vec<UsedTheme> {
        let mut used = Vec::new();
        let mut known: Map<ThemeId, ()> = Map::default();
        let mut add = |id: ThemeId, place: Option<Span>, is_implied: bool| {
            if known.insert(id, ()).is_none() {
                used.push(UsedTheme {
                    id,
                    place,
                    is_implied,
                });
            }
        };
        if let Some(app) = &self.themes.app {
            add(app.light, Some(app.place), !app.is_set);
            add(app.dark, Some(app.place), !app.is_set);
            if app.has_terminal {
                add(app.terminal, Some(app.place), !app.is_set);
                add(app.terminal_dark, Some(app.place), !app.is_set);
            }
        }
        if let Some(reached) = &self.themes.reached {
            // A theme for a part can lie on others wherever it is.
            for of in reached {
                let named = of.from.and_then(|from| self.themes.named.get(&from));
                if !of.is_of_test || self.in_tests(of.theme).is_some() {
                    add(of.theme, named.copied(), false);
                }
            }
            return used;
        }
        let mut named: Vec<(ThemeId, Span)> = self
            .themes
            .named
            .iter()
            .filter(|(id, _)| self.is_shown(**id))
            .map(|(id, at)| (*id, *at))
            .collect();
        named.sort_unstable_by_key(|(_, at)| (at.file, at.start));
        for (id, place) in named {
            add(id, Some(place), false);
        }
        used
    }

    /// Themes whose values are checked: those that the program uses, and all that the project declares.
    pub(super) fn checked_themes(&self) -> Vec<ThemeId> {
        let mut all: Vec<ThemeId> = self.used_themes().iter().map(|used| used.id).collect();
        all.extend(
            self.themes
                .infos
                .indices()
                .filter(|id| self.is_own_theme(*id)),
        );
        all.sort_unstable();
        all.dedup();
        all
    }

    /// The name of a theme for messages: `` `Studio` ``, or `` the dark form of `Studio` ``.
    pub(super) fn theme_shown(&self, theme: ThemeId) -> String {
        let info = &self.themes.infos[theme];
        if !info.sheets.is_empty() {
            return self.pile_shown(&info.sheets);
        }
        match (info.is_dark, info.base) {
            (Some(dark), Some(base)) => {
                let form = if dark { "dark" } else { "light" };
                format!("the {form} form of `{}`", self.program.themes[base].name)
            }
            _ => format!("`{}`", self.program.themes[theme].name),
        }
    }

    /// Themes on each other for messages: `` `Small` on `Night` ``, without those that one of them extends.
    fn pile_shown(&self, sheets: &[ThemeId]) -> String {
        let mut shown: Vec<ThemeId> = Vec::new();
        for sheet in sheets {
            if shown
                .iter()
                .all(|above| self.theme_chain(*above).all(|id| id != *sheet))
            {
                shown.push(*sheet);
            }
        }
        let shown: Vec<String> = shown.iter().map(|id| self.theme_shown(*id)).collect();
        shown.join(" on ")
    }

    /// A color token with this name, without the group.
    pub(super) fn color_called(&self, name: &str) -> Option<mosaic_ir::TokenId> {
        let group = self.tokens.groups.get(&Symbol::new("color"))?;
        group.get(&Symbol::new(name)).copied()
    }
}
