//! A `watch` whose loop never begins, because its condition holds from the start.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::visit::each_expr;
use mosaic_ir::{CellKind, CompId, Expr, ExprKind, FuncBody, StmtKind, Watch};

use crate::checker::Checker;

/// How much work a condition may be.
const STEPS: u64 = 10_000;

/// A `watch` with a loop that asks for what is watched.
struct Loop {
    comp: CompId,
    /// The value that is watched, or the part of it that is a condition.
    watched: Span,
    /// The condition of the loop.
    asked: Expr,
    /// How many locals there are around the loop.
    locals: usize,
    /// The property that the condition asks for, if there is one.
    property: Option<Symbol>,
}

impl Checker<'_> {
    /// Warns about `watch running { while running { … } }` with a `running` that is `true` from the start. Needs to know
    /// which cells each function reads and writes.
    pub fn idle_watches(&mut self) {
        let mut loops = Vec::new();
        for id in self.program.comps.indices() {
            for watch in &self.program.comps[id].watches {
                loops.extend(self.loop_of(id, watch));
            }
        }
        if loops.is_empty() {
            return;
        }
        let mut evaluator = Evaluator::new(&self.program, STEPS);
        evaluator.globals(self.program.globals.indices());
        loops.retain(|l| evaluator.holds_at_first(l.comp, &l.asked, l.locals));
        for found in loops {
            let diagnostic = self.idle_watch(&found);
            self.report(diagnostic);
        }
    }

    /// The loop in the block of a `watch` that has the condition that is watched, if nothing in `mount` has to do with it.
    fn loop_of(&self, comp: CompId, watch: &Watch) -> Option<Loop> {
        let func = &self.program.funcs[watch.func];
        let FuncBody::Expr(code) = &func.body else {
            return None;
        };
        let ExprKind::Block(stmts, _) = &code.kind else {
            return None;
        };
        let mut watched = vec![&watch.value.expr];
        if let ExprKind::Tuple(parts) = &watch.value.expr.kind {
            watched = parts.iter().collect();
        }
        let text = |span: Span| {
            let text = self.text(span);
            text.split_whitespace()
                .collect::<String>()
                .replace("self.", "")
        };
        let (watched, asked) = stmts.iter().find_map(|s| {
            let StmtKind::While(asked, _) = &s.kind else {
                return None;
            };
            let asked_text = text(asked.span);
            let watched = watched.iter().find(|w| text(w.span) == asked_text)?;
            Some((watched.span, asked.clone()))
        })?;
        let deps = &watch.value.deps;
        let mounts = &self.program.comps[comp].mounts;
        let is_started = mounts.iter().any(|mount| {
            let mount = &self.program.funcs[*mount];
            deps.iter()
                .any(|cell| mount.reads.contains(cell) || mount.writes.contains(cell))
        });
        if is_started {
            return None;
        }
        let mut property = None;
        each_expr(&asked, &mut |e| {
            if let ExprKind::Cell(cell) = e.kind {
                let cell = &self.program.comps[comp].cells[cell];
                let is_property = matches!(cell.kind, CellKind::Prop);
                property = property.or(is_property.then_some(cell.name));
            }
        });
        Some(Loop {
            comp,
            watched,
            asked,
            locals: func.locals.len(),
            property,
        })
    }

    fn idle_watch(&self, found: &Loop) -> Diagnostic {
        let shown = self.text(found.watched);
        let unless = match found.property {
            Some(name) if name == shown => " unless it is given".to_owned(),
            Some(name) => format!(" unless `{name}` is given"),
            None => String::new(),
        };
        let diagnostic = Diagnostic::warning(
            "watch.never_starts",
            found.watched,
            format!(
                "`{shown}` is `true` from the start{unless}, and a `watch` doesn't run for the first value, so its loop doesn't begin"
            ),
        )
        .label(found.asked.span, "this loop asks for the same");
        let title = "start it when the component appears";
        match self.start_with_mount(found) {
            Some(edits) => diagnostic.fix_edits(FixStatus::Likely, title, edits),
            None => diagnostic,
        }
    }

    /// The edits that add a state which is `true` after the start.
    fn start_with_mount(&self, found: &Loop) -> Option<Vec<Edit>> {
        let file = found.watched.file;
        let text = &self.project.sources.file(file).text;
        let before = &text[..found.watched.start as usize];
        let word = before.rfind("watch")?;
        let line = before[..word].rfind('\n').map_or(0, |at| at + 1);
        let gap = &before[line..word];
        let gap = if gap.trim().is_empty() {
            format!("\n{gap}")
        } else {
            " ".to_owned()
        };
        let mut name = "on_screen".to_owned();
        let mut count = 2;
        let is_given = |name: &str| {
            let fixes = self.diagnostics.iter().flat_map(|d| &d.fixes);
            let mut edits = fixes.flat_map(|fix| &fix.edits);
            let state = format!("state {name} =");
            text.contains(name) || edits.any(|e| e.span.file == file && e.text.contains(&state))
        };
        while is_given(&name) {
            name = format!("on_screen{count}");
            count += 1;
        }
        let shown = self.text(found.watched);
        let is_choice = matches!(found.asked.kind, ExprKind::Or(..));
        let condition = if is_choice && !shown.starts_with('(') {
            format!("({shown})")
        } else {
            shown.to_owned()
        };
        let members = format!("state {name} = false{gap}mount {{ {name} = true }}{gap}");
        Some(vec![
            Edit {
                span: Span::new(file, word as u32, word as u32),
                text: members,
            },
            Edit {
                span: found.watched,
                text: format!("{name} && {condition}"),
            },
        ])
    }
}
