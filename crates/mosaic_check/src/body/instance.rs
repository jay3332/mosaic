//! What names around code in a component or service mean, and how such code is checked.

#![allow(dead_code, reason = "the part that checks components makes and reads all of this")]

use std::rc::Rc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{BlockId, CellId, Code, CompId, FuncId, TyId, TypeTable};
use mosaic_syntax::ast;

use super::{Body, Ret, VarKind, Want};
use crate::checker::{Checker, Mention};
use crate::decl::{Needed, Sig, TypeParams};
use crate::effects::Effect;
use crate::hash::Map;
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
        env: Env,
        names: TypeParams,
        given: &[(ast::Ident, TyId)],
        instance: Rc<Instance>,
    ) -> CheckedCode {
        let mut body = Body::new(self, env, names, None);
        body.instance = Some(instance);
        let is_async = kind == InstanceCode::AsyncHandler;
        let ret = if kind == InstanceCode::Value { Ret::Nothing } else { Ret::Known(TypeTable::VOID) };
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

#[cfg(test)]
mod tests;
