//! Statements and patterns while compiling.

use super::ops::pattern_const;
use super::{Eval, Locals, Result, Stop, bind};
use crate::opt::value::Value;
use crate::{BinaryOp, Expr, Iter, Pattern, PatternVar, Stmt, StmtKind};

impl Eval<'_> {
    /// Runs the statements of a block, then evaluates its value, then does what it has deferred, the last first.
    pub(super) fn block(
        &mut self,
        stmts: &[Stmt],
        value: Option<&Expr>,
        locals: &mut Locals,
    ) -> Result {
        let mut deferred = Vec::new();
        let result = self.in_block(stmts, value, &mut deferred, locals);
        if !matches!(result, Err(Stop::Unknown | Stop::Trap)) {
            while let Some(later) = deferred.pop() {
                self.expr(later, locals)?;
            }
        }
        result
    }

    fn in_block<'e>(
        &mut self,
        stmts: &'e [Stmt],
        value: Option<&Expr>,
        deferred: &mut Vec<&'e Expr>,
        locals: &mut Locals,
    ) -> Result {
        for stmt in stmts {
            if let StmtKind::Defer(later) = &stmt.kind {
                deferred.push(later);
            } else {
                self.stmt(stmt, locals)?;
            }
        }
        value.map_or(Ok(Value::Void), |value| self.expr(value, locals))
    }

    fn stmt(&mut self, s: &Stmt, locals: &mut Locals) -> Result<()> {
        match &s.kind {
            StmtKind::Let(id, value) => {
                let value = self.expr(value, locals)?;
                bind(locals, *id, value);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                let value = self.expr(value, locals)?;
                if !self.pattern(pattern, &value, locals)? {
                    if let Some(or_else) = or_else {
                        self.expr(or_else, locals)?;
                    }
                    return Err(Stop::Unknown);
                }
            }
            StmtKind::Assign(place, value) => {
                let path = self.path(place, locals)?;
                let value = self.expr(value, locals)?;
                *self.target(place, &path, true, locals)? = value;
            }
            StmtKind::AssignOp(op, place, value) => {
                let path = self.path(place, locals)?;
                let old = self.target(place, &path, false, locals)?.clone();
                let right = self.expr(value, locals)?;
                let new = self.binary(*op, place.ty, &old, &right);
                let new = self.or_skipped(new);
                if let Err(Stop::Trap) = new {
                    self.trap.push(s.span);
                }
                let new = new?;
                *self.target(place, &path, false, locals)? = new;
            }
            StmtKind::Expr(e) => {
                self.expr(e, locals)?;
            }
            StmtKind::Return(value) => {
                let value = match value {
                    Some(value) => self.expr(value, locals)?,
                    None => Value::Void,
                };
                return Err(Stop::Return(value));
            }
            StmtKind::Break => return Err(Stop::Break),
            StmtKind::Continue => return Err(Stop::Continue),
            StmtKind::While(cond, body) => {
                while self.truth(cond, locals)? {
                    if !self.loop_body(body, locals)? {
                        break;
                    }
                }
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => self.each(pattern, iter, body, locals)?,
            // A test that fails ends there.
            StmtKind::Expect(e) => {
                if !self.truth(e, locals)? {
                    return Err(Stop::Trap);
                }
            }
            // A block knows what to do with those that it defers.
            StmtKind::Defer(_) => return Err(Stop::Unknown),
        }
        Ok(())
    }

    /// Runs the body of a loop once. False after `break`.
    fn loop_body(&mut self, body: &Expr, locals: &mut Locals) -> Result<bool> {
        self.round()?;
        match self.expr(body, locals) {
            Ok(_) | Err(Stop::Continue) => Ok(true),
            Err(Stop::Break) => Ok(false),
            Err(other) => Err(other),
        }
    }

    fn each(
        &mut self,
        pattern: &Pattern,
        iter: &Iter,
        body: &Expr,
        locals: &mut Locals,
    ) -> Result<()> {
        let run = |eval: &mut Self, item: Value, locals: &mut Locals| {
            if !eval.pattern(pattern, &item, locals)? {
                return Err(Stop::Unknown);
            }
            eval.loop_body(body, locals)
        };
        match iter {
            Iter::Range {
                start,
                end,
                exclusive,
            } => {
                let (Value::Int(start), Value::Int(end)) =
                    (self.expr(start, locals)?, self.expr(end, locals)?)
                else {
                    return Err(Stop::Unknown);
                };
                let mut at = start;
                while at < end || (at == end && !exclusive) {
                    if !run(self, Value::Int(at), locals)? {
                        break;
                    }
                    at += 1;
                }
            }
            Iter::Value(value) => {
                let items = self.expr(value, locals)?.items().ok_or(Stop::Unknown)?;
                self.go_through(items.len())?;
                for item in items {
                    if !run(self, item, locals)? {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    /// Tests a pattern and sets the names in it.
    pub fn pattern(&mut self, p: &Pattern, value: &Value, locals: &mut Locals) -> Result<bool> {
        self.work(1)?;
        Ok(match (p, value) {
            (Pattern::Any, _) => true,
            (Pattern::Bind(PatternVar::Local(id)), value) => {
                bind(locals, *id, value.clone());
                true
            }
            (Pattern::Bind(PatternVar::Cell(id)), value) => {
                let bound = self.bound.as_mut().ok_or(Stop::Unknown)?;
                bound.push((*id, value.clone()));
                true
            }
            (Pattern::Const(_), Value::Skipped) => return Err(Stop::Unknown),
            (Pattern::Const(c), value) => {
                let constant = pattern_const(c)?;
                value.equals(&constant)
            }
            (Pattern::Range(low, high, exclusive), value) => {
                let below = if *exclusive {
                    BinaryOp::Lt
                } else {
                    BinaryOp::Le
                };
                let low = Value::compares(BinaryOp::Le, &pattern_const(low)?, value);
                let high = Value::compares(below, value, &pattern_const(high)?);
                low.zip(high).map(|(a, b)| a && b).ok_or(Stop::Unknown)?
            }
            (Pattern::Variant(case, parts), Value::Variant(actual, values)) => {
                case == actual && self.patterns(parts, values, locals)?
            }
            (Pattern::None, Value::None) => true,
            (Pattern::None, Value::Some(_)) | (Pattern::Some(_), Value::None) => false,
            (Pattern::Some(part), Value::Some(value)) => self.pattern(part, value, locals)?,
            (Pattern::Tuple(parts), Value::Parts(values)) => {
                self.patterns(parts, values, locals)?
            }
            // It always has these parts.
            (Pattern::Tuple(parts), Value::Skipped) => {
                let values = vec![Value::Skipped; parts.len()];
                self.patterns(parts, &values, locals)?
            }
            (Pattern::Or(parts), value) => {
                for part in parts {
                    if self.pattern(part, value, locals)? {
                        return Ok(true);
                    }
                }
                false
            }
            _ => return Err(Stop::Unknown),
        })
    }

    fn patterns(&mut self, ps: &[Pattern], values: &[Value], locals: &mut Locals) -> Result<bool> {
        for (p, value) in ps.iter().zip(values) {
            if !self.pattern(p, value, locals)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
