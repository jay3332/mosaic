//! Computed values of a type that need themselves, directly or through others.

use std::collections::VecDeque;

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{ExprKind, FuncBody, FuncId, LocalId, Program};

use crate::checker::Checker;
use crate::decl::MemberKind;
use crate::hash::{Map, Set};

/// Code with the value in one of its locals: a computed value or a function with `self`, a lambda in it, or a function that
/// gets the value as an argument.
type Node = (FuncId, LocalId);

/// A call from one of them to another, with the same value.
#[derive(Clone, Copy)]
struct Step {
    to: Node,
    span: Span,
}

impl Checker<'_> {
    /// Reports computed values that need themselves for the same value. `next.depth` in `depth` is fine, and so is a function
    /// that calls itself.
    pub fn type_circles(&mut self) {
        let mut steps = Map::default();
        let mut done = Set::default();
        let mut found = Vec::new();
        for member in self.members.iter() {
            let MemberKind::Computed(func) = member.kind else {
                continue;
            };
            if self.modules[self.funcs[func].module].is_std || done.contains(&func) {
                continue;
            }
            if let Some(way) = way_back(&self.program, (func, LocalId(0)), &mut steps) {
                done.extend(way.iter().map(|step| step.to.0));
                found.push((member.name, way));
            }
        }
        for (name, way) in found {
            self.report_type_circle(name, &way);
        }
    }

    fn report_type_circle(&mut self, name: Symbol, way: &[Step]) {
        let diagnostic = Diagnostic::error(
            "computed.cycle",
            way[0].span,
            format!("`{name}` needs its own value"),
        );
        let names = way.iter().map(|step| &self.program.funcs[step.to.0]);
        // Lambdas have no name that somebody knows.
        let names = names.filter(|func| func.captures == 0);
        let names = names.map(|func| func.name.as_str().rsplit('.').next().unwrap_or(""));
        let names: Vec<String> = names.map(|name| format!("uses `{name}`")).collect();
        let diagnostic = match names.len() {
            0 | 1 => diagnostic,
            _ => diagnostic.note(format!("`{name}` {}", names.join(", which "))),
        };
        self.report(diagnostic);
    }
}

/// The shortest way from a computed value back to itself.
fn way_back(program: &Program, from: Node, steps: &mut Map<Node, Vec<Step>>) -> Option<Vec<Step>> {
    let mut came: Map<Node, (Node, Step)> = Map::default();
    let mut next = VecDeque::from([from]);
    while let Some(at) = next.pop_front() {
        let all = steps.entry(at).or_insert_with(|| steps_of(program, at));
        for step in all.iter() {
            if step.to != from && came.contains_key(&step.to) {
                continue;
            }
            came.insert(step.to, (at, *step));
            if step.to != from {
                next.push_back(step.to);
                continue;
            }
            let mut way = vec![*step];
            let mut place = at;
            while place != from {
                let (before, step) = came[&place];
                way.push(step);
                place = before;
            }
            way.reverse();
            return Some(way);
        }
    }
    None
}

/// The calls in some code that pass on the value itself. As for components, one that never runs counts, too.
fn steps_of(program: &Program, (func, local): Node) -> Vec<Step> {
    let mut found = Vec::new();
    let of = &program.funcs[func];
    let FuncBody::Expr(body) = &of.body else {
        return found;
    };
    // A mutating function may have changed it.
    if of.inout_self {
        return found;
    }
    each_expr(body, &mut |e| {
        let (ExprKind::Call(to, _, values)
        | ExprKind::Closure(to, values)
        | ExprKind::Background(to, values)) = &e.kind
        else {
            return;
        };
        for (i, value) in values.iter().enumerate() {
            if matches!(value.kind, ExprKind::Local(l) if l == local) {
                let to = (*to, LocalId(i as u32));
                found.push(Step { to, span: e.span });
            }
        }
    });
    found
}
