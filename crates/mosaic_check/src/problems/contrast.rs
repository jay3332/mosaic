//! Texts that can't be read on what is behind them, where one of the two colors is written out. What the tokens of a theme are
//! next to each other is looked at in the theme (`crate::themes::contrast`).

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, FixStatus};
use mosaic_ir::const_intrinsics::{color_hex, contrast, covered};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{Attr, Const, Expr, ExprKind, Node, View};

use super::around::Step;
use super::{Look, has_any};
use crate::text::whole_value;
use crate::themes::contrast::{TEXT, nearest, shown_contrast};

/// The contrast that large text needs.
const LARGE: f64 = 3.0;

/// The numbers of the fields of a `Font`.
const SIZE: usize = 1;
const WEIGHT: usize = 3;

/// What changes how a view looks, or where it is.
const CHANGES: [PropId; 11] = [
    PropId::Opacity,
    PropId::Blend,
    PropId::Blur,
    PropId::OffsetX,
    PropId::OffsetY,
    PropId::OffsetXPart,
    PropId::OffsetYPart,
    PropId::Scale,
    PropId::Rotate,
    PropId::Theme,
    PropId::Hidden,
];

/// Whether a color is written out, so that no theme decides it.
fn is_written(color: &Expr) -> bool {
    let mut is_written = true;
    each_expr(color, &mut |e| {
        is_written &= !matches!(e.kind, ExprKind::Token(_) | ExprKind::Call(..));
    });
    is_written
}

/// The color of a value, which can be all of a background.
fn color(value: &Expr) -> Option<u32> {
    match &value.kind {
        ExprKind::Const(Const::Color(color)) => Some(*color),
        ExprKind::Some(inner) => color(inner),
        ExprKind::Variant(_, parts) => match &parts[..] {
            [one] => color(one),
            _ => None,
        },
        _ => None,
    }
}

impl Look<'_> {
    pub(super) fn faint_text(&mut self, node: &Node, around: &[Step<'_>]) {
        if node.kind != NodeKind::Text {
            return;
        }
        let Some(front) = self.inherited(node, around, PropId::Color) else {
            return;
        };
        let Some(behind) = self.behind(node, around) else {
            return;
        };
        let (front, behind) = (&front.value.expr, &behind.value.expr);
        if !is_written(front) && !is_written(behind) {
            return;
        }
        let colors =
            |value: &Expr| -> Option<Vec<u32>> { self.in_each(value)?.iter().map(color).collect() };
        let (Some(fronts), Some(behinds)) = (colors(front), colors(behind)) else {
            return;
        };
        let least = self.least_contrast(node, around);
        let all: Vec<(u32, u32)> = fronts.into_iter().zip(behinds).collect();
        let reached = |(front, behind): (u32, u32)| contrast(covered(behind, front), behind);
        let is_faint = |&(front, behind): &(u32, u32)| {
            behind & 0xff == 0xff && reached((front, behind)) < least
        };
        if all.is_empty() || !all.iter().all(is_faint) {
            return;
        }
        let best = all.iter().map(|both| reached(*both)).fold(0.0, f64::max);
        let is_one = all.iter().all(|both| *both == all[0]);
        let mut found = Diagnostic::warning(
            "access.contrast",
            front.span,
            format!(
                "this text can't be read well: its contrast is {}{}, and it needs {least}",
                shown_contrast(best),
                if is_one { "" } else { " at most" }
            ),
        );
        if behind.span != front.span {
            found = found.label(behind.span, "this is behind it");
        }
        let (now, below) = all[0];
        let better = nearest(now, |color| reached((color, below)) >= TEXT);
        if let Some(better) = better.filter(|_| is_one) {
            let hex = color_hex(better);
            let at = whole_value(self.sources, front.span);
            let before = &self.sources.file(at.file).text[..at.start as usize];
            let new = match before.trim_end().ends_with("raw") {
                true => hex.clone(),
                false => format!("raw {hex}"),
            };
            let title = format!("use `{hex}`, the nearest color that can be read");
            found = found.fix(FixStatus::Likely, title, at, new);
        }
        self.found.push(found);
    }

    /// What a text is painted on, if that is the background of a view around it with nothing between them.
    fn behind<'n>(&self, node: &'n Node, around: &[Step<'n>]) -> Option<&'n Attr> {
        let mut at = node;
        let mut outer = around.iter().rev();
        loop {
            let props = [PropId::Background];
            if has_any(&at.attrs, &at.rules, &CHANGES)
                || has_any(&[], &at.rules, &props)
                || self.facts.is_given(self.of, at, &CHANGES)
                || self.facts.is_given(self.of, at, &props)
                || at.kind == NodeKind::Layer
            {
                return None;
            }
            if let Some(found) = at.attrs.iter().find(|a| a.prop == PropId::Background) {
                return Some(found);
            }
            let Some(Step::Node(next)) = outer.next() else {
                return None;
            };
            // Something else in it can be behind the text.
            if !matches!(next.children[..], [View::Node(_)]) {
                return None;
            }
            at = next;
        }
    }

    /// 3 for text that is large, or that may be.
    fn least_contrast(&self, node: &Node, around: &[Step<'_>]) -> f64 {
        let is_small = |font: &Expr| {
            let ExprKind::Struct(fields) = &font.kind else {
                return false;
            };
            let number = |i: usize| match fields.get(i)?.kind {
                ExprKind::Const(Const::Float(value)) => Some(value),
                ExprKind::Const(Const::Int(value)) => Some(value as f64),
                _ => None,
            };
            match (number(SIZE), number(WEIGHT)) {
                (Some(size), Some(weight)) => size < 18.66 || (size < 24.0 && weight < 700.0),
                _ => false,
            }
        };
        match self.fonts(node, around) {
            Some(fonts) if fonts.iter().all(is_small) => TEXT,
            _ => LARGE,
        }
    }

    /// The font of a text in each theme, if nothing else decides it.
    fn fonts(&self, node: &Node, around: &[Step<'_>]) -> Option<Vec<Expr>> {
        const FONT: PropId = PropId::Font;
        let mut at = Some(node);
        for step in around.iter().rev().map(Some).chain([None]) {
            if let Some(node) = at {
                let is_open = has_any(&[], &node.rules, &[FONT])
                    || has_any(&node.attrs, &node.rules, &[PropId::Theme])
                    || self.facts.is_given(self.of, node, &[FONT, PropId::Theme]);
                if is_open {
                    return None;
                }
                if let Some(font) = node.attrs.iter().find(|attr| attr.prop == FONT) {
                    return self.in_each(&font.value.expr);
                }
            }
            at = match step {
                Some(Step::Node(node)) => Some(node),
                Some(Step::Given(usage)) => {
                    let props = [FONT, PropId::Theme];
                    if has_any(&usage.outer, &usage.outer_rules, &props)
                        || self.facts.sets_font(usage.comp)
                    {
                        return None;
                    }
                    None
                }
                Some(Step::Unknown) => return None,
                None => None,
            };
        }
        if self.facts.is_in_font(self.of) {
            return None;
        }
        // Around everything stands `font.body`.
        let mut tokens = self.program.tokens.iter_enumerated();
        let (body, token) = tokens.find(|(_, token)| token.name.as_str() == "font.body")?;
        self.in_each(&Expr {
            kind: ExprKind::Token(body),
            ty: token.ty,
            span: node.span,
        })
    }
}
