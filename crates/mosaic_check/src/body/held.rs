//! States that are read before an `await` and written after it, in one assignment.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::visit::{Visitor, each_expr, read};
use mosaic_ir::{Expr, ExprKind, FuncBody, Place, PlaceRoot, PlaceStep, Ty};
use mosaic_syntax::ast;

use super::Body;

/// A value that waits while it holds what was read before.
struct Held {
    /// Where the state is read.
    read: Span,
    /// The `await`, with what it waits for.
    wait: Span,
    /// No choice is in the way, so this can be waited for on a line of its own.
    always: bool,
}

impl<'a> Body<'_, 'a> {
    /// Warns about `total += await …`, which writes what `total` was before the wait and forgets what happened since.
    /// The place is in a state, or in what a `?.` has found in one.
    pub(super) fn held_over_wait(
        &mut self,
        place: &Place,
        target: &'a ast::Expr,
        op: Option<ast::BinaryOp>,
        value: &'a ast::Expr,
        found: &Expr,
        span: Span,
    ) {
        let fields = place.path.iter().map_while(|step| match step {
            PlaceStep::Field(field) => Some(*field),
            _ => None,
        });
        let written = (place.root, fields.collect::<Vec<_>>());
        // A variable that only this code writes is the right place for what goes to the background and comes back.
        if matches!(place.root, PlaceRoot::Cell(_))
            && let Some((read, wait)) = self.read_in_work(found, &written)
        {
            self.old_value_of_work(read, wait, place);
            return;
        }
        let Some(held) = held_in(found, &written, true) else {
            return;
        };
        let read = if op.is_some() { target.span } else { held.read };
        let name = self.c.text(read).to_owned();
        let mut diagnostic = Diagnostic::warning(
            "async.old_value",
            read,
            format!(
                "`{name}` is read here, before the `await`, so what changes it while this waits is lost"
            ),
        )
        .label(held.wait, "this waits");
        // With an operator, all of the right side can be found before the state is read.
        let first = match op {
            Some(_) => Some(value.span),
            None if held.always => Some(held.wait),
            None => None,
        };
        if let Some(first) = first {
            let given = self.name_for(first, span);
            let edits = self.name_first(span, first, &given);
            let title = format!("wait first, and then read `{name}`");
            diagnostic = diagnostic.fix_edits(FixStatus::Likely, title, edits);
        } else {
            diagnostic = diagnostic.note(format!(
                "wait first, on a line of its own, and then read `{name}`: `let result = await …`"
            ));
        }
        self.report(diagnostic);
    }

    /// Where a work that a value waits for reads a state, and the `await`.
    fn read_in_work(
        &self,
        value: &Expr,
        state: &(PlaceRoot, Vec<u32>),
    ) -> Option<(Span, Span)> {
        let mut found = None;
        each_expr(value, &mut |e| {
            let ExprKind::Await(task) = &e.kind else {
                return;
            };
            let tasks = match &task.kind {
                ExprKind::Tuple(tasks) => tasks.as_slice(),
                _ => std::slice::from_ref(&**task),
            };
            for task in tasks {
                if found.is_none()
                    && let ExprKind::Background(work, _) = &task.kind
                    && let FuncBody::Expr(code) = &self.c.program.funcs[*work].body
                {
                    found = read_in(code, state).map(|read| (read, e.span));
                }
            }
        });
        found
    }

    /// `light = await in_background(() => light.further(…))`
    fn old_value_of_work(&mut self, read: Span, wait: Span, place: &Place) {
        let name = self.c.text(read).to_owned();
        let diagnostic = Diagnostic::warning(
            "async.old_value",
            read,
            format!("`{name}` may have changed while this ran, and that is lost"),
        )
        .label(wait, "this waits")
        .note(format!(
            "keep it in a `var`, and give `{name}` its value from there"
        ));
        let ty = self.c.underlying(place.ty);
        self.report(if matches!(self.c.kind(ty), Ty::List(_)) {
            diagnostic.note(format!(
                "or let the work give only what is new, and add it here: `{name}.append(more)`"
            ))
        } else {
            diagnostic
        });
    }

    /// A name that nothing here has yet, for what is waited for in a statement.
    fn name_for(&mut self, value: Span, statement: Span) -> String {
        let text = self.c.text(value);
        let first = if text.contains("clock.frame()") {
            "passed"
        } else {
            "result"
        };
        let mut name = first.to_owned();
        let mut count = 2;
        while self.is_known(Symbol::new(&name)) || self.is_given(&name, statement) {
            name = format!("{first}{count}");
            count += 1;
        }
        name
    }

    /// Whether a name is given later in the block of a statement, or by the fix of another one.
    fn is_given(&self, name: &str, statement: Span) -> bool {
        let start = format!("let {name} =");
        let fixes = self.c.diagnostics.iter().flat_map(|d| &d.fixes);
        let mut edits = fixes.flat_map(|fix| &fix.edits);
        if edits.any(|e| e.span.file == statement.file && e.text.contains(&start)) {
            return true;
        }
        let text = &self.c.project.sources.file(statement.file).text;
        let mut depth = 0;
        let rest = text[statement.end as usize..].split_inclusive(['{', '}']);
        for part in rest {
            if depth == 0 && (part.contains(&start) || part.contains(&format!("var {name} ="))) {
                return true;
            }
            depth += if part.ends_with('{') { 1 } else { -1 };
            if depth < 0 {
                return false;
            }
        }
        false
    }

    /// The edits that put a part of a statement on a line of its own before it, with a name.
    fn name_first(&self, statement: Span, part: Span, name: &str) -> Vec<Edit> {
        let text = &self.c.project.sources.file(statement.file).text;
        let before = &text[..statement.start as usize];
        let line = before.rfind('\n').map_or(0, |at| at + 1);
        let start = format!("let {name} = {}", self.c.text(part));
        let edit = |span: Span, text: String| Edit { span, text };
        let mut edits = Vec::new();
        let is_bare = before.trim_end().ends_with("=>");
        if is_bare {
            edits.push(edit(statement.at_start(), format!("{{ {start}; ")));
        } else if before[line..].trim().is_empty() {
            let indent = &before[line..];
            edits.push(edit(statement.at_start(), format!("{start}\n{indent}")));
        } else {
            edits.push(edit(statement.at_start(), format!("{start}; ")));
        }
        edits.push(edit(part, name.to_owned()));
        if is_bare {
            edits.push(edit(statement.at_end(), " }".to_owned()));
        }
        edits
    }
}

/// Finds a state that is read for a value and held while the rest of the value is waited for. `always` says whether this
/// part of the value is always evaluated.
fn held_in(e: &Expr, state: &(PlaceRoot, Vec<u32>), always: bool) -> Option<Held> {
    let one = |e: &Expr, always| held_in(e, state, always);
    let mut parts: Vec<&Expr> = Vec::new();
    match &e.kind {
        // Of these, only the result goes on, and not what was read to choose it.
        ExprKind::If(cond, then, other) => {
            return one(cond, always)
                .or_else(|| one(then, false))
                .or_else(|| one(other.as_ref()?, false));
        }
        ExprKind::Match(of, arms) => {
            return one(of, always).or_else(|| arms.iter().find_map(|arm| one(&arm.body, false)));
        }
        ExprKind::Block(_, Some(value)) => return one(value, false),
        ExprKind::And(a, b) | ExprKind::Or(a, b) => {
            return one(a, always).or_else(|| one(b, false));
        }
        ExprKind::Field(a, _)
        | ExprKind::Convert(_, a)
        | ExprKind::Unary(_, a)
        | ExprKind::Some(a)
        | ExprKind::Await(a)
        | ExprKind::CheckRefined(_, a)
        | ExprKind::Json(_, a)
        | ExprKind::Is(a, _)
        | ExprKind::Try { value: a, .. } => return one(a, always),
        ExprKind::Binary(_, a, b) => parts.extend([&**a, &**b]),
        ExprKind::Struct(all)
        | ExprKind::Tuple(all)
        | ExprKind::Variant(_, all)
        | ExprKind::List(all)
        | ExprKind::Concat(all)
        | ExprKind::Call(_, _, all)
        | ExprKind::CallTrait { values: all, .. }
        | ExprKind::CallService(_, _, all) => parts.extend(all),
        ExprKind::CallValue(func, all) => {
            parts.push(func);
            parts.extend(all);
        }
        ExprKind::Map(all) => parts.extend(all.iter().flat_map(|(k, v)| [k, v])),
        _ => return None,
    }
    let mut read = None;
    for part in parts {
        if let Some(read) = read
            && let Some((wait, is_always)) = wait_in(part)
        {
            return Some(Held {
                read,
                wait,
                always: always && is_always,
            });
        }
        if let Some(held) = one(part, always) {
            return Some(held);
        }
        read = read.or_else(|| read_in(part, state));
    }
    None
}

/// The first `await` in a value, and whether nothing before it chooses.
fn wait_in(e: &Expr) -> Option<(Span, bool)> {
    let mut found = None;
    let mut choices = 0;
    each_expr(e, &mut |e| match e.kind {
        ExprKind::Await(_) if found.is_none() => found = Some((e.span, choices == 0)),
        ExprKind::If(..)
        | ExprKind::Match(..)
        | ExprKind::And(..)
        | ExprKind::Or(..)
        | ExprKind::Block(..)
            if found.is_none() =>
        {
            choices += 1;
        }
        _ => {}
    });
    found
}

/// Where a value reads a state, or a part of it that contains the written one or is in it.
fn read_in(e: &Expr, state: &(PlaceRoot, Vec<u32>)) -> Option<Span> {
    struct Reads<'s> {
        state: &'s (PlaceRoot, Vec<u32>),
        found: Option<Span>,
    }
    impl Visitor for Reads<'_> {
        fn expr(&mut self, e: &Expr) {
            match path_of(e) {
                // `form.name` doesn't lose a change of `form.age`.
                Some((root, fields)) => {
                    let same = fields.iter().zip(&self.state.1).all(|(a, b)| a == b);
                    if self.found.is_none() && root == self.state.0 && same {
                        self.found = Some(e.span);
                    }
                }
                None => read::walk_expr(self, e),
            }
        }
    }
    let mut reads = Reads { state, found: None };
    reads.expr(e);
    reads.found
}

/// The state that a value is or is in, and the fields that lead to it.
fn path_of(e: &Expr) -> Option<(PlaceRoot, Vec<u32>)> {
    match &e.kind {
        ExprKind::Cell(cell) => Some((PlaceRoot::Cell(*cell), Vec::new())),
        ExprKind::Local(local) => Some((PlaceRoot::Local(*local), Vec::new())),
        ExprKind::Field(of, field) => {
            let (root, mut fields) = path_of(of)?;
            fields.push(*field);
            Some((root, fields))
        }
        _ => None,
    }
}
