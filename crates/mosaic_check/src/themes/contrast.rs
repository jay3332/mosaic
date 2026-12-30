//! Whether text can be read on what is behind it, in every theme.
//!
//! The rule is in *Contrast* in chapter 10 of the specification. A pair that hasn't enough is the fault of the theme that is
//! furthest from `Base` among those that say something about it. What it says there is reported once, however many pairs
//! and themes it is wrong for, with the nearest color that is right for all of them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Idx, IndexVec, Span, Symbol};
use mosaic_ir::const_intrinsics::{chroma, color_hex, contrast, covered, hue, lightness, oklch};
use mosaic_ir::opt::evaluate::{Evaluator, TokenValues};
use mosaic_ir::stacks::{PileId, Stacks};
use mosaic_ir::visit::Visitor;
use mosaic_ir::{CompId, Const, Expr, ExprKind, FuncBody, FuncId, ThemeId, TokenId, TypeTable};
use mosaic_syntax::ast;

use super::shown::InTests;
use super::values::Used;
use crate::checker::Checker;
use crate::consts::STEPS;
use crate::hash::{Map, Set};

/// The contrast that text needs, and the one for lines around controls.
pub(crate) const TEXT: f64 = 4.5;
const LINE: f64 = 3.0;

/// Two colors, one shown on the other.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) struct Pair {
    pub front: TokenId,
    pub behind: TokenId,
    /// The front is a line, not text.
    is_line: bool,
}

impl Pair {
    pub fn least(self) -> f64 {
        if self.is_line { LINE } else { TEXT }
    }

    /// What somebody does with the front.
    pub fn verb(self) -> &'static str {
        if self.is_line { "seen" } else { "read" }
    }
}

/// The colors of a theme that is checked.
pub(crate) struct Colors {
    pub theme: ThemeId,
    /// The theme in a window.
    pub pile: PileId,
    pub values: TokenValues,
    pub is_dark: bool,
    /// All that it is looked at with, if only tests show it.
    pub within: Option<Arc<InTests>>,
}

/// What a theme says, or could say, about a color.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Say {
    theme: ThemeId,
    token: TokenId,
    /// The theme says nothing yet, but something that the color is made from.
    instead_of: Option<TokenId>,
}

/// A pair without enough contrast, and in which of the checked themes.
struct Low {
    pair: Pair,
    of: usize,
    contrast: f64,
}

impl Colors {
    /// Whether all of these tokens can be there under this theme.
    pub(super) fn shows(&self, tokens: &[TokenId]) -> bool {
        let is_there = |tests: &Arc<InTests>| tokens.iter().all(|t| tests.tokens.contains(t));
        self.within.as_ref().is_none_or(is_there)
    }

    /// Whether a component can be shown under this theme.
    pub(crate) fn is_around(&self, comp: CompId) -> bool {
        let tests = self.within.as_ref();
        tests.is_none_or(|tests| tests.comps.contains(&comp))
    }

    /// The contrast of a pair, as if a token had another color.
    pub(super) fn contrast(
        &self,
        pair: Pair,
        surface: TokenId,
        other: Option<(TokenId, u32)>,
    ) -> Option<f64> {
        let color = |token| match other {
            Some((of, color)) if of == token => Some(color),
            _ => self.values.color(token),
        };
        let window = if self.is_dark {
            0x0000_00ff
        } else {
            0xffff_ffff
        };
        let below = covered(window, color(surface)?);
        let behind = match pair.behind == surface {
            true => below,
            false => covered(below, color(pair.behind)?),
        };
        Some(contrast(covered(behind, color(pair.front)?), behind))
    }
}

/// The nearest color of the same hue for which `is_enough` holds.
pub(crate) fn nearest(color: u32, is_enough: impl Fn(u32) -> bool) -> Option<u32> {
    let (l, c, h) = (lightness(color), chroma(color), hue(color));
    let alpha = f64::from(color & 255) / 255.0;
    for alpha in [alpha, 1.0] {
        let mut best: Option<(f64, u32)> = None;
        for step in 0..=512 {
            let away = f64::from(step) / 512.0;
            if best.is_some_and(|(distance, _)| distance <= away) {
                break;
            }
            for lightness_now in [l - away, l + away] {
                if !(0.0..=1.0).contains(&lightness_now) {
                    continue;
                }
                for part in 0..=4 {
                    let found = oklch(lightness_now, c * (1.0 - f64::from(part) / 4.0), h, alpha);
                    let distance = (lightness(found) - l).hypot(chroma(found) - c);
                    if best.is_none_or(|(least, _)| distance < least) && is_enough(found) {
                        best = Some((distance, found));
                    }
                }
            }
        }
        if let Some((_, found)) = best {
            return Some(found);
        }
    }
    None
}

/// Two digits after the point, never more than there is.
pub(crate) fn shown_contrast(contrast: f64) -> String {
    format!("{}", (contrast * 100.0).floor() / 100.0)
}

impl<'a> Checker<'a> {
    /// The pairs that every theme must make readable.
    pub(super) fn pairs(&self) -> Vec<Pair> {
        let color = Symbol::new("color");
        let Some(group) = self.tokens.groups.get(&color) else {
            return Vec::new();
        };
        let mut pairs = self.pairs_of(group.iter().map(|(name, id)| (*name, *id)), true);
        // A package that has some of them apart sees those together with the others.
        let of_color = self.tokens.own.iter().filter(|((of, _), _)| *of == color);
        let apart: BTreeSet<TokenId> = of_color.flat_map(|(_, ids)| ids).copied().collect();
        let modules = apart.iter().map(|id| self.tokens.infos[*id].module);
        let modules: BTreeMap<_, _> = modules
            .map(|module| (self.modules[module].package, module))
            .collect();
        for module in modules.into_values() {
            let known = self.known_tokens(module, color);
            let mut own = self.pairs_of(known.into_iter(), false);
            own.retain(|pair| apart.contains(&pair.front) || apart.contains(&pair.behind));
            pairs.extend(own);
        }
        pairs
    }

    /// The pairs among some colors, and with those of code.
    fn pairs_of(
        &self,
        colors: impl Iterator<Item = (Symbol, TokenId)>,
        with_code: bool,
    ) -> Vec<Pair> {
        let mut colors: Vec<(&str, TokenId)> = colors
            .filter(|(_, id)| self.program.tokens[*id].ty == TypeTable::COLOR)
            .map(|(name, id)| (name.as_str(), id))
            .collect();
        colors.sort_unstable_by_key(|(_, id)| *id);
        let is_of = |name: &str, first: &str| {
            let rest = name.strip_prefix(first);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
        };
        let surfaces: Vec<TokenId> = colors
            .iter()
            .filter(|(name, _)| is_of(name, "surface"))
            .map(|(_, id)| *id)
            .collect();
        let mut pairs = Vec::new();
        for (name, front) in &colors {
            let front = *front;
            if let Some(behind) = name.strip_prefix("on_")
                && let Some((_, behind)) = colors.iter().find(|(n, _)| *n == behind)
            {
                pairs.push(Pair {
                    front,
                    behind: *behind,
                    is_line: false,
                });
            }
            let is_line = matches!(*name, "line_strong" | "focus");
            if is_line || is_of(name, "text") {
                pairs.extend(surfaces.iter().map(|behind| Pair {
                    front,
                    behind: *behind,
                    is_line,
                }));
            }
        }
        let of_code = match with_code {
            true => self.colors_of_code(),
            false => Vec::new(),
        };
        for front in of_code {
            pairs.extend(surfaces.iter().map(|behind| Pair {
                front,
                behind: *behind,
                is_line: false,
            }));
        }
        pairs
    }

    /// The colors of the words in a program that is shown. What a theme adds to them can be anything, also a ground.
    fn colors_of_code(&self) -> Vec<TokenId> {
        let group = self.tokens.groups.get(&Symbol::new("code"));
        let (Some(group), Some(base)) = (group, self.std_theme("Base")) else {
            return Vec::new();
        };
        let mut colors: Vec<TokenId> = group.values().copied().collect();
        colors.retain(|id| {
            self.program.tokens[*id].ty == TypeTable::COLOR && self.giver(base, *id).is_some()
        });
        colors.sort_unstable();
        colors
    }

    /// Reports pairs of colors without enough contrast. Gives the colors that can't be read, each with the theme. `is_more` says that these are the
    /// themes for people who want more contrast.
    pub(super) fn contrasts(
        &mut self,
        stacks: &Stacks,
        all: &[Colors],
        is_more: bool,
    ) -> BTreeSet<(ThemeId, TokenId)> {
        let Some(surface) = self.color_called("surface") else {
            return BTreeSet::new();
        };
        let pairs = self.pairs();
        let mut low = Vec::new();
        for (of, colors) in all.iter().enumerate() {
            for pair in &pairs {
                let given = [pair.front, pair.behind];
                if !colors.shows(&given) {
                    continue;
                }
                let is_given = given.iter().all(|t| self.giver(colors.theme, *t).is_some());
                let Some(contrast) = colors.contrast(*pair, surface, None) else {
                    continue;
                };
                if is_given && contrast < pair.least() {
                    low.push(Low {
                        pair: *pair,
                        of,
                        contrast,
                    });
                }
            }
        }
        let fronts = low
            .iter()
            .map(|low| (all[low.of].theme, low.pair.front))
            .collect();
        if low.is_empty() {
            return fronts;
        }
        let mut found = Contrasts {
            c: self,
            stacks,
            all,
            is_more,
            pairs,
            surface,
            made_from: Map::default(),
            wrong: Vec::new(),
        };
        let mut by_say: Vec<(Say, Vec<Low>)> = Vec::new();
        for one in low {
            let Some(say) = found.blame(&one) else {
                continue;
            };
            match by_say.iter_mut().find(|(known, _)| *known == say) {
                Some((_, all)) => all.push(one),
                None => by_say.push((say, vec![one])),
            }
        }
        // What is made from a color that is wrong itself will change with it.
        let wrong: Vec<Say> = by_say.iter().map(|(say, _)| *say).collect();
        by_say.retain(|(say, _)| {
            let is_cause = |other: &Say| {
                other.theme == say.theme
                    && other.instead_of.is_none()
                    && Some(other.token) == say.instead_of
            };
            !wrong.iter().any(is_cause)
        });
        found.wrong = by_say.iter().map(|(say, _)| *say).collect();
        let reports: Vec<Diagnostic> = by_say
            .iter()
            .map(|(say, low)| found.report(*say, low))
            .collect();
        self.diagnostics.extend(reports);
        fronts
    }
}

struct Contrasts<'c, 'a, 's> {
    c: &'c Checker<'a>,
    stacks: &'s Stacks,
    all: &'s [Colors],
    /// See [`Checker::contrasts`].
    is_more: bool,
    pairs: Vec<Pair>,
    surface: TokenId,
    /// Tokens that each value of a theme is made from, directly or through others.
    made_from: Map<ThemeId, IndexVec<TokenId, BTreeSet<TokenId>>>,
    /// Everything that has to change.
    wrong: Vec<Say>,
}

impl<'a> Contrasts<'_, 'a, '_> {
    /// Who has to change something about a pair.
    fn blame(&mut self, low: &Low) -> Option<Say> {
        let theme = self.all[low.of].theme;
        let Pair { front, behind, .. } = low.pair;
        let parts = |s: &mut Self, token: TokenId| {
            let mut parts = s.parts(theme, token).clone();
            parts.insert(token);
            parts
        };
        let (of_front, of_behind) = (parts(self, front), parts(self, behind));
        // How far a theme is from the one in force. That a form is dark isn't something that its author has said.
        let c = self.c;
        let distance = |token: &TokenId| {
            let giver = c.giver(theme, *token)?;
            let is_form = c.themes.infos[giver].is_dark.is_some();
            let distance = c.theme_chain(theme).position(|id| id == giver)?;
            (!is_form).then_some((distance, giver))
        };
        let own = |token: TokenId| distance(&token);
        let all = of_front.iter().chain(&of_behind).filter_map(distance);
        let (least, giver) = all.min()?;
        let is_there = |token| own(token).is_some_and(|(at, _)| at == least);
        let mut says = Vec::new();
        let mut say = |token, instead_of| {
            says.push(Say {
                theme: giver,
                token,
                instead_of,
            });
        };
        if is_there(front) {
            say(front, None);
        }
        if is_there(behind) {
            say(behind, None);
        }
        // Something that one of them is made from. Colors say more than the values in `look`.
        // That a theme is dark is rarely what is wrong with it.
        let dark = c.dark_token();
        let part = |parts: &BTreeSet<TokenId>| {
            let parts = parts.iter().copied().filter(|t| is_there(*t));
            parts.max_by_key(|t| {
                let is_color = c.program.tokens[*t].ty == TypeTable::COLOR;
                (is_color, Some(*t) != dark, *t)
            })
        };
        let cause = part(&of_front).or_else(|| part(&of_behind))?;
        if !is_there(front) {
            say(front, Some(cause));
        }
        if !is_there(behind) {
            say(behind, Some(cause));
        }
        let can = says.iter().find(|say| self.better(**say, 1.0).is_some());
        can.or(says.first()).copied()
    }

    /// What a value of a theme is made from.
    fn parts(&mut self, theme: ThemeId, token: TokenId) -> &BTreeSet<TokenId> {
        let c = self.c;
        let all = self.made_from.entry(theme).or_insert_with(|| {
            let values = &c.program.themes[theme].values;
            let mut all: IndexVec<TokenId, BTreeSet<TokenId>> =
                values.iter().map(|value| c.tokens_of(value)).collect();
            // Follow them until nothing new comes.
            let mut again = true;
            while again {
                again = false;
                for id in all.indices() {
                    let inner: Vec<TokenId> = all[id]
                        .iter()
                        .flat_map(|part| all[*part].iter().copied())
                        .collect();
                    let before = all[id].len();
                    all[id].extend(inner);
                    again |= all[id].len() > before;
                }
            }
            all
        });
        &all[token]
    }

    /// The checked themes in which a color would come from what a theme says.
    fn themes_of(&self, say: Say) -> Vec<&Colors> {
        let all = self.all.iter().filter(|colors| {
            let chain: Vec<ThemeId> = self.c.theme_chain(colors.theme).collect();
            let Some(at) = chain.iter().position(|id| *id == say.theme) else {
                return false;
            };
            let giver = self.c.giver(colors.theme, say.token);
            let given = giver.and_then(|giver| chain.iter().position(|id| *id == giver));
            given.is_some_and(|given| given >= at)
        });
        all.collect()
    }

    /// The nearest colors with which everything is right, also what is made from them. If other mistakes don't let that
    /// happen, those that are right by themselves.
    fn right(&self, say: Say) -> Option<Better> {
        let mut first = None;
        for strictness in [1.0, 1.02, 1.05, 1.08, 1.12, 1.17, 1.25, 1.4] {
            let Some(better) = self.better(say, strictness) else {
                break;
            };
            if self.is_right(say, &better) {
                return Some(better);
            }
            first = first.or(Some(better));
        }
        first
    }

    /// Whether everything that comes from a color can be read once it is another one.
    fn is_right(&self, say: Say, better: &Better) -> bool {
        let program = &self.c.program;
        let mut evaluator = Evaluator::new(program, STEPS);
        self.themes_of(say).into_iter().all(|colors| {
            let color = match colors.is_dark {
                true => better.dark.or(better.now_dark),
                false => better.light.or(better.now_light),
            };
            let Some(color) = color else {
                return true;
            };
            let kind = ExprKind::Const(Const::Color(color));
            let new = Expr::new(kind, TypeTable::COLOR, Span::default());
            let values = evaluator.tokens(|id| match id == say.token {
                true => Some(&new),
                false => self.stacks.value(program, colors.pile, id),
            });
            let new = Colors {
                theme: colors.theme,
                pile: colors.pile,
                values,
                is_dark: colors.is_dark,
                within: colors.within.clone(),
            };
            let made = self.made_from.get(&colors.theme);
            let comes_from = |token: TokenId| {
                token == say.token || made.is_some_and(|made| made[token].contains(&say.token))
            };
            // Another color that is wrong itself is another mistake.
            let has_another = |tokens: [TokenId; 2]| {
                let others = self.wrong.iter().filter(|other| other.token != say.token);
                others
                    .into_iter()
                    .any(|other| tokens.contains(&other.token))
            };
            let pairs = self.pairs.iter().filter(|pair| {
                let tokens = [pair.front, pair.behind];
                tokens.into_iter().any(comes_from) && !has_another(tokens) && colors.shows(&tokens)
            });
            let mut pairs = pairs
                .filter_map(|pair| Some(new.contrast(*pair, self.surface, None)? >= pair.least()));
            pairs.all(|is_right| is_right)
                && !self.c.themes.shades.iter().any(|shade| {
                    let Some(from) = self.c.made_for(shade) else {
                        return false;
                    };
                    let tokens = [shade.front, from];
                    tokens.into_iter().any(comes_from)
                        && !has_another(tokens)
                        && self.c.answers_for(colors.theme, shade.front, from)
                        && self.c.is_low(shade, self.surface, &new)
                })
        })
    }

    /// The nearest colors with enough contrast: for light and for dark themes. `None` if there is none, and in it for those
    /// where the color is right as it is. `strictness` multiplies the contrast that is needed.
    fn better(&self, say: Say, strictness: f64) -> Option<Better> {
        let themes = self.themes_of(say);
        let touched = self.pairs.iter().copied().filter(|pair| {
            pair.front == say.token || pair.behind == say.token || say.token == self.surface
        });
        let touched: Vec<Pair> = touched.collect();
        let holds = |colors: &Colors, color: u32| {
            let there = |pair: &&Pair| colors.shows(&[pair.front, pair.behind]);
            touched.iter().filter(there).all(|pair| {
                let other = Some((say.token, color));
                // Another color can't be asked to cure what has another cause.
                let now = colors.contrast(*pair, self.surface, other);
                now.is_none_or(|now| now >= pair.least() * strictness)
            })
        };
        let now = |dark: bool| {
            let of_mode = themes.iter().find(|colors| colors.is_dark == dark);
            of_mode.and_then(|colors| colors.values.color(say.token))
        };
        let of_mode = |dark: bool| -> Option<Option<u32>> {
            let Some(color) = now(dark) else {
                return Some(None);
            };
            let mode: Vec<&&Colors> = themes.iter().filter(|c| c.is_dark == dark).collect();
            if mode.iter().all(|colors| holds(colors, color)) {
                return Some(None);
            }
            nearest(color, |color| {
                mode.iter().all(|colors| holds(colors, color))
            })
            .map(Some)
        };
        let (light, dark) = (of_mode(false)?, of_mode(true)?);
        // One color for both is simpler, if there was one before.
        let both = match (now(false), now(true)) {
            (Some(a), Some(b)) if a == b => {
                nearest(a, |color| themes.iter().all(|colors| holds(colors, color)))
            }
            _ => None,
        };
        let better = Better {
            light: both.or(light),
            dark: both.or(dark),
            now_light: now(false),
            now_dark: now(true),
        };
        (better.light.is_some() || better.dark.is_some()).then_some(better)
    }

    fn report(&self, say: Say, low: &[Low]) -> Diagnostic {
        let c = self.c;
        let worst = low.iter().min_by(|a, b| {
            let (a, b) = (a.contrast / a.pair.least(), b.contrast / b.pair.least());
            a.total_cmp(&b)
        });
        let worst = worst.unwrap_or(&low[0]);
        let place = |token: TokenId| c.place_under(say.theme, token);
        let at = place(say.instead_of.unwrap_or(say.token));
        let theme = self.all[worst.of].theme;
        let where_ = match theme == say.theme {
            true => String::new(),
            false => format!(" in {}", c.theme_shown(theme)),
        };
        let where_ = match self.is_more {
            true => format!("{where_} where people want more contrast"),
            false => where_,
        };
        let (front, behind) = (
            c.token_name(worst.pair.front),
            c.token_name(worst.pair.behind),
        );
        let verb = worst.pair.verb();
        let message = format!(
            "`{front}` can't be {verb} well on `{behind}`{where_}: the contrast is {}, and it needs {}",
            shown_contrast(worst.contrast),
            worst.pair.least()
        );
        // Whoever has never heard of this form has nothing to repair, but can.
        let mut diagnostic = if self.is_more {
            Diagnostic::warning("theme.high_contrast", at, message)
        } else {
            Diagnostic::error("theme.contrast", at, message)
        };
        if c.is_light_in_the_dark(theme) {
            diagnostic = diagnostic.note(format!(
                "nothing in {} says that it is dark, so the other colors are those of a light theme",
                c.theme_shown(theme)
            ));
        }
        if let Some(cause) = say.instead_of {
            let made = [worst.pair.front, worst.pair.behind];
            let made = made.iter().copied().find(|token| {
                let parts = self.made_from.get(&theme).map(|all| &all[*token]);
                parts.is_some_and(|parts| parts.contains(&cause))
            });
            if let Some(made) = made {
                diagnostic = diagnostic.note(format!(
                    "`{}` is made from `{}`",
                    c.token_name(made),
                    c.token_name(cause)
                ));
            }
        } else {
            let other = match worst.pair.front == say.token {
                true => worst.pair.behind,
                false => worst.pair.front,
            };
            if c.giver(theme, other)
                .is_some_and(|giver| c.is_own_theme(giver))
            {
                let is = if other == worst.pair.behind {
                    "behind it"
                } else {
                    "in front"
                };
                diagnostic = diagnostic.label(place(other), format!("the color {is} is here"));
            }
        }
        let mut others: Vec<Pair> = low.iter().map(|low| low.pair).collect();
        others.sort_unstable();
        others.dedup();
        others.retain(|pair| *pair != worst.pair);
        if !others.is_empty() {
            let shown = others.iter().map(|pair| {
                let (front, behind) = (c.token_name(pair.front), c.token_name(pair.behind));
                format!("`{front}` on `{behind}`")
            });
            let count = shown.len();
            let mut list: Vec<String> = shown.take(4).collect();
            if count > 4 {
                list.push(format!("{} more", count - 4));
            }
            let list = match list.split_last() {
                Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
                _ => list.concat(),
            };
            diagnostic = diagnostic.note(format!("the same goes for {list}"));
        }
        let name = c.token_name(say.token);
        let line = || {
            let own = name.as_str().rsplit('.').next().unwrap_or_default();
            format!("`{own} = if look.high_contrast {{ … }} else {{ … }}` gives them another color")
        };
        let Some(better) = self.right(say) else {
            if self.is_more {
                diagnostic = diagnostic.note(line());
            }
            return diagnostic.note(match others.is_empty() {
                true => "no color with this hue has enough contrast",
                false => "no color with this hue has enough contrast to all of them",
            });
        };
        diagnostic = diagnostic.note(match (better.light, better.dark) {
            (Some(light), Some(dark)) if light != dark => format!(
                "the nearest colors for `{name}` with the same hue and enough contrast are `{}` in light themes and `{}` in dark ones",
                color_hex(light),
                color_hex(dark)
            ),
            (light, dark) => format!(
                "the nearest color for `{name}` with the same hue and enough contrast is `{}`",
                light.or(dark).map(color_hex).unwrap_or_default()
            ),
        });
        match c
            .is_own_theme(say.theme)
            .then(|| self.edits(say, &better))
            .flatten()
        {
            Some((title, edits)) => diagnostic.fix_edits(FixStatus::Likely, title, edits),
            None if self.is_more => diagnostic.note(line()),
            None => diagnostic,
        }
    }

    /// The change that gives a token its better color.
    fn edits(&self, say: Say, better: &Better) -> Option<(String, Vec<Edit>)> {
        let c = self.c;
        let name = c.token_name(say.token);
        let one = |color: u32| (format!("use `{}`", color_hex(color)), color_hex(color));
        let two = |light: &str, dark: &str| {
            let title = "use another color for light or dark themes".to_string();
            (
                title,
                format!("if look.dark {{ {dark} }} else {{ {light} }}"),
            )
        };
        let same = |a: Option<u32>, b: Option<u32>| match (a, b) {
            (Some(a), Some(b)) if a != b => None,
            (a, b) => a.or(b),
        };
        if self.is_more && say.instead_of.is_some() {
            return None;
        }
        if say.instead_of.is_some() {
            let light = better.light.or(better.now_light);
            let dark = better.dark.or(better.now_dark);
            let (_, value) = match (same(light, dark), light, dark) {
                (Some(color), ..) => one(color),
                (_, Some(light), Some(dark)) => two(&color_hex(light), &color_hex(dark)),
                _ => return None,
            };
            let edit = c.token_edit(say.theme, say.token, &value)?;
            return Some((format!("give `{name}` a color of its own"), vec![edit]));
        }
        let value = &c.themes.infos[say.theme].tokens.get(&say.token)?.value;
        // The branches of `if look.dark { … } else { … }` are values for one mode each.
        if let Some((dark, light)) = branches(value).filter(|_| !self.is_more) {
            let mut edits = Vec::new();
            for (place, color) in [(dark, better.dark), (light, better.light)] {
                if let Some(color) = color {
                    edits.push(Edit {
                        span: place,
                        text: color_hex(color),
                    });
                }
            }
            let title = match same(better.light, better.dark) {
                Some(color) => one(color).0,
                None => two("", "").0,
            };
            return Some((title, edits));
        }
        let text = c.text(value.span);
        let there = |now: Option<u32>, better: Option<u32>| match (now, better) {
            (_, Some(better)) => Some(color_hex(better)),
            (Some(now), None) if self.is_more => Some(color_hex(now)),
            (Some(_), None) => Some(text.to_string()),
            (None, None) => None,
        };
        let (title, new) = match (
            there(better.now_light, better.light),
            there(better.now_dark, better.dark),
        ) {
            (Some(light), Some(dark)) if light != dark => two(&light, &dark),
            _ => one(better.light.or(better.dark)?),
        };
        let (title, new) = match self.is_more {
            true => (
                "use another color where people want more contrast".to_string(),
                format!("if look.high_contrast {{ {new} }} else {{ {text} }}"),
            ),
            false => (title, new),
        };
        let edit = Edit {
            span: value.span,
            text: new,
        };
        Some((title, vec![edit]))
    }
}

/// See [`Contrasts::better`].
struct Better {
    light: Option<u32>,
    dark: Option<u32>,
    now_light: Option<u32>,
    now_dark: Option<u32>,
}

/// The places of `a` and `b` in `if look.dark { a } else { b }`.
fn branches(value: &ast::Expr) -> Option<(Span, Span)> {
    let ast::ExprKind::If(of) = &value.kind else {
        return None;
    };
    let [ast::ConditionPart::Expr(cond)] = &of.cond.parts[..] else {
        return None;
    };
    let ast::ExprKind::Member { object, name, .. } = &cond.kind else {
        return None;
    };
    let is_look = matches!(object.kind, ast::ExprKind::Name(group) if group == "look");
    if !is_look || name.name != "dark" {
        return None;
    }
    let only = |block: &ast::Block| match &block.stmts[..] {
        [stmt] => Some(stmt.span),
        _ => None,
    };
    Some((only(&of.then)?, only(of.or_else.as_ref()?)?))
}

impl Checker<'_> {
    /// Tokens that code uses, also in functions that it calls.
    pub(super) fn tokens_of(&self, e: &Expr) -> BTreeSet<TokenId> {
        let mut used = Used::default();
        used.expr(e);
        let mut seen: Set<FuncId> = Set::default();
        while let Some((func, _)) = used.funcs.pop() {
            if seen.insert(func)
                && let FuncBody::Expr(body) = &self.program.funcs[func].body
            {
                used.expr(body);
            }
        }
        used.tokens.into_iter().map(|(id, _)| id).collect()
    }

    /// Reports colors for text on a color that isn't there.
    pub(super) fn lonely_colors(&mut self) {
        let Some(group) = self.tokens.groups.get(&Symbol::new("color")) else {
            return;
        };
        let mut lonely: Vec<(TokenId, String)> = group
            .iter()
            .filter_map(|(name, id)| Some((*id, name.as_str().strip_prefix("on_")?.to_string())))
            .filter(|(_, behind)| self.color_called(behind).is_none())
            .collect();
        lonely.sort_unstable_by_key(|(id, _)| id.index());
        let names: Vec<String> = group.keys().map(|n| n.as_str().to_string()).collect();
        for (id, behind) in lonely {
            let info = &self.tokens.infos[id];
            if self.modules[info.module].is_std {
                continue;
            }
            let Some(name) = info.ast.map(|ast| ast.name) else {
                continue;
            };
            let mut diagnostic = Diagnostic::error(
                "theme.pair",
                name.span,
                format!(
                    "`color.{}` is for text on `color.{behind}`, which doesn't exist",
                    name.name
                ),
            );
            let colors = names.iter().map(String::as_str);
            let colors = colors.filter(|n| !n.starts_with("on_"));
            if let Some(better) = crate::text::similar(&behind, colors) {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `on_{better}`"),
                    name.span,
                    format!("on_{better}"),
                );
            }
            self.report(diagnostic);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_color_is_near_and_enough() {
        let yellow = 0xffd8_4dff;
        let enough = |color| contrast(color, yellow) >= TEXT;
        let gray = nearest(0xffff_ffff, enough).expect("dark ones are");
        assert!(enough(gray) && !enough(gray + 0x0202_0200), "{gray:08x}");
        // A color that is right stays.
        assert_eq!(nearest(gray, enough), Some(gray));
        let blue = nearest(0x3b82_f6ff, |c| contrast(c, 0xffff_ffff) >= TEXT).expect("darker");
        assert!((hue(blue) - hue(0x3b82_f6ff)).abs() < 2.0, "{blue:08x}");
        assert!(lightness(blue) > 0.5, "{blue:08x}");
        // Too thin to be read, so it becomes solid.
        let faint = nearest(0x0000_0020, |c| {
            contrast(covered(0xffff_ffff, c), 0xffff_ffff) >= TEXT
        });
        assert_eq!(faint.map(|c| c & 255), Some(255));
        assert_eq!(nearest(0x8080_80ff, |_| false), None);
    }

    #[test]
    fn contrasts_are_never_shown_higher_than_they_are() {
        assert_eq!(shown_contrast(4.499), "4.49");
        assert_eq!(shown_contrast(3.0), "3");
    }
}
