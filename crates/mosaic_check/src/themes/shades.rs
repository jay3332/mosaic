//! Backgrounds that a view makes from a color, as `set background = color.accent.lighter(0.05)` when the pointer is over it.
//!
//! The text on it was chosen for the color that it is made from, so the same contrast is needed as for that one.

use std::collections::BTreeSet;

use mosaic_abi::{Interaction, PropId};
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::const_intrinsics::{color_hex, contrast, covered};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::visit::Visitor;
use mosaic_ir::{
    Attr, Const, Expr, ExprKind, FuncId, Rule, StyleCond, ThemeId, TokenId, TypeTable,
};

use super::contrast::{Colors, TEXT, nearest, shown_contrast};
use super::values::Used;
use crate::checker::Checker;
use crate::decl::ModuleId;
use crate::text::whole_value;

/// A background under text of a color that has its own rules.
#[derive(Clone)]
pub(crate) struct Shade {
    /// The color of the text.
    pub(super) front: TokenId,
    behind: Expr,
    /// Tokens that stand in it. A template can make a different background each time that it is used.
    tokens: Vec<TokenId>,
    /// It is only there in dark themes, or only in light ones.
    is_dark: Option<bool>,
    module: ModuleId,
}

impl Shade {
    /// Whether it can be there under a theme.
    fn is_in(&self, colors: &Colors) -> bool {
        let tests = colors.within.as_ref();
        self.is_dark.is_none_or(|is| is == colors.is_dark)
            && colors.shows(&[self.front])
            && tests.is_none_or(|tests| tests.colors.contains(&self.behind.span))
    }
}

/// Where a background can't be read on, and the worst theme for it.
struct Low {
    /// By its place in the themes that are checked.
    of: usize,
    contrast: f64,
    /// The nearest color with enough contrast there.
    better: Option<u32>,
}

impl<'a> Checker<'a> {
    /// Notes the backgrounds that a view makes itself. They are looked at when the values of all themes are known.
    pub fn note_shades(&mut self, attrs: &[Attr], rules: &[Rule], module: ModuleId) {
        let find = |attrs: &[Attr], prop| attrs.iter().find(|a| a.prop == prop).cloned();
        let color = find(attrs, PropId::Color);
        let background = find(attrs, PropId::Background);
        self.note_shade(color.as_ref(), background.as_ref(), None, module);
        for rule in rules {
            // What is disabled needs no contrast.
            if holds(&rule.cond, &StyleCond::Interaction(Interaction::Disabled)) {
                continue;
            }
            let is_dark = match holds(&rule.cond, &StyleCond::Dark) {
                true => Some(true),
                false => {
                    holds(&rule.cond, &StyleCond::Not(Box::new(StyleCond::Dark))).then_some(false)
                }
            };
            let own = [PropId::Color, PropId::Background].map(|prop| find(&rule.attrs, prop));
            if own.iter().any(Option::is_some) {
                let [own_color, own_background] = own;
                let color = own_color.or(color.clone());
                let background = own_background.or(background.clone());
                self.note_shade(color.as_ref(), background.as_ref(), is_dark, module);
            }
        }
    }

    fn note_shade(
        &mut self,
        color: Option<&Attr>,
        background: Option<&Attr>,
        is_dark: Option<bool>,
        module: ModuleId,
    ) {
        let (Some(color), Some(background)) = (color, background) else {
            return;
        };
        let ExprKind::Token(front) = plain(&color.value.expr).kind else {
            return;
        };
        let behind = plain(&background.value.expr);
        if behind.ty != TypeTable::COLOR || !background.value.locals.is_empty() {
            return;
        }
        // Functions that it calls may not be checked yet.
        let mut used = Used::default();
        used.expr(behind);
        let tokens: Vec<TokenId> = used.tokens.into_iter().map(|(id, _)| id).collect();
        let is_known = |known: &Shade| {
            known.front == front
                && known.behind.span == behind.span
                && known.tokens == tokens
                && known.is_dark == is_dark
        };
        if self.themes.shades.iter().any(is_known) {
            return;
        }
        self.themes.shades.push(Shade {
            front,
            behind: behind.clone(),
            tokens,
            is_dark,
            module,
        });
    }

    /// Reports backgrounds on which their text can't be read. `known` are colors of text that were reported already.
    pub(super) fn check_shades(&mut self, all: &[Colors], known: &BTreeSet<(ThemeId, TokenId)>) {
        let Some(surface) = self.color_called("surface") else {
            return;
        };
        // Of several with the same mistake, the first one says it, in whatever order they were checked.
        let place = |shade: &Shade| (shade.behind.span.file, shade.behind.span.start);
        self.themes.shades.sort_by_key(place);
        let mut reports = Vec::new();
        for shade in &self.themes.shades {
            let Some(from) = self.made_for(shade) else {
                continue;
            };
            let mut low = self.low_shades(shade, &shade.behind, surface, all);
            low.retain(|low| {
                let theme = all[low.of].theme;
                !known.contains(&(theme, shade.front)) && self.answers_for(theme, shade.front, from)
            });
            if !low.is_empty() {
                reports.push(self.report_shade(shade, from, surface, &low, all));
            }
        }
        for report in reports {
            if !self
                .diagnostics
                .iter()
                .any(|d| d.span == report.span && d.code == report.code)
            {
                self.diagnostics.push(report);
            }
        }
    }

    /// Whether a theme gives both colors. With the small prelude, components of the library take from `Base` what it doesn't give.
    pub(super) fn answers_for(&self, theme: ThemeId, front: TokenId, behind: TokenId) -> bool {
        let is_given = |token| self.giver(theme, token).is_some();
        !self.is_strict() || is_given(front) && is_given(behind)
    }

    /// The color that the text is meant for, if the background is made from that.
    pub(super) fn made_for(&self, shade: &Shade) -> Option<TokenId> {
        let name = self.token_name(shade.front);
        let name = name.as_str().strip_prefix("color.")?;
        // Pairs of tokens are the business of the themes.
        let is_token = matches!(shade.behind.kind, ExprKind::Token(_));
        let tokens = self.tokens_of(&shade.behind);
        if let Some(behind) = name.strip_prefix("on_") {
            let behind = self.color_called(behind)?;
            let is_same = matches!(shade.behind.kind, ExprKind::Token(id) if id == behind);
            let mut tokens = tokens.into_iter();
            let is_made = tokens.any(|token| token == behind || self.is_made_from(token, behind));
            return (is_made && !is_same).then_some(behind);
        }
        if name != "text" && !name.starts_with("text_") {
            return None;
        }
        let is_surface = |token: &TokenId| {
            let name = self.token_name(*token);
            let name = name.as_str().strip_prefix("color.");
            name.is_some_and(|name| name == "surface" || name.starts_with("surface_"))
        };
        tokens.into_iter().find(is_surface).filter(|_| !is_token)
    }

    /// Whether the value of a token is made from another one in the theme that declares it.
    fn is_made_from(&self, token: TokenId, from: TokenId) -> bool {
        let declared = self.tokens.infos[token].theme;
        let value = self.program.themes[declared].values.get(token);
        value.is_some_and(|value| self.tokens_of(value).contains(&from))
    }

    /// Whether a background has too little contrast with its text in a theme.
    pub(super) fn is_low(&self, shade: &Shade, surface: TokenId, colors: &Colors) -> bool {
        let all = std::slice::from_ref(colors);
        !self
            .low_shades(shade, &shade.behind, surface, all)
            .is_empty()
    }

    /// The themes in which a background has too little contrast with its text, the worst one first.
    fn low_shades(
        &self,
        shade: &Shade,
        behind: &Expr,
        surface: TokenId,
        all: &[Colors],
    ) -> Vec<Low> {
        let evaluator = Evaluator::new(&self.program, crate::consts::STEPS);
        let mut low = Vec::new();
        for (of, colors) in all.iter().enumerate() {
            if !shade.is_in(colors) {
                continue;
            }
            let (_, value) = evaluator.in_theme(&colors.values, behind);
            let Some(ExprKind::Const(Const::Color(color))) = value.map(|v| v.kind) else {
                continue;
            };
            let (Some(front), Some(surface)) = (
                colors.values.color(shade.front),
                colors.values.color(surface),
            ) else {
                continue;
            };
            let window = if colors.is_dark {
                0x0000_00ff
            } else {
                0xffff_ffff
            };
            let below = covered(window, surface);
            let reached = |color: u32| {
                let behind = covered(below, color);
                contrast(covered(behind, front), behind)
            };
            let contrast = reached(color);
            if contrast < TEXT {
                low.push(Low {
                    of,
                    contrast,
                    better: nearest(color, |color| reached(color) >= TEXT),
                });
            }
        }
        low.sort_by(|a, b| a.contrast.total_cmp(&b.contrast));
        low
    }

    fn report_shade(
        &self,
        shade: &Shade,
        from: TokenId,
        surface: TokenId,
        low: &[Low],
        all: &[Colors],
    ) -> Diagnostic {
        let worst = &low[0];
        let theme = all[worst.of].theme;
        let shown = self.theme_shown(theme);
        let front = self.token_name(shade.front);
        let package = self.modules[shade.module].package;
        let is_own = self.is_own(shade.module);
        let at = shade.behind.span;
        let place = match (is_own, self.giver(theme, from)) {
            (true, _) => at,
            (false, Some(giver)) if self.is_own_theme(giver) => self.place_under(theme, from),
            (false, _) if self.is_own_theme(theme) => self.program.themes[theme].span,
            _ => at,
        };
        let (contrast, least) = (shown_contrast(worst.contrast), TEXT);
        let mut diagnostic = Diagnostic::error(
            "theme.contrast",
            place,
            match is_own {
                true => format!(
                    "`{front}` can't be read well on this color in {shown}: the contrast is {contrast}, and it needs {least}"
                ),
                false => format!(
                    "`{front}` can't be read well in {shown} on a color that the package `{}` makes from `{}`: the contrast is {contrast}, and it needs {least}",
                    self.project.package_name(package),
                    self.token_name(from)
                ),
            },
        );
        if !is_own {
            return diagnostic;
        }
        if let Some((name, span)) = self.other_direction(shade, surface, all) {
            return diagnostic.fix(FixStatus::Likely, format!("use `{name}`"), span, name);
        }
        let mut better: Vec<Option<u32>> = low.iter().map(|low| low.better).collect();
        better.dedup();
        match (better.first(), better.len()) {
            (Some(Some(color)), 1) if low.len() == self.themes_for(shade, all) => {
                let hex = color_hex(*color);
                diagnostic = diagnostic.note(format!(
                    "the nearest color with the same hue and enough contrast is `{hex}`"
                ));
                let at = whole_value(&self.project.sources, at);
                if !self.is_raw(at) {
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{hex}` in every theme"),
                        at,
                        format!("raw {hex}"),
                    );
                }
            }
            (Some(Some(color)), _) => {
                diagnostic = diagnostic.note(format!(
                    "the nearest color with the same hue and enough contrast in {shown} is `{}`; a token can have another value in each theme",
                    color_hex(*color)
                ));
            }
            _ => {
                diagnostic = diagnostic.note("no color with this hue has enough contrast");
            }
        }
        diagnostic
    }

    /// In how many themes a background is there.
    fn themes_for(&self, shade: &Shade, all: &[Colors]) -> usize {
        all.iter().filter(|colors| shade.is_in(colors)).count()
    }

    fn is_raw(&self, at: Span) -> bool {
        let start = Span::new(at.file, at.start.saturating_sub(4), at.start);
        self.text(start) == "raw "
    }

    /// `darker` where `lighter` is wrong, or the other way around, if that is right in every theme.
    fn other_direction(
        &self,
        shade: &Shade,
        surface: TokenId,
        all: &[Colors],
    ) -> Option<(&'static str, Span)> {
        let ExprKind::Call(func, types, args) = &shade.behind.kind else {
            return None;
        };
        let (now, other) = match self.program.funcs[*func].name.as_str().rsplit('.').next()? {
            "lighter" => ("lighter", "darker"),
            "darker" => ("darker", "lighter"),
            _ => return None,
        };
        let is_other = |name: Symbol| name.as_str() == format!("Color.{other}");
        let mut funcs = self.program.funcs.iter_enumerated();
        let new: FuncId = funcs.find(|(_, f)| is_other(f.name))?.0;
        let behind = Expr {
            kind: ExprKind::Call(new, types.clone(), args.clone()),
            ..shade.behind.clone()
        };
        if !self.low_shades(shade, &behind, surface, all).is_empty() {
            return None;
        }
        let at = shade.behind.span;
        let start = at.start + self.text(at).rfind(&format!(".{now}("))? as u32 + 1;
        Some((other, Span::new(at.file, start, start + now.len() as u32)))
    }
}

/// Whether a condition includes a part.
fn holds(cond: &StyleCond, part: &StyleCond) -> bool {
    match (cond, part) {
        (StyleCond::All(parts), _) => parts.iter().any(|cond| holds(cond, part)),
        (StyleCond::Interaction(a), StyleCond::Interaction(b)) => a == b,
        (StyleCond::Dark, StyleCond::Dark) => true,
        (StyleCond::Not(a), StyleCond::Not(b)) => holds(a, b),
        _ => false,
    }
}

/// The color in what only wraps it: `.solid(color)`, and values that could be missing.
fn plain(e: &Expr) -> &Expr {
    match &e.kind {
        ExprKind::Some(inner) => plain(inner),
        ExprKind::Variant(0, parts) if parts.len() == 1 && parts[0].ty == TypeTable::COLOR => {
            plain(&parts[0])
        }
        _ => e,
    }
}
