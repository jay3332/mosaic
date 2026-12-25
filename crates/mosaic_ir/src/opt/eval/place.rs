//! Changing variables and what is in them while compiling.

use std::sync::Arc;

use super::{Eval, Locals, Result, Stop};
use crate::opt::intrinsic;
use crate::opt::value::{Keyed, Many, Value};
use crate::{Expr, FuncBody, FuncId, Place, PlaceRoot, PlaceStep, TyId};

impl Eval<'_> {
    /// Evaluates the indexes and keys in a path. Fields have none.
    pub(super) fn path(&mut self, place: &Place, locals: &mut Locals) -> Result<Vec<Value>> {
        let steps = place.path.iter().map(|step| match step {
            PlaceStep::Field(_) => Ok(Value::Void),
            PlaceStep::Index(e) | PlaceStep::Key(e) => {
                let value = self.expr(e, locals)?;
                self.whole(&value)?;
                Ok(value)
            }
        });
        steps.collect()
    }

    /// The value in a place. With `insert`, a last step to a missing key of a map makes an entry.
    pub(super) fn target<'l>(
        &mut self,
        place: &Place,
        path: &[Value],
        insert: bool,
        locals: &'l mut Locals,
    ) -> Result<&'l mut Value> {
        let PlaceRoot::Local(root) = place.root else {
            return Err(Stop::Unknown);
        };
        let known = locals.get_mut(root.0 as usize).and_then(Option::as_mut);
        let mut at = known.ok_or(Stop::Unknown)?;
        for (i, (step, value)) in place.path.iter().zip(path).enumerate() {
            at = match (step, at, value) {
                (PlaceStep::Field(i), Value::Parts(parts), _) => {
                    self.own(parts)?;
                    &mut parts.change()[*i as usize]
                }
                (PlaceStep::Index(_), Value::List(items), Value::Int(index)) => {
                    self.own(items)?;
                    let index = usize::try_from(*index).map_err(|_| Stop::Trap)?;
                    items.change().get_mut(index).ok_or(Stop::Trap)?
                }
                (PlaceStep::Key(_), Value::Map(map), key) => {
                    let map = self.own_keys(map)?;
                    let at = match map.find(key) {
                        Some(at) => at,
                        None if insert && i + 1 == place.path.len() => {
                            map.insert(key.clone(), Value::Void)
                        }
                        None => return Err(Stop::Unknown),
                    };
                    map.at_mut(at)
                }
                _ => return Err(Stop::Unknown),
            };
        }
        Ok(at)
    }

    /// Counts the work of copying something shared before it is changed.
    pub fn own(&mut self, items: &Many) -> Result<()> {
        if items.is_shared() {
            self.go_through(items.len())?;
        }
        Ok(())
    }

    /// A map or set to change, which is copied first if somebody else has it too.
    pub fn own_keys<'k, V: Clone>(
        &mut self,
        keys: &'k mut Arc<Keyed<V>>,
    ) -> Result<&'k mut Keyed<V>> {
        if Arc::strong_count(keys) > 1 {
            self.go_through(keys.len())?;
        }
        Ok(Arc::make_mut(keys))
    }

    pub(super) fn call_mut(
        &mut self,
        id: FuncId,
        types: Vec<Option<TyId>>,
        place: &Place,
        args: &[Expr],
        locals: &mut Locals,
    ) -> Result {
        let path = self.path(place, locals)?;
        let args = self.all(args, locals)?;
        // Taken out while the function runs, so that changing it doesn't copy it.
        let this = std::mem::replace(self.target(place, &path, false, locals)?, Value::Void);
        let mut all = vec![this];
        all.extend(args);
        let (this, result) = self.change_or_skip(id, types, all)?;
        *self.target(place, &path, false, locals)? = this;
        Ok(result)
    }

    /// Calls a function that changes its first argument. Gives that and the result.
    pub(super) fn change(
        &mut self,
        id: FuncId,
        types: Vec<Option<TyId>>,
        mut args: Vec<Value>,
    ) -> Result<(Value, Value)> {
        let func = &self.program.funcs[id];
        if func.is_async || !func.inout_self {
            return Err(Stop::Unknown);
        }
        self.round()?;
        match &func.body {
            FuncBody::Intrinsic(name) => {
                let this = args.remove(0);
                let result = intrinsic::call_mut(self, name.as_str(), this, args);
                self.explain(name.as_str(), result)
            }
            FuncBody::Expr(body) => {
                let mut own = self.enter(func, &[], args)?;
                let around = std::mem::replace(&mut self.types, types);
                let result = self.body(body, &mut own);
                self.types = around;
                self.calls -= 1;
                let result = result?;
                Ok((own[0].take().ok_or(Stop::Unknown)?, result))
            }
            _ => Err(Stop::Unknown),
        }
    }
}
