//! Colors that components of the library ask for and that a theme doesn't give.
//!
//! They have the values of `Base` then, which were chosen for its own ground, and not for the one of this theme. Whether the
//! two lie on each other isn't known here, so this only warns.

use std::collections::{BTreeMap, VecDeque};

use mosaic_abi::Interaction;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::const_intrinsics::color_hex;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{CompId, CompUse, FuncId, Rule, StyleCond, ThemeId, TokenId, TyId};

use super::contrast::{Colors, Pair, nearest, shown_contrast};
use super::shades::holds;
use crate::checker::Checker;
use crate::hash::{Map, Set};
use crate::tokens::BASE;

/// The tokens, components and functions that some code names.
#[derive(Default)]
struct Named {
    tokens: Vec<TokenId>,
    comps: Vec<(CompId, Span)>,
    funcs: Vec<FuncId>,
}

impl Visitor for Named {
    fn token_id(&mut self, id: &TokenId) {
        self.tokens.push(*id);
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.funcs.push(*id);
    }
    fn comp_use(&mut self, usage: &CompUse) {
        self.comps.push((usage.comp, usage.span));
        read::walk_comp_use(self, usage);
    }
    fn rule(&mut self, rule: &Rule) {
        // What is disabled needs no contrast.
        if !holds(&rule.cond, &StyleCond::Interaction(Interaction::Disabled)) {
            read::walk_rule(self, rule);
        }
    }
}

/// A component of the library, and where the program shows it.
#[derive(Clone, Copy)]
struct Asker {
    name: Symbol,
    at: Span,
}

/// A color that can't be read on the ground of a theme.
struct Low {
    pair: Pair,
    /// By its place in the themes that are checked.
    of: usize,
    contrast: f64,
}

impl Low {
    /// How much of what is needed is there.
    fn part(&self) -> f64 {
        self.contrast / self.pair.least()
    }
}

impl Checker<'_> {
    /// Warns about colors of the library that can't be read on the ground of a theme which doesn't give them.
    pub(super) fn check_asked(&mut self, all: &[Colors]) {
        let Some(surface) = self.color_called("surface") else {
            return;
        };
        let used: Set<ThemeId> = self.used_themes().iter().map(|used| used.id).collect();
        let mut pairs = self.pairs();
        pairs.retain(|pair| pair.behind == surface && self.is_token_of_std(pair.front));
        let mut low: BTreeMap<ThemeId, Vec<Low>> = BTreeMap::new();
        for (of, colors) in all.iter().enumerate() {
            if !used.contains(&colors.theme) || !self.is_own_theme(colors.theme) {
                continue;
            }
            for pair in &pairs {
                let is_there = colors.shows(&[pair.front, pair.behind]);
                if !is_there || self.giver(colors.theme, pair.front).is_some() {
                    continue;
                }
                let Some(contrast) = colors.contrast(*pair, surface, None) else {
                    continue;
                };
                if contrast < pair.least()
                    && let Some(theme) = self.theme_of_ground(colors.theme, surface)
                {
                    let one = Low {
                        pair: *pair,
                        of,
                        contrast,
                    };
                    low.entry(theme).or_default().push(one);
                }
            }
        }
        if low.is_empty() {
            return;
        }
        let askers = self.askers();
        for (theme, mut low) in low {
            low.retain(|low| askers.contains_key(&low.pair.front));
            low.sort_by(|a, b| a.part().total_cmp(&b.part()));
            if !low.is_empty() {
                let warning = self.report_asked(theme, &low, &askers, surface, all);
                self.report(warning);
            }
        }
    }

    fn is_token_of_std(&self, token: TokenId) -> bool {
        let theme = self.tokens.infos[token].theme;
        self.modules[self.themes.infos[theme].module].is_std
    }

    /// The theme of the project whose ground another one has, or the first one that somebody has written.
    fn theme_of_ground(&self, theme: ThemeId, surface: TokenId) -> Option<ThemeId> {
        let is_written =
            |id: &ThemeId| self.is_own_theme(*id) && self.themes.infos[*id].item.is_some();
        self.giver(theme, surface)
            .filter(is_written)
            .or_else(|| self.theme_chain(theme).find(is_written))
    }

    /// The colors and other tokens that components of the library ask for, each with the first one that the program shows.
    fn askers(&self) -> Map<TokenId, Asker> {
        let mut askers: Map<TokenId, Asker> = Map::default();
        let mut comps: Set<CompId> = Set::default();
        let mut funcs: Set<(FuncId, bool)> = Set::default();
        let mut todo: VecDeque<(CompId, Option<Asker>)> = VecDeque::new();
        for (id, info) in self.comps.iter_enumerated() {
            if self.project.root() == Some(self.modules[info.module].package) {
                comps.insert(id);
                todo.push_back((id, None));
            }
        }
        while let Some((id, asker)) = todo.pop_front() {
            let mut named = Named::default();
            named.component(&self.program.comps[id]);
            while let Some(func) = named.funcs.pop() {
                // The program's own code can call a function of the library before a component does.
                if funcs.insert((func, asker.is_some())) {
                    named.func(&self.program.funcs[func]);
                }
            }
            if let Some(asker) = asker {
                for token in named.tokens {
                    askers.entry(token).or_insert(asker);
                }
            }
            for (comp, at) in named.comps {
                if !comps.insert(comp) {
                    continue;
                }
                let info = &self.comps[comp];
                let own = || {
                    let is_std = self.modules[info.module].is_std;
                    is_std.then_some(Asker {
                        name: info.name,
                        at,
                    })
                };
                todo.push_back((comp, asker.or_else(own)));
            }
        }
        askers
    }

    /// `low` begins with the worst one.
    fn report_asked(
        &self,
        theme: ThemeId,
        low: &[Low],
        askers: &Map<TokenId, Asker>,
        surface: TokenId,
        all: &[Colors],
    ) -> Diagnostic {
        let worst = &low[0];
        let front = worst.pair.front;
        let asker = askers[&front];
        let (name, ground) = (self.token_name(front), self.token_name(surface));
        let shown = self.program.themes[theme].name;
        let of = all[worst.of].theme;
        let where_ = match of == theme {
            true => String::new(),
            false => format!(" in {}", self.theme_shown(of)),
        };
        let mut warning = Diagnostic::warning(
            "theme.contrast_used",
            self.program.themes[theme].span,
            format!(
                "`{}` uses `{name}`, which `{shown}` doesn't give, and it can't be {} well on `{ground}`{where_}: the contrast is {}, and it needs {}",
                asker.name,
                worst.pair.verb(),
                shown_contrast(worst.contrast),
                worst.pair.least()
            ),
        )
        .label(asker.at, format!("`{}` is shown here", asker.name));
        let mut others: Vec<TokenId> = Vec::new();
        for low in low {
            if low.pair.front != front && !others.contains(&low.pair.front) {
                others.push(low.pair.front);
            }
        }
        if !others.is_empty() {
            let count = others.len();
            let shown = others
                .iter()
                .take(4)
                .map(|token| format!("`{}` of `{}`", self.token_name(*token), askers[token].name));
            let mut list: Vec<String> = shown.collect();
            if count > 4 {
                list.push(format!("{} more", count - 4));
            }
            warning = warning.note(format!("the same goes for {}", list.join(", ")));
        }
        warning = warning.note(format!(
            "give `{name}` a value in `{shown}`, or let `{shown}` extend `Base`, which gives all colors that the library uses"
        ));
        // One color for every form of the theme in which it can't be read.
        let mine: Vec<&Colors> = low
            .iter()
            .filter(|low| low.pair == worst.pair)
            .map(|low| &all[low.of])
            .collect();
        let is_enough = |color: u32| {
            mine.iter().all(|colors| {
                let contrast = colors.contrast(worst.pair, surface, Some((front, color)));
                contrast.is_none_or(|contrast| contrast >= worst.pair.least())
            })
        };
        let better = all[worst.of].values.color(front);
        let better = better.and_then(|color| nearest(color, is_enough));
        let edit = better.and_then(|color| {
            let hex = color_hex(color);
            let mut edits = match self.knows_token(theme, front) {
                true => Vec::new(),
                false => self.reach_library(self.themes.infos[theme].module, BASE)?,
            };
            edits.push(self.token_edit(theme, front, &hex)?);
            Some((edits, hex))
        });
        if let Some((edits, hex)) = edit {
            let title = format!("give `{name}` the nearest color with enough contrast, `{hex}`");
            warning = warning.fix_edits(FixStatus::Likely, title, edits);
        }
        warning
    }

    /// Whether the file of a theme knows a color.
    fn knows_token(&self, theme: ThemeId, color: TokenId) -> bool {
        let module = self.themes.infos[theme].module;
        let whole = self.token_name(color).as_str();
        whole.split_once('.').is_some_and(|(group, name)| {
            self.known_token(module, Symbol::new(group), Symbol::new(name)) == Some(color)
        })
    }
}
