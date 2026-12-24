//! What names around code in a component or service mean, and how such code is checked.

#![allow(
    dead_code,
    reason = "the part that checks components makes and reads all of this"
)]

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{BlockId, CellId, Code, CompId, FuncId, TyId, TypeTable};
use mosaic_syntax::ast;

use super::{Body, LocalName, Ret, VarKind, Want};
use crate::checker::{Checker, Mention};
use crate::decl::{Need, Needed, Sig, TypeParams};
use crate::effects::Effect;
use crate::hash::{Map, Set};
use crate::index::DefinitionId;
use crate::members::Env;

/// A component or service around code. Its members are found by their names, and `self` stands for it.
///
/// Whoever checks components makes one for each of them, with the types of all members, and hands it to the
/// [`super::Body`]s of its functions and expressions.
#[derive(Debug)]
pub(crate) struct Instance {
    /// The component and the innermost of its blocks around the code, which functions and lambdas in it belong to.
    pub owner: (CompId, BlockId),
    /// For messages.
    pub name: Symbol,
    pub members: Map<Symbol, InstanceName>,
    /// Services and contexts that it consumes, with the name that it gives them.
    pub consumed: Vec<(Symbol, Needed)>,
    /// Those that some code has used.
    pub used: RefCell<Set<Symbol>>,
}

/// A member of an [`Instance`].
#[derive(Clone, Debug)]
pub(crate) struct InstanceName {
    pub def: DefinitionId,
    pub kind: InstanceKind,
}

/// The kinds of [`InstanceName`].
#[derive(Clone, Debug)]
pub(crate) enum InstanceKind {
    /// A property, `let` or anything else that code can only read.
    Cell(CellId, TyId, Change),
    /// A function.
    Func(FuncId),
    /// An event, with its number.
    Event(u32, Rc<Sig>),
}

/// How the value of a cell changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Change {
    /// Not as long as the instance lives.
    Never,
    /// With something that it is computed from, or by the parent.
    Derived,
    /// By assignments, which code can do. The word is what it is declared with: `state`.
    Assigned,
}

/// An expression in a component that isn't the body of a function.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InstanceCode {
    /// A `computed`, the value of a property, a condition in the views: must be pure.
    Value,
    /// `on click => …`, `on mount { … }`: can change the instance, and starts tasks where it calls async functions.
    Handler,
    /// The same with `await` in it.
    AsyncHandler,
}

/// Where code of a component is, and what it can name there.
#[derive(Clone, Debug)]
pub(crate) struct Inside {
    pub env: Env,
    /// The type parameters of the component.
    pub names: TypeParams,
    pub instance: Rc<Instance>,
}

/// What [`Checker::instance_code`] has found.
#[derive(Debug)]
pub(crate) struct CheckedCode {
    /// The code, whose first locals are the parameters.
    pub code: Code,
    /// What it does, for the component to judge.
    pub effects: Vec<Effect>,
    /// The functions and constants that it mentions.
    pub uses: Vec<(Mention, Span)>,
    /// Its lambdas.
    pub closures: Vec<FuncId>,
}

impl<'a> Checker<'a> {
    /// Checks an expression in a component, with names for the values that it is given: the payload of an event, or the item
    /// of a `for`.
    pub fn instance_code(
        &mut self,
        value: &'a ast::Expr,
        want: Want,
        kind: InstanceCode,
        given: &[(ast::Ident, TyId)],
        place: Inside,
    ) -> CheckedCode {
        let mut body = Body::new(self, place.env, place.names, None);
        body.inside(place.instance);
        let is_async = kind == InstanceCode::AsyncHandler;
        let ret = if kind == InstanceCode::Value {
            Ret::Nothing
        } else {
            Ret::Known(TypeTable::VOID)
        };
        body.enter(ret, is_async);
        for (name, ty) in given {
            body.declare(*name, *ty, VarKind::Param);
        }
        body.frame().params = given.len() as u32;
        body.block = body.names.len();
        let expr = match (kind, want) {
            (InstanceCode::Value, Some(ty)) => body.check(value, ty),
            (InstanceCode::Value, None) => body.value(value, None),
            _ => {
                let value = body.run(value);
                body.dropped(value)
            }
        };
        body.note_consumed();
        let frame = body.leave();
        CheckedCode {
            code: Code {
                locals: frame.locals,
                expr,
                deps: Default::default(),
            },
            effects: frame.effects,
            uses: frame.uses,
            closures: frame.closures,
        }
    }
}

impl Body<'_, '_> {
    /// Gives the code the names of a component. Those that it consumes are used like the `needs` of a function.
    pub(super) fn inside(&mut self, instance: Rc<Instance>) {
        for (name, what) in &instance.consumed {
            self.names.push((*name, LocalName::Need(self.needs.len())));
            self.needs.push(Need {
                name: ast::Ident {
                    name: *name,
                    span: Span::default(),
                },
                what: *what,
                used: false,
            });
        }
        self.instance = Some(instance);
    }

    /// Remembers what the code has used of the things that the component consumes.
    pub(super) fn note_consumed(&mut self) {
        if let Some(instance) = &self.instance {
            let used = self.needs.iter().filter(|n| n.used);
            instance.used.borrow_mut().extend(used.map(|n| n.name.name));
        }
    }
}

#[cfg(test)]
mod tests;
