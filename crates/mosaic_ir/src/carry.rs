//! Handlers for `drop`: `on drop(task: Task, before: Task?) if !full => …`. A view can have several.
//!
//! The function takes what was carried, then the item behind the new place if the program asks for it. With a condition it
//! takes a last `bool` and gives a `bool`. With `true`, it only answers whether the condition holds; with `false`, it does
//! what the handler does if the condition holds, and answers the same.

use mosaic_abi::EventId;

use crate::{FuncId, Handler, HandlerEvent, LocalId, Program, Ty, TyId, TypeTable};

/// What a handler for `drop` takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Takes {
    /// What a view carries. `None` for files and text from other programs, which come as a list.
    pub item: Option<TyId>,
    /// The item behind the new place, without its optional.
    pub before: Option<TyId>,
    /// It has a condition.
    pub is_asked: bool,
}

impl Program {
    /// What a handler for `drop` takes.
    pub fn takes(&self, func: FuncId) -> Takes {
        let f = &self.funcs[func];
        let params = f.captures..f.captures + f.params;
        let mut types: Vec<TyId> = params.map(|i| f.locals[LocalId(i)].ty).collect();
        let is_asked = is_asked(&types, f.ret);
        if is_asked {
            types.pop();
        }
        Takes {
            item: (types.first().copied()).filter(|ty| !matches!(self.types.get(*ty), Ty::List(_))),
            before: types.get(1).map(|ty| self.types.without_optional(*ty)),
            is_asked,
        }
    }

    /// Whether a handler is for something that a view of the program carries.
    pub fn is_for_carried(&self, handler: &Handler) -> bool {
        handler.event == HandlerEvent::Scene(EventId::Drop)
            && self.takes(handler.func).item.is_some()
    }

    /// Whether a type says something about type parameters, so that it can stand for several.
    pub fn is_open(&self, ty: TyId) -> bool {
        crate::types_util::is_generic(&self.types, ty)
    }

    /// The number of a type that is carried, never 0. A view and a target with the same number belong together.
    pub fn carried(&self, ty: TyId) -> i32 {
        self.types.without_optional(ty).0 as i32 + 1
    }
}

/// Whether a function with these parameters is first asked whether it takes something.
pub(crate) fn is_asked(params: &[TyId], ret: TyId) -> bool {
    ret == TypeTable::BOOL && params.len() > 1 && params.last() == Some(&TypeTable::BOOL)
}
