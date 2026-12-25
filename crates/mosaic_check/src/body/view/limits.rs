//! `min_width`, `max_width` and the same for heights.
//!
//! A limit that is a length is one number, as most of them are. Every other one is written down twice: the number is NaN then, which means
//! none, and a second property has the whole value. That one only counts where the number is none, so a rule that sets a length needs to say
//! nothing about it, and so does one that sets a percentage over a length.

use mosaic_abi::PropId;
use mosaic_base::{Diagnostic, IndexVec, Symbol};
use mosaic_ir::{
    Arm, Attr, Code, Const, Expr, ExprKind, Local, LocalId, Pattern, PatternVar, Program, TypeTable,
};

use super::super::Body;

/// The cases of `Extent`.
const WEIGHT: u32 = 2;
const LENGTH: u32 = 3;

/// The two properties of a limit.
pub(super) fn props(name: &str) -> Option<[PropId; 2]> {
    Some(match name {
        "min_width" => [PropId::MinWidth, PropId::MinWidthSize],
        "max_width" => [PropId::MaxWidth, PropId::MaxWidthSize],
        "min_height" => [PropId::MinHeight, PropId::MinHeightSize],
        "max_height" => [PropId::MaxHeight, PropId::MaxHeightSize],
        _ => return None,
    })
}

impl Body<'_, '_> {
    /// Splits a limit.
    pub(super) fn limit(&mut self, name: Symbol, props: [PropId; 2], value: Code) -> Vec<Attr> {
        let [number, size] = props;
        if let Some(at) = share(&self.c.program, &value.expr) {
            let main = if name.as_str().ends_with("width") {
                "width"
            } else {
                "height"
            };
            let message = format!("`{name}` can't be a share of the space that is left");
            self.report(Diagnostic::error("style.limit", at.span, message).note(format!(
                "a limit is a length, a percentage or `.hug`. To take the space that is left, write `{main}: .fill`"
            )));
            return Vec::new();
        }
        if let Some(expr) = length(&value.expr) {
            let value = Code { expr, ..value };
            return vec![Attr {
                prop: number,
                value,
            }];
        }
        let whole = &value.expr;
        let span = whole.span;
        let mut locals: IndexVec<LocalId, Local> = value.locals.clone();
        let none = Expr::new(ExprKind::Const(Const::Float(f64::NAN)), TypeTable::PX, span);
        let expr = match &whole.kind {
            ExprKind::Variant(..) => none,
            _ => {
                let px = locals.push(Local {
                    name: Symbol::EMPTY,
                    ty: TypeTable::PX,
                    mutable: false,
                    span,
                });
                let bound = vec![Pattern::Bind(PatternVar::Local(px))];
                let arms = vec![
                    Arm {
                        pattern: Pattern::Variant(LENGTH, bound),
                        guard: None,
                        body: Expr::new(ExprKind::Local(px), TypeTable::PX, span),
                    },
                    Arm {
                        pattern: Pattern::Any,
                        guard: None,
                        body: none,
                    },
                ];
                let kind = ExprKind::Match(Box::new(whole.clone()), arms);
                Expr::new(kind, TypeTable::PX, span)
            }
        };
        let of_number = Code {
            locals,
            expr,
            deps: Default::default(),
            needs_size: false,
        };
        vec![
            Attr {
                prop: number,
                value: of_number,
            },
            Attr { prop: size, value },
        ]
    }
}

/// The part of a value that is a share of the free space, as far as it is written there.
fn share<'e>(program: &Program, e: &'e Expr) -> Option<&'e Expr> {
    let share = |e| share(program, e);
    match &e.kind {
        ExprKind::Variant(WEIGHT, _) => Some(e),
        // `Extent.fill`, whose value may not have been looked at yet.
        ExprKind::Global(id) if program.globals[*id].name == "Extent.fill" => Some(e),
        ExprKind::Block(_, Some(last)) => share(last),
        ExprKind::If(_, then, Some(or_else)) => share(then).or_else(|| share(or_else)),
        ExprKind::Match(_, arms) => arms.iter().find_map(|arm| share(&arm.body)),
        _ => None,
    }
}

/// The number of a value that is a length whichever way it goes.
fn length(e: &Expr) -> Option<Expr> {
    let inner = |e: &Expr| length(e).map(Box::new);
    let kind = match &e.kind {
        ExprKind::Variant(LENGTH, parts) => return parts.first().cloned(),
        ExprKind::Block(stmts, Some(last)) => ExprKind::Block(stmts.clone(), Some(inner(last)?)),
        ExprKind::If(cond, then, Some(or_else)) => {
            ExprKind::If(cond.clone(), inner(then)?, Some(inner(or_else)?))
        }
        ExprKind::Match(of, arms) => {
            let arms = arms.iter().map(|arm| {
                Some(Arm {
                    body: length(&arm.body)?,
                    ..arm.clone()
                })
            });
            ExprKind::Match(of.clone(), arms.collect::<Option<_>>()?)
        }
        _ => return None,
    };
    Some(Expr::new(kind, TypeTable::PX, e.span))
}
