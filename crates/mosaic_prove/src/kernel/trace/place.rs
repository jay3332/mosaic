//! Reading and changing parts of locals.

use std::rc::Rc;

use mosaic_ir::{Expr, FuncId, Place, PlaceRoot, PlaceStep};

use super::{Locals, Result, Tracer};
use crate::kernel::op::Id;
use crate::kernel::value::Value;

/// A step of a path with its position or key known.
#[derive(Clone, Debug)]
pub(super) enum Step {
    Field(usize),
    Index(Id),
    Key(Value),
}

impl Tracer<'_> {
    /// Evaluates the positions and keys of a place.
    pub(super) fn path(&mut self, place: &Place, locals: &mut Locals) -> Result<Vec<Step>> {
        let mut steps = Vec::with_capacity(place.path.len());
        for step in &place.path {
            steps.push(match step {
                PlaceStep::Field(i) => Step::Field(*i as usize),
                PlaceStep::Index(e) => Step::Index(self.truth(e, locals)?),
                PlaceStep::Key(e) => Step::Key(self.expr(e, locals)?),
            });
        }
        Ok(steps)
    }

    fn root(&mut self, place: &Place) -> Result<usize> {
        match place.root {
            PlaceRoot::Local(id) => Ok(id.0 as usize),
            PlaceRoot::Cell(_) => Err(self.gap("a value of a component")),
        }
    }

    pub(super) fn read(&mut self, place: &Place, path: &[Step], locals: &Locals) -> Result {
        let root = self.root(place)?;
        let Some(mut value) = locals[root].clone() else {
            return Err(self.gap("a choice between lists or texts of different lengths"));
        };
        for step in path {
            value = match (step, &value) {
                (Step::Field(i), Value::Parts(parts)) => parts[*i].clone(),
                (Step::Index(at), Value::List(items)) => self.item(items, *at)?,
                (Step::Key(key), Value::Map(entries)) => {
                    match self.find(entries.iter().map(|(k, _)| k), key)? {
                        Some(at) => entries[at].1.clone(),
                        None => return Err(self.gap("a part of a map that isn't there")),
                    }
                }
                _ => return Err(self.gap("a part of something that isn't followed")),
            };
        }
        Ok(value)
    }

    /// Puts a value into a place.
    pub(super) fn write(
        &mut self,
        place: &Place,
        path: &[Step],
        value: Value,
        locals: &mut Locals,
    ) -> Result<()> {
        let root = self.root(place)?;
        if path.is_empty() {
            locals[root] = Some(value);
            return Ok(());
        }
        // Taken out, so that it can be changed without a copy.
        let Some(mut whole) = locals[root].take() else {
            return Err(self.gap("a choice between lists or texts of different lengths"));
        };
        self.put(&mut whole, path, value)?;
        locals[root] = Some(whole);
        Ok(())
    }

    fn put(&mut self, target: &mut Value, path: &[Step], value: Value) -> Result<()> {
        let Some((step, rest)) = path.split_first() else {
            *target = value;
            return Ok(());
        };
        match (step, target) {
            (Step::Field(i), Value::Parts(parts)) => {
                self.put(&mut Rc::make_mut(parts)[*i], rest, value)
            }
            (Step::Index(at), Value::List(items)) => {
                self.stop_outside(*at, items.len())?;
                if Rc::strong_count(items) > 1 {
                    self.work(items.len())?;
                }
                let items = Rc::make_mut(items);
                if let Some(at) = self.g.known_int(*at) {
                    return self.put(&mut items[at as usize], rest, value);
                }
                for (i, item) in items.iter_mut().enumerate() {
                    self.step()?;
                    let mut changed = item.clone();
                    self.put(&mut changed, rest, value.clone())?;
                    let i = self.g.int(i as i128);
                    let is_here = self.g.eq(*at, i);
                    *item = self.select(is_here, &changed, item)?;
                }
                Ok(())
            }
            (Step::Key(key), Value::Map(entries)) => {
                let known = self.find(entries.iter().map(|(k, _)| k), key)?;
                let entries = Rc::make_mut(entries);
                match known {
                    Some(at) => self.put(&mut entries[at].1, rest, value),
                    None if rest.is_empty() => {
                        entries.push((key.clone(), value));
                        Ok(())
                    }
                    None => Err(self.gap("a part of a map that isn't there")),
                }
            }
            _ => Err(self.gap("a part of something that isn't followed")),
        }
    }

    /// The program stops if a position isn't in a list.
    pub(super) fn stop_outside(&mut self, at: Id, count: usize) -> Result<()> {
        let outside = match count {
            0 => self.g.truth(true),
            _ => self.g.is_outside(at, (0, count as i128 - 1)),
        };
        self.stop_if(outside, || "a position that is out of range".into())
    }

    /// The item at a position.
    pub(super) fn item(&mut self, items: &Rc<Vec<Value>>, at: Id) -> Result {
        self.stop_outside(at, items.len())?;
        self.pick(items, at)
    }

    /// The item at a position that is in range.
    pub(super) fn pick(&mut self, items: &[Value], at: Id) -> Result {
        if let Some(at) = self.g.known_int(at) {
            return Ok(items[at as usize].clone());
        }
        let known = |value: &Value| match value {
            Value::Num(id) => self.g.known_int(*id),
            _ => None,
        };
        let numbers: Option<Vec<i128>> = items.iter().map(known).collect();
        if let Some(numbers) = numbers {
            let table = self.g.table(numbers);
            return Ok(Value::Num(
                self.g.push(crate::kernel::op::Op::Item(table, at)),
            ));
        }
        let (least, most) = self.g.bounds(at);
        let last = most.clamp(0, items.len() as i128 - 1) as usize;
        let first = least.clamp(0, last as i128) as usize;
        self.work(last - first)?;
        let mut result = items[last].clone();
        for i in (first..last).rev() {
            let position = self.g.int(i as i128);
            let is_here = self.g.eq(at, position);
            result = self.select(is_here, &items[i], &result)?;
        }
        Ok(result)
    }

    pub(super) fn call_mut(
        &mut self,
        id: FuncId,
        place: &Place,
        args: &[Expr],
        locals: &mut Locals,
    ) -> Result {
        let path = self.path(place, locals)?;
        let args = self.all(args, locals)?;
        let this = self.read(place, &path, locals)?;
        // Whoever changes the value shouldn't have to copy it.
        if path.is_empty() {
            let root = self.root(place)?;
            locals[root] = None;
        }
        let mut all = vec![this];
        all.extend(args);
        let (result, this) = self.call_with(id, &[], all)?;
        match this {
            Some(this) => self.write(place, &path, this, locals)?,
            None => return Err(self.gap("a function that changes its first argument")),
        }
        Ok(result)
    }
}
