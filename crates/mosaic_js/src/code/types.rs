//! What values of each type are in JavaScript, and which can be changed in place.

use mosaic_base::{BitSet, Idx, IndexVec};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    Code, CompId, Component, Dim, EnumId, Expr, ExprKind, Func, IntTy, Local, LocalId, Place,
    PlaceRoot, PlaceStep, Program, Stmt, StmtKind, Ty, TyId,
};

/// Facts about the types of a program.
pub struct Types<'p> {
    program: &'p Program,
    /// Structs and tuples whose collections are changed where they are, so that they have owners too.
    in_place: BitSet,
    /// For each type: 0 is unknown yet, 1 that it has no owner, 2 that it has one.
    owned: Vec<u8>,
}

impl<'p> Types<'p> {
    /// Looks at everything that changes a part of a value.
    pub fn of(program: &'p Program) -> Self {
        let mut found = Changes {
            program,
            in_place: BitSet::new(),
            locals: Vec::new(),
            comp: None,
            follow: Vec::new(),
        };
        walk::walk_program(&mut found, program);
        for (id, comp) in program.comps.iter_enumerated() {
            found.comp = Some(id);
            walk::walk_component(&mut found, comp);
        }
        let mut goes_on = true;
        while goes_on {
            goes_on = false;
            for (ty, around) in &found.follow {
                if found.in_place.contains(ty.index()) {
                    for ty in around {
                        goes_on |= !found.in_place.contains(ty.index());
                        found.in_place.insert(ty.index());
                    }
                }
            }
        }
        Self {
            program,
            in_place: found.in_place,
            owned: vec![0; program.types.len()],
        }
    }

    /// The type below any refinements.
    pub fn base(&self, ty: TyId) -> TyId {
        base(self.program, ty)
    }

    /// What a type is, below any refinements.
    pub fn get(&self, ty: TyId) -> &'p Ty {
        self.program.types.get(self.base(ty))
    }

    /// Whether its values have an owner, and so may need `share` when they get into a second place.
    pub fn owns(&mut self, ty: TyId) -> bool {
        let id = self.base(ty);
        match self.owned[id.index()] {
            0 => {
                let owns = match self.program.types.get(id) {
                    Ty::List(_) | Ty::Map(..) | Ty::Set(_) => true,
                    Ty::Optional(inner) => {
                        // The object around an inner optional is never changed.
                        !self.is_wrapped(id) && self.owns(*inner)
                    }
                    Ty::Struct(..) | Ty::Tuple(_) => self.in_place.contains(id.index()),
                    _ => false,
                };
                self.owned[id.index()] = 1 + u8::from(owns);
                owns
            }
            known => known == 2,
        }
    }

    /// Whether the integers of this type are BigInts.
    pub fn is_big(&self, ty: TyId) -> bool {
        self.int(ty).is_some_and(|ty| ty.bits() == 64)
    }

    /// The integers that a type has.
    pub fn int(&self, ty: TyId) -> Option<IntTy> {
        match self.get(ty) {
            Ty::Int(ty) => Some(*ty),
            Ty::Dim(Dim::Bytes) => Some(IntTy::I64),
            _ => None,
        }
    }

    /// Whether `undefined` is one of its values.
    pub fn has_undefined(&self, ty: TyId) -> bool {
        matches!(self.get(ty), Ty::Optional(_) | Ty::Void | Ty::Never)
    }

    /// Whether an optional has an object around its value, because the value itself can be `undefined`.
    pub fn is_wrapped(&self, optional: TyId) -> bool {
        matches!(self.get(optional), Ty::Optional(inner) if self.has_undefined(*inner))
    }

    /// Whether an enum is a number.
    pub fn is_plain(&self, id: EnumId) -> bool {
        self.program.enums[id]
            .cases
            .iter()
            .all(|c| c.payload.is_empty())
    }

    /// Whether `===` is the equality that keys have, and texts don't have to stand for them.
    pub fn is_simple_key(&self, ty: TyId) -> bool {
        match self.get(ty) {
            Ty::Bool | Ty::Char | Ty::Str | Ty::Color | Ty::Int(_) | Ty::Dim(Dim::Bytes) => true,
            Ty::Enum(id, _) => self.is_plain(*id),
            Ty::Optional(inner) => !self.has_undefined(*inner) && self.is_simple_key(*inner),
            _ => false,
        }
    }
}

/// The type below any refinements.
pub fn base(program: &Program, mut ty: TyId) -> TyId {
    while let Ty::Refined(id) = program.types.get(ty) {
        ty = program.refined[*id].base;
    }
    ty
}

/// The type of a part of a value.
pub fn part(program: &Program, ty: TyId, step: &PlaceStep) -> TyId {
    match (program.types.get(base(program, ty)), step) {
        (Ty::Struct(id, _), PlaceStep::Field(i)) => program.structs[*id].fields[*i as usize].ty,
        (Ty::Tuple(parts), PlaceStep::Field(i)) => parts[*i as usize],
        (Ty::List(item), PlaceStep::Index(_)) => *item,
        (Ty::Map(_, value), PlaceStep::Key(_)) => *value,
        (ty, _) => unreachable!("{ty:?} has no such part"),
    }
}

/// Finds the structs and tuples on the way to collections that are changed.
struct Changes<'p> {
    program: &'p Program,
    in_place: BitSet,
    /// Types of the locals of the function or code.
    locals: Vec<TyId>,
    comp: Option<CompId>,
    /// If the first type is changed in place, so are the others: calls of functions that change a struct.
    follow: Vec<(TyId, Vec<TyId>)>,
}

impl Changes<'_> {
    /// Structs and tuples on the way of the first `count` steps of a place.
    fn on_the_way(&self, place: &Place, count: usize) -> Vec<TyId> {
        let mut ty = match place.root {
            PlaceRoot::Local(id) => match self.locals.get(id.index()) {
                Some(ty) => *ty,
                None => return Vec::new(),
            },
            PlaceRoot::Cell(id) => match self.comp {
                Some(comp) => self.program.comps[comp].cells[id].ty,
                None => return Vec::new(),
            },
        };
        let mut found = Vec::new();
        for step in &place.path[..count] {
            let id = base(self.program, ty);
            if matches!(self.program.types.get(id), Ty::Struct(..) | Ty::Tuple(_)) {
                found.push(id);
            }
            ty = part(self.program, ty, step);
        }
        found
    }

    /// A place gets a new value. Structs around it are replaced, up to the first list or map.
    fn assigned(&mut self, place: &Place) {
        let is_part = |step: &PlaceStep| !matches!(step, PlaceStep::Field(_));
        if let Some(last) = place.path.iter().rposition(is_part) {
            for ty in self.on_the_way(place, last) {
                self.in_place.insert(ty.index());
            }
        }
    }

    fn with_locals(&mut self, locals: &IndexVec<LocalId, Local>, f: impl FnOnce(&mut Self)) {
        let locals = locals.iter().map(|local| local.ty).collect();
        let outer = std::mem::replace(&mut self.locals, locals);
        f(self);
        self.locals = outer;
    }
}

impl Visitor for Changes<'_> {
    fn component(&mut self, _: &Component) {
        // They are visited with their numbers.
    }

    fn func(&mut self, func: &Func) {
        self.comp = func.owner.map(|(comp, _)| comp);
        self.with_locals(&func.locals, |v| walk::walk_func(v, func));
        self.comp = None;
    }

    fn code(&mut self, code: &Code) {
        self.with_locals(&code.locals, |v| walk::walk_code(v, code));
    }

    fn stmt(&mut self, s: &Stmt) {
        if let StmtKind::Assign(place, _) | StmtKind::AssignOp(_, place, _) = &s.kind {
            self.assigned(place);
        }
        walk::walk_stmt(self, s);
    }

    fn expr(&mut self, e: &Expr) {
        if let ExprKind::CallMut(_, _, place, _) = &e.kind {
            let ty = base(self.program, place.ty);
            match self.program.types.get(ty) {
                Ty::List(_) | Ty::Map(..) | Ty::Set(_) => {
                    for ty in self.on_the_way(place, place.path.len()) {
                        self.in_place.insert(ty.index());
                    }
                }
                Ty::Struct(..) | Ty::Tuple(_) => {
                    let around = self.on_the_way(place, place.path.len());
                    self.follow.push((ty, around));
                    self.assigned(place);
                }
                _ => self.assigned(place),
            }
        }
        walk::walk_expr(self, e);
    }
}
