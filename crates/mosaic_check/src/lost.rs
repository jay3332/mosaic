//! Changes that come to nothing: of a variable that nothing reads after that, and of what a `watch` looks at, while it still
//! has something to wait for.
//!
//! Both are found by going through finished code from its end to its start. On the way, each place knows what may be read
//! after it, and whether something may be waited for.

use mosaic_base::{BitSet, Diagnostic, IndexVec, Span, Symbol};
use mosaic_ir::visit::{Visitor, each_expr, read};
use mosaic_ir::{
    CellId, Code, Expr, ExprKind, FuncBody, FuncId, Iter, Local, LocalId, Place, PlaceRoot,
    PlaceStep, Program, Stmt, StmtKind, Ty, TypeTable,
};

use crate::checker::Checker;
use crate::lang::Lang;
use crate::text::is_inside;

impl Checker<'_> {
    /// Warns about changes that come to nothing. Needs to know which cells each function writes.
    pub fn lost_changes(&mut self) {
        let mut found = Vec::new();
        let mut values = Values {
            program: &self.program,
            lang: &self.lang,
            found: Vec::new(),
        };
        for func in &self.program.funcs {
            let FuncBody::Expr(code) = &func.body else {
                continue;
            };
            if func.locals.iter().any(|l| l.mutable) && !has_errors(code) {
                let changed = func.inout_self.then_some(LocalId(func.captures));
                let lost = lost_in(&self.program, &self.lang, &func.locals, changed, code);
                found.extend(lost);
            }
            values.expr(code);
        }
        for global in &self.program.globals {
            values.code(&global.value);
        }
        for comp in &self.program.comps {
            values.component(comp);
        }
        found.append(&mut values.found);
        for comp in &self.program.comps {
            for watch in &comp.watches {
                let FuncBody::Expr(code) = &self.program.funcs[watch.func].body else {
                    continue;
                };
                let mut watched = Vec::new();
                each_watched(&self.program, &watch.value.expr, &mut watched);
                if watched.is_empty() || has_errors(code) {
                    continue;
                }
                for what in watched {
                    let name = comp.cells[what.cell].name;
                    let restart = restart_in(&self.program, &self.lang, watch.func, code, what);
                    found.extend(restart.map(|restart| restart.diagnostic(name)));
                }
            }
        }
        // What a lambda doesn't see any more was reported there.
        let stale = self.diagnostics.iter().filter(|d| d.code == "lambda.stale");
        let stale: Vec<Span> = stale
            .flat_map(|d| d.labels.iter().map(|l| l.span))
            .collect();
        found.retain(|d| !stale.iter().any(|s| s.at_start() == d.span.at_start()));
        // The code of a service function can be there for each implementation.
        let mut seen: Vec<Span> = Vec::new();
        for diagnostic in found {
            if !seen.contains(&diagnostic.span) {
                seen.push(diagnostic.span);
                self.report(diagnostic);
            }
        }
    }
}

/// Finds what is lost in values that have variables of their own: of a `computed`, or of a property of a view.
struct Values<'p> {
    program: &'p Program,
    lang: &'p Lang,
    found: Vec<Diagnostic>,
}

impl Visitor for Values<'_> {
    fn code(&mut self, code: &Code) {
        if code.locals.iter().any(|l| l.mutable) && !has_errors(&code.expr) {
            let lost = lost_in(self.program, self.lang, &code.locals, None, &code.expr);
            self.found.extend(lost);
        }
        read::walk_code(self, code);
    }
}

/// The variables that are changed in some code and not read after that. The caller reads the one in `given_back`.
fn lost_in(
    program: &Program,
    lang: &Lang,
    locals: &IndexVec<LocalId, Local>,
    given_back: Option<LocalId>,
    code: &Expr,
) -> Vec<Diagnostic> {
    let mut walk = Walk::new(program, lang);
    if let Some(local) = given_back {
        walk.after.live.insert(local.0 as usize);
        walk.end.live.insert(local.0 as usize);
    }
    let mut defers = Defers {
        reads: &mut walk.always,
        code: Vec::new(),
    };
    defers.expr(code);
    let mut deferred = defers.code;
    walk.expr(code);
    // Code after `defer` runs at another time, when everything around it can still be read.
    while let Some(code) = deferred.pop() {
        let mut inner = Walk::new(program, lang);
        for (id, local) in locals.iter().enumerate() {
            if !is_inside(local.span, code.span) {
                inner.always.insert(id);
            }
        }
        let mut defers = Defers {
            reads: &mut inner.always,
            code: Vec::new(),
        };
        defers.expr(&code);
        deferred.append(&mut defers.code);
        inner.expr(&code);
        walk.lost.append(&mut inner.lost);
        walk.copies.append(&mut inner.copies);
    }
    let mut lost = walk.lost;
    lost.reverse();
    let diagnostics = lost.into_iter().filter_map(|(local, span)| {
        let of = &locals[local];
        if !of.mutable || of.name == Symbol::EMPTY {
            return None;
        }
        let diagnostic = Diagnostic::warning(
            "statement.lost_change",
            span,
            format!(
                "nothing reads `{}` after this, so the change is lost",
                of.name
            ),
        );
        let start = walk.copies.iter().find(|(copy, _)| *copy == local);
        Some(match start {
            Some(_) => diagnostic.label(
                of.span,
                "this is a copy, and what it was copied from stays as it is",
            ),
            None => diagnostic,
        })
    });
    diagnostics.collect()
}

/// The first change in the block of a `watch` that starts it again, while it still has something to wait for.
fn restart_in(
    program: &Program,
    lang: &Lang,
    id: FuncId,
    code: &Expr,
    watched: Watched,
) -> Option<Restart> {
    let mut walk = Walk::new(program, lang);
    walk.watched = Some(&watched);
    walk.funcs.push(id);
    walk.expr(code);
    walk.restarts.pop()
}

/// What a `watch` looks at: `x`, `x.y` or `x.count`.
struct Watched {
    cell: CellId,
    /// The fields that lead to it.
    path: Vec<u32>,
    /// Only how many there are of them.
    is_count: bool,
}

/// Finds the places that a watched value consists of: `(x, y.z)` has two. There is none in `x > 5` or `x.trim()`, which can
/// stay the same when `x` changes.
fn each_watched(program: &Program, value: &Expr, out: &mut Vec<Watched>) {
    let from = out.len();
    match &value.kind {
        ExprKind::Cell(cell) => out.push(Watched {
            cell: *cell,
            path: Vec::new(),
            is_count: false,
        }),
        ExprKind::Field(of, field) => {
            each_watched(program, of, out);
            for watched in &mut out[from..] {
                watched.path.push(*field);
            }
        }
        ExprKind::Convert(_, of) => each_watched(program, of, out),
        ExprKind::Tuple(parts) => {
            for part in parts {
                each_watched(program, part, out);
            }
        }
        ExprKind::Call(func, _, of) => {
            let counts = ["list.count", "set.count", "map.count"];
            if matches!(program.funcs[*func].body, FuncBody::Intrinsic(name) if counts.contains(&name.as_str()))
            {
                each_watched(program, &of[0], out);
                for watched in &mut out[from..] {
                    watched.is_count = true;
                }
            }
        }
        _ => {}
    }
}

impl Watched {
    /// Whether a change of a place is one of the value, unless it gets what it had before.
    fn is_changed_by(&self, place: &Place) -> bool {
        let steps = place.path.iter().map(|step| match step {
            PlaceStep::Field(field) => Some(*field),
            PlaceStep::Index(_) | PlaceStep::Key(_) => None,
        });
        place.root == PlaceRoot::Cell(self.cell)
            && place.path.len() >= self.path.len()
            && !(self.is_count && place.path.len() > self.path.len())
            && steps
                .zip(&self.path)
                .all(|(step, field)| step == Some(*field))
    }
}

/// A change after which a `watch` starts again.
struct Restart {
    span: Span,
    /// Where the block still waits.
    wait: Span,
}

impl Restart {
    fn diagnostic(&self, name: Symbol) -> Diagnostic {
        Diagnostic::warning(
            "watch.stops_itself",
            self.span,
            format!("this changes `{name}`, which starts this `watch` again and stops what it still does"),
        )
        .label(self.wait, "the run that has made the change stops here")
        .note(format!(
            "change `{name}` as the last thing, or watch another state, such as a number that goes up when there is something to do"
        ))
    }
}

/// What can happen after a place in the code.
#[derive(Clone, Default)]
struct After {
    /// The variables that may be read.
    live: BitSet,
    /// Something that may be waited for.
    wait: Option<Span>,
}

impl After {
    /// Adds another way to go on, and tells whether that is new.
    fn or(&mut self, other: &Self) -> bool {
        let is_new = self.wait.is_none() && other.wait.is_some();
        self.wait = self.wait.or(other.wait);
        self.live.union_with(&other.live) || is_new
    }
}

struct Walk<'p> {
    program: &'p Program,
    lang: &'p Lang,
    /// What happens after the place that the walk is at.
    after: After,
    /// What happens after `return`.
    end: After,
    /// What code after `defer` reads, which can run after everything.
    always: BitSet,
    /// In code after `defer`, the variables that are made there. Nobody follows what happens to others after it.
    own: Option<BitSet>,
    /// What happens after `break` and `continue` in the loops around.
    loops: Vec<(After, After)>,
    /// A loop is only looked at to find out what happens after its body.
    quiet: bool,
    lost: Vec<(LocalId, Span)>,
    /// Variables that start with a value from elsewhere.
    copies: Vec<(LocalId, Span)>,
    watched: Option<&'p Watched>,
    restarts: Vec<Restart>,
    /// The functions around, while the code of one is looked at for a call of it.
    funcs: Vec<FuncId>,
    /// The expression that is a statement here, so that nothing uses its value.
    dropped: Option<Span>,
    /// A call such as `xs?.pop()` whose value is used. It stores the rest in a statement of its own.
    used: Option<Span>,
}

impl<'p> Walk<'p> {
    fn new(program: &'p Program, lang: &'p Lang) -> Self {
        Self {
            program,
            lang,
            after: After::default(),
            end: After::default(),
            always: BitSet::default(),
            own: None,
            loops: Vec::new(),
            quiet: false,
            lost: Vec::new(),
            copies: Vec::new(),
            watched: None,
            restarts: Vec::new(),
            funcs: Vec::new(),
            dropped: None,
            used: None,
        }
    }

    fn all<'e>(
        &mut self,
        parts: impl IntoIterator<Item = &'e Expr, IntoIter: DoubleEndedIterator>,
    ) {
        for part in parts.into_iter().rev() {
            self.expr(part);
        }
    }

    /// Code that may run or not.
    fn maybe(&mut self, code: &Expr) {
        let without = self.after.clone();
        self.expr(code);
        self.after.or(&without);
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Local(local) => {
                self.after.live.insert(local.0 as usize);
            }
            ExprKind::Unary(_, a)
            | ExprKind::Convert(_, a)
            | ExprKind::Field(a, _)
            | ExprKind::Some(a)
            | ExprKind::Panic(a)
            | ExprKind::Json(_, a)
            | ExprKind::Is(a, _)
            | ExprKind::CheckRefined(_, a)
            | ExprKind::Spawn(a) => self.expr(a),
            ExprKind::Try { value, .. } => {
                let end = self.end.clone();
                self.after.or(&end);
                self.expr(value);
            }
            ExprKind::Await(task) => {
                let after = self.after.wait.replace(e.span);
                self.awaited(task, after);
            }
            ExprKind::Binary(_, a, b) => self.all([&**a, b]),
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                self.maybe(b);
                self.expr(a);
            }
            ExprKind::Struct(parts)
            | ExprKind::Tuple(parts)
            | ExprKind::Variant(_, parts)
            | ExprKind::List(parts)
            | ExprKind::Concat(parts)
            | ExprKind::Emit(_, parts)
            | ExprKind::CallService(_, _, parts)
            | ExprKind::CallTrait { values: parts, .. }
            | ExprKind::Closure(_, parts)
            | ExprKind::Background(_, parts) => self.all(parts),
            ExprKind::Map(entries) => {
                for (key, value) in entries.iter().rev() {
                    self.all([key, value]);
                }
            }
            ExprKind::Call(func, _, values) => {
                if !self.program.funcs[*func].is_async {
                    self.called(*func, e.span, self.after.wait);
                }
                self.all(values);
            }
            ExprKind::CallMut(_, _, place, values) => {
                self.changed(place, e.span, e.ty == TypeTable::VOID);
                self.all(values);
                self.steps(place);
            }
            ExprKind::CallValue(callee, values) => {
                self.all(values);
                self.expr(callee);
            }
            ExprKind::Block(stmts, value) => {
                if let Some(value) = value {
                    self.expr(value);
                }
                let result = value.as_ref().and_then(|_| result_of_change(stmts));
                let outer = self.used;
                self.used = result.filter(|call| self.dropped != Some(*call)).or(outer);
                for stmt in stmts.iter().rev() {
                    self.stmt(stmt);
                }
                self.used = outer;
            }
            ExprKind::If(condition, then, or_else) => {
                let after = self.after.clone();
                if let Some(or_else) = or_else {
                    self.expr(or_else);
                }
                let other = std::mem::replace(&mut self.after, after);
                self.expr(then);
                self.after.or(&other);
                self.expr(condition);
            }
            ExprKind::Match(value, arms) => {
                let after = self.after.clone();
                // What happens if the arms so far don't match.
                let mut next = After::default();
                for arm in arms.iter().rev() {
                    self.after = after.clone();
                    self.expr(&arm.body);
                    if let Some(guard) = &arm.guard {
                        self.after.or(&next);
                        self.expr(guard);
                    }
                    next.or(&self.after);
                }
                self.after = next;
                self.expr(value);
            }
            ExprKind::Const(_)
            | ExprKind::None
            | ExprKind::Cell(_)
            | ExprKind::Known(_)
            | ExprKind::Global(_)
            | ExprKind::Token(_)
            | ExprKind::ServiceCell(..)
            | ExprKind::Reload(_)
            | ExprKind::ViewBlock(_)
            | ExprKind::SpecSelf
            | ExprKind::Error => {}
            // Whatever is in there may be read, in any order.
            ExprKind::MakeView(_)
            | ExprKind::MakeService(..)
            | ExprKind::Render(_)
            | ExprKind::Quantifier(_)
            | ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecStateIs(..) => Reads(&mut self.after.live).expr(e),
        }
    }

    /// A task that is waited for, and what is waited for after that.
    fn awaited(&mut self, task: &Expr, after: Option<Span>) {
        match &task.kind {
            ExprKind::Tuple(tasks) => {
                for task in tasks.iter().rev() {
                    self.awaited(task, after);
                }
            }
            ExprKind::Call(func, _, values) => {
                self.called(*func, task.span, after);
                self.all(values);
            }
            _ => self.expr(task),
        }
    }

    /// A call that is over before the code goes on.
    fn called(&mut self, func: FuncId, span: Span, after: Option<Span>) {
        let Some(watched) = self.watched.filter(|_| !self.quiet) else {
            return;
        };
        let of = &self.program.funcs[func];
        // Which part it writes isn't known.
        if of.owner.is_none()
            || !watched.path.is_empty()
            || watched.is_count
            || !of.writes.contains(watched.cell.0 as usize)
        {
            return;
        }
        if let Some(wait) = after {
            self.restarts.push(Restart { span, wait });
        } else if of.is_async
            && !self.funcs.contains(&func)
            && let FuncBody::Expr(code) = &of.body
        {
            // It may wait itself, after its change.
            let mut inner = Walk::new(self.program, self.lang);
            inner.watched = self.watched;
            inner.funcs = self.funcs.clone();
            inner.funcs.push(func);
            inner.expr(code);
            if let Some(found) = inner.restarts.last() {
                self.restarts.push(Restart {
                    span,
                    wait: found.wait,
                });
            }
        }
    }

    /// Whether a condition asks for the watched value, such as `running` or `phase is .playing`. A change mostly ends a loop with
    /// it, so nothing more is waited for there.
    fn is_asked(&self, condition: &Expr) -> bool {
        let Some(watched) = self.watched else {
            return false;
        };
        match &condition.kind {
            ExprKind::Unary(_, a) | ExprKind::Convert(_, a) => self.is_asked(a),
            ExprKind::And(a, b) | ExprKind::Or(a, b) => self.is_asked(a) || self.is_asked(b),
            ExprKind::Binary(_, a, b) => self.is_asked(a) || self.is_asked(b),
            ExprKind::Is(value, pattern) => {
                let mut names = Names(false);
                names.pattern(pattern);
                !names.0 && self.is_asked(value)
            }
            ExprKind::Field(of, _) => self.is_asked(of),
            ExprKind::Cell(cell) => {
                let kind = self.program.types.get(condition.ty);
                *cell == watched.cell && matches!(kind, Ty::Bool | Ty::Enum(..) | Ty::Optional(_))
            }
            _ => false,
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(local, value) => {
                self.set(*local);
                if self.is_place(value) && !self.quiet {
                    self.copies.push((*local, value.span));
                }
                self.expr(value);
            }
            StmtKind::LetPattern(_, value, or_else) => {
                if let Some(or_else) = or_else {
                    self.maybe(or_else);
                }
                self.expr(value);
            }
            StmtKind::Assign(place, value) => {
                self.changed(place, s.span, self.used != Some(s.span));
                if let (PlaceRoot::Local(local), []) = (place.root, &place.path[..]) {
                    self.set(local);
                }
                self.expr(value);
                self.steps(place);
            }
            StmtKind::AssignOp(_, place, value) => {
                self.changed(place, s.span, true);
                self.expr(value);
                self.steps(place);
            }
            StmtKind::Expr(e) => match &e.kind {
                // What it gives is dropped.
                ExprKind::CallMut(_, _, place, values) => {
                    self.changed(place, e.span, true);
                    self.all(values);
                    self.steps(place);
                }
                _ => {
                    let outer = self.dropped.replace(e.span);
                    self.expr(e);
                    self.dropped = outer;
                }
            },
            StmtKind::Expect(e) => self.expr(e),
            StmtKind::Return(value) => {
                self.after = self.end.clone();
                if let Some(value) = value {
                    self.expr(value);
                }
            }
            StmtKind::Break => {
                self.after = self.loops.last().map_or(&self.end, |l| &l.0).clone();
            }
            StmtKind::Continue => {
                self.after = self.loops.last().map_or(&self.end, |l| &l.1).clone();
            }
            StmtKind::While(condition, body) => {
                let is_asked = self.is_asked(condition);
                self.round(|walk, after| {
                    walk.expr(body);
                    walk.after.or(after);
                    if is_asked {
                        walk.after.wait = after.wait;
                    }
                    walk.expr(condition);
                });
            }
            StmtKind::For { iter, body, .. } => {
                self.round(|walk, after| {
                    walk.expr(body);
                    walk.after.or(after);
                });
                match iter {
                    Iter::Value(value) => self.expr(value),
                    Iter::Range { start, end, .. } => self.all([start, end]),
                }
            }
            // What it reads was noted for all places.
            StmtKind::Defer(e) => {
                let mut own = BitSet::default();
                Made(&mut own).expr(e);
                let own = self.own.replace(own);
                let after = std::mem::take(&mut self.after);
                self.expr(e);
                self.after = after;
                self.own = own;
            }
        }
    }

    /// A loop. `once` goes through one round of it, from what happens after the round to what happens after its start.
    fn round(&mut self, mut once: impl FnMut(&mut Self, &After)) {
        let after = self.after.clone();
        let outer = std::mem::replace(&mut self.quiet, true);
        // At the start of a round, all of what is read in later rounds may be read.
        let mut start = after.clone();
        loop {
            self.after = start.clone();
            self.loops.push((after.clone(), start.clone()));
            once(self, &after);
            self.loops.pop();
            if !start.or(&self.after) {
                break;
            }
        }
        self.quiet = outer;
        if !self.quiet {
            self.after = start.clone();
            self.loops.push((after.clone(), start.clone()));
            once(self, &after);
            self.loops.pop();
        }
        self.after = start;
    }

    /// Whether a value is that of a variable, a state, or a part of one.
    fn is_place(&self, value: &Expr) -> bool {
        match &value.kind {
            ExprKind::Local(_) | ExprKind::Cell(_) => true,
            ExprKind::Field(of, _) => self.is_place(of),
            ExprKind::Call(func, _, values) if self.lang.list_at == Some(*func) => {
                self.is_place(&values[0])
            }
            _ => false,
        }
    }

    /// The positions in a place.
    fn steps(&mut self, place: &Place) {
        for step in place.path.iter().rev() {
            match step {
                PlaceStep::Field(_) => {}
                PlaceStep::Index(e) | PlaceStep::Key(e) => self.expr(e),
            }
        }
    }

    /// A variable gets a new value, so the old one isn't read after this.
    fn set(&mut self, local: LocalId) {
        self.after.live.remove(local.0 as usize);
    }

    /// Something in a place changes. If that is all that is done, the place isn't read for it.
    fn changed(&mut self, place: &Place, span: Span, is_all: bool) {
        match place.root {
            PlaceRoot::Local(local) => {
                let i = local.0 as usize;
                if !is_all {
                    self.after.live.insert(i);
                } else if !self.quiet
                    && self.own.as_ref().is_none_or(|own| own.contains(i))
                    && !self.after.live.contains(i)
                    && !self.always.contains(i)
                    && !self.lost.iter().any(|(known, _)| *known == local)
                {
                    self.lost.push((local, span));
                }
            }
            PlaceRoot::Cell(_) => {
                if !self.quiet
                    && self.watched.is_some_and(|w| w.is_changed_by(place))
                    && let Some(wait) = self.after.wait
                {
                    self.restarts.push(Restart { span, wait });
                }
            }
        }
    }
}

/// The call in `let result = copy.pop()`, which starts what `xs?.pop()` does when there is something to change.
fn result_of_change(stmts: &[Stmt]) -> Option<Span> {
    stmts.iter().find_map(|stmt| match &stmt.kind {
        StmtKind::Let(_, value) if matches!(value.kind, ExprKind::CallMut(..)) => Some(value.span),
        _ => None,
    })
}

/// Collects the variables that are read.
struct Reads<'s>(&'s mut BitSet);

impl Visitor for Reads<'_> {
    fn local(&mut self, id: &LocalId) {
        self.0.insert(id.0 as usize);
    }
}

/// Whether a pattern has names.
struct Names(bool);

impl Visitor for Names {
    fn local(&mut self, _: &LocalId) {
        self.0 = true;
    }
}

/// Collects the code after each `defer`, and the variables that it reads, except for its own.
struct Defers<'s> {
    reads: &'s mut BitSet,
    code: Vec<Expr>,
}

impl Visitor for Defers<'_> {
    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::Defer(e) = &stmt.kind {
            let mut found = BitSet::default();
            Reads(&mut found).expr(e);
            let mut own = BitSet::default();
            Made(&mut own).expr(e);
            for local in own.iter() {
                found.remove(local);
            }
            self.reads.union_with(&found);
            self.code.push(e.clone());
            return;
        }
        read::walk_stmt(self, stmt);
    }
}

/// Collects the variables that code makes with `var`.
struct Made<'s>(&'s mut BitSet);

impl Visitor for Made<'_> {
    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::Let(local, _) = &stmt.kind {
            self.0.insert(local.0 as usize);
        }
        read::walk_stmt(self, stmt);
    }
}

/// Whether something in the code was reported.
fn has_errors(code: &Expr) -> bool {
    let mut found = false;
    each_expr(code, &mut |e| found |= matches!(e.kind, ExprKind::Error));
    found
}
