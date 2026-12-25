//! Which texts a program can hand to a function of its runtime.

use std::collections::{BTreeSet, HashSet};

use mosaic_base::Symbol;

use crate::visit::{Visitor, read};
use crate::{
    Arm, Const, EnumId, Expr, ExprKind, Func, FuncBody, JsonOp, Pattern, Program, Ty, TyId,
};

/// The texts in the code of a program, in order. A table that is looked up with one of them needs no other line.
///
/// `Measure` of the standard library has a name for each unit, in a `match`. A program that writes kilometers makes only that case, and then
/// only that arm counts. This is so for every enum, unless foreign functions, the runtime or JSON can make its cases too.
pub fn words(program: &Program) -> BTreeSet<&'static str> {
    let mut made = Made {
        program,
        cases: HashSet::new(),
        from_elsewhere: HashSet::new(),
        seen: HashSet::new(),
    };
    read::walk_program(&mut made, program);
    let mut words = Words {
        made,
        found: BTreeSet::new(),
    };
    read::walk_program(&mut words, program);
    words.found.iter().map(|word| word.as_str()).collect()
}

/// Which cases of enums there can be.
struct Made<'p> {
    program: &'p Program,
    cases: HashSet<(EnumId, u32)>,
    /// Enums whose cases can all come from somewhere else.
    from_elsewhere: HashSet<EnumId>,
    /// Types that were looked into.
    seen: HashSet<TyId>,
}

impl Made<'_> {
    fn enumeration(&self, ty: TyId) -> Option<EnumId> {
        match self.program.types.get(ty) {
            Ty::Enum(id, _) => Some(*id),
            Ty::Refined(id) => self.enumeration(self.program.refined[*id].base),
            _ => None,
        }
    }

    /// Everything inside of a value of this type can come from elsewhere.
    fn elsewhere(&mut self, ty: TyId) {
        if !self.seen.insert(ty) {
            return;
        }
        let program = self.program;
        match program.types.get(ty) {
            Ty::Optional(inner) | Ty::List(inner) | Ty::Set(inner) | Ty::Task(inner) => {
                self.elsewhere(*inner);
            }
            Ty::Map(key, value) => {
                self.elsewhere(*key);
                self.elsewhere(*value);
            }
            Ty::Tuple(parts) => parts.iter().for_each(|part| self.elsewhere(*part)),
            Ty::Struct(id, args) => {
                let fields = program.structs[*id].fields.iter().map(|field| field.ty);
                fields
                    .chain(args.iter().copied())
                    .for_each(|ty| self.elsewhere(ty));
            }
            Ty::Enum(id, args) => {
                self.from_elsewhere.insert(*id);
                let parts = program.enums[*id]
                    .cases
                    .iter()
                    .flat_map(|case| &case.payload);
                let parts = parts.map(|(_, ty)| *ty);
                parts
                    .chain(args.iter().copied())
                    .for_each(|ty| self.elsewhere(ty));
            }
            Ty::Refined(id) => self.elsewhere(program.refined[*id].base),
            Ty::Func { params, ret, .. } => {
                params.iter().for_each(|ty| self.elsewhere(*ty));
                self.elsewhere(*ret);
            }
            _ => {}
        }
    }

    /// Whether a value of the type can match a pattern.
    fn is_possible(&self, pattern: &Pattern, ty: TyId) -> bool {
        match (pattern, self.enumeration(ty)) {
            (Pattern::Variant(case, _), Some(id)) => {
                self.from_elsewhere.contains(&id) || self.cases.contains(&(id, *case))
            }
            (Pattern::Or(any), _) => any.iter().any(|one| self.is_possible(one, ty)),
            _ => true,
        }
    }
}

impl Visitor for Made<'_> {
    fn func(&mut self, func: &Func) {
        if !matches!(func.body, FuncBody::Expr(_)) {
            self.elsewhere(func.ret);
            // What it calls gets its arguments from there.
            let locals = func
                .locals
                .iter()
                .take((func.captures + func.params) as usize);
            for ty in locals.map(|local| local.ty) {
                if let Ty::Func { params, .. } = self.program.types.get(ty) {
                    params.iter().for_each(|ty| self.elsewhere(*ty));
                }
            }
        }
        read::walk_func(self, func);
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Variant(case, _) => {
                self.cases
                    .extend(self.enumeration(e.ty).map(|id| (id, *case)));
            }
            ExprKind::Json(JsonOp::Decode, _) => self.elsewhere(e.ty),
            _ => {}
        }
        read::walk_expr(self, e);
    }
}

struct Words<'p> {
    made: Made<'p>,
    found: BTreeSet<Symbol>,
}

impl Visitor for Words<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Const(Const::Str(text)) => {
                self.found.insert(*text);
            }
            ExprKind::Match(value, arms) => {
                self.expr(value);
                for Arm {
                    pattern,
                    guard,
                    body,
                } in arms
                {
                    if self.made.is_possible(pattern, value.ty) {
                        self.pattern(pattern);
                        guard.iter().for_each(|guard| self.expr(guard));
                        self.expr(body);
                    }
                }
                return;
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }
}
