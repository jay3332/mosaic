//! What is wrong with the values of themes, when all code is there.

use std::collections::BTreeSet;

use mosaic_abi::MORE_CONTRAST;
use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::opt::evaluate::{Evaluator, Outcome, TokenValues, Why};
use mosaic_ir::stacks::{Stacks, Window};
use mosaic_ir::visit::Visitor;
use mosaic_ir::{FuncId, ThemeId, TokenId};
use mosaic_syntax::ast::{self, ItemKind, ThemeEntry};

use super::app::UsedTheme;
use super::contrast::Colors;
use super::values::Used;
use crate::checker::Checker;
use crate::consts::STEPS;
use crate::decl::Owner;
use crate::effects::{Effect, EffectKind};
use crate::hash::Map;

impl Checker<'_> {
    /// Finds out which themes the program uses, and gives each of them its values. All code must be checked by then.
    pub fn finish_themes(&mut self) {
        self.find_app_themes();
        if self.is_strict() {
            self.program.plain_theme = self.usual_theme();
        }
        self.asked_forms();
        self.own_forms();
        self.fill_themes();
    }

    /// Reports what is wrong with themes.
    pub fn check_themes(&mut self) {
        for effects in std::mem::take(&mut self.themes.effects) {
            self.value_effects(&effects);
        }
        self.find_shown_themes();
        self.lonely_colors();
        self.misspelled_tokens();
        let circles = self.theme_circles();
        self.break_circles(&circles);
        self.missing_tokens();
        self.evaluate_themes(&circles);
    }

    /// A value can use tokens, and nothing else that isn't there while compiling.
    fn value_effects(&mut self, effects: &[Effect]) {
        let bad = effects.iter().filter(|effect| match effect.kind {
            EffectKind::Token(_) => false,
            EffectKind::Call(func) | EffectKind::Closure(func) => {
                let does = self.does[func.0 as usize];
                let needs = self.funcs[func].needs.as_ref();
                does.effects || does.prints || needs.is_some_and(|needs| !needs.is_empty())
            }
            _ => true,
        });
        let bad: Vec<Effect> = bad.copied().collect();
        self.constant_effects(&bad, "a token");
    }

    /// Tokens that a theme lacks have the code of another theme, which may use them in turn. They get plain values then.
    fn break_circles(&mut self, circles: &Map<ThemeId, BTreeSet<TokenId>>) {
        let mut plain = Vec::new();
        {
            let mut evaluator = Evaluator::new(&self.program, STEPS);
            let mut known: Map<ThemeId, TokenValues> = Map::default();
            for (theme, tokens) in circles {
                for token in tokens.iter().filter(|t| self.giver(*theme, **t).is_none()) {
                    let declared = self.tokens.infos[*token].theme;
                    let values = known.entry(declared).or_insert_with(|| {
                        let of = &self.program.themes[declared].values;
                        evaluator.tokens(|id| of.get(id))
                    });
                    let span = self.place_under(declared, *token);
                    plain.push((*theme, *token, evaluator.written(values, *token, span)));
                }
            }
        }
        for (theme, token, value) in plain {
            if let Some(value) = value {
                self.program.themes[theme].values[token] = value;
            }
        }
    }

    // Tokens without a value

    /// Reports used tokens that a used theme has no value for, once for each theme.
    fn missing_tokens(&mut self) {
        let used = self.used_themes();
        let tokens = self.program.tokens.indices();
        let open: Vec<TokenId> = tokens
            .filter(|id| used.iter().any(|used| self.lacks(*used, *id)))
            .collect();
        if open.is_empty() {
            return;
        }
        let places = self.token_places();
        let mut lacking: Map<ThemeId, Vec<(TokenId, Span)>> = Map::default();
        for theme in &used {
            let mut missing: Vec<(TokenId, Span)> = Vec::new();
            let mut places = places.clone();
            if let Some(tests) = self.in_tests(theme.id) {
                places.retain(|token, _| tests.tokens.contains(token));
            }
            for (token, at) in self.needed_tokens(*theme, places) {
                if self.lacks(*theme, token) {
                    missing.push((token, at));
                }
            }
            missing.sort_unstable_by_key(|(_, at)| (at.file, at.start));
            lacking.insert(theme.id, missing);
        }
        for theme in used {
            let missing = &lacking[&theme.id];
            // What a theme lacks because another one lacks it is said there.
            let is_said = self
                .theme_chain(theme.id)
                .skip(1)
                .any(|base| lacking.get(&base).is_some_and(|l| l == missing));
            if !missing.is_empty() && !is_said {
                self.report_missing(theme, missing);
            }
        }
    }

    /// Whether a theme has no value for a token that should have one.
    ///
    /// A theme that adds a token gives its value for all themes that don't extend it, or no library could have tokens of its own.
    /// But the themes of one project are written together, and an app without a theme has forgotten the one with the token.
    fn lacks(&self, theme: UsedTheme, token: TokenId) -> bool {
        let is_expected = || {
            let added = self.tokens.infos[token].theme;
            self.is_own_theme(added) && (theme.is_implied || self.is_own_theme(theme.id))
        };
        !self.is_hidden(token) && self.giver(theme.id, token).is_none() && is_expected()
    }

    /// Tokens that the code of the program uses, each with its first place.
    fn token_places(&self) -> Map<TokenId, Span> {
        let mut used = Used::default();
        for (id, func) in self.program.funcs.iter_enumerated() {
            if !self.is_of_theme(id) {
                used.func(func);
            }
        }
        for comp in &self.program.comps {
            used.component(comp);
        }
        let mut places: Map<TokenId, Span> = Map::default();
        for (token, at) in used.tokens {
            let first = places.entry(token).or_insert(at);
            // The project's own code says more than that of a package.
            let rank = |at: Span| (self.project.is_std(at.file), at.file, at.start);
            if rank(at) < rank(*first) {
                *first = at;
            }
        }
        places
    }

    /// Whether only values of themes can call a function.
    fn is_of_theme(&self, func: FuncId) -> bool {
        matches!(self.funcs[func].owner, Owner::Theme(_))
    }

    /// Tokens that code uses under a theme, and those that their values are made from.
    fn needed_tokens(&self, theme: UsedTheme, mut all: Map<TokenId, Span>) -> Vec<(TokenId, Span)> {
        let mut todo: Vec<TokenId> = all.keys().copied().collect();
        while let Some(token) = todo.pop() {
            if self.lacks(theme, token) || !self.is_asked(theme.id, token) {
                continue;
            }
            let value = &self.program.themes[theme.id].values[token];
            for inner in self.tokens_of(value) {
                all.entry(inner).or_insert_with(|| {
                    todo.push(inner);
                    value.span
                });
            }
        }
        all.into_iter().collect()
    }

    fn report_missing(&mut self, theme: UsedTheme, missing: &[(TokenId, Span)]) {
        let (first, at) = missing[0];
        let name = self.program.themes[theme.id].name;
        let info = &self.themes.infos[theme.id];
        let is_own = info.item.is_some() && self.is_own_theme(theme.id);
        let shown = self.token_name(first);
        let others = match missing.len() - 1 {
            0 => String::new(),
            1 => format!(" and `{}`", self.token_name(missing[1].0)),
            more => format!(" and {more} other tokens"),
        };
        let place = match theme.place {
            _ if is_own => self.program.themes[theme.id].span,
            Some(place) => place,
            None => at,
        };
        let message = if is_own {
            format!("the theme `{name}` has no value for `{shown}`{others}")
        } else if theme.is_implied {
            format!("the app has the theme `{name}`, which has no value for `{shown}`{others}")
        } else {
            format!("`{name}` has no value for `{shown}`{others}")
        };
        let mut diagnostic = Diagnostic::error("theme.missing_token", place, message);
        if place != at {
            diagnostic = diagnostic.label(at, "it is used here");
        }
        // Another theme may have everything that is missing.
        let lacks = |id: ThemeId| {
            missing
                .iter()
                .any(|(token, _)| self.giver(id, *token).is_none())
        };
        let having = self.themes.infos.iter_enumerated();
        let mut having: Vec<ThemeId> = having
            .filter(|(id, info)| info.item.is_some() && !lacks(*id))
            .map(|(id, _)| id)
            .collect();
        having.sort_by_key(|id| self.theme_chain(*id).count());
        let edits = if is_own {
            let edits = missing
                .iter()
                .map(|(token, _)| self.copied_value(theme.id, *token));
            edits.collect::<Option<Vec<Edit>>>()
        } else {
            None
        };
        if let Some(edits) = edits {
            let title = if edits.len() == 1 {
                format!("give `{shown}` a value")
            } else {
                "give them values".to_string()
            };
            diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, together(edits));
        } else if let Some(better) = having.first() {
            let better_name = self.program.themes[*better].name;
            diagnostic = diagnostic.note(format!("the theme `{better_name}` has a value"));
            if theme.is_implied
                && let Some(edits) = self.app_theme_edits(*better)
            {
                let title = format!("use the theme `{better_name}` for the app");
                diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, edits);
            } else if !theme.is_implied && !is_own && place != at {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `{better_name}`"),
                    place,
                    better_name.as_str(),
                );
            }
        }
        self.report(diagnostic);
    }

    /// The edit that adds a setting at the start of the `app`.
    fn app_theme_edits(&self, theme: ThemeId) -> Option<Vec<Edit>> {
        let app = self.others.iter().find(|other| {
            matches!(other.item.kind, ItemKind::App(_)) && !self.modules[other.module].is_std
        })?;
        let ItemKind::App(ast) = &app.item.kind else {
            return None;
        };
        let name = self.program.themes[theme].name;
        let def = self.others[self.themes.infos[theme].item?].def;
        let mut edits = self.reach(app.module, name, def)?;
        edits.push(self.first_line_edit(ast.name.span, "  ", &format!("theme = {name}"))?);
        Some(edits)
    }

    /// The edit that puts a line behind the first `{` after a place, or on that line if there is more on it.
    fn first_line_edit(&self, after: Span, indent: &str, line: &str) -> Option<Edit> {
        let text = &self.project.sources.file(after.file).text;
        let rest = &text[after.end as usize..];
        let brace = after.end + rest.find('{')? as u32 + 1;
        let inside = &text[brace as usize..];
        let first = inside.trim_start_matches([' ', '\t']);
        let new = if first.starts_with('\n') {
            format!("\n{indent}{line}")
        } else if inside.starts_with('}') {
            format!(" {line} ")
        } else if first.starts_with('}') {
            format!(" {line}")
        } else {
            format!(" {line};")
        };
        Some(Edit {
            span: Span::new(after.file, brace, brace),
            text: new,
        })
    }

    /// The edit that gives a token the same value in a theme as in the one that declares it.
    fn copied_value(&self, theme: ThemeId, token: TokenId) -> Option<Edit> {
        let declared = self.tokens.infos[token].theme;
        let ast = self.themes.infos[declared].tokens.get(&token)?;
        let value = self.themes.infos[declared].values.get(&token)?;
        let mut used = Used::default();
        used.expr(value);
        // Functions of a theme are only known there.
        let can_move = used.funcs.iter().all(|(func, _)| !self.is_of_theme(*func))
            && used
                .tokens
                .iter()
                .all(|(t, _)| self.giver(theme, *t).is_some());
        let text = self.text(ast.value.span).to_string();
        can_move.then(|| self.token_edit(theme, token, &text))?
    }

    /// The edit that gives a token a value in a theme that has none for it.
    pub(super) fn token_edit(&self, theme: ThemeId, token: TokenId, value: &str) -> Option<Edit> {
        let item = self.themes.infos[theme].item?;
        let ItemKind::Theme(ast) = &self.others[item].item.kind else {
            return None;
        };
        let (group, name) = self.token_name(token).as_str().split_once('.')?;
        let known = ast.entries.iter().find_map(|entry| match entry {
            ThemeEntry::Group(of, tokens) if of.name == group => Some((of, tokens)),
            _ => None,
        });
        let line = format!("{name} = {value}");
        let Some((of, tokens)) = known else {
            let line = format!("{group} {{ {line} }}");
            return self.first_line_edit(ast.name.span, "  ", &line);
        };
        let last = tokens.iter().rev().find_map(|entry| match entry {
            ThemeEntry::Token(ast::ThemeToken { name, value, .. }) => Some((name, value)),
            _ => None,
        });
        let Some((first, value)) = last else {
            return self.first_line_edit(of.span, "    ", &line);
        };
        // On a line of its own if the one before has one.
        let text = &self.project.sources.file(first.span.file).text;
        let before = &text[..first.span.start as usize];
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        let indent = &before[start..];
        let text = match indent.trim().is_empty() {
            true => format!("\n{indent}{line}"),
            false => format!(", {line}"),
        };
        Some(Edit {
            span: value.span.at_end(),
            text,
        })
    }

    // Values

    /// Evaluates the values of themes, and compares their colors.
    fn evaluate_themes(&mut self, circles: &Map<ThemeId, BTreeSet<TokenId>>) {
        let mut stops: Vec<(Span, Diagnostic)> = Vec::new();
        let mut all = Vec::new();
        // The same themes where the person wants more contrast.
        let mut more = Vec::new();
        let mut usual = None;
        let stacks = Stacks::of(&self.program);
        let window = stacks.window(Window::default());
        {
            let mut evaluator = Evaluator::new(&self.program, STEPS);
            for theme in self.checked_themes() {
                let pile = stacks.on(window, theme, None);
                let values = stacks.table(&self.program, &mut evaluator, pile);
                for token in self.program.tokens.indices() {
                    let Outcome::Stops(places, why) = values.outcome(token) else {
                        continue;
                    };
                    let place = self.place_under(theme, token);
                    let is_known = stops.iter().any(|(at, _)| *at == place);
                    if !is_known && self.giver(theme, token).is_some() {
                        stops.push((place, self.token_stops(theme, token, places, why)));
                    }
                }
                if circles.contains_key(&theme) {
                    continue;
                }
                let colors = |pile, values: TokenValues| Colors {
                    theme,
                    pile,
                    is_dark: self
                        .dark_token()
                        .and_then(|id| values.bool(id))
                        .unwrap_or(false),
                    values,
                    within: self.in_tests(theme).cloned(),
                };
                all.push(colors(pile, values));
                if self.has_contrast(theme) {
                    let pile = stacks.sized(pile, MORE_CONTRAST);
                    more.push(colors(
                        pile,
                        stacks.table(&self.program, &mut evaluator, pile),
                    ));
                }
            }
            // What tests show in another theme is shown in the usual one, too.
            if !all.is_empty() && all.iter().all(|colors: &Colors| colors.within.is_some()) {
                usual = Some(stacks.table(&self.program, &mut evaluator, window));
            }
        }
        self.diagnostics.extend(stops.into_iter().map(|(_, d)| d));
        let low = self.contrasts(&stacks, &all);
        if low.is_empty() && !more.is_empty() {
            // Together with the usual ones, so that what makes one right isn't wrong in the other.
            let count = all.len();
            all.append(&mut more);
            self.contrasts(&stacks, &all);
            all.truncate(count);
        }
        self.check_shades(&all, &low);
        self.problems(&all, usual.as_ref());
    }

    /// Whether a theme can be shown with more contrast, and the program has a say in what it looks like then. The themes of the library have a test.
    fn has_contrast(&self, theme: ThemeId) -> bool {
        let terminal = self.std_theme("TerminalTheme");
        self.token_called("look", "high_contrast").is_some()
            && self.is_own_theme(theme)
            && self.theme_chain(theme).all(|id| Some(id) != terminal)
    }

    fn token_stops(
        &self,
        theme: ThemeId,
        token: TokenId,
        places: &[Span],
        why: &Why,
    ) -> Diagnostic {
        let name = self.token_name(token);
        let mut diagnostic = self.stops(name, self.place_under(theme, token), places, why);
        diagnostic.message = diagnostic.message.replacen("the constant", "the token", 1);
        if self.giver(theme, token) != Some(theme) {
            diagnostic = diagnostic.note(format!("this happens in {}", self.theme_shown(theme)));
        }
        diagnostic
    }
}

/// Edits at the same place, which can't be made one after the other, as one.
fn together(edits: Vec<Edit>) -> Vec<Edit> {
    let mut all: Vec<Edit> = Vec::new();
    for edit in edits {
        match all.iter_mut().find(|known| known.span == edit.span) {
            Some(known) => known.text.push_str(&edit.text),
            None => all.push(edit),
        }
    }
    all
}
