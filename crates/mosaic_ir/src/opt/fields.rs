//! Fields that have the same value wherever a program makes the struct, such as the `view` of a `TableColumn` where no table has one.
//!
//! This has to know all places that make one. So it is only about structs that hold a function value: they can't come from JSON, from foreign
//! code or from what runs the program.

use mosaic_base::{Idx, IndexVec};

use super::cells::{Given, open_comps};
use super::value::{Value, from_expr, is_scalar};
use crate::{
    CellId, Code, CompId, Component, Expr, ExprKind, Func, FuncBody, Place, PlaceRoot, PlaceStep,
    Program, StructId, Ty, TyId,
    types_util::underlying,
    visit::{Visitor, read},
};

/// By [`StructId`] and field, what every value of the struct has there.
pub(super) struct Fields(IndexVec<StructId, Vec<Option<Value>>>);

impl Fields {
    pub fn of(program: &Program) -> Self {
        let hold_functions = |fields: &[crate::Field]| {
            let mut types = fields.iter().map(|field| program.types.get(field.ty));
            types.any(|ty| matches!(ty, Ty::Func { .. }))
        };
        let given = program.structs.iter().map(|s| {
            let count = if hold_functions(&s.fields) {
                s.fields.len()
            } else {
                0
            };
            vec![Given::Nothing; count]
        });
        let mut made = Made {
            program,
            given: given.collect(),
            locals: Vec::new(),
            inside: None,
            next: 0,
        };
        if made.given.iter().all(Vec::is_empty) {
            return Self(IndexVec::new());
        }
        read::walk_program(&mut made, program);
        // Whoever shows a component from outside, or has a function called there, may make them, too.
        let mut outside = Outside {
            program,
            given: &mut made.given,
            seen: vec![false; program.types.len()],
        };
        for comp in open_comps(program).iter() {
            let comp = &program.comps[CompId::new(comp)];
            for prop in &comp.props {
                outside.ty(&comp.cells[prop.cell].ty);
            }
        }
        for func in &program.funcs {
            if let FuncBody::Extern(..) = func.body {
                func.locals.iter().for_each(|local| outside.ty(&local.ty));
                outside.ty(&func.ret);
            }
        }
        let values = |given: &Vec<Given>| -> Vec<_> { given.iter().map(Given::always).collect() };
        Self(made.given.iter().map(values).collect())
    }

    /// What a field of a value of this type always is.
    pub fn get(&self, program: &Program, ty: TyId, field: u32) -> Option<&Value> {
        let Ty::Struct(id, _) = program.types.get(ty) else {
            return None;
        };
        self.0.get(*id)?.get(field as usize)?.as_ref()
    }
}

/// Goes through everything that makes or changes a struct.
struct Made<'a> {
    program: &'a Program,
    /// Empty for structs that this isn't about.
    given: IndexVec<StructId, Vec<Given>>,
    /// Types of the locals of the code that is looked at.
    locals: Vec<TyId>,
    /// The component whose code this is.
    inside: Option<CompId>,
    next: u32,
}

impl Made<'_> {
    fn cell_type(&self, id: CellId) -> Option<TyId> {
        Some(self.program.comps[self.inside?].cells[id].ty)
    }

    /// Notes the fields on the way to a place. Whatever is done there, they have other values after it.
    fn changes(&mut self, place: &Place) {
        let program = self.program;
        let mut at = match place.root {
            PlaceRoot::Local(id) => self.locals.get(id.index()).copied(),
            PlaceRoot::Cell(id) => self.cell_type(id),
        };
        for step in &place.path {
            let ty = at.map(|ty| program.types.get(underlying(program, ty)));
            at = match (ty, step) {
                (Some(Ty::Struct(id, _)), PlaceStep::Field(i)) => {
                    let i = *i as usize;
                    if let Some(given) = self.given[*id].get_mut(i) {
                        *given = Given::Varies;
                    }
                    program.structs[*id].fields.get(i).map(|f| f.ty)
                }
                (Some(Ty::Tuple(parts)), PlaceStep::Field(i)) => parts.get(*i as usize).copied(),
                (
                    Some(Ty::List(item) | Ty::Map(_, item)),
                    PlaceStep::Index(_) | PlaceStep::Key(_),
                ) => Some(*item),
                _ => None,
            };
            if at.is_none() {
                // It could be any of them.
                self.given
                    .iter_mut()
                    .flatten()
                    .for_each(|g| *g = Given::Varies);
                return;
            }
        }
    }
}

impl Visitor for Made<'_> {
    fn expr(&mut self, e: &Expr) {
        if let (ExprKind::Struct(parts), Ty::Struct(id, _)) = (
            &e.kind,
            self.program.types.get(underlying(self.program, e.ty)),
        ) {
            for (given, part) in self.given[*id].iter_mut().zip(parts) {
                let value = is_scalar(part).then(|| from_expr(self.program, part));
                // A longer text would be there several times.
                given.add(value.flatten().filter(|value| value.size(1).is_some()));
            }
        }
        read::walk_expr(self, e);
    }

    fn place(&mut self, place: &Place) {
        if !place.path.is_empty() {
            self.changes(place);
        }
        read::walk_place(self, place);
    }

    fn code(&mut self, code: &Code) {
        let locals = code.locals.iter().map(|local| local.ty).collect();
        let around = std::mem::replace(&mut self.locals, locals);
        read::walk_code(self, code);
        self.locals = around;
    }

    fn func(&mut self, func: &Func) {
        self.inside = func.owner.map(|(comp, _)| comp);
        self.locals = func.locals.iter().map(|local| local.ty).collect();
        read::walk_func(self, func);
        self.inside = None;
        self.locals = Vec::new();
    }

    fn component(&mut self, comp: &Component) {
        self.inside = Some(CompId(self.next));
        self.next += 1;
        read::walk_component(self, comp);
        self.inside = None;
    }
}

/// Structs that are somewhere in a type.
struct Outside<'a> {
    program: &'a Program,
    given: &'a mut IndexVec<StructId, Vec<Given>>,
    seen: Vec<bool>,
}

impl Visitor for Outside<'_> {
    fn ty(&mut self, id: &TyId) {
        if std::mem::replace(&mut self.seen[id.index()], true) {
            return;
        }
        let program = self.program;
        let ty = program.types.get(underlying(program, *id));
        match ty {
            Ty::Struct(id, _) => {
                self.given[*id].clear();
                for field in &program.structs[*id].fields {
                    self.ty(&field.ty);
                }
            }
            Ty::Enum(id, _) => {
                let cases = program.enums[*id].cases.iter();
                for (_, ty) in cases.flat_map(|case| &case.payload) {
                    self.ty(ty);
                }
            }
            _ => {}
        }
        read::walk_ty(self, ty);
    }
}
