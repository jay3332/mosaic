//! Functions that aren't followed: what they, and the functions that they get, may do.

use mosaic_ir::{CellId, Func, Ty, TyId};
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
        self.loses_children();
        let why = self.g.cx.note(what);
        let stops = self.g.cx.loose_truth(why);
        self.stop_if(stops, what);
        for arg in args {
            self.may_call(arg, 0);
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
    pub(crate) fn may_call(&mut self, value: &Value, depth: u32) {
        if depth > DEEPEST_CALLABLE {
            self.outside_if(Formula::TRUE, "a call of a function that isn't known");
            return;
        }
        let mut each = |values: &[Value]| {
            for value in values {
                self.may_call(value, depth + 1);
            }
        };
        match value {
            Value::Parts(parts) => each(parts),
            Value::List(List::Known(items)) => each(items),
            Value::Cases(cases) => cases.iter().for_each(|case| each(&case.parts)),
            Value::Map(entries) => entries.iter().for_each(|(_, value)| {
                each(std::slice::from_ref(value));
            }),
            Value::Either(both) => {
                each(&[both.then.clone(), both.otherwise.clone()]);
            }
            Value::Func(func) => match &**func {
                Function::Closure(id, captures, scope) => {
                    each(captures);
                    self.loses_children();
                    if let Some(scope) = scope {
                        for cell in self.program.funcs[*id].writes.iter() {
                            self.forget_cell(scope, CellId(cell as u32));
                        }
                    }
                    if self.follows {
                        let effects = self.effects.clone();
                        effects.escapes(self, *id, scope.as_ref());
                    }
                }
                Function::Unknown { is_ours: true, .. } => {
                    self.outside_if(Formula::TRUE, "a call of a function that isn't known");
                }
                Function::Unknown { .. } | Function::Block(..) => {}
            },
            Value::Later(later) => {
                self.may_be_ours(later.loose.is_some(), later.ty);
            }
            Value::List(List::Unknown(list)) => {
                self.may_be_ours(list.loose.is_some(), list.item);
            }
            _ => {}
        }
    }

    /// Functions in values that whoever uses the program gives can't change its cells. Those in values that code made can.
    fn may_be_ours(&mut self, is_ours: bool, ty: TyId) {
        if is_ours && self.has_functions(ty, 0) {
            self.outside_if(Formula::TRUE, "a call of a function that isn't known");
        }
    }

    /// Whether values of a type can have functions inside.
    pub(super) fn has_functions(&self, ty: TyId, depth: u32) -> bool {
        if depth > DEEPEST_CALLABLE {
            return true;
        }
        let program = self.program;
        let any = |types: Vec<TyId>| {
            types
                .into_iter()
                .any(|ty| self.has_functions(ty, depth + 1))
        };
        match program.types.get(ty) {
            Ty::Func { .. } => true,
            Ty::Refined(id) => any(vec![program.refined[*id].base]),
            Ty::Optional(ty) | Ty::List(ty) | Ty::Set(ty) => any(vec![*ty]),
            Ty::Map(key, value) => any(vec![*key, *value]),
            Ty::Tuple(parts) => any(parts.clone()),
            Ty::Struct(id, _) => any(program.structs[*id].fields.iter().map(|f| f.ty).collect()),
            Ty::Enum(id, _) => {
                let cases = program.enums[*id].cases.iter();
                any(cases
                    .flat_map(|case| case.payload.iter().map(|(_, ty)| *ty))
                    .collect())
            }
            _ => false,
        }
    }
}
