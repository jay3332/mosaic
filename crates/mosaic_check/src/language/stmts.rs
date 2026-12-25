//! Statements, patterns and places that change, which give names their values.

use mosaic_ir::{Iter, Pattern, PatternVar, Place, PlaceRoot, PlaceStep, Stmt, StmtKind, Ty, TyId};

use super::flow::{Flow, To, Value, args};
use super::mark::{filled, has_params, parts};

impl<'c> Flow<'c, '_> {
    pub fn stmt(&mut self, stmt: &'c Stmt) {
        let nowhere = To::default();
        match &stmt.kind {
            StmtKind::Let(local, value) => {
                let Some(name) = self.local(*local) else {
                    return;
                };
                let to = To::new(self.mark_of_name(name), name);
                let found = self.give(value, &to);
                self.name(name, &found);
                self.types.insert(name, value.ty);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                let found = self.flow(value, &nowhere);
                self.pattern(pattern, value.ty, found);
                if let Some(or_else) = or_else {
                    self.give(or_else, &nowhere);
                }
            }
            StmtKind::Assign(place, value) | StmtKind::AssignOp(_, place, value) => {
                let place = self.place(place);
                let to = To {
                    mark: place.mark,
                    place: place.from.first().copied(),
                    ..To::default()
                };
                self.give(value, &to);
            }
            StmtKind::Expr(e) | StmtKind::Defer(e) | StmtKind::Expect(e) => {
                self.give(e, &nowhere);
            }
            StmtKind::Return(value) => {
                if let Some(value) = value {
                    let to = self.ret.clone();
                    self.give(value, &to);
                }
            }
            StmtKind::Break | StmtKind::Continue => {}
            StmtKind::While(cond, body) => {
                self.give(cond, &nowhere);
                self.give(body, &nowhere);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                match iter {
                    Iter::Value(value) => {
                        let found = self.flow(value, &nowhere);
                        self.items(pattern, value.ty, found);
                    }
                    Iter::Range { start, end, .. } => {
                        self.give(start, &nowhere);
                        self.give(end, &nowhere);
                    }
                }
                self.give(body, &nowhere);
            }
        }
    }

    /// Names in a pattern for the items of a collection.
    pub fn items(&mut self, pattern: &Pattern, ty: TyId, value: Value) {
        match *self.c.kind(ty) {
            Ty::List(item) | Ty::Set(item) => self.pattern(pattern, item, value.part(0)),
            // Each item is a tuple with the key and the value, whose marks are those of the map.
            Ty::Map(key, item) => match pattern {
                Pattern::Tuple(parts) if parts.len() == 2 => {
                    self.pattern(&parts[0], key, value.clone().part(0));
                    self.pattern(&parts[1], item, value.part(1));
                }
                _ => self.pattern(pattern, ty, value),
            },
            _ => {}
        }
    }

    /// Gives a value to the names in a pattern.
    pub fn pattern(&mut self, pattern: &Pattern, ty: TyId, value: Value) {
        match pattern {
            Pattern::Any | Pattern::Const(_) | Pattern::Range(..) | Pattern::None => {}
            Pattern::Bind(var) => {
                let name = match var {
                    PatternVar::Local(id) => self.local(*id),
                    PatternVar::Cell(id) => self.cell(*id),
                };
                if let Some(name) = name {
                    self.name(name, &value);
                }
            }
            Pattern::Some(inner) => {
                if let Ty::Optional(of) = *self.c.kind(ty) {
                    self.pattern(inner, of, value.part(0));
                }
            }
            Pattern::Tuple(patterns) => {
                let types = parts(self.c, ty);
                for (i, (pattern, ty)) in patterns.iter().zip(types).enumerate() {
                    self.pattern(pattern, ty, value.clone().part(i));
                }
            }
            Pattern::Variant(case, patterns) => {
                let Ty::Enum(id, _) = *self.c.kind(ty) else {
                    return;
                };
                let known = args(&value.mark);
                for (pattern, (ty, mark, name)) in patterns.iter().zip(self.case(id, *case)) {
                    let mark = filled(self.c, ty, &mark, &known);
                    let from = if has_params(self.c, ty) {
                        value.from.clone()
                    } else {
                        vec![name]
                    };
                    self.pattern(pattern, ty, Value::new(mark, from));
                }
            }
            Pattern::Or(patterns) => {
                for pattern in patterns {
                    self.pattern(pattern, ty, value.clone());
                }
            }
        }
    }

    /// What is changed, with the name that it belongs to.
    pub fn place(&mut self, place: &'c Place) -> Value {
        let (name, mut ty) = match place.root {
            PlaceRoot::Local(id) => (self.local(id), self.locals[id].ty),
            PlaceRoot::Cell(id) => {
                let Some(comp) = self.comp else {
                    return Value::default();
                };
                (self.cell(id), self.program.comps[comp].cells[id].ty)
            }
        };
        let mut value = self.of_place(name);
        for step in &place.path {
            match step {
                PlaceStep::Field(index) => match *self.c.kind(ty) {
                    Ty::Struct(id, _) => {
                        let field = &self.c.structs[id].ast.fields[*index as usize];
                        let declared = self.program.structs[id].fields[*index as usize].ty;
                        let known = args(&value.mark);
                        value.mark = filled(self.c, declared, &self.written(&field.ty), &known);
                        if !has_params(self.c, declared) {
                            value.from = vec![field.name.span];
                        }
                        ty = declared;
                    }
                    _ => {
                        let part = parts(self.c, ty).get(*index as usize).copied();
                        ty = part.unwrap_or(ty);
                        value = value.part(*index as usize);
                    }
                },
                PlaceStep::Index(at) => {
                    self.give(at, &To::default());
                    ty = parts(self.c, ty).first().copied().unwrap_or(ty);
                    value = value.part(0);
                }
                PlaceStep::Key(at) => {
                    let to = To::default().with(value.mark.part(0));
                    self.give(at, &to);
                    ty = parts(self.c, ty).get(1).copied().unwrap_or(ty);
                    value = value.part(1);
                }
            }
        }
        value
    }
}
