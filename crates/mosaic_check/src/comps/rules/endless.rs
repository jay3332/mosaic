//! Components that always show themselves, directly or through others.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{BlockId, CompId, Component, View};

use super::walk::blocks_of;
use crate::checker::Checker;

/// Components that an instance always shows, and where.
fn always(comp: &Component) -> Vec<(CompId, Span)> {
    let mut found = Vec::new();
    let mut blocks = vec![BlockId(0)];
    let mut views: Vec<&View> = Vec::new();
    while let Some(block) = blocks.pop() {
        let Some(of) = comp.blocks.get(block) else {
            break;
        };
        views.extend(&of.views);
        while let Some(view) = views.pop() {
            match view {
                View::Node(node) => views.extend(&node.children),
                View::Comp(usage) => found.push((usage.comp, usage.span)),
                _ => blocks_of(view, &mut |block, is_certain| {
                    if is_certain {
                        blocks.push(block);
                    }
                }),
            }
        }
    }
    found
}

/// For each component whether showing it could go on without end. Nearly always that is none, and nobody has to look for a way back.
fn could_be_endless(shows: &[Vec<(CompId, Span)>]) -> Vec<bool> {
    let mut shown_by = vec![Vec::new(); shows.len()];
    for (user, shown) in shows.iter().enumerate() {
        for (comp, _) in shown {
            shown_by[comp.0 as usize].push(user);
        }
    }
    // One ends if everything that it shows does.
    let mut open: Vec<usize> = shows.iter().map(Vec::len).collect();
    let mut ends: Vec<usize> = (0..shows.len()).filter(|i| open[*i] == 0).collect();
    while let Some(comp) = ends.pop() {
        for user in &shown_by[comp] {
            open[*user] -= 1;
            if open[*user] == 0 {
                ends.push(*user);
            }
        }
    }
    open.into_iter().map(|left| left > 0).collect()
}

impl Checker<'_> {
    pub(super) fn endless_views(&mut self) {
        let shows: Vec<Vec<(CompId, Span)>> = self.program.comps.iter().map(always).collect();
        let could_be = could_be_endless(&shows);
        let mut reported = vec![false; shows.len()];
        for start in 0..shows.len() {
            if reported[start] || !could_be[start] {
                continue;
            }
            // The shortest way back.
            let mut before: Vec<Option<(usize, Span)>> = vec![None; shows.len()];
            let mut open = std::collections::VecDeque::from([start]);
            while let Some(at) = open.pop_front() {
                if before[start].is_some() {
                    break;
                }
                for (next, span) in &shows[at] {
                    let next = next.0 as usize;
                    if before[next].is_none() {
                        before[next] = Some((at, *span));
                        open.push_back(next);
                    }
                }
            }
            if before[start].is_none() {
                continue;
            }
            let mut way = Vec::new();
            let mut at = start;
            while let Some((from, span)) = before[at] {
                way.push((from, span, at));
                reported[from] = true;
                at = from;
                if at == start {
                    break;
                }
            }
            way.reverse();
            let name = |i: usize| self.comps[CompId(i as u32)].name;
            let span = way[0].1;
            let mut diagnostic = Diagnostic::error(
                "component.endless",
                span,
                format!("`{}` always shows itself, so this never ends", name(start)),
            );
            if way.len() > 1 {
                let steps: Vec<String> = way
                    .iter()
                    .map(|w| format!("shows `{}`", name(w.2)))
                    .collect();
                diagnostic =
                    diagnostic.note(format!("`{}` {}", name(start), steps.join(", which ")));
            }
            diagnostic =
                diagnostic.note("show it in an `if`, or in a `for` over what is left to show");
            self.report(diagnostic);
        }
    }
}
