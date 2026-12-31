//! Themes inside of others: a `theme:` puts a whole theme in force, so what only the theme around it says would be lost.

use mosaic_base::{Diagnostic, Symbol};
use mosaic_ir::stacks::{Nested, Places, Stacks, Window};
use mosaic_ir::{ThemeId, TokenId};
use mosaic_syntax::ast::{ItemKind, ThemeEntry};

use crate::checker::Checker;
use crate::decl::OtherId;
use crate::hash::Map;

/// What a theme can say something about.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Said {
    Token(TokenId),
    /// What a function gives, by its name.
    Func(Symbol),
    /// The templates of a component.
    Templates(OtherId),
}

impl Checker<'_> {
    /// Reports every `theme:` that loses something of the theme around it.
    pub(super) fn lost_tokens(&mut self) {
        let stacks = Stacks::of(&self.program);
        // In a terminal, every theme for a window loses what the one for terminals says.
        let windows = [false, true].map(|is_dark| Window::new(false, is_dark));
        let nested = Places::nested(&self.program, &stacks, &windows);
        let mut seen = Vec::new();
        for Nested {
            span,
            around,
            theme,
        } in nested
        {
            // Once for a place, and only where the author can change it.
            if seen.contains(&span) || self.project.is_std(span.file) {
                continue;
            }
            let lost = self.lost_in(theme, around);
            let Some((first, others)) = lost.split_first() else {
                continue;
            };
            seen.push(span);
            // A dark form says nothing else than the theme itself.
            let around = match self.themes.infos[around] {
                ref info if info.item.is_none() => info.base.unwrap_or(around),
                _ => around,
            };
            let (inner, outer) = (self.theme_shown(theme), self.theme_shown(around));
            let mut diagnostic = Diagnostic::error(
                "theme.lost_tokens",
                span,
                format!(
                    "{inner} is shown inside of {outer} and doesn't extend it, so {first} of {outer} is lost"
                ),
            );
            if !others.is_empty() {
                let shown = others.iter().take(5).map(String::as_str);
                let shown = shown.collect::<Vec<_>>().join(", ");
                let more = match others.len().saturating_sub(5) {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                };
                diagnostic = diagnostic.note(format!("the same goes for {shown}{more}"));
            }
            let name = self.program.themes[around].name;
            let is_own = self.themes.infos[theme].item.is_some() && self.is_own_theme(theme);
            diagnostic = diagnostic.note(match is_own {
                true => format!(
                    "write `theme {}: {name}`, or say all of it in one theme",
                    self.program.themes[theme].name
                ),
                false => format!(
                    "use a theme that extends `{name}`, such as `{name}.dark` or `{name}.light`"
                ),
            });
            self.report(diagnostic);
        }
    }

    /// What has another value in a theme inside of another one than it had if the themes lay on each other.
    fn lost_in(&self, theme: ThemeId, around: ThemeId) -> Vec<String> {
        let own: Vec<ThemeId> = self.theme_chain(theme).collect();
        let outer: Vec<ThemeId> = self.theme_chain(around).collect();
        // The themes that it extends come with it, down to the first one that is there already.
        let new = own
            .iter()
            .take_while(|id| !outer.contains(id))
            .count()
            .max(1);
        // `BaseDark` is there to give a part the look of the library.
        let is_form = |dark| self.is_form(&self.themes.infos[theme], dark);
        let is_form = (is_form(false) || is_form(true)) && !self.is_own_theme(theme);
        let new = if is_form { new.max(2) } else { new };
        let pile = own[..new]
            .iter()
            .chain(outer.iter().filter(|id| !own[..new].contains(id)));
        let mut says: Map<Said, ThemeId> = Map::default();
        for id in &own {
            for said in self.said_by(*id) {
                says.entry(said).or_insert(*id);
            }
        }
        let mut lost = Vec::new();
        let mut known: Vec<Said> = Vec::new();
        for id in pile {
            for said in self.said_by(*id) {
                if known.contains(&said) {
                    continue;
                }
                known.push(said);
                // A theme of a package can't say anything about those, and its parts don't ask for them.
                if let Said::Token(token) = said
                    && !self.is_own_theme(theme)
                    && self.is_own_theme(self.tokens.infos[token].theme)
                {
                    continue;
                }
                let (giver, shown) = match said {
                    // Where nobody says anything, the value of the theme that adds the token holds.
                    Said::Token(token) => (
                        Some(self.tokens.infos[token].theme),
                        format!("`{}`", self.token_name(token)),
                    ),
                    // It can't be called there.
                    Said::Func(name) => (Some(*id), format!("the function `{name}`")),
                    Said::Templates(of) => {
                        let name = self.index.definitions[self.others[of].def].name;
                        (None, format!("the template for `{name}`"))
                    }
                };
                if says.get(&said).copied().or(giver) != Some(*id) {
                    lost.push(shown);
                }
            }
        }
        lost
    }

    /// What a theme says itself, in the order in which it is written. Whether it is dark isn't in it: that is asked of the system, too.
    fn said_by(&self, theme: ThemeId) -> Vec<Said> {
        let info = &self.themes.infos[theme];
        let dark = self.dark_token();
        let tokens = info.tokens.iter().filter(|(id, _)| Some(**id) != dark);
        let mut said: Vec<(u32, Said)> = tokens
            .map(|(id, ast)| (ast.name.span.start, Said::Token(*id)))
            .collect();
        if let Some(ItemKind::Theme(ast)) = info.item.map(|item| &self.others[item].item.kind) {
            let funcs = ast.entries.iter().filter_map(|entry| match entry {
                ThemeEntry::Func(func) => Some((func.name.span.start, Said::Func(func.name.name))),
                _ => None,
            });
            said.extend(funcs);
        }
        let uses = self.themes.uses.iter().filter(|of| of.theme == theme);
        said.extend(uses.filter_map(|of| {
            let at = of.ast.name.parts.first()?.span.start;
            Some((at, Said::Templates(of.on)))
        }));
        said.sort_unstable_by_key(|(at, _)| *at);
        said.into_iter().map(|(_, said)| said).collect()
    }
}
