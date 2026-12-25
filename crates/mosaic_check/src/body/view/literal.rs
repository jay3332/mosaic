//! Values that belong into a theme.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{TokenId, Ty, TyId};
use mosaic_syntax::ast::{self, ArgKind, ExprKind, StmtKind, StrPart};

use super::super::Body;
use crate::text::is_inside;

/// Properties whose values are the business of the theme, and what a token for them is called.
const WITH_TOKENS: &[&str] = &[
    "background",
    "color",
    "border",
    "border_top",
    "border_end",
    "border_bottom",
    "border_start",
    "focus_ring",
    "scrim",
    "caret_color",
    "selection_color",
    "placeholder_color",
    "pad",
    "pad_x",
    "pad_y",
    "pad_top",
    "pad_end",
    "pad_bottom",
    "pad_start",
    "gap",
    "line_gap",
    "radius",
    "font",
    "shadow",
    "animate",
];

/// What was found in an expression.
#[derive(Default)]
struct Found {
    /// A name that isn't one of the standard library.
    has_names: bool,
    /// A color, a distance, a time, or something made of them.
    is_literal: bool,
}

impl<'a> Body<'_, 'a> {
    /// Warns about a value that is written out where there should be a token.
    pub(super) fn written_out(&mut self, name: Symbol, value: &'a ast::Expr) {
        if !WITH_TOKENS.contains(&name.as_str()) {
            return;
        }
        // Something of another type was reported, with what belongs there.
        let mut last = self.c.diagnostics.iter().rev().take(4);
        if last.any(|d| d.is_error() && is_inside(d.span, value.span)) {
            return;
        }
        let is_border = name.as_str().starts_with("border");
        if !self.is_literal(value, is_border) {
            return;
        }
        let (kind, group) = match name.as_str() {
            "pad" | "pad_x" | "pad_y" | "pad_top" | "pad_end" | "pad_bottom" | "pad_start"
            | "gap" | "line_gap" => ("distance", "space"),
            "radius" => ("radius", "radius"),
            "font" => ("font", "font"),
            "shadow" => ("shadow", "shadow"),
            "animate" => ("motion", "motion"),
            _ => ("color", "color"),
        };
        let mut diagnostic = Diagnostic::warning(
            "style.literal",
            value.span,
            format!("this {kind} is written out, so no theme can change it"),
        );
        if let Some(tokens) = self.c.tokens.groups.get(&Symbol::new(group)) {
            let mut tokens: Vec<_> = tokens.iter().collect();
            tokens.sort_by_key(|(_, id)| **id);
            let shown: Vec<String> = tokens
                .iter()
                .take(5)
                .map(|(name, _)| format!("`{group}.{name}`"))
                .collect();
            let more = if tokens.len() > shown.len() {
                ", …"
            } else {
                ""
            };
            if !shown.is_empty() {
                diagnostic = diagnostic.note(format!("there are {}{more}", shown.join(", ")));
            }
        }
        diagnostic = self.with_token(diagnostic, value, group);
        self.report(diagnostic.fix(
            FixStatus::Likely,
            "say that it is meant to be the same in every theme",
            value.span.at_start(),
            "raw ",
        ));
    }

    /// Proposes the token of a group that is the same in the standard theme, or nearly, for each distance or color.
    fn with_token(&self, diagnostic: Diagnostic, value: &ast::Expr, group: &str) -> Diagnostic {
        let mut ends = Vec::new();
        each_end(value, &mut ends);
        let mut edits = Vec::new();
        let mut shown = Vec::new();
        for end in ends {
            if matches!(&end.kind, ExprKind::Number(n) if is_zero(n)) {
                continue;
            }
            if let Some((name, note)) = self.token_for(end, group) {
                let token = format!("{group}.{name}");
                shown.push(format!("`{token}`{note}"));
                edits.push(Edit {
                    span: end.span,
                    text: token,
                });
            } else if matches!(end.kind, ExprKind::Number(_) | ExprKind::Color(_)) {
                return diagnostic;
            }
        }
        if edits.is_empty() {
            return diagnostic;
        }
        shown.dedup();
        diagnostic.fix_edits(
            FixStatus::Likely,
            format!("use {}", shown.join(" and ")),
            edits,
        )
    }

    /// The token with a size or color, or the one with the nearest size, with what the difference is.
    fn token_for(&self, value: &ast::Expr, group: &str) -> Option<(Symbol, String)> {
        let tokens = self.c.tokens.groups.get(&Symbol::new(group))?;
        let mut tokens: Vec<_> = tokens.iter().collect();
        tokens.sort_by_key(|(_, id)| **id);
        let value_of = |id: TokenId| self.c.tokens.infos[id].ast.map(|ast| &ast.value);
        if let ExprKind::Color(color) = value.kind {
            let mut same = tokens.iter();
            let same = same.find(|(_, id)| {
                value_of(**id).is_some_and(|v| matches!(v.kind, ExprKind::Color(c) if c == color))
            });
            return same.map(|(name, _)| (**name, String::new()));
        }
        let size = size_of(value)?;
        let sizes = tokens
            .iter()
            .filter_map(|(name, id)| Some((**name, size_of(value_of(**id)?)?)));
        let far = |other: f64| (other - size).abs();
        let (name, nearest) = sizes.min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
        if nearest == size {
            return Some((name, String::new()));
        }
        // Something much larger or smaller is meant to be another one.
        (far(nearest) <= size / 3.0).then(|| (name, format!(" ({nearest}px)")))
    }

    /// Whether a value is written out. Of a choice, this is asked of each branch.
    fn is_literal(&mut self, e: &'a ast::Expr, is_border: bool) -> bool {
        match &e.kind {
            ExprKind::Paren(inner) => self.is_literal(inner, is_border),
            ExprKind::Raw(_) => false,
            ExprKind::If(i) => {
                let or_else = i.or_else.as_ref();
                self.is_literal_block(&i.then, is_border)
                    || or_else.is_some_and(|b| self.is_literal_block(b, is_border))
            }
            ExprKind::Match(m) => m
                .arms
                .iter()
                .any(|arm| self.is_literal_block(&arm.body, is_border)),
            ExprKind::Block(block) => self.is_literal_block(block, is_border),
            ExprKind::Call(call) if is_border && self.makes(e.span, &["Border"]) => {
                let args = call.args.iter().flatten();
                let mut values = args.filter_map(|arg| match &arg.kind {
                    ArgKind::Value { name, value, .. } => Some((name, value)),
                    _ => None,
                });
                let color = values.find(|(name, _)| name.is_none_or(|n| n.name == "color"));
                color.is_some_and(|(_, color)| self.is_literal(color, false))
            }
            _ => {
                let mut found = Found::default();
                self.look(e, &mut found);
                found.is_literal && !found.has_names
            }
        }
    }

    fn is_literal_block(&mut self, block: &'a ast::Block, is_border: bool) -> bool {
        match block.stmts.last().map(|s| &s.kind) {
            Some(StmtKind::Expr(e)) => self.is_literal(e, is_border),
            _ => false,
        }
    }

    /// Whether an expression was found to be one of these types of the standard library.
    fn makes(&self, span: Span, names: &[&str]) -> bool {
        let types = self.c.index.types.iter().rev();
        let found = types.take_while(|(s, _)| s.file == span.file);
        let mut found = found.filter(|(s, _)| *s == span);
        found
            .next()
            .is_some_and(|(_, ty)| self.is_one_of(*ty, names))
    }

    fn is_one_of(&self, ty: TyId, names: &[&str]) -> bool {
        match self.c.kind(ty) {
            Ty::Color => names.contains(&"Color"),
            Ty::Struct(id, _) => names.contains(&self.c.program.structs[*id].name.as_str()),
            Ty::Enum(id, _) => names.contains(&self.c.program.enums[*id].name.as_str()),
            _ => false,
        }
    }

    fn look(&mut self, e: &'a ast::Expr, found: &mut Found) {
        match &e.kind {
            ExprKind::Color(_) => found.is_literal = true,
            ExprKind::Number(n) => {
                use ast::Unit as U;
                found.is_literal |= match n.unit {
                    Some(U::Px) => !is_zero(n),
                    Some(U::Ms | U::S | U::Min | U::H) => true,
                    _ => false,
                };
            }
            ExprKind::Name(name) => found.has_names |= !self.is_of_std(*name),
            ExprKind::SelfValue | ExprKind::Lambda(_) => found.has_names = true,
            ExprKind::Str(parts) => {
                for part in parts {
                    if let StrPart::Expr(e) = part {
                        self.look(e, found);
                    }
                }
            }
            ExprKind::List(items) | ExprKind::Tuple(items) => {
                items.iter().for_each(|e| self.look(e, found));
            }
            ExprKind::Paren(a) | ExprKind::Unary(_, a) | ExprKind::Member { object: a, .. } => {
                self.look(a, found);
            }
            ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) => {
                self.look(a, found);
                self.look(b, found);
            }
            ExprKind::Call(call) => {
                found.is_literal |= self.makes(e.span, &["Color", "Font", "Shadow", "Motion"]);
                self.look(&call.callee, found);
                for arg in call.args.iter().flatten() {
                    if let ArgKind::Value { value, .. } = &arg.kind {
                        self.look(value, found);
                    }
                }
            }
            ExprKind::Bool(_)
            | ExprKind::None
            | ExprKind::Char(_)
            | ExprKind::Implied(_)
            | ExprKind::Raw(_) => {}
            // Whatever else it is, it isn't only written out.
            _ => found.has_names = true,
        }
    }
}

/// The values that a choice can give.
fn each_end<'e>(value: &'e ast::Expr, out: &mut Vec<&'e ast::Expr>) {
    let mut block = |block: &'e ast::Block| {
        if let Some(StmtKind::Expr(e)) = block.stmts.last().map(|s| &s.kind) {
            each_end(e, out);
        }
    };
    match &value.kind {
        ExprKind::Paren(inner) => each_end(inner, out),
        ExprKind::If(i) => {
            block(&i.then);
            i.or_else.iter().for_each(block);
        }
        ExprKind::Match(m) => m.arms.iter().for_each(|arm| block(&arm.body)),
        ExprKind::Block(b) => block(b),
        _ => out.push(value),
    }
}

/// How many pixels a distance has. That of a token can also depend on the look, whose factors are 1 in the standard theme.
fn size_of(value: &ast::Expr) -> Option<f64> {
    match &value.kind {
        ExprKind::Number(ast::Number {
            value,
            unit: Some(ast::Unit::Px),
        }) => Some(match value {
            ast::NumberValue::Int(n) => *n as f64,
            ast::NumberValue::Float(n) => *n,
        }),
        ExprKind::Paren(a) | ExprKind::Binary(ast::BinaryOp::Mul, a, _) => size_of(a),
        ExprKind::Call(call) => match call.args.as_deref() {
            Some(
                [
                    ast::Arg {
                        kind: ArgKind::Value { value, .. },
                        ..
                    },
                ],
            ) => size_of(value),
            _ => None,
        },
        _ => None,
    }
}

fn is_zero(n: &ast::Number) -> bool {
    match n.value {
        ast::NumberValue::Int(x) => x == 0,
        ast::NumberValue::Float(x) => x == 0.0,
    }
}
