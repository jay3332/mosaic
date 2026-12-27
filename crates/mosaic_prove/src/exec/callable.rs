//! Functions that aren't followed: what they, and the functions that they get, may do.

use std::collections::HashSet;
use std::rc::Rc;

use mosaic_ir::{CellId, Func};
use mosaic_solver::Formula;

use super::Machine;
use crate::scope::Scope;
use crate::value::{Function, List, Value};

/// How deep in a value functions are looked for.
const DEEPEST_CALLABLE: u32 = 6;

impl Machine<'_> {
    /// A function that isn't followed may stop the program, and do everything that its declaration says.
    pub(super) fn unfollowed(
        &mut self,
        func: &Func,
        what: &str,
        scope: Option<&Scope>,
        args: &[Value],
    ) {
        let why = self.g.cx.note(what);
        let stops = self.g.cx.loose_truth(why);
        self.stop_if(stops, what);
        for arg in args {
            self.may_call(arg);
        }
        if func.is_pure {
            return;
        }
        self.services_change();
        if self.follows && matches!(func.body, mosaic_ir::FuncBody::Expr(_)) {
            // It may wait, or call services and other functions.
            self.outside_if(Formula::TRUE, what);
        }
        let effects = self.effects.clone();
        effects.other(self, func.name.as_str());
        if let Some(scope) = scope {
            for cell in func.writes.iter() {
                self.forget_cell(scope, CellId(cell as u32));
            }
        }
    }

    /// Something that isn't followed gets this value, and may call every function in it.
    pub(crate) fn may_call(&mut self, value: &Value) {
        if self.has_functions(value) {
            self.give_away(value, 0, true);
        }
    }

    /// A cell of the component that is looked at gets this value. Code that reads the cell at any time from now on may call every function in
    /// it, and doesn't know which one it is: at the start of a turn, a cell has any value.
    pub(super) fn keep(&mut self, scope: &Scope, cell: CellId, value: &Value) {
        let instance = scope.instance();
        let ty = self.program.comps[instance.comp].cells[cell].ty;
        // Nobody keeps track of the cells of components inside: see `Turns::kept_inside`.
        if self.follows && instance.path.is_empty() && self.program.can_hold_actions(ty) {
            self.give_away(value, 0, false);
        }
    }

    /// Whether there may be a function in a value. Parts that it has several times are looked at once.
    fn has_functions(&self, value: &Value) -> bool {
        let mut open = vec![value];
        let mut seen = HashSet::new();
        while let Some(value) = open.pop() {
            match value {
                Value::Parts(parts) | Value::List(List::Known(parts)) => {
                    if seen.insert(Rc::as_ptr(parts).cast::<()>()) {
                        open.extend(parts.iter());
                    }
                }
                Value::Cases(cases) => {
                    if seen.insert(Rc::as_ptr(cases).cast()) {
                        open.extend(cases.iter().flat_map(|case| &case.parts));
                    }
                }
                Value::Map(entries) => {
                    if seen.insert(Rc::as_ptr(entries).cast()) {
                        open.extend(entries.iter().map(|(_, value)| value));
                    }
                }
                Value::Either(both) => {
                    if seen.insert(Rc::as_ptr(both).cast()) {
                        open.extend([&both.then, &both.otherwise]);
                    }
                }
                Value::Later(later) if self.program.can_hold_functions(later.ty) => return true,
                Value::List(List::Unknown(list)) if self.program.can_hold_functions(list.item) => {
                    return true;
                }
                Value::Func(_) => return true,
                _ => {}
            }
        }
        false
    }

    /// Finds the functions in a value that somebody gets who isn't followed. `calls_now` says whether they may be called right here.
    fn give_away(&mut self, value: &Value, depth: u32, calls_now: bool) {
        let what = match calls_now {
            true => "a call of a function that isn't known",
            false => "a function that isn't known and is given away",
        };
        if depth > DEEPEST_CALLABLE {
            self.outside_if(Formula::TRUE, what);
            return;
        }
        let depth = depth + 1;
        match value {
            Value::Parts(parts) | Value::List(List::Known(parts)) => {
                for part in parts.iter() {
                    self.give_away(part, depth, calls_now);
                }
            }
            Value::Cases(cases) => {
                for case in cases.iter() {
                    self.under(&case.when, |m| {
                        for part in &case.parts {
                            m.give_away(part, depth, calls_now);
                        }
                    });
                }
            }
            Value::Map(entries) => {
                for (_, value) in entries.iter() {
                    self.give_away(value, depth, calls_now);
                }
            }
            Value::Either(both) => {
                self.under(&both.when, |m| m.give_away(&both.then, depth, calls_now));
                self.under(&!&both.when, |m| {
                    m.give_away(&both.otherwise, depth, calls_now);
                });
            }
            Value::Func(func) => match &**func {
                Function::Closure(id, captures, scope) => {
                    for value in captures {
                        self.give_away(value, depth, calls_now);
                    }
                    let writes = &self.program.funcs[*id].writes;
                    if let Some(scope) = scope {
                        if calls_now {
                            for cell in writes.iter() {
                                self.forget_cell(scope, CellId(cell as u32));
                            }
                        } else if !writes.is_empty() && !scope.instance().path.is_empty() {
                            // Its cells would change while other code runs.
                            self.outside_if(Formula::TRUE, "a function that is given away");
                        }
                    }
                    if self.follows {
                        let effects = self.effects.clone();
                        effects.escapes(self, *id, scope.as_ref());
                    }
                }
                Function::Block(..) if !calls_now => {
                    self.outside_if(Formula::TRUE, "a function that is given away");
                }
                Function::Unknown { is_ours: true, .. } => self.outside_if(Formula::TRUE, what),
                Function::Unknown { .. } | Function::Block(..) => {}
            },
            // Functions in values that whoever uses the program gives can't change its cells. Those in values that code made can.
            Value::Later(later)
                if later.loose.is_some() && self.program.can_hold_actions(later.ty) =>
            {
                self.outside_if(Formula::TRUE, what);
            }
            Value::List(List::Unknown(list))
                if list.loose.is_some() && self.program.can_hold_actions(list.item) =>
            {
                self.outside_if(Formula::TRUE, what);
            }
            _ => {}
        }
    }
}
