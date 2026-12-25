//! Computed values of structs and enums that need themselves. For those of components, see `comps/rules/order.rs`.
//!
//! Only uses of `self` count: a tree can have a `computed size` that adds up the sizes of its children.

use std::collections::VecDeque;

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{Expr, ExprKind, FuncBody, FuncId, LocalId, Program};

use crate::checker::Checker;
use crate::decl::MemberKind;
use crate::hash::{Map, Set};

/// Calls of members of `self`, by the function that makes them.
type Uses = Map<FuncId, Vec<(FuncId, Span)>>;

/// Finds the calls of members of `self` in some code, where `self` is this local.
fn uses_in(program: &Program, code: &Expr, this: LocalId, found: &mut Vec<(FuncId, Span)>) {
    let is_self = |e: &Expr| matches!(e.kind, ExprKind::Local(local) if local == this);
    each_expr(code, &mut |e| match &e.kind {
        ExprKind::Call(func, _, args) if args.first().is_some_and(is_self) => {
            found.push((*func, e.span));
        }
        ExprKind::Closure(func, captures) => {
            if let Some(place) = captures.iter().position(is_self)
                && let FuncBody::Expr(body) = &program.funcs[*func].body
            {
                uses_in(program, body, LocalId(place as u32), found);
            }
        }
        _ => {}
    });
}

/// The shortest way from a function back to itself.
fn way_back(program: &Program, from: FuncId, uses: &mut Uses) -> Option<Vec<(FuncId, Span)>> {
    let mut reached: Map<FuncId, (FuncId, Span)> = Map::default();
    let mut open = VecDeque::from([from]);
    while let Some(at) = open.pop_front() {
        let next = uses.entry(at).or_insert_with(|| {
            let func = &program.funcs[at];
            let mut found = Vec::new();
            if let FuncBody::Expr(body) = &func.body
                && func.params > 0
            {
                uses_in(program, body, LocalId(func.captures), &mut found);
            }
            found
        });
        for (to, span) in next {
            if reached.contains_key(to) {
                continue;
            }
            reached.insert(*to, (at, *span));
            if *to != from {
                open.push_back(*to);
                continue;
            }
            let mut way = Vec::new();
            let mut at = from;
            loop {
                let (before, span) = reached[&at];
                way.push((at, span));
                at = before;
                if at == from {
                    way.reverse();
                    return Some(way);
                }
            }
        }
    }
    None
}

impl Checker<'_> {
    pub fn computed_circles(&mut self) {
        let members = self.members.iter();
        let mut computed: Vec<FuncId> = members
            .filter_map(|member| match member.kind {
                MemberKind::Computed(func) => Some(func),
                _ => None,
            })
            .collect();
        computed.sort_unstable();
        computed.dedup();
        let mut uses = Uses::default();
        let mut reported: Set<FuncId> = Set::default();
        for func in computed {
            if reported.contains(&func) {
                continue;
            }
            let Some(way) = way_back(&self.program, func, &mut uses) else {
                continue;
            };
            let name = |func: FuncId| {
                let name = self.program.funcs[func].name.as_str();
                name.rsplit('.').next().unwrap_or(name).to_owned()
            };
            let own = name(func);
            let mut diagnostic = Diagnostic::error(
                "computed.cycle",
                way[0].1,
                format!("`{own}` needs its own value"),
            );
            if way.len() > 1 {
                let steps = way.iter().map(|(to, _)| format!("uses `{}`", name(*to)));
                let steps: Vec<String> = steps.collect();
                diagnostic = diagnostic.note(format!("`{own}` {}", steps.join(", which ")));
            }
            reported.extend(way.iter().map(|(func, _)| *func));
            self.report(diagnostic);
        }
    }
}
