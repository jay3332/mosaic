//! Checks locals, cells, places and patterns.

use super::*;
use crate::types_util::underlying;

impl<'v, 'a> Body<'v, 'a> {
    pub(super) fn read_local(&mut self, id: LocalId) {
        if self
            .flow
            .as_ref()
            .is_some_and(|set| !set.contains(id.0 as usize))
        {
            let name = local_name(self.locals, id);
            self.v
                .error(format!("local {name} is read where it may not be set"));
        }
    }

    /// Sets a local for the first time.
    pub(super) fn introduce(&mut self, id: LocalId, ty: TyId) {
        let local = &self.locals[id];
        if !self.accepts(local.ty, ty) {
            let message = format!(
                "local {} is `{}` but is set to `{}`",
                local_name(self.locals, id),
                self.name(local.ty),
                self.name(ty)
            );
            self.v.error(message);
        }
        if !self.introduced.insert(id.0 as usize) {
            let name = local_name(self.locals, id);
            self.v
                .error(format!("local {name} is introduced more than once"));
        }
        if let Some(flow) = &mut self.flow {
            flow.insert(id.0 as usize);
        }
    }

    /// The type of a cell that can be used here.
    pub(super) fn cell(&self, id: CellId) -> Option<TyId> {
        let comp = self.at.comp?;
        self.v
            .visible(self.at, id)
            .then(|| self.v.program.comps[comp].cells[id].ty)
    }

    pub(super) fn place(&mut self, place: &'a Place) {
        let Some(ty) = self.type_of_place(place) else {
            return;
        };
        if !self.accepts(place.ty, ty) {
            self.recorded_wrong(place, ty);
        }
    }

    /// A place that a function changes. It can take a value of a refinement type for one of its base, as `swap` does with an `int[3]`. That the
    /// condition still holds after it is for the checker to know.
    pub(super) fn place_as_base(&mut self, place: &'a Place) {
        let program = self.v.program;
        let Some(ty) = self.type_of_place(place) else {
            return;
        };
        let mut base = ty;
        for _ in 0..=program.refined.len() {
            match self.ty(base) {
                Ty::Refined(id) if !self.accepts(place.ty, base) => {
                    base = program.refined[*id].base;
                }
                _ => break,
            }
        }
        if !self.accepts(place.ty, base) {
            self.recorded_wrong(place, ty);
        }
    }

    fn recorded_wrong(&mut self, place: &Place, ty: TyId) {
        let message = format!(
            "a place of type `{}` is recorded as `{}`",
            self.name(ty),
            self.name(place.ty)
        );
        self.v.error(message);
    }

    /// The type that a place has where it is, if there is such a place.
    fn type_of_place(&mut self, place: &'a Place) -> Option<TyId> {
        let program = self.v.program;
        let mut ty = match place.root {
            PlaceRoot::Local(id) => {
                self.read_local(id);
                let is_self = self
                    .func
                    .is_some_and(|f| f.inout_self && f.captures == id.0);
                if !self.locals[id].mutable && !is_self {
                    let name = local_name(self.locals, id);
                    self.v
                        .error(format!("local {name} is changed but isn't `var`"));
                }
                self.locals[id].ty
            }
            PlaceRoot::Cell(id) => {
                let Some(ty) = self.cell(id) else {
                    self.v.error("a cell that can't be used here is changed");
                    return None;
                };
                let kind = self.at.comp.map(|c| &program.comps[c].cells[id].kind);
                if !matches!(kind, Some(CellKind::State(_))) {
                    let name = program.comps[self.at.comp.unwrap_or(CompId(0))].cells[id].name;
                    self.v
                        .error(format!("cell `{name}` is changed but isn't `state`"));
                }
                ty
            }
        };
        for step in &place.path {
            // The parts of a value of a refinement type are those of its base.
            let base = self.ty(underlying(program, ty));
            let next = match step {
                PlaceStep::Field(i) => match base {
                    Ty::Tuple(parts) => parts.get(*i as usize).copied(),
                    Ty::Struct(id, args) => {
                        let field = program.structs[*id].fields.get(*i as usize);
                        field.and_then(|f| self.instance_of(f.ty, args))
                    }
                    _ => None,
                },
                PlaceStep::Index(e) => {
                    self.typed(e, TypeTable::INT, "an index");
                    match base {
                        Ty::List(item) => Some(*item),
                        _ => None,
                    }
                }
                PlaceStep::Key(e) => {
                    self.expr(e);
                    match base {
                        Ty::Map(key, value) => {
                            self.has_type(e, *key, "a key");
                            Some(*value)
                        }
                        _ => None,
                    }
                }
            };
            match next {
                Some(next) => ty = next,
                None => {
                    let message = format!("`{}` has no {step:?}", self.name(ty));
                    self.v.error(message);
                    return None;
                }
            }
        }
        Some(ty)
    }

    /// The type that `pattern` is with these type arguments, if it exists in the program.
    pub(super) fn instance_of(&self, pattern: TyId, args: &[TyId]) -> Option<TyId> {
        let program = self.v.program;
        if args.is_empty() {
            return Some(pattern);
        }
        program
            .types
            .iter()
            .map(|(id, _)| id)
            .find(|id| matches(program, pattern, Env::of(args), *id))
    }

    // Patterns

    pub(super) fn pattern(&mut self, pattern: &'a Pattern, ty: TyId) {
        // Values of a refinement type look like those of its base. Names keep the type.
        let ty = match pattern {
            Pattern::Any | Pattern::Bind(_) | Pattern::Or(_) => ty,
            _ => crate::types_util::underlying(self.v.program, ty),
        };
        let wrong = match (pattern, self.ty(ty)) {
            (Pattern::Any, _) => false,
            (Pattern::Bind(PatternVar::Local(id)), _) => {
                self.introduce(*id, ty);
                false
            }
            (Pattern::Bind(PatternVar::Cell(id)), _) => {
                match self.cell(*id) {
                    Some(actual) if self.accepts(actual, ty) => {}
                    Some(actual) => {
                        let message = format!(
                            "a cell of type `{}` is bound to `{}`",
                            self.name(actual),
                            self.name(ty)
                        );
                        self.v.error(message);
                    }
                    None => self.v.error("a pattern binds a cell of another block"),
                }
                self.bound_cells.push(*id);
                false
            }
            (_, Ty::Error) => self.v.stage != Stage::Checked,
            (Pattern::Const(c), _) => !self.constant_fits(c, ty),
            (
                Pattern::Range(a, b, _),
                Ty::Int(_) | Ty::Char | Ty::Float | Ty::Float32 | Ty::Dim(_),
            ) => !self.constant_fits(a, ty) || !self.constant_fits(b, ty),
            (Pattern::Variant(case, parts), Ty::Enum(id, args)) => {
                let program = self.v.program;
                match program.enums[*id].cases.get(*case as usize) {
                    Some(case) if case.payload.len() == parts.len() => {
                        for (part, (_, ty)) in parts.iter().zip(&case.payload) {
                            match self.instance_of(*ty, args) {
                                Some(ty) => self.pattern(part, ty),
                                // A type that isn't in the table has no names bound to it, but parts can be skipped.
                                None if matches!(part, Pattern::Any) => {}
                                None => self.v.error("a pattern for a type that doesn't exist"),
                            }
                        }
                        false
                    }
                    _ => true,
                }
            }
            (Pattern::None, Ty::Optional(_)) => false,
            (Pattern::Some(part), Ty::Optional(inner)) => {
                self.pattern(part, *inner);
                false
            }
            (Pattern::Tuple(parts), Ty::Tuple(types)) if parts.len() == types.len() => {
                for (part, ty) in parts.iter().zip(types) {
                    self.pattern(part, *ty);
                }
                false
            }
            (Pattern::Or(parts), _) => {
                self.or_pattern(parts, ty);
                false
            }
            _ => true,
        };
        if wrong {
            let message = format!("pattern {pattern:?} doesn't fit `{}`", self.name(ty));
            self.v.error(message);
        }
    }

    fn constant_fits(&mut self, c: &Const, ty: TyId) -> bool {
        let before = self.v.errors.len();
        self.constant(
            &Expr::new(ExprKind::Const(c.clone()), ty, mosaic_base::Span::default()),
            c,
        );
        let fits = self.v.errors.len() == before;
        self.v.errors.truncate(before);
        fits
    }

    /// Every alternative must bind the same names.
    fn or_pattern(&mut self, parts: &'a [Pattern], ty: TyId) {
        let (introduced, flow) = (self.introduced.clone(), self.flow.clone());
        let start = self.bound_cells.len();
        let mut first: Option<(BitSet, Vec<CellId>)> = None;
        for part in parts {
            self.introduced = introduced.clone();
            self.flow = flow.clone();
            self.bound_cells.truncate(start);
            self.pattern(part, ty);
            let mut cells = self.bound_cells[start..].to_vec();
            cells.sort_unstable();
            let names = (self.introduced.clone(), cells);
            if *first.get_or_insert_with(|| names.clone()) != names {
                self.v
                    .error("alternatives of a pattern don't bind the same names");
            }
        }
    }
}
