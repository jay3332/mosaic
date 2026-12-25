//! Values that need themselves, and states that need states which come after them.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{CellId, CellKind, Code, CompId, Component, ExprKind, Program};

use crate::checker::Checker;
use crate::comps::Sort;

/// A use of a cell in the code of another one.
#[derive(Clone, Copy)]
struct Step {
    from: CellId,
    to: CellId,
    /// The function in which it is.
    through: Option<Symbol>,
    span: Span,
}

/// The code by which a cell gets its value.
fn code_of(comp: &Component, cell: CellId) -> Option<&Code> {
    match &comp.cells[cell].kind {
        CellKind::Computed(code) | CellKind::State(code) => Some(code),
        CellKind::Async { call, .. } => Some(call),
        CellKind::Prop => {
            let prop = comp.props.iter().find(|p| p.cell == cell)?;
            prop.default.as_ref()
        }
        _ => None,
    }
}

/// The cell whose code makes the value: the last value of an `async computed` comes from the same call.
fn source(comp: &Component, cell: CellId) -> CellId {
    match comp.cells[cell].kind {
        CellKind::LastValue(of) => of,
        _ => cell,
    }
}

/// Every cell that a cell needs before it has a value, itself only if it is in a circle. States count, but not what they
/// were made from.
fn needed(comp: &Component, cell: CellId) -> Vec<CellId> {
    let mut found: Vec<CellId> = Vec::new();
    let mut open = vec![cell];
    while let Some(at) = open.pop() {
        if at != cell && matches!(comp.cells[at].kind, CellKind::State(_)) {
            continue;
        }
        let Some(code) = code_of(comp, at) else {
            continue;
        };
        for next in code.deps.iter().map(|i| source(comp, CellId(i as u32))) {
            if !found.contains(&next) {
                found.push(next);
                open.push(next);
            }
        }
    }
    found
}

/// The uses in the code of a cell, those in functions at the place of the call.
fn steps(program: &Program, comp: &Component, cell: CellId) -> Vec<Step> {
    let mut found = Vec::new();
    let Some(code) = code_of(comp, cell) else {
        return found;
    };
    each_expr(&code.expr, &mut |e| match &e.kind {
        ExprKind::Cell(to) => found.push(Step {
            from: cell,
            to: source(comp, *to),
            through: None,
            span: e.span,
        }),
        ExprKind::Call(func, ..) | ExprKind::Closure(func, _) | ExprKind::Background(func, _) => {
            let of = &program.funcs[*func];
            if of.owner.is_none() && of.captures == 0 {
                return;
            }
            let name = of.name.as_str().rsplit('.').next().unwrap_or("");
            found.extend(of.reads.iter().map(|to| Step {
                from: cell,
                to: source(comp, CellId(to as u32)),
                through: (of.captures == 0 && !name.is_empty()).then_some(Symbol::new(name)),
                span: e.span,
            }));
        }
        _ => {}
    });
    found
}

impl Checker<'_> {
    pub(super) fn orders(&mut self) {
        for comp in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            if self.comps[comp].sort == Sort::Made {
                continue;
            }
            let count = self.program.comps[comp].cells.len();
            for cell in (0..count).map(|i| CellId(i as u32)) {
                match self.program.comps[comp].cells[cell].kind {
                    CellKind::State(_) => self.state_order(comp, cell),
                    CellKind::Computed(_) | CellKind::Async { .. } | CellKind::Prop => {
                        self.cell_circle(comp, cell);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Reports a value that needs itself.
    fn cell_circle(&mut self, comp: CompId, cell: CellId) {
        if self.comps[comp].circles.contains(&cell) {
            return;
        }
        let of = &self.program.comps[comp];
        if !needed(of, cell).contains(&cell) {
            return;
        }
        // The way back, over cells that also lead to it.
        let mut way: Vec<Step> = Vec::new();
        let mut at = cell;
        while way.len() <= of.cells.len() {
            let all = steps(&self.program, of, at);
            let back = |s: &&Step| s.to == cell;
            let further = |s: &&Step| {
                !way.iter().any(|w| w.from == s.to)
                    && s.to != at
                    && !matches!(of.cells[s.to].kind, CellKind::State(_))
                    && needed(of, s.to).contains(&cell)
            };
            let Some(step) = all.iter().find(back).or_else(|| all.iter().find(further)) else {
                break;
            };
            way.push(*step);
            at = step.to;
            if at == cell {
                break;
            }
        }
        self.comps[comp].circles.extend(way.iter().map(|s| s.from));
        self.comps[comp].circles.insert(cell);
        self.report_cell_circle(comp, cell, &way);
    }

    fn report_cell_circle(&mut self, comp: CompId, cell: CellId, way: &[Step]) {
        let of = &self.program.comps[comp];
        let name = of.cells[cell].name;
        let span = way.first().map_or(of.cells[cell].span, |s| s.span);
        let mut diagnostic = Diagnostic::error(
            "computed.cycle",
            span,
            format!("`{name}` needs its own value"),
        );
        let mut shown = format!("`{name}`");
        for (i, step) in way.iter().enumerate() {
            let which = if i == 0 { "" } else { ", which" };
            let through = match step.through {
                Some(func) => format!(" through `{func}`"),
                None => String::new(),
            };
            shown.push_str(&format!(
                "{which} uses `{}`{through}",
                of.cells[step.to].name
            ));
        }
        if way.len() > 1 || way.iter().any(|s| s.through.is_some()) {
            diagnostic = diagnostic.note(shown);
        }
        self.report(diagnostic);
    }

    /// A cell whose type isn't known yet is used in its own code.
    pub fn needs_itself(&mut self, comp: CompId, cell: CellId, span: Span) {
        let info = &self.comps[comp];
        let from = info.open.iter().position(|(c, _)| *c == cell).unwrap_or(0);
        let open: Vec<(CellId, Span)> = info.open[from..].to_vec();
        if open.iter().any(|(c, _)| info.circles.contains(c)) {
            return;
        }
        let mut way: Vec<Step> = Vec::with_capacity(open.len());
        for (i, (at, _)) in open.iter().enumerate() {
            let (to, span) = open.get(i + 1).copied().unwrap_or((cell, span));
            way.push(Step {
                from: *at,
                to,
                through: None,
                span,
            });
        }
        // It starts with the one that is declared first.
        if let Some(first) = (0..way.len()).min_by_key(|i| way[*i].from) {
            way.rotate_left(first);
        }
        self.comps[comp].circles.extend(way.iter().map(|s| s.from));
        let is_state =
            |c: CellId| matches!(self.program.comps[comp].cells[c].kind, CellKind::State(_));
        let states: Vec<usize> = (0..way.len()).filter(|i| is_state(way[*i].from)).collect();
        // Among states, one of them uses one that comes later.
        let wrong = states.iter().enumerate().find_map(|(i, at)| {
            let next = way[states[(i + 1) % states.len()]].from;
            (next >= way[*at].from).then_some((way[*at], next))
        });
        match wrong {
            Some((step, later)) => self.report_order(comp, step, later, false),
            None => self.report_cell_circle(comp, way[0].from, &way),
        }
    }

    // States

    /// Reports a first value that uses something that has none yet.
    fn state_order(&mut self, comp: CompId, cell: CellId) {
        if self.comps[comp].circles.contains(&cell) {
            return;
        }
        let of = &self.program.comps[comp];
        let is_later = |c: CellId| match of.cells[c].kind {
            CellKind::State(_) => c >= cell,
            CellKind::Async { .. } => true,
            _ => false,
        };
        let Some(later) = needed(of, cell).into_iter().filter(|c| is_later(*c)).min() else {
            return;
        };
        let all = steps(&self.program, of, cell);
        let direct = all.iter().find(|s| s.to == later);
        let step = direct.or_else(|| all.iter().find(|s| needed(of, s.to).contains(&later)));
        let step = step.copied().unwrap_or(Step {
            from: cell,
            to: later,
            through: None,
            span: of.cells[cell].span,
        });
        self.report_order(comp, step, later, true);
    }

    fn report_order(&mut self, comp: CompId, step: Step, later: CellId, can_move: bool) {
        let of = &self.program.comps[comp];
        let cell = step.from;
        let (name, other) = (of.cells[cell].name, of.cells[later].name);
        let message = if cell == later {
            format!("the first value of `{name}` uses `{name}` itself")
        } else if matches!(of.cells[later].kind, CellKind::Async { .. }) {
            format!("`{other}` starts to load after `{name}` has its first value")
        } else {
            format!("`{other}` has no value yet when `{name}` gets its first one")
        };
        let mut diagnostic = Diagnostic::error("state.order", step.span, message);
        if cell != later {
            diagnostic = diagnostic.label(of.cells[later].span, "declared here");
            if let Some(func) = step.through {
                diagnostic = diagnostic.note(format!("`{func}` uses `{other}`"));
            } else if step.to != later {
                let through = of.cells[step.to].name;
                diagnostic = diagnostic.note(format!("`{through}` is made from `{other}`"));
            }
        }
        if matches!(
            self.program.comps[comp].cells[later].kind,
            CellKind::Async { .. }
        ) {
            diagnostic = diagnostic.note(format!(
                "a `computed` value follows `{other}`, and a `watch` can store what it brings"
            ));
        }
        if can_move && let Some(edits) = self.move_below(comp, cell, later) {
            diagnostic = diagnostic.fix_edits(
                FixStatus::Likely,
                format!("declare `{name}` after `{other}`"),
                edits,
            );
        }
        self.report(diagnostic);
    }

    /// Puts the declaration of a state below another one, if no other first value then lacks it.
    fn move_below(&self, comp: CompId, cell: CellId, later: CellId) -> Option<Vec<Edit>> {
        let of = &self.program.comps[comp];
        let is_state = |c: &CellId| matches!(of.cells[*c].kind, CellKind::State(_));
        if cell == later || !is_state(&later) {
            return None;
        }
        // Everything that it uses must be there by then, and nothing between may use it.
        let all_there = needed(of, cell)
            .iter()
            .filter(|c| is_state(c))
            .all(|c| *c <= later);
        let mut between = (cell.0 + 1..=later.0).map(CellId).filter(is_state);
        if !all_there || between.any(|c| needed(of, c).contains(&cell)) {
            return None;
        }
        let line = |cell: CellId| {
            let name = of.cells[cell].span;
            let written = self.comps[comp].written.iter();
            let mut spans = written.map(|w| w.member.span);
            spans.find(|s| s.file == name.file && s.start <= name.start && name.end <= s.end)
        };
        let (own, other) = (line(cell)?, line(later)?);
        let text = &self.project.sources.file(own.file).text;
        let from = text[..own.start as usize].rfind('\n')? + 1;
        // Only lines that hold nothing else can move.
        if !text[from..own.start as usize].trim().is_empty() {
            return None;
        }
        let whole = self.whole_line(own);
        if self.whole_line(other).end == other.end || whole.end == own.end {
            return None;
        }
        Some(vec![
            Edit {
                span: Span::new(own.file, from as u32, whole.end),
                text: String::new(),
            },
            Edit {
                span: other.at_end(),
                text: format!("\n{}", &text[from..own.end as usize]),
            },
        ])
    }
}
