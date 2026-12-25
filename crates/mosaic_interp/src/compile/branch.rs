//! Conditions and patterns.

use mosaic_ir::{BinaryOp, Const, Expr, ExprKind, IntTy, Pattern, PatternVar, Ty, TyId, UnaryOp};

use super::{Compiler, Label, constant};
use crate::Value;
use crate::cells::{can_be_none, underlying};
use crate::code::{Class, N, Op, Register, Repr, V};

impl<'p> Compiler<'p> {
    /// Jumps if a `bool` is `when`, and goes on otherwise.
    pub(super) fn jump_if(&mut self, e: &'p Expr, when: bool, to: Label) {
        let outer = self.span;
        if e.span != mosaic_base::Span::default() {
            self.span = e.span;
        }
        let mark = self.top;
        match &e.kind {
            ExprKind::Const(Const::Bool(v)) => {
                if *v == when {
                    self.jump(to);
                }
            }
            ExprKind::Unary(UnaryOp::Not, a) => self.jump_if(a, !when, to),
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                // The value that the first side decides alone.
                let decides = matches!(e.kind, ExprKind::Or(..));
                if when == decides {
                    self.jump_if(a, when, to);
                    self.jump_if(b, when, to);
                } else {
                    let decided = self.label();
                    self.jump_if(a, decides, decided);
                    self.jump_if(b, when, to);
                    self.place(decided);
                }
            }
            ExprKind::Is(value, pattern) => {
                let s = self.get(value);
                if when {
                    let no = self.label();
                    self.pattern(pattern, s, value.ty, no);
                    self.jump(to);
                    self.place(no);
                } else {
                    self.pattern(pattern, s, value.ty, to);
                }
            }
            ExprKind::Binary(op, a, b) if matches!(self.repr(a.ty), Repr::Number(_)) => {
                self.jump_if_compares(*op, a, b, when, to);
            }
            _ => {
                let s = self.number_of(e);
                self.emit(if when {
                    Op::If { s, to: to.0 }
                } else {
                    Op::IfNot { s, to: to.0 }
                });
            }
        }
        self.top = mark;
        self.span = outer;
    }

    fn jump_if_compares(&mut self, op: BinaryOp, a: &'p Expr, b: &'p Expr, when: bool, to: Label) {
        let Repr::Number(class) = self.repr(a.ty) else {
            unreachable!("checked by the caller")
        };
        let to = to.0;
        if class != Class::Float
            && class != Class::UInt64
            && let Some(k) = Self::small(b)
        {
            let a = self.number_of(a);
            // Everything in terms of `<`, `>=`, `==` and `!=`.
            use BinaryOp as B;
            let (op, k) = match (op, k.checked_add(1)) {
                (B::Le, Some(next)) => (B::Lt, next),
                (B::Gt, Some(next)) => (B::Ge, next),
                _ => (op, k),
            };
            let op = if when { op } else { opposite(op) };
            let with = match op {
                B::Lt => Some(Op::IfLtK { a, k, to }),
                B::Ge => Some(Op::IfGeK { a, k, to }),
                B::Eq => Some(Op::IfEqK { a, k, to }),
                B::Ne => Some(Op::IfNeK { a, k, to }),
                _ => None,
            };
            match with {
                Some(op) => self.emit(op),
                // `<=` or `>` with the greatest `int`.
                None => {
                    let b = self.new_number();
                    self.emit(Op::Int { d: b, k });
                    self.emit(match op {
                        B::Le => Op::IfLe { a, b, to },
                        _ => Op::IfLt { a: b, b: a, to },
                    });
                }
            }
            return;
        }
        let first = self.operand(a, &[b]);
        let second = self.get(b);
        let (a, b) = (self.number(first), self.number(second));
        self.jump_if_related(class, op, a, b, when, to);
    }

    fn jump_if_related(&mut self, class: Class, op: BinaryOp, a: N, b: N, when: bool, to: u32) {
        use BinaryOp as B;
        let (op, a, b) = match op {
            B::Gt => (B::Lt, b, a),
            B::Ge => (B::Le, b, a),
            op => (op, a, b),
        };
        let op = match (class, op) {
            // With NaN, "not less" isn't "greater or equal".
            (Class::Float, B::Lt) if when => Op::IfLtF { a, b, to },
            (Class::Float, B::Lt) => Op::IfNotLtF { a, b, to },
            (Class::Float, B::Le) if when => Op::IfLeF { a, b, to },
            (Class::Float, B::Le) => Op::IfNotLeF { a, b, to },
            (Class::Float, _) | (Class::UInt64, B::Lt | B::Le) => {
                let d = self.new_number();
                self.emit(match (class, op) {
                    (Class::Float, B::Eq) => Op::EqF { d, a, b },
                    (Class::Float, _) => Op::NeF { d, a, b },
                    (_, B::Lt) => Op::LtU { d, a, b },
                    _ => Op::LeU { d, a, b },
                });
                if when {
                    Op::If { s: d, to }
                } else {
                    Op::IfNot { s: d, to }
                }
            }
            (_, op) => match if when { op } else { opposite(op) } {
                B::Lt => Op::IfLt { a, b, to },
                B::Le => Op::IfLe { a, b, to },
                B::Gt => Op::IfLt { a: b, b: a, to },
                B::Ge => Op::IfLe { a: b, b: a, to },
                B::Eq => Op::IfEq { a, b, to },
                _ => Op::IfNe { a, b, to },
            },
        };
        self.emit(op);
    }

    /// Tests what is in a register, and gives names to its parts. Jumps to `fail` if it doesn't match.
    pub(super) fn pattern(&mut self, pattern: &Pattern, s: Register, ty: TyId, fail: Label) {
        match pattern {
            Pattern::Any => {}
            Pattern::Bind(PatternVar::Local(local)) => self.copy(self.registers[*local], s),
            Pattern::Bind(PatternVar::Cell(cell)) => {
                let v = self.new_value();
                self.close(v, s, ty);
                // The code runs in the block that has the names.
                let (hops, i) = self.cell_place(*cell);
                self.emit(Op::Bind { hops, i, s: v });
            }
            Pattern::Const(c) => match (constant::bits(c), c) {
                (Some(bits), _) => {
                    let (s, b) = (self.number(s), self.new_number());
                    self.load_bits(b, bits);
                    self.jump_unless(ty, BinaryOp::Eq, s, b, fail);
                }
                (None, Const::Str(text)) => {
                    let (a, b, d) = (self.value(s), self.new_value(), self.new_number());
                    self.load(b, Value::str(text.as_str()));
                    let by_memory = true;
                    self.emit(Op::EqV { d, a, b, by_memory });
                    self.emit(Op::IfNot { s: d, to: fail.0 });
                }
                _ => {}
            },
            Pattern::Range(low, high, exclusive) => {
                let (s, b) = (self.number(s), self.new_number());
                self.load_bits(b, constant::bits(low).unwrap_or_default());
                self.jump_unless(ty, BinaryOp::Le, b, s, fail);
                self.load_bits(b, constant::bits(high).unwrap_or_default());
                let op = if *exclusive {
                    BinaryOp::Lt
                } else {
                    BinaryOp::Le
                };
                self.jump_unless(ty, op, s, b, fail);
            }
            Pattern::Variant(case, parts) => {
                let Ty::Enum(id, _) = self.program.types.get(underlying(self.program, ty)) else {
                    self.broken("a pattern for an enum meets something else");
                    return;
                };
                let cases = &self.program.enums[*id].cases;
                match s {
                    Register::N(a) => {
                        self.emit(Op::IfNeK {
                            a,
                            k: *case as i32,
                            to: fail.0,
                        });
                    }
                    _ => {
                        let s = self.value(s);
                        if cases.len() > 1 {
                            self.emit(Op::IfNotCase {
                                s,
                                case: *case,
                                to: fail.0,
                            });
                        }
                        for (i, (part, (_, ty))) in
                            parts.iter().zip(&cases[*case as usize].payload).enumerate()
                        {
                            self.part(part, s, i as u32, *ty, true, fail);
                        }
                    }
                }
            }
            Pattern::None => {
                let s = self.value(s);
                self.emit(Op::IfSome { s, to: fail.0 });
            }
            Pattern::Some(inner) => {
                let s = self.value(s);
                self.emit(Op::IfNone { s, to: fail.0 });
                if matches!(**inner, Pattern::Any) {
                    return;
                }
                let Ty::Optional(ty) = self.program.types.get(underlying(self.program, ty)) else {
                    self.broken("a pattern for an optional meets something else");
                    return;
                };
                let register = self.inside(s, *ty);
                self.pattern(inner, register, *ty, fail);
            }
            Pattern::Tuple(parts) => {
                let s = self.value(s);
                let Ty::Tuple(types) = self.program.types.get(underlying(self.program, ty)) else {
                    self.broken("a pattern for a tuple meets something else");
                    return;
                };
                for (i, (part, ty)) in parts.iter().zip(types).enumerate() {
                    self.part(part, s, i as u32, *ty, false, fail);
                }
            }
            Pattern::Or(patterns) => {
                let matched = self.label();
                let mark = self.top;
                for (i, pattern) in patterns.iter().enumerate() {
                    self.top = mark;
                    if i + 1 == patterns.len() {
                        self.pattern(pattern, s, ty, fail);
                    } else {
                        let next = self.label();
                        self.pattern(pattern, s, ty, next);
                        self.jump(matched);
                        self.place(next);
                    }
                }
                self.place(matched);
            }
        }
    }

    /// What an optional that isn't `none` holds.
    fn inside(&mut self, s: V, ty: TyId) -> Register {
        if can_be_none(self.program, ty) {
            let d = self.new_value();
            self.emit(Op::Unwrap { d, s });
            return Register::V(d);
        }
        self.open(s, ty)
    }

    fn part(&mut self, pattern: &Pattern, s: V, i: u32, ty: TyId, payload: bool, fail: Label) {
        if matches!(pattern, Pattern::Any) {
            return;
        }
        // Straight into the register of the name.
        let d = match pattern {
            Pattern::Bind(PatternVar::Local(local)) => self.registers[*local],
            _ => self.fresh(self.repr(ty)),
        };
        match (d, payload) {
            (Register::None, _) => {}
            (Register::N(d), true) => self.emit(Op::PayloadN { d, s, i }),
            (Register::N(d), false) => self.emit(Op::FieldN { d, s, i }),
            (Register::V(d), true) => self.emit(Op::Payload { d, s, i }),
            (Register::V(d), false) => self.emit(Op::Field { d, s, i }),
        }
        self.pattern(pattern, d, ty, fail);
    }

    fn jump_unless(&mut self, ty: TyId, op: BinaryOp, a: N, b: N, fail: Label) {
        let class = match self.repr(ty) {
            Repr::Number(class) => class,
            _ => Class::Int,
        };
        debug_assert!(
            class != Class::UInt64
                || matches!(
                    self.program.types.get(underlying(self.program, ty)),
                    Ty::Int(IntTy::U64)
                )
        );
        self.jump_if_related(class, op, a, b, false, fail.0);
    }
}

/// The comparison that holds exactly when `op` doesn't, for types where that exists.
fn opposite(op: BinaryOp) -> BinaryOp {
    match op {
        BinaryOp::Eq => BinaryOp::Ne,
        BinaryOp::Ne => BinaryOp::Eq,
        BinaryOp::Lt => BinaryOp::Ge,
        BinaryOp::Ge => BinaryOp::Lt,
        BinaryOp::Le => BinaryOp::Gt,
        _ => BinaryOp::Le,
    }
}
