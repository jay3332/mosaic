//! Views that cover a number of columns, in a `Grid` with `.fit` or `.fill`, whose number of columns nobody knows.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Attr, Code, Component, Const, Expr, ExprKind, Program, Rule, Ty, View};

use super::walk::blocks_of;
use crate::body::ALL_COLUMNS;
use crate::checker::Checker;

/// Every value that is written for a property.
fn values<'c>(
    attrs: &'c [Attr],
    rules: &'c [Rule],
    prop: PropId,
) -> impl Iterator<Item = &'c Code> {
    let all = attrs.iter().chain(rules.iter().flat_map(|r| &r.attrs));
    all.filter(move |a| a.prop == prop).map(|a| &a.value)
}

/// `.fit` or `.fill`, whichever way a value goes.
fn open_columns(program: &Program, e: &Expr) -> Option<Symbol> {
    let both = |a, b| match (a, b) {
        (Some(one), Some(_)) => Some(one),
        _ => None,
    };
    match &e.kind {
        ExprKind::Variant(case, _) => {
            let Ty::Enum(id, _) = program.types.get(e.ty) else {
                return None;
            };
            let name = program.enums[*id].cases[*case as usize].name;
            matches!(name.as_str(), "fit" | "fill").then_some(name)
        }
        ExprKind::If(_, then, Some(or_else)) => {
            both(open_columns(program, then), open_columns(program, or_else))
        }
        ExprKind::Match(_, arms) => {
            let mut all = arms.iter().map(|arm| open_columns(program, &arm.body));
            all.next().and_then(|first| all.fold(first, both))
        }
        ExprKind::Block(_, Some(e)) => open_columns(program, e),
        ExprKind::Global(id) => open_columns(program, &program.globals[*id].value.expr),
        _ => None,
    }
}

/// The numbers of columns above 1 that are written in the value of a `column_span`: the number, where, and whether it stands
/// there. Behind the name of a constant it stands somewhere else.
fn numbers(program: &Program, e: &Expr, at: Option<Span>, found: &mut Vec<(i128, Span, bool)>) {
    let span = at.unwrap_or(e.span);
    match &e.kind {
        ExprKind::Const(Const::Int(n)) if *n > 1 && *n != ALL_COLUMNS => {
            found.push((*n, span, at.is_none()));
        }
        ExprKind::Variant(_, parts) => {
            // `.count(2)`
            for e in parts {
                let of = found.len();
                numbers(program, e, at, found);
                found[of..].iter_mut().for_each(|(_, at, _)| *at = span);
            }
        }
        ExprKind::If(_, then, Some(or_else)) => {
            numbers(program, then, at, found);
            numbers(program, or_else, at, found);
        }
        ExprKind::Match(of, arms) => {
            // The checker turns a `ColumnSpan` into a number this way.
            if matches!(program.types.get(of.ty), Ty::Enum(id, _) if program.enums[*id].name == "ColumnSpan")
            {
                numbers(program, of, at, found);
            }
            arms.iter()
                .for_each(|arm| numbers(program, &arm.body, at, found));
        }
        ExprKind::Block(_, Some(e)) => numbers(program, e, at, found),
        ExprKind::Global(id) => {
            numbers(program, &program.globals[*id].value.expr, Some(span), found)
        }
        _ => {}
    }
}

/// The values of `column_span` of all views that a view shows.
fn spans<'c>(comp: &'c Component, view: &'c View, found: &mut Vec<&'c Code>) {
    match view {
        View::Node(node) => found.extend(values(&node.attrs, &node.rules, PropId::ColumnSpan)),
        View::Comp(of) => found.extend(values(&of.outer, &of.outer_rules, PropId::ColumnSpan)),
        _ => blocks_of(view, &mut |block, _| {
            let views = &comp.blocks[block].views;
            views.iter().for_each(|view| spans(comp, view, found));
        }),
    }
}

impl Checker<'_> {
    pub(super) fn spans(&mut self) {
        let program = &self.program;
        let mut found = Vec::new();
        let mut look = |comp: &Component, view: &View| {
            each_grid(view, &mut |grid| {
                let columns = values(&grid.attrs, &grid.rules, PropId::Columns);
                let names: Option<Vec<Symbol>> =
                    columns.map(|c| open_columns(program, &c.expr)).collect();
                let Some(&name) = names.as_ref().and_then(|names| names.first()) else {
                    return;
                };
                let mut of_children = Vec::new();
                grid.children
                    .iter()
                    .for_each(|view| spans(comp, view, &mut of_children));
                let mut written = Vec::new();
                for code in of_children {
                    numbers(program, &code.expr, None, &mut written);
                }
                found.extend(written.into_iter().map(|it| (name, it)));
            });
        };
        for comp in &program.comps {
            for block in &comp.blocks {
                block.views.iter().for_each(|view| look(comp, view));
            }
        }
        for (columns, (number, span, is_written)) in found {
            let message =
                format!("nobody knows whether the `Grid` around this has {number} columns");
            let mut diagnostic = Diagnostic::error("layout.column_span", span, message).note(
                format!("with `.{columns}`, there are as many columns as fit, and a view covers one of them or `.all`"),
            );
            if is_written {
                diagnostic =
                    diagnostic.fix(FixStatus::Likely, "cover the whole line", span, ".all");
            }
            self.report(diagnostic);
        }
    }
}

/// Calls `f` for each `Grid` among a view and the views in it.
fn each_grid(view: &View, f: &mut dyn FnMut(&mosaic_ir::Node)) {
    if let View::Node(node) = view {
        if node.kind == NodeKind::Grid {
            f(node);
        }
        node.children.iter().for_each(|view| each_grid(view, f));
    }
}
