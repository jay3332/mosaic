//! `Motions`: a motion for each part of a view.

use mosaic_abi::{Part, PropId};
use mosaic_base::{Diagnostic, FixStatus, Symbol};
use mosaic_ir::{Arm, Conversion, Expr, ExprKind, FuncId, GlobalId, Ty, TyId};
use mosaic_syntax::ast::{ArgKind, Ident};

use super::Body;
use super::infer::Given;
use crate::checker::Checker;
use crate::decl::{Head, MemberKind, Sig};
use crate::text::list_of_names;

/// What the library makes `Motions` with that are the same for every part.
pub(in crate::body) struct Plain {
    /// `Motion`
    ty: TyId,
    /// `Motions.instant`
    instant: Option<GlobalId>,
    /// `Motions.curve` and the like, and the number of the case of `Motion` that has the same parts.
    cases: Vec<(FuncId, u32)>,
}

impl Checker<'_> {
    pub(super) fn plain_motions(&mut self) -> Option<Plain> {
        let motion = *self.lang.enums.get(&Symbol::new("Motion"))?;
        let motions = *self.lang.structs.get(&Symbol::new("Motions"))?;
        let members = |name: &str| {
            let found = self
                .by_name
                .get(&(Head::Struct(motions), Symbol::new(name)));
            found.into_iter().flatten().map(|m| self.members[*m].kind)
        };
        let cases = self.program.enums[motion].cases.iter().zip(0..);
        let cases = cases.filter_map(|(case, i)| {
            members(case.name.as_str()).find_map(|kind| match kind {
                MemberKind::Static(func) => Some((func, i)),
                _ => None,
            })
        });
        let cases = cases.collect();
        let instant = members("instant").find_map(|kind| match kind {
            MemberKind::Const(global) => Some(global),
            _ => None,
        });
        Some(Plain {
            ty: self.ty(Ty::Enum(motion, Vec::new())),
            instant,
            cases,
        })
    }
}

impl Plain {
    /// The `Motion` in a `Motions` that has the same for every part, if the code shows it. With it, tokens and constants stay what they are, so
    /// that styles name them.
    pub(super) fn of(&self, value: &Expr) -> Option<Expr> {
        let inner = |e: &Expr| self.of(e).map(Box::new);
        let kind = match &value.kind {
            ExprKind::Struct(parts) => {
                let (all, parts) = parts.split_first()?;
                if !parts.iter().all(|part| matches!(part.kind, ExprKind::None)) {
                    return None;
                }
                match &all.kind {
                    ExprKind::Some(motion) | ExprKind::Convert(Conversion::Wrap, motion) => {
                        return Some((**motion).clone());
                    }
                    // Nothing moves.
                    ExprKind::None => ExprKind::Variant(0, Vec::new()),
                    _ => return None,
                }
            }
            ExprKind::Global(id) if Some(*id) == self.instant => ExprKind::Variant(0, Vec::new()),
            ExprKind::Call(func, _, args) => {
                let (_, case) = self.cases.iter().find(|(known, _)| known == func)?;
                ExprKind::Variant(*case, args.clone())
            }
            ExprKind::Block(stmts, Some(last)) => {
                ExprKind::Block(stmts.clone(), Some(inner(last)?))
            }
            ExprKind::If(cond, then, Some(or_else))
                if then.ty == value.ty && or_else.ty == value.ty =>
            {
                ExprKind::If(cond.clone(), inner(then)?, Some(inner(or_else)?))
            }
            ExprKind::Match(of, arms) if arms.iter().all(|a| a.body.ty == value.ty) => {
                let arms = arms.iter().map(|arm| {
                    Some(Arm {
                        body: self.of(&arm.body)?,
                        ..arm.clone()
                    })
                });
                ExprKind::Match(of.clone(), arms.collect::<Option<_>>()?)
            }
            _ => return None,
        };
        Some(Expr::new(kind, self.ty, value.span))
    }
}

/// The part of a view that an argument with this name belongs to.
fn part_of(name: &str) -> Option<Part> {
    match name {
        "pad" | "pad_x" | "pad_y" | "radius" => Some(Part::Size),
        "border" | "border_top" | "border_end" | "border_bottom" | "border_start" => {
            Some(Part::Color)
        }
        _ => PropId::from_name(name)?.part(),
    }
}

impl Body<'_, '_> {
    /// What is wrong with `Motions(background: …)`.
    pub(super) fn motion_of_property(&self, sig: &Sig, name: Ident) -> Option<Diagnostic> {
        let Ty::Struct(id, _) = self.c.kind(sig.ret) else {
            return None;
        };
        if self.c.lang.structs.get(&Symbol::new("Motions")) != Some(id) {
            return None;
        }
        let part = part_of(name.name.as_str())?.name();
        let parts = list_of_names(Part::ALL.map(Part::name).iter());
        Some(
            Diagnostic::error(
                "motion.part",
                name.span,
                format!("`{}` belongs to the part `{part}`", name.name),
            )
            .note(format!("the parts are {parts}"))
            .fix(FixStatus::Likely, format!("use `{part}`"), name.span, part),
        )
    }

    /// What is wrong with `Motion(color: …)`, which is a type without parts.
    pub(super) fn motion_with_parts(&self, ty: TyId, given: Given<'_>) -> Option<Diagnostic> {
        let Ty::Enum(id, _) = self.c.kind(ty) else {
            return None;
        };
        if self.c.lang.enums.get(&Symbol::new("Motion")) != Some(id) {
            return None;
        }
        let is_part =
            |name: &str| part_of(name).is_some() || Part::ALL.iter().any(|p| p.name() == name);
        let mut names = given.args.iter().filter_map(|arg| match &arg.kind {
            ArgKind::Value { name, .. } => *name,
            _ => None,
        });
        names.find(|name| is_part(name.name.as_str()))?;
        Some(
            Diagnostic::error(
                "motion.part",
                given.name,
                "a `Motion` is the same for every part of a view",
            )
            .note("`Motions` has one for each: `Motions(motion.settle, color: motion.quick)`")
            .fix(FixStatus::Certain, "use `Motions`", given.name, "Motions"),
        )
    }
}
