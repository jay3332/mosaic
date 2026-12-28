//! Conditions, patterns, blocks and statements.

use std::rc::Rc;

use super::places::{read, write};
use super::{Eval, Exit, Frame, Outcome};
use crate::ast::*;
use crate::value::Value;

impl Eval<'_> {
    /// Whether conditions hold. Binds their names.
    pub fn conds(&mut self, f: &mut Frame, conds: &[Cond]) -> Result<bool, Exit> {
        for cond in conds {
            let holds = match cond {
                Cond::Test(e) => self.eval(f, e)?.as_bool(),
                Cond::Let(pat, e) => {
                    let value = self.eval(f, e)?;
                    self.matches_opened(f, pat, &value)?
                }
            };
            if !holds {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Matches a pattern where an optional is opened first. Binds its names.
    pub fn matches_opened(
        &mut self,
        f: &mut Frame,
        pat: &Pat,
        value: &Value,
    ) -> Result<bool, Exit> {
        match (pat, value) {
            (Pat::Any, _) | (Pat::None, Value::None) => Ok(true),
            (Pat::Or(all), _) => {
                for one in all {
                    let count = f.vars.len();
                    if self.matches_opened(f, one, value)? {
                        return Ok(true);
                    }
                    f.vars.truncate(count);
                }
                Ok(false)
            }
            (_, Value::None) | (Pat::None, _) => Ok(false),
            (_, Value::Some(inner)) => self.matches(f, pat, inner),
            _ => self.matches(f, pat, value),
        }
    }

    /// Matches a pattern and binds its names.
    pub fn matches(&mut self, f: &mut Frame, pat: &Pat, value: &Value) -> Result<bool, Exit> {
        // A name and `_` take an optional as it is. Everything else is for what is in it, and in
        // what is in that.
        let mut value = value;
        if !matches!(pat, Pat::Any | Pat::Name(_) | Pat::None | Pat::Or(_)) {
            while let Value::Some(inner) = value {
                value = inner;
            }
            if matches!(value, Value::None) {
                return Ok(false);
            }
        }
        Ok(match pat {
            Pat::Any => true,
            Pat::Name(id) => {
                f.vars.push((*id, value.clone()));
                true
            }
            Pat::None => matches!(value, Value::None),
            Pat::Lit(e) => self.eval(f, e)?.equals(value),
            Pat::Range(a, b, closed) => {
                let a = self.eval(f, a)?;
                let b = self.eval(f, b)?;
                self.operator(Op::Le, &a, value)?.as_bool()
                    && self
                        .operator(if *closed { Op::Le } else { Op::Lt }, value, &b)?
                        .as_bool()
            }
            Pat::Case(_, case, parts) => {
                let Value::Enum(_, is, values) = value else {
                    panic!("a case for {value:?}")
                };
                if is != case {
                    return Ok(false);
                }
                for (part, value) in parts.iter().flatten().zip(values.iter()) {
                    if !self.matches(f, part, value)? {
                        return Ok(false);
                    }
                }
                true
            }
            Pat::Tuple(parts) => {
                let Value::Tuple(values) = value else {
                    panic!("a tuple for {value:?}")
                };
                for (part, value) in parts.iter().zip(values.iter()) {
                    if !self.matches(f, part, value)? {
                        return Ok(false);
                    }
                }
                true
            }
            Pat::Or(all) => {
                for one in all {
                    let count = f.vars.len();
                    if self.matches(f, one, value)? {
                        return Ok(true);
                    }
                    f.vars.truncate(count);
                }
                false
            }
        })
    }

    /// Runs a block, then its `defer`s. The value is that of its last statement, if this is an
    /// expression.
    pub fn block(&mut self, f: &mut Frame, block: &Block) -> Outcome {
        let count = f.vars.len();
        let mut defers = Vec::new();
        let result = self.statements(f, block, &mut defers);
        if !matches!(result, Err(Exit::Stop(_) | Exit::Fuel | Exit::Wait)) {
            self.run_defers(f, defers)?;
        }
        f.vars.truncate(count);
        result
    }

    /// Runs `defer`s, the last one first.
    pub fn run_defers(&mut self, f: &mut Frame, defers: Vec<&Block>) -> Result<(), Exit> {
        for block in defers.into_iter().rev() {
            self.block(f, block)?;
        }
        Ok(())
    }

    /// Runs statements, and notes the `defer`s that are reached.
    pub fn statements<'a>(
        &mut self,
        f: &mut Frame,
        block: &'a Block,
        defers: &mut Vec<&'a Block>,
    ) -> Outcome {
        let mut last = Value::Unit;
        for stmt in block {
            last = Value::Unit;
            match stmt {
                Stmt::Defer(block) => defers.push(block),
                Stmt::Expr(e) => last = self.eval(f, e)?,
                _ => self.stmt(f, stmt)?,
            }
        }
        Ok(last)
    }

    /// Runs one statement.
    pub fn stmt(&mut self, f: &mut Frame, stmt: &Stmt) -> Result<(), Exit> {
        self.step()?;
        match stmt {
            Stmt::Let {
                pat, value, other, ..
            } => {
                let value = self.eval(f, value)?;
                match other {
                    None => {
                        let does = self.matches(f, pat, &value)?;
                        assert!(does, "a pattern of `let` that doesn't match");
                    }
                    Some(other) => {
                        let count = f.vars.len();
                        if !self.matches_opened(f, pat, &value)? {
                            f.vars.truncate(count);
                            self.block(f, other)?;
                            panic!("the block after `else` goes on");
                        }
                    }
                }
            }
            Stmt::Assign(place, op, value) => {
                let steps = self.steps(f, place)?;
                // The copy of a part is taken after the new value.
                let is_late = place
                    .path
                    .iter()
                    .any(|step| matches!(step, Step::Index(e) if matches!(e.kind, Kind::Range(..))));
                let mut before = match op {
                    Some(_) if !is_late => {
                        let whole = self.root(f, place.root)?;
                        Some(read(&whole, &steps)?)
                    }
                    _ => None,
                };
                let mut value = self.eval(f, value)?;
                if op.is_some() && is_late {
                    let whole = self.root(f, place.root)?;
                    before = Some(read(&whole, &steps)?);
                }
                if let (Some(op), Some(before)) = (op, before) {
                    let result = self.operator(*op, &before, &value);
                    let result = self.paid(result)?;
                    // The result of the operator fits the place by a conversion, as for `r += 0.5`
                    // on a float.
                    value = result;
                }
                let whole = self.root(f, place.root)?;
                self.set_root(f, place.root, write(&whole, &steps, value)?)?;
            }
            Stmt::Mutate {
                on,
                name,
                args,
                into,
            } => {
                let steps = self.steps(f, on)?;
                let args = self.lib_args(f, args)?;
                let whole = self.root(f, on.root)?;
                let before = read(&whole, &steps)?;
                let (result, after) = self.library_mutating(before, name, args)?;
                let after = self.paid(Ok(after))?;
                let whole = self.root(f, on.root)?;
                self.set_root(f, on.root, write(&whole, &steps, after)?)?;
                if let Some((id, _)) = into {
                    f.vars.push((*id, result));
                }
            }
            Stmt::MutateOwn {
                on,
                func,
                args,
                into,
            } => {
                let steps = self.steps(f, on)?;
                let (mut args, lent) =
                    self.args_and_places(f, args, &self.program.funcs[*func].params)?;
                let whole = self.root(f, on.root)?;
                let before = read(&whole, &steps)?;
                self.read_lent(f, &lent, &mut args)?;
                let (func, types) = self.chosen(*func, &self.ty(f, &on.ty), Some(&before));
                let (result, after) = self.call_and_places(f, func, types, args, Some(before))?;
                let whole = self.root(f, on.root)?;
                self.set_root(
                    f,
                    on.root,
                    write(&whole, &steps, after.this.expect("self has a value"))?,
                )?;
                self.give_back(f, &lent, after.lent)?;
                if let Some((id, _)) = into {
                    f.vars.push((*id, result));
                }
            }
            Stmt::Expr(e) => {
                self.eval(f, e)?;
            }
            Stmt::Print(e) => {
                let text = self.eval(f, e)?;
                self.print(text.as_str())?;
            }
            Stmt::While(conds, body) => loop {
                self.step()?;
                let count = f.vars.len();
                let holds = self.conds(f, conds)?;
                let result = if holds {
                    self.block(f, body).map(|_| ())
                } else {
                    Err(Exit::Break)
                };
                f.vars.truncate(count);
                match result {
                    Ok(()) | Err(Exit::Continue) => {}
                    Err(Exit::Break) => break,
                    Err(other) => return Err(other),
                }
            },
            Stmt::For(pat, over, body) => {
                let items = self.items(f, over)?;
                for item in items {
                    self.step()?;
                    let count = f.vars.len();
                    let does = self.matches(f, pat, &item)?;
                    assert!(does, "a pattern of `for` that doesn't match");
                    let result = self.block(f, body);
                    f.vars.truncate(count);
                    match result {
                        Ok(_) | Err(Exit::Continue) => {}
                        Err(Exit::Break) => break,
                        Err(other) => return Err(other),
                    }
                }
            }
            Stmt::Return(None) => return Err(Exit::Return(Value::Unit)),
            Stmt::Return(Some(e)) => {
                let value = self.eval(f, e)?;
                return Err(Exit::Return(value));
            }
            Stmt::Break => return Err(Exit::Break),
            Stmt::Continue => return Err(Exit::Continue),
            Stmt::Defer(_) => panic!("a `defer` that isn't in a block"),
            Stmt::Raw(_) => return Err(Exit::Fuel),
        }
        Ok(())
    }

    /// What `for` goes through.
    pub fn items(&mut self, f: &mut Frame, over: &Expr) -> Result<Vec<Value>, Exit> {
        if let Kind::Range(a, b, closed) = &over.kind {
            let a = self.eval(f, a)?;
            let b = self.eval(f, b)?;
            return self.range(&a, &b, *closed);
        }
        Ok(match self.eval(f, over)? {
            Value::List(items) | Value::Set(items) => (*items).clone(),
            Value::Map(entries) => entries
                .iter()
                .map(|(k, v)| Value::Tuple(Rc::new(vec![k.clone(), v.clone()])))
                .collect(),
            Value::Str(text) => text.chars().map(Value::Char).collect(),
            other => panic!("for in {other:?}"),
        })
    }

    /// The way to a place, with the values of the indexes.
    pub fn steps(&mut self, f: &mut Frame, place: &Place) -> Result<Vec<Value>, Exit> {
        place
            .path
            .iter()
            .map(|step| match step {
                Step::Field(_, n) | Step::Part(n) => Ok(Value::Int(IntKind::U64, *n as i128)),
                Step::Index(e) => self.index(f, e),
            })
            .collect()
    }

    /// The value of a variable.
    pub fn root(&mut self, f: &mut Frame, root: Root) -> Outcome {
        match root {
            Root::Local(id) => Ok(f.var(id).cloned().expect("the variable exists")),
            Root::This => Ok(f
                .vars
                .iter()
                .rev()
                .find_map(|(id, v)| self.is_self(*id).then(|| v.clone()))
                .expect("self")),
            Root::State(id) => self.member(f, id),
        }
    }

    fn is_self(&self, id: Id) -> bool {
        self.program.name(id) == "self"
    }

    /// Gives a variable another value.
    pub fn set_root(&mut self, f: &mut Frame, root: Root, value: Value) -> Result<(), Exit> {
        let program = self.program;
        let var = match root {
            Root::State(id) => return self.set_member(f, id, value),
            Root::Local(id) => f.vars.iter_mut().rev().find(|(name, _)| *name == id),
            Root::This => f
                .vars
                .iter_mut()
                .rev()
                .find(|(name, _)| program.name(*name) == "self"),
        };
        var.expect("the variable exists").1 = value;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Kind, Program, Root};

    #[test]
    fn a_text_that_doubles_again_and_again_ends() {
        let program = Program::empty();
        let mut eval = Eval::new(&program, 300_000);
        let mut frame = Frame::default();
        frame.vars.push((1, Value::text("ab")));
        let place = Place {
            root: Root::Local(1),
            path: Vec::new(),
            ty: Type::Str,
        };
        let value = Expr {
            kind: Kind::Var(1),
            ty: Type::Str,
        };
        // Without a limit, this would be 128 GB.
        let block = vec![Stmt::Assign(place, Some(Op::Add), value); 36];
        assert!(matches!(eval.block(&mut frame, &block), Err(Exit::Fuel)));
    }
}
