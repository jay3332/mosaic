//! Values that belong into a theme.

use mosaic_base::{Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{Expr, Ty, TyId};
use mosaic_syntax::ast::{self, ArgKind, ExprKind, StmtKind, StrPart};

use super::super::Body;
use super::super::raw::has_raw;
use crate::text::is_inside;
use crate::themes::literals::Literal;

/// Properties whose values are the business of the theme, and what a token for them is called.
const WITH_TOKENS: &[&str] = &[
    "background",
    "color",
    "border",
    "border_x",
    "border_y",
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
    /// Notes a value that is written out where there should be a token. `code` is what became of it.
    pub(super) fn written_out(&mut self, name: Symbol, value: &'a ast::Expr, code: &Expr) {
        if !WITH_TOKENS.contains(&name.as_str()) || self.quiet {
            return;
        }
        // Something of another type was reported, with what belongs there.
        let mut last = self.c.diagnostics.iter().rev().take(4);
        if last.any(|d| d.is_error() && is_inside(d.span, value.span)) {
            return;
        }
        let is_border = name.as_str().starts_with("border");
        let Some(literal) = self.literal_part(value, is_border) else {
            return;
        };
        let at = literal.span;
        let mut lowered = None;
        each_expr(code, &mut |e| {
            if lowered.is_none() && e.span == at {
                lowered = Some(e.clone());
            }
        });
        if name.as_str() == "animate"
            && let Some(motions) = &lowered
            && let Some(plain) = self.c.plain_motions()
        {
            lowered = plain.of(motions).or(lowered);
        }
        self.c.themes.literals.push(Literal {
            name,
            at,
            // Beside a branch with `raw`, only this one still needs it.
            whole: if has_raw(value) { at } else { value.span },
            value: lowered,
            module: self.env.module,
        });
    }

    /// The part of a value that is written out. Of a choice, that is one of the branches.
    fn literal_part(&mut self, e: &'a ast::Expr, is_border: bool) -> Option<&'a ast::Expr> {
        match &e.kind {
            ExprKind::Paren(inner) => self.literal_part(inner, is_border),
            ExprKind::Raw(_) => None,
            ExprKind::If(i) => self.literal_in(&i.then, is_border).or_else(|| {
                let or_else = i.or_else.as_ref()?;
                self.literal_in(or_else, is_border)
            }),
            ExprKind::Match(m) => {
                let mut arms = m.arms.iter();
                arms.find_map(|arm| self.literal_in(&arm.body, is_border))
            }
            ExprKind::Block(block) => self.literal_in(block, is_border),
            ExprKind::Call(call) if is_border && self.makes(e.span, &["Border"]) => {
                let args = call.args.iter().flatten();
                let mut values = args.filter_map(|arg| match &arg.kind {
                    ArgKind::Value { name, value, .. } => Some((name, value)),
                    _ => None,
                });
                let color = values.find(|(name, _)| name.is_none_or(|n| n.name == "color"));
                self.literal_part(color?.1, false)
            }
            _ => {
                let mut found = Found::default();
                self.look(e, &mut found);
                (found.is_literal && !found.has_names).then_some(e)
            }
        }
    }

    fn literal_in(&mut self, block: &'a ast::Block, is_border: bool) -> Option<&'a ast::Expr> {
        match block.stmts.last().map(|s| &s.kind) {
            Some(StmtKind::Expr(e)) => self.literal_part(e, is_border),
            _ => None,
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
            ExprKind::Paren(a)
            | ExprKind::Raw(a)
            | ExprKind::Unary(_, a)
            | ExprKind::Member { object: a, .. } => {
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
            ExprKind::Bool(_) | ExprKind::None | ExprKind::Char(_) | ExprKind::Implied(_) => {}
            // Whatever else it is, it isn't only written out.
            _ => found.has_names = true,
        }
    }
}

fn is_zero(n: &ast::Number) -> bool {
    match n.value {
        ast::NumberValue::Int(x) => x == 0,
        ast::NumberValue::Float(x) => x == 0.0,
    }
}
