//! Statements and loops.

use std::rc::Rc;

use mosaic_ir::{BinaryOp, Expr, Iter, Pattern, Stmt, StmtKind};

use super::reach::Reached;
use super::{Locals, Result, Tracer};
use crate::kernel::op::Id;
use crate::kernel::value::Value;

/// After this many rounds of a loop, it is worth looking whether there can be more.
const LOOK: usize = 8;

impl Tracer<'_> {
    pub(super) fn stmt(&mut self, s: &Stmt, locals: &mut Locals) -> Result<()> {
        let outer = std::mem::replace(&mut self.span, s.span);
        let result = self.run_stmt(s, locals);
        self.span = outer;
        result
    }

    fn run_stmt(&mut self, s: &Stmt, locals: &mut Locals) -> Result<()> {
        match &s.kind {
            StmtKind::Let(id, value) => {
                locals[id.0 as usize] = Some(self.expr(value, locals)?);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                let value = self.expr(value, locals)?;
                let matches = self.pattern(pattern, &value, locals)?;
                self.either(
                    matches,
                    locals,
                    |_, _| Ok(Value::Void),
                    |t, locals| {
                        let result = match or_else {
                            Some(or_else) => t.expr(or_else, locals),
                            None => Ok(Value::Void),
                        };
                        Err(t.must_leave(result))
                    },
                )?;
            }
            StmtKind::Assign(place, value) => {
                let path = self.path(place, locals)?;
                let value = self.expr(value, locals)?;
                self.write(place, &path, value, locals)?;
            }
            StmtKind::AssignOp(op, place, value) => {
                let path = self.path(place, locals)?;
                let old = self.read(place, &path, locals)?;
                let right = self.expr(value, locals)?;
                let new = self.binary(*op, place.ty, &old, &right)?;
                self.write(place, &path, new, locals)?;
            }
            StmtKind::Expr(e) => {
                self.expr(e, locals)?;
            }
            StmtKind::Return(value) => {
                let value = match value {
                    Some(value) => self.expr(value, locals)?,
                    None => Value::Void,
                };
                let yes = self.g.truth(true);
                let result = self.return_if(yes, value, locals);
                return Err(self.must_leave(result));
            }
            StmtKind::Break => {
                self.scope.broken.push((self.scope.path, locals.clone()));
                return Err(self.leave());
            }
            StmtKind::Continue => {
                self.scope.skipped.push((self.scope.path, locals.clone()));
                return Err(self.leave());
            }
            StmtKind::While(cond, body) => {
                self.rounds(locals, body, |t, _, locals| {
                    Ok(Some(t.truth(cond, locals)?))
                })?;
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => self.each(pattern, iter, body, locals)?,
            StmtKind::Defer(_) => return Err(self.gap("`defer`")),
            StmtKind::Expect(_) => return Err(self.gap("`expect`")),
        }
        Ok(())
    }

    fn each(
        &mut self,
        pattern: &Pattern,
        iter: &Iter,
        body: &Expr,
        locals: &mut Locals,
    ) -> Result<()> {
        match iter {
            Iter::Range {
                start,
                end,
                exclusive,
            } => {
                let start = self.truth(start, locals)?;
                let end = self.truth(end, locals)?;
                let below = if *exclusive {
                    BinaryOp::Lt
                } else {
                    BinaryOp::Le
                };
                self.rounds(locals, body, |t, round, locals| {
                    let round = t.g.int(round as i128);
                    let at = Value::Num(t.g.add(start, round));
                    let goes_on = t.compare(below, &at, &Value::Num(end))?;
                    if !t.g.is_false(goes_on) {
                        t.bind(pattern, &at, locals)?;
                    }
                    Ok(Some(goes_on))
                })
            }
            Iter::Value(value) => {
                let items: Rc<Vec<Value>> = match self.expr(value, locals)? {
                    Value::List(items) => items,
                    Value::Str(text) => {
                        let chars = text.chars();
                        let chars = chars.map(|ch| Value::Num(self.g.int(u32::from(ch).into())));
                        Rc::new(chars.collect())
                    }
                    Value::Map(map) => {
                        let pairs = map
                            .iter()
                            .map(|(k, v)| Value::parts(vec![k.clone(), v.clone()]));
                        Rc::new(pairs.collect())
                    }
                    _ => return Err(self.gap("a loop through something else")),
                };
                self.rounds(locals, body, |t, round, locals| match items.get(round) {
                    Some(item) => {
                        t.bind(pattern, item, locals)?;
                        Ok(Some(t.g.truth(true)))
                    }
                    None => Ok(None),
                })
            }
        }
    }

    /// A pattern that always matches.
    fn bind(&mut self, pattern: &Pattern, value: &Value, locals: &mut Locals) -> Result<()> {
        let matches = self.pattern(pattern, value, locals)?;
        let fails = self.g.not(matches);
        self.gap_if(fails, "a pattern of a loop that doesn't match")
    }

    /// Runs rounds of a loop. `enter` says when a round takes place, or `None` if there is none.
    fn rounds(
        &mut self,
        locals: &mut Locals,
        body: &Expr,
        mut enter: impl FnMut(&mut Self, usize, &mut Locals) -> Result<Option<Id>>,
    ) -> Result<()> {
        let mut own = std::mem::take(locals);
        let (ends, scope) = self.scoped(|t| {
            let mut ends = Vec::new();
            // Nothing is lost when this ends early: what left the loop has been noted.
            let _: Result<()> = t.unroll(&mut own, body, &mut enter, &mut ends);
            ends
        });
        self.leave_scope(&scope.dead);
        let path = self.scope.path;
        for (when, value, first) in scope.returned {
            let here = self.g.and(path, when);
            if !self.g.is_false(here) {
                self.scope.returned.push((here, value, first));
            }
            self.narrow_path(when, false).ok();
        }
        for when in scope.dead {
            self.narrow_path(when, false).ok();
        }
        let mut all = ends;
        all.extend(scope.broken);
        let mut result = None;
        for (when, locals) in all.into_iter().rev() {
            result = Some(match result {
                None => locals,
                Some(other) => self.select_locals(when, locals, other)?,
            });
        }
        match result {
            Some(result) if !self.g.is_false(self.scope.path) => {
                *locals = result;
                Ok(())
            }
            _ => Err(self.leave()),
        }
    }

    fn unroll(
        &mut self,
        locals: &mut Locals,
        body: &Expr,
        enter: &mut impl FnMut(&mut Self, usize, &mut Locals) -> Result<Option<Id>>,
        ends: &mut Vec<(Id, Locals)>,
    ) -> Result<()> {
        let (mut uncertain, mut look) = (0, LOOK);
        for round in 0.. {
            self.step()?;
            let Some(when) = enter(self, round, locals)? else {
                ends.push((self.scope.path, std::mem::take(locals)));
                return Ok(());
            };
            if self.g.is_false(when) {
                ends.push((self.scope.path, std::mem::take(locals)));
                return Ok(());
            }
            if !self.g.is_true(when) {
                let path = self.scope.path;
                let ends_here = self.g.not(when);
                let ends_here = self.g.and(path, ends_here);
                if !self.g.is_false(ends_here) {
                    ends.push((ends_here, locals.clone()));
                }
                self.narrow_path(when, true)?;
                uncertain += 1;
                if uncertain == look {
                    look = match self.reached() {
                        // The ways out have all been noted.
                        Reached::Never => return Ok(()),
                        Reached::Yes => look + LOOK,
                        Reached::Unknown => look * 2,
                    };
                }
                if uncertain > self.limits.rounds {
                    return Err(self.gap("a loop with this many rounds"));
                }
            }
            self.round(locals, body)?;
        }
        Ok(())
    }

    /// Runs the body of a loop once.
    fn round(&mut self, locals: &mut Locals, body: &Expr) -> Result<()> {
        let (before, mark) = (self.scope.path, self.mark());
        let result = self.expr(body, locals);
        let skipped = self.scope.skipped.split_off(mark.0[3]);
        let gone = self.gone(mark, false);
        self.scope.path = before;
        self.narrow_path(gone, false)?;
        let mut state = result.is_ok().then(|| std::mem::take(locals));
        for (when, skipped) in skipped.into_iter().rev() {
            state = Some(match state {
                None => skipped,
                Some(other) => self.select_locals(when, skipped, other)?,
            });
        }
        match state {
            Some(state) => {
                *locals = state;
                Ok(())
            }
            // All ways out have been noted, though the path doesn't show it.
            None => Err(self.leave()),
        }
    }
}
