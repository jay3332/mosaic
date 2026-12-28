//! Values that are written out where the theme has something, and which token comes closest.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::const_intrinsics::{chroma, color_hex, hue, lightness};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::{Const, Conversion, Expr, ExprKind, Program, ThemeId, Ty, TyId, TypeTable};

use crate::checker::Checker;
use crate::consts::STEPS;
use crate::decl::ModuleId;

/// A value that no theme can change.
pub(crate) struct Literal {
    /// The property.
    pub name: Symbol,
    pub at: Span,
    /// What `raw` is for: the whole argument, or this one if another branch has `raw` already.
    pub whole: Span,
    /// What is written, if something came of it.
    pub value: Option<Expr>,
    /// Where it stands.
    pub module: ModuleId,
}

/// A value of which it can be said how near it is to others.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Known {
    Length(f64),
    /// Lightness, and what makes it colorful as a point.
    Color(u32, [f64; 3]),
    /// Size and weight.
    Font(f64, f64),
    /// Which kind of motion, with its duration or stiffness.
    Motion(u32, f64),
}

/// How far something may be away to be proposed.
const FAR_LENGTH: f64 = 0.5;
const FAR_COLOR: f64 = 0.1;
const FAR_ALPHA: u32 = 64;
const FAR_FONT: f64 = 0.35;
const FAR_MOTION: f64 = 1.0;

impl Known {
    /// How far it is from a token, or `None` if it is too far.
    fn distance(self, token: Self) -> Option<f64> {
        let near = |distance: f64, far: f64| (distance <= far).then_some(distance);
        let part = |a: f64, b: f64| (a - b).abs() / a.abs().max(1.0);
        let alpha = |color: u32| color & 255;
        match (self, token) {
            (Self::Length(a), Self::Length(b)) => near(part(a, b), FAR_LENGTH),
            // `#000000` isn't close to `.clear`, although that is black, too.
            (Self::Color(a, _), Self::Color(b, _)) if alpha(a).abs_diff(alpha(b)) > FAR_ALPHA => {
                None
            }
            (Self::Color(_, a), Self::Color(_, b)) => {
                // Another hue looks more wrong than a lighter or darker one.
                let [light, x, y] = [(a[0] - b[0]) / 2.0, a[1] - b[1], a[2] - b[2]];
                near(light.hypot(x).hypot(y), FAR_COLOR)
            }
            (Self::Font(a, x), Self::Font(b, y)) => {
                near(part(a, b) + (x - y).abs() / 2000.0, FAR_FONT)
            }
            (Self::Motion(a, x), Self::Motion(b, y)) if a == b => near(part(x, y), FAR_MOTION),
            _ => None,
        }
    }

    /// The value in words, where it helps to see how near it is.
    fn shown(self) -> Option<String> {
        match self {
            Self::Length(length) => Some(format!("{length}px")),
            Self::Color(color, _) => Some(color_hex(color)),
            Self::Font(..) | Self::Motion(..) => None,
        }
    }
}

/// The group of tokens for a property, and what its values are called.
fn group_of(name: &str) -> (&'static str, &'static str) {
    match name {
        "pad" | "pad_x" | "pad_y" | "pad_top" | "pad_end" | "pad_bottom" | "pad_start" | "gap"
        | "line_gap" => ("distance", "space"),
        "radius" => ("radius", "radius"),
        "font" => ("font", "font"),
        "shadow" => ("shadow", "shadow"),
        "animate" => ("motion", "motion"),
        _ => ("color", "color"),
    }
}

/// Whether a color is meant for a property.
fn is_meant_for(property: &str, token: &str) -> bool {
    let is_text = token == "text" || token.starts_with("text_") || token.starts_with("on_");
    let is_line = token == "line" || token.starts_with("line_");
    let is_laid_over = matches!(token, "hover" | "press" | "scrim" | "selection" | "focus");
    match property {
        "color" => is_text || matches!(token, "accent" | "danger" | "success" | "warning"),
        "background" => !(is_text || is_line || is_laid_over),
        name if name.starts_with("border") => {
            !(is_text || is_laid_over || token.starts_with("surface"))
        }
        "focus_ring" => token == "focus",
        "scrim" => token == "scrim",
        "selection_color" => token == "selection",
        "placeholder_color" | "caret_color" => is_text,
        _ => true,
    }
}

impl Checker<'_> {
    /// Warns about values that are written out.
    pub fn check_literals(&mut self) {
        let literals = std::mem::take(&mut self.themes.literals);
        if literals.is_empty() {
            return;
        }
        let mut reports = Vec::new();
        {
            // Without all themes, their values aren't known.
            let is_known = |id: &ThemeId| !self.program.themes[*id].values.is_empty();
            // Without an app, `Base` has a value for each token that could be meant.
            let theme = match self.themes.app {
                Some(app) => Some(app.light).filter(is_known),
                None => (self.std_theme("Base").filter(is_known))
                    .or_else(|| self.usual_theme().filter(is_known)),
            };
            let mut evaluator = Evaluator::new(&self.program, STEPS);
            let values = theme.map(|theme| {
                let of = &self.program.themes[theme].values;
                evaluator.tokens(|id| of.get(id))
            });
            for literal in &literals {
                let (kind, group) = group_of(literal.name.as_str());
                let mut tokens = self.tokens_for(literal.module, group);
                let mut others = Vec::new();
                if group == "color" {
                    let is_meant =
                        |(name, _): &(&'static str, _)| is_meant_for(literal.name.as_str(), name);
                    (tokens, others) = tokens.into_iter().partition(is_meant);
                }
                // What every program has says nothing about its look.
                if tokens.iter().all(|(_, id)| self.is_plain_token(*id)) {
                    continue;
                }
                let value = values.as_ref().and_then(|values| {
                    let (_, value) = evaluator.in_theme(values, literal.value.as_ref()?);
                    known(&self.program, &value?)
                });
                let mut nearest: Option<(f64, &str, Known)> = None;
                if let (Some(value), Some(values)) = (value, &values) {
                    // A token for something else is only meant if it has the very same value.
                    let all = tokens.iter().map(|token| (token, true));
                    let all = all.chain(others.iter().map(|token| (token, false)));
                    for ((name, id), is_meant) in all {
                        let token = evaluator.written(values, *id, Span::default());
                        let token = token.and_then(|token| known(&self.program, &token));
                        let Some(token) = token else {
                            continue;
                        };
                        if let Some(distance) = value.distance(token)
                            && (is_meant || distance == 0.0)
                            && nearest.is_none_or(|(least, ..)| distance < least)
                        {
                            nearest = Some((distance, name, token));
                        }
                    }
                }
                let mut diagnostic = Diagnostic::warning(
                    "style.literal",
                    literal.at,
                    format!("this {kind} is written out, so no theme can change it"),
                );
                if let Some((_, name, token)) = nearest {
                    let name = format!("{group}.{name}");
                    diagnostic = diagnostic.note(match token.shown() {
                        Some(shown) => format!("the nearest token is `{name}`, which is `{shown}`"),
                        None => format!("the nearest token is `{name}`"),
                    });
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{name}`"),
                        literal.at,
                        name,
                    );
                } else if !tokens.is_empty() {
                    let count = tokens.len();
                    tokens.truncate(5);
                    let mut shown: Vec<String> = tokens
                        .iter()
                        .map(|(name, _)| format!("`{group}.{name}`"))
                        .collect();
                    if count > shown.len() {
                        shown.push("others".to_string());
                    }
                    let last = shown.pop().unwrap_or_default();
                    diagnostic = diagnostic.note(match shown.is_empty() {
                        true => format!("there is {last}"),
                        false => format!("there are {} and {last}", shown.join(", ")),
                    });
                }
                reports.push(diagnostic.fix(
                    FixStatus::Likely,
                    "say that it is meant to be the same in every theme",
                    literal.whole.at_start(),
                    "raw ",
                ));
            }
        }
        self.diagnostics.extend(reports);
    }

    /// The tokens of a group that a module knows, in the order in which they are declared.
    fn tokens_for(&self, module: ModuleId, group: &str) -> Vec<(&'static str, mosaic_ir::TokenId)> {
        let group = Symbol::new(group);
        if !self.knows_group(module, group) {
            return Vec::new();
        }
        let tokens = self.tokens_of_look(module, group).into_iter();
        tokens.map(|(name, id)| (name.as_str(), id)).collect()
    }
}

/// What a value is, if it can be compared.
fn known(program: &Program, e: &Expr) -> Option<Known> {
    let number = |e: &Expr| match &e.kind {
        ExprKind::Const(Const::Float(x)) => Some(*x),
        ExprKind::Const(Const::Int(x)) => Some(*x as f64),
        _ => None,
    };
    let is_struct = |ty: TyId, name: &str| matches!(program.types.get(ty), Ty::Struct(id, _) if program.structs[*id].name == name);
    let is_enum = |ty: TyId, name: &str| matches!(program.types.get(ty), Ty::Enum(id, _) if program.enums[*id].name == name);
    match &e.kind {
        ExprKind::Const(Const::Float(length)) if e.ty == TypeTable::PX => {
            Some(Known::Length(*length))
        }
        ExprKind::Const(Const::Color(color)) => {
            let (l, c, h) = (lightness(*color), chroma(*color), hue(*color).to_radians());
            Some(Known::Color(*color, [l, c * h.cos(), c * h.sin()]))
        }
        ExprKind::Some(inner) => known(program, inner),
        // The parts of `Motions` are optional.
        ExprKind::Convert(Conversion::Wrap, inner) if is_enum(inner.ty, "Motion") => {
            known(program, inner)
        }
        ExprKind::Variant(0, parts) if is_enum(e.ty, "Paint") => known(program, parts.first()?),
        ExprKind::Variant(kind, parts) if is_enum(e.ty, "Motion") => {
            Some(Known::Motion(*kind, number(parts.first()?)?))
        }
        ExprKind::Struct(parts) if is_struct(e.ty, "Insets") || is_struct(e.ty, "Corners") => {
            let first = number(parts.first()?)?;
            let is_same = parts.iter().all(|part| number(part) == Some(first));
            is_same.then_some(Known::Length(first))
        }
        ExprKind::Struct(parts) if is_struct(e.ty, "Font") => {
            Some(Known::Font(number(parts.get(1)?)?, number(parts.get(3)?)?))
        }
        _ => None,
    }
}
