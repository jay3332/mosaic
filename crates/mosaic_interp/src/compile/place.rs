//! Places: reading, writing and changing parts of variables and states.

use mosaic_ir::{BinaryOp, Expr, FuncId, IntTy, LocalId, Place, PlaceRoot, PlaceStep, Ty, TyId};

use super::Compiler;
use super::expr::changes;
use crate::cells::underlying;
use crate::code::{Class, N, Op, Path, Register, Repr, Step, V};

/// The last field that fits into an instruction together with a position.
const NEAR: u32 = u16::MAX as u32;

/// A place whose positions and keys have been evaluated.
pub(super) struct Target {
    root: Root,
    steps: Vec<Step>,
    ty: TyId,
}

#[derive(Clone, Copy)]
enum Root {
    Local(Register),
    Cell(u8, u16),
}

impl<'p> Compiler<'p> {
    /// Evaluates the positions and keys of a place, which is used when what comes `after` it has been evaluated as well.
    pub(super) fn target(&mut self, place: &'p Place, after: &'p [Expr]) -> Target {
        let root = match place.root {
            PlaceRoot::Local(local) => Root::Local(self.registers[local]),
            PlaceRoot::Cell(cell) => {
                let (hops, i) = self.cell_place(cell);
                Root::Cell(hops, i)
            }
        };
        let mut steps = Vec::with_capacity(place.path.len());
        for (at, step) in place.path.iter().enumerate() {
            steps.push(match step {
                PlaceStep::Field(i) => Step::Field(*i),
                PlaceStep::Index(e) => {
                    let further = place.path[at + 1..].iter().filter_map(|step| match step {
                        PlaceStep::Index(e) | PlaceStep::Key(e) => Some(e),
                        PlaceStep::Field(_) => None,
                    });
                    let after: Vec<&Expr> = further.chain(after).collect();
                    let register = self.operand(e, &after);
                    Step::Index(self.number(register))
                }
                PlaceStep::Key(e) => {
                    let d = self.new_value();
                    self.value_into(e, d);
                    Step::Key(d)
                }
            });
        }
        Target {
            root,
            steps,
            ty: place.ty,
        }
    }

    fn path(&mut self, steps: &[Step]) -> u32 {
        self.chunk.paths.push(Path {
            steps: steps.to_vec(),
            spans: Vec::new(),
        });
        self.chunk.paths.len() as u32 - 1
    }

    /// `place = value`
    pub(super) fn assign(&mut self, place: &'p Place, value: &'p Expr) {
        if let Some(d) = self.lifted_place(place) {
            self.put(value, Register::N(d));
            return;
        }
        let target = self.target(place, std::slice::from_ref(value));
        if target.steps.is_empty() {
            match target.root {
                Root::Local(Register::None) => self.run(value),
                Root::Local(d) => self.put(value, d),
                Root::Cell(hops, i) => match (self.get(value), self.repr(value.ty)) {
                    (Register::N(s), Repr::Number(class)) => {
                        self.emit(Op::SetCellN { hops, i, s, class })
                    }
                    (Register::V(s), _) => {
                        let own = self.new_value();
                        self.emit(Op::Copy { d: own, s });
                        self.emit(Op::SetCell { hops, i, s: own });
                    }
                    _ => {}
                },
            }
            return;
        }
        // Numbers go straight to where they belong.
        if self.repr(target.ty).is_number() {
            let s = self.get(value);
            self.write(&target, s);
            return;
        }
        let s = self.new_value();
        self.value_into(value, s);
        self.write_value(&target, s);
    }

    /// `place op= value`
    pub(super) fn assign_op(&mut self, op: BinaryOp, place: &'p Place, value: &'p Expr) {
        if let Some(d) = self.lifted_place(place) {
            self.assign_op_to(op, place.ty, None, d, value);
            return;
        }
        let target = self.target(place, std::slice::from_ref(value));
        if let (PlaceRoot::Local(local), [], Root::Local(Register::N(d))) =
            (place.root, &target.steps[..], target.root)
        {
            self.assign_op_to(op, place.ty, Some(local), d, value);
            return;
        }
        let first = self.read(&target);
        let second = self.get(value);
        let d = self.new_number();
        self.operate(op, place.ty, value.ty, place.ty, first, second, d);
        self.write(&target, Register::N(d));
    }

    /// The same for a register, which belongs to a local or has a field for a while.
    fn assign_op_to(
        &mut self,
        op: BinaryOp,
        ty: TyId,
        local: Option<LocalId>,
        d: N,
        value: &'p Expr,
    ) {
        let is_int = matches!(
            self.program.types.get(underlying(self.program, ty)),
            Ty::Int(IntTy::I32)
        );
        let k = Self::small(value).filter(|_| is_int);
        let with = match (op, k) {
            (BinaryOp::Add, Some(k)) => Some(Op::AddK { d, a: d, k }),
            (BinaryOp::Sub, Some(k)) => k.checked_neg().map(|k| Op::AddK { d, a: d, k }),
            (BinaryOp::Mul, Some(k)) => Some(Op::MulK { d, a: d, k }),
            _ => None,
        };
        if let Some(op) = with {
            self.emit(op);
            return;
        }
        let first = if local.is_some_and(|local| changes(value, local)) {
            let old = self.new_number();
            self.emit(Op::CopyN { d: old, s: d });
            Register::N(old)
        } else {
            Register::N(d)
        };
        let second = self.get(value);
        self.operate(op, ty, value.ty, ty, first, second, d);
    }

    /// Reads a place into a new register.
    fn read(&mut self, target: &Target) -> Register {
        let d = self.fresh(self.repr(target.ty));
        let mark = self.top;
        let root = match (target.root, &target.steps[..]) {
            (Root::Local(s), []) => {
                self.copy(d, s);
                return d;
            }
            (Root::Cell(hops, i), []) => {
                match d {
                    Register::None => {}
                    Register::N(d) => self.emit(Op::CellN { d, hops, i }),
                    Register::V(d) => self.emit(Op::Cell { d, hops, i }),
                }
                return d;
            }
            (Root::Local(s), _) => self.value(s),
            (Root::Cell(hops, i), _) => {
                let s = self.new_value();
                self.emit(Op::Cell { d: s, hops, i });
                s
            }
        };
        match (&target.steps[..], d) {
            (_, Register::None) => {}
            ([Step::Index(i)], Register::N(d)) => self.emit(Op::ItemN {
                d,
                list: root,
                i: *i,
            }),
            ([Step::Index(i)], Register::V(d)) => self.emit(Op::Item {
                d,
                list: root,
                i: *i,
            }),
            ([Step::Field(i)], Register::N(d)) => self.emit(Op::FieldN { d, s: root, i: *i }),
            ([Step::Field(i)], Register::V(d)) => self.emit(Op::Field { d, s: root, i: *i }),
            ([Step::Index(i), Step::Field(field @ 0..=NEAR)], Register::N(d)) => {
                self.emit(Op::ItemFieldN {
                    d,
                    list: root,
                    i: *i,
                    field: *field as u16,
                });
            }
            ([Step::Index(i), Step::Field(field @ 0..=NEAR)], Register::V(d)) => {
                self.emit(Op::ItemField {
                    d,
                    list: root,
                    i: *i,
                    field: *field as u16,
                });
            }
            (steps, Register::N(d)) => {
                let path = self.path(steps);
                self.emit(Op::GetPathN { d, s: root, path });
            }
            (steps, Register::V(d)) => {
                let path = self.path(steps);
                self.emit(Op::GetPath { d, s: root, path });
            }
        }
        if matches!(target.root, Root::Cell(..)) {
            self.emit(Op::Drop { s: root });
        }
        self.top = mark;
        d
    }

    /// Writes what is in a register into a place.
    fn write(&mut self, target: &Target, s: Register) {
        let class = match self.repr(target.ty) {
            Repr::Number(class) => class,
            _ => Class::Int,
        };
        match (target.root, &target.steps[..], s) {
            (Root::Local(d), [], _) => self.copy(d, s),
            (Root::Cell(hops, i), [], Register::N(s)) => {
                self.emit(Op::SetCellN { hops, i, s, class })
            }
            (root, steps, Register::N(s)) => {
                let path = match steps {
                    [Step::Index(_)] | [Step::Field(_)] => 0,
                    [Step::Index(_), Step::Field(0..=NEAR)] => 0,
                    _ => self.path(steps),
                };
                self.change(root, |c, to| {
                    c.emit(match *steps {
                        [Step::Index(i)] => Op::SetItemN {
                            list: to,
                            i,
                            s,
                            class,
                        },
                        [Step::Field(i)] => Op::SetFieldN {
                            target: to,
                            i,
                            s,
                            class,
                        },
                        [Step::Index(i), Step::Field(field @ 0..=NEAR)] => Op::SetItemFieldN {
                            list: to,
                            i,
                            field: field as u16,
                            s,
                            class,
                        },
                        _ => Op::SetPathN {
                            target: to,
                            s,
                            class,
                            path,
                        },
                    });
                });
            }
            _ => {
                let v = self.new_value();
                self.close(v, s, target.ty);
                self.write_value(target, v);
            }
        }
    }

    /// Writes a value into a place. The register is empty afterwards.
    pub(super) fn write_value(&mut self, target: &Target, s: V) {
        match (target.root, &target.steps[..]) {
            (Root::Local(d), []) => self.open_into(d, s),
            (Root::Cell(hops, i), []) => self.emit(Op::SetCell { hops, i, s }),
            (root, [Step::Index(i)]) => {
                let i = *i;
                self.change(root, |c, list| c.emit(Op::SetItem { list, i, s }));
            }
            (root, [Step::Field(i)]) => {
                let i = *i;
                self.change(root, |c, target| c.emit(Op::SetField { target, i, s }));
            }
            (root, [Step::Index(i), Step::Field(field @ 0..=NEAR)]) => {
                let (i, field) = (*i, *field as u16);
                self.change(root, |c, list| {
                    c.emit(Op::SetItemField { list, i, field, s });
                });
            }
            (root, steps) => {
                let path = self.path(steps);
                self.change(root, |c, target| c.emit(Op::SetPath { target, s, path }));
            }
        }
    }

    /// Changes the value of a variable or state where it is.
    fn change(&mut self, root: Root, f: impl FnOnce(&mut Self, V)) {
        match root {
            Root::Local(register) => {
                let register = self.value(register);
                f(self, register);
            }
            Root::Cell(hops, i) => {
                let own = self.new_value();
                self.emit(Op::TakeCell { d: own, hops, i });
                f(self, own);
                self.emit(Op::SetCell { hops, i, s: own });
            }
        }
    }

    /// Whether something could see the place while a mutating function changes its value.
    pub(super) fn is_watched(&self, target: &Target, func: FuncId, args: &[Expr]) -> bool {
        matches!(target.root, Root::Cell(..))
            && (!self.program.funcs[func].needs.is_empty()
                || args.iter().any(|a| self.source.facts.opaque[a.ty]))
    }

    /// Puts the value of a place into a register for changing it. Unless it is watched, the place is empty until it is written.
    pub(super) fn take(&mut self, target: &Target, d: Register, watched: bool) {
        let Register::V(d) = d else {
            let s = self.read(target);
            self.copy(d, s);
            return;
        };
        if watched {
            let s = self.read(target);
            self.copy(Register::V(d), s);
            if let Register::V(s) = s {
                self.emit(Op::Drop { s });
            }
            return;
        }
        match (target.root, &target.steps[..]) {
            (Root::Local(Register::V(s)), []) => self.emit(Op::Move { d, s }),
            (Root::Cell(hops, i), []) => self.emit(Op::TakeCell { d, hops, i }),
            (root, steps) => {
                let path = self.path(steps);
                self.change(root, |c, target| c.emit(Op::TakePath { d, target, path }));
            }
        }
    }

    /// The register of a list that can be changed where it is.
    pub(super) fn in_place(&self, target: &Target) -> Option<V> {
        match (target.root, &target.steps[..]) {
            (Root::Local(Register::V(v)), []) => Some(v),
            _ => None,
        }
    }
}
