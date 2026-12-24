//! Places that can be assigned to.

use std::rc::Rc;

use mosaic_ir::{Place, PlaceRoot, PlaceStep, Ty, TyId};
use mosaic_solver::{Formula, Term};

use super::{Frame, Machine};
use crate::math::{is_false, is_true};
use crate::value::{Choice, List, Value};

/// A step into a value, with its position or key already computed.
#[derive(Clone, Debug)]
pub(super) enum Step {
    /// A field.
    Field(usize),
    /// A position in a list.
    Index(Term),
    /// A key of a map.
    Key(Value),
}

impl Machine<'_> {
    /// Computes positions and keys, in order.
    pub(super) fn path_of(&mut self, place: &Place, frame: &mut Frame) -> Vec<Step> {
        let mut steps = Vec::new();
        for step in &place.path {
            steps.push(match step {
                PlaceStep::Field(index) => Step::Field(*index as usize),
                PlaceStep::Index(e) => {
                    let value = self.expr(e, frame);
                    Step::Index(self.num(&value))
                }
                PlaceStep::Key(e) => Step::Key(self.expr(e, frame)),
            });
        }
        steps
    }

    /// The value at a place.
    pub(super) fn read_place(
        &mut self,
        place: &Place,
        steps: &[Step],
        frame: &mut Frame,
    ) -> Value {
        let mut value = self.root_value(place.root, frame);
        let mut ty = self.root_ty(place, frame);
        for step in steps {
            let inner = self.step_ty(ty, step);
            value = match step {
                Step::Field(index) => self.part(&value, *index, inner),
                Step::Index(at) => self.at(&value, at, inner),
                Step::Key(key) => self.map_at(&value, key, inner),
            };
            ty = inner;
        }
        value
    }

    fn root_ty(&self, place: &Place, frame: &Frame) -> TyId {
        if place.path.is_empty() {
            return place.ty;
        }
        match (place.root, &frame.scope) {
            (PlaceRoot::Cell(id), Some(scope)) => {
                self.program.comps[scope.instance().comp].cells[id].ty
            }
            // Only looked at where a value isn't known, and then only for its items.
            _ => mosaic_ir::TypeTable::ERROR,
        }
    }

    fn step_ty(&self, ty: TyId, step: &Step) -> TyId {
        let mut ty = ty;
        while let Ty::Refined(id) = self.program.types.get(ty) {
            ty = self.program.refined[*id].base;
        }
        match (self.program.types.get(ty), step) {
            (Ty::Struct(id, _), Step::Field(index)) => self.program.structs[*id].fields[*index].ty,
            (Ty::Tuple(items), Step::Field(index)) => items[*index],
            (Ty::List(item), Step::Index(_)) => *item,
            _ => mosaic_ir::TypeTable::ERROR,
        }
    }

    /// The item at a position. The program stops if there is none.
    pub(super) fn at(&mut self, list: &Value, at: &Term, ty: TyId) -> Value {
        self.check_position(list, at);
        self.item_at(list, at, ty)
    }

    fn check_position(&mut self, list: &Value, at: &Term) {
        let count = self.count(list);
        let inside = self.g.cx.le(&Term::zero(), at) & self.g.cx.lt(at, &count);
        self.stop_if(!inside, "this position is out of range");
    }

    /// Runs `f` for the case that a condition holds.
    pub(crate) fn under<T>(&mut self, when: &Formula, f: impl FnOnce(&mut Self) -> T) -> T {
        let inner = self.path.clone() & when;
        let path = std::mem::replace(&mut self.path, inner);
        let result = f(self);
        self.path = path;
        result
    }

    /// The item at a position that is in the list, or anything if it isn't.
    pub(crate) fn item_at(&mut self, list: &Value, at: &Term, ty: TyId) -> Value {
        match self.settle(list) {
            Value::List(List::Known(items)) => {
                if let Some(at) = at.as_constant() {
                    let at = at.to_i64().and_then(|at| usize::try_from(at).ok());
                    return at.and_then(|at| items.get(at).cloned()).unwrap_or(Value::Void);
                }
                let mut result = Value::Void;
                for (i, item) in items.iter().enumerate().rev() {
                    let here = self.g.cx.eq(at, &(i as i64).into());
                    if !is_false(&here) {
                        result = self.join(&here, item.clone(), result);
                    }
                }
                result
            }
            Value::List(List::Unknown(list)) => self.item_of(&list, at),
            Value::Nodes(nodes) => self.node_at(&nodes, at),
            Value::Either(both) => {
                let a = self.item_at(&both.then, at, ty);
                let b = self.item_at(&both.otherwise, at, ty);
                self.join(&both.when, a, b)
            }
            _ => self.any("an item of a value of an unknown type", ty),
        }
    }

    /// Changes the value at a place.
    pub(super) fn write_place(
        &mut self,
        place: &Place,
        steps: &[Step],
        value: Value,
        frame: &mut Frame,
    ) {
        let value = if steps.is_empty() {
            value
        } else {
            let old = self.root_value(place.root, frame);
            self.changed(&old, steps, value)
        };
        match place.root {
            PlaceRoot::Local(id) => frame.set(id, value),
            PlaceRoot::Cell(id) => {
                if let Some(scope) = frame.scope.clone() {
                    self.write_cell(&scope, id, value);
                }
            }
        }
    }

    /// `old` with the value at the end of some steps replaced.
    fn changed(&mut self, old: &Value, steps: &[Step], value: Value) -> Value {
        let Some((step, rest)) = steps.split_first() else {
            return value;
        };
        let old = self.settle(old);
        match (step, &old) {
            (_, Value::Either(both)) => {
                let then = self.under(&both.when, |m| m.changed(&both.then, steps, value.clone()));
                let otherwise = self.under(&!&both.when, |m| {
                    m.changed(&both.otherwise, steps, value)
                });
                Value::Either(Rc::new(Choice {
                    when: both.when.clone(),
                    then,
                    otherwise,
                    joined: std::cell::OnceCell::new(),
                }))
            }
            (Step::Field(index), Value::Parts(parts)) if *index < parts.len() => {
                let mut parts = parts.to_vec();
                parts[*index] = self.changed(&parts[*index].clone(), rest, value);
                Value::parts(parts)
            }
            (Step::Index(at), Value::List(List::Known(items))) => {
                self.check_position(&old, at);
                let mut items = items.to_vec();
                for (i, item) in items.iter_mut().enumerate() {
                    let here = self.g.cx.eq(at, &(i as i64).into());
                    if is_false(&here) {
                        continue;
                    }
                    let new =
                        self.under(&here, |m| m.changed(&item.clone(), rest, value.clone()));
                    *item = self.join(&here, new, item.clone());
                    if is_true(&here) {
                        break;
                    }
                }
                Value::list(items)
            }
            (Step::Index(at), Value::List(List::Unknown(list))) => {
                self.check_position(&old, at);
                if !rest.is_empty() {
                    let item = self.item_of(list, at);
                    self.changed(&item, rest, value);
                }
                self.other_items(list, list.count.clone())
            }
            (Step::Key(key), _) => {
                let value = if rest.is_empty() {
                    value
                } else {
                    let inner = self.map_at(&old, key, mosaic_ir::TypeTable::ERROR);
                    self.changed(&inner, rest, value)
                };
                self.map_set(&old, key.clone(), value)
            }
            _ => self.any("a value of an unknown type", mosaic_ir::TypeTable::ERROR),
        }
    }

    /// A list of which only the type of the items and the length are known.
    pub(super) fn other_items(&mut self, list: &crate::value::UnknownList, count: Term) -> Value {
        let why = self.g.cx.note("the items of a list that was changed");
        self.unknown_list(&list.path, list.item, Formula::TRUE, Some(why), Some(count))
    }
}
