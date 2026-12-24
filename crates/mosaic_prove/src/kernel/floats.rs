//! Whether functions have anything to do with floats.
//!
//! For the part of the prover that knows about texts and lists, numbers are exact: 0.1 · 3 is 0.3, -0.0 is 0.0, and there is no NaN. What it
//! says about functions that compute with floats doesn't count for kernels.

use std::collections::HashSet;

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Dim, Expr, FuncBody, FuncId, GlobalId, Program, RefinedId, Ty, TyId};

use crate::answer::Why;

/// Why nothing is known about what a function computes.
pub(super) fn unknown() -> Why {
    Why::Loose("the result of arithmetic with floats".into())
}

struct Floats<'p> {
    program: &'p Program,
    types: HashSet<TyId>,
    funcs: HashSet<FuncId>,
    globals: HashSet<GlobalId>,
    /// Functions to look at.
    open: Vec<FuncId>,
    found: bool,
}

/// Whether one of the functions, or something that they call, takes, gives or computes a float.
pub(super) fn has_floats(program: &Program, funcs: [FuncId; 2]) -> bool {
    let mut look = Floats {
        program,
        types: HashSet::new(),
        funcs: HashSet::new(),
        globals: HashSet::new(),
        open: Vec::new(),
        found: false,
    };
    for func in &funcs {
        look.func_id(func, None);
    }
    while let Some(id) = look.open.pop() {
        let func = &program.funcs[id];
        look.ty(&func.ret);
        func.locals.raw.iter().for_each(|local| look.ty(&local.ty));
        match &func.body {
            FuncBody::Expr(body) => look.expr(body),
            FuncBody::Kernel(id) => look.func_id(&program.kernels[*id].reference, None),
            FuncBody::Intrinsic(_) | FuncBody::Extern(..) | FuncBody::None => {}
        }
    }
    look.found
}

impl Visitor for Floats<'_> {
    fn ty(&mut self, id: &TyId) {
        if !self.types.insert(*id) {
            return;
        }
        let program = self.program;
        match program.types.get(*id) {
            Ty::Float | Ty::Float32 => self.found = true,
            Ty::Dim(dim) => self.found |= *dim != Dim::Bytes,
            Ty::Optional(ty) | Ty::List(ty) | Ty::Set(ty) => self.ty(ty),
            Ty::Map(key, value) => {
                self.ty(key);
                self.ty(value);
            }
            Ty::Tuple(types) => types.iter().for_each(|ty| self.ty(ty)),
            Ty::Struct(id, _) => {
                let fields = program.structs[*id].fields.iter();
                fields.for_each(|field| self.ty(&field.ty));
            }
            Ty::Enum(id, _) => {
                let parts = program.enums[*id].cases.iter().flat_map(|c| &c.payload);
                parts.for_each(|(_, ty)| self.ty(ty));
            }
            Ty::Refined(id) => self.refined_id(id),
            _ => {}
        }
    }

    fn expr(&mut self, expr: &Expr) {
        self.ty(&expr.ty);
        read::walk_expr(self, expr);
    }

    fn func_id(&mut self, id: &FuncId, args: Option<&Vec<TyId>>) {
        if self.funcs.insert(*id) {
            self.open.push(*id);
        }
        read::walk_type_args(self, args);
    }

    fn global_id(&mut self, id: &GlobalId) {
        if self.globals.insert(*id) {
            self.code(&self.program.globals[*id].value);
        }
    }

    fn refined_id(&mut self, id: &RefinedId) {
        let refined = &self.program.refined[*id];
        self.ty(&refined.base);
        self.func_id(&refined.condition, None);
    }
}
