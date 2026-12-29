//! Expressions.

use mosaic_ir::{
    BinaryOp, Conversion, Dim, Expr, ExprKind, IntTy, LocalId, PlaceRoot, Quantifier, StmtKind, Ty,
    TyId, TypeTable, UnaryOp,
    stops::can_stop,
    visit::{Visitor, read},
};

use super::{Compiler, Label, constant};
use crate::cells::{can_be_none, holds, underlying};
use crate::code::{Among, Class, N, Op, Register, Repr, Text, V};
use crate::{List, Map, Set, Value};

/// How many parts are put into a list, set or map at once.
const AT_ONCE: usize = 32;

impl<'p> Compiler<'p> {
    /// Evaluates an expression and says where the result is: in the register of a local, which may be changed later, or in a new one.
    pub(super) fn get(&mut self, e: &'p Expr) -> Register {
        self.expr(e, None)
    }

    /// Evaluates an expression into a register.
    pub(super) fn put(&mut self, e: &'p Expr, d: Register) {
        let result = self.expr(e, Some(d));
        self.copy(d, result);
    }

    /// Evaluates an expression for its effects.
    pub(super) fn run(&mut self, e: &'p Expr) {
        let mark = self.top;
        if let Register::V(s) = self.get(e)
            && s >= mark.values
        {
            self.emit(Op::Drop { s });
        }
        self.top = mark;
    }

    pub(super) fn number_of(&mut self, e: &'p Expr) -> N {
        let register = self.get(e);
        self.number(register)
    }

    pub(super) fn value_of(&mut self, e: &'p Expr) -> V {
        let register = self.get(e);
        self.value(register)
    }

    /// Evaluates an operand. It keeps its value while those after it are evaluated.
    pub(super) fn operand(&mut self, e: &'p Expr, after: &[&'p Expr]) -> Register {
        if let ExprKind::Local(id) = &e.kind
            && self.locals[*id].mutable
            && after.iter().any(|e| changes(e, *id))
        {
            let d = self.fresh(self.repr(e.ty));
            self.copy(d, self.registers[*id]);
            return d;
        }
        self.get(e)
    }

    /// Evaluates an expression and makes a value of the result, whatever its type.
    pub(super) fn value_into(&mut self, e: &'p Expr, d: V) {
        if let Some(value) = constant::value(self.program, e) {
            self.load(d, value);
            self.proved(e, Register::V(d));
            return;
        }
        let mark = self.top;
        if self.repr(e.ty) == Repr::Value {
            self.put(e, Register::V(d));
        } else {
            let s = self.get(e);
            if e.ty != TypeTable::NEVER {
                self.close(d, s, e.ty);
            }
        }
        self.top = mark;
    }

    /// Evaluates several expressions to values that follow each other.
    pub(super) fn values_in_a_row(
        &mut self,
        parts: impl IntoIterator<Item = &'p Expr>,
    ) -> (V, u16) {
        let (at, mut n) = (self.top.values, 0);
        for part in parts {
            let d = self.new_value();
            self.value_into(part, d);
            n += 1;
        }
        (at, n)
    }

    /// Evaluates an expression. With `want`, the result is there or in another register from which it has to be copied.
    pub(super) fn expr(&mut self, e: &'p Expr, want: Option<Register>) -> Register {
        if let Some((_, known)) = self.known.iter().find(|(known, _)| std::ptr::eq(*known, e)) {
            return *known;
        }
        let outer = self.span;
        if e.span != mosaic_base::Span::default() {
            self.span = e.span;
        }
        let result = self.expr_here(e, want);
        self.proved(e, result);
        self.span = outer;
        result
    }

    /// Whoever tests the checker wants to know whether a value of a refinement type really is one. So everything is looked at that gives or
    /// reads one, because not only a conversion makes them: a function of a trait that the base implements says `Self` too.
    fn proved(&mut self, e: &Expr, s: Register) {
        if !self.source.facts.checks_proofs {
            return;
        }
        let program = self.program;
        let is_refined = |ty: &Ty| matches!(ty, Ty::Refined(_));
        let looks = is_refined(program.types.get(e.ty))
            || matches!(&e.kind, ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..)
                if program.funcs[*func].ret != e.ty && holds(program, e.ty, is_refined));
        if !looks || s == Register::None {
            return;
        }
        let mark = self.top;
        let v = match s {
            Register::V(v) => v,
            _ => {
                let v = self.new_value();
                self.close(v, s, e.ty);
                v
            }
        };
        self.emit(Op::Proved { s: v, ty: e.ty });
        self.top = mark;
    }

    /// Where a result goes that is written only when everything it depends on has been read.
    fn result(&mut self, e: &Expr, want: Option<Register>) -> Register {
        want.unwrap_or_else(|| self.fresh(self.repr(e.ty)))
    }

    fn expr_here(&mut self, e: &'p Expr, want: Option<Register>) -> Register {
        match &e.kind {
            ExprKind::Local(id) => return self.registers[*id],
            ExprKind::Block(stmts, value) => {
                return self.block(stmts, value.as_deref(), e.ty, want);
            }
            ExprKind::Call(..)
            | ExprKind::CallMut(..)
            | ExprKind::CallValue(..)
            | ExprKind::CallService(..)
            | ExprKind::Await(_) => return self.call(e, want, false),
            ExprKind::Spawn(task) => return self.get(task),
            ExprKind::Field(a, i) => {
                if let Some(n) = self.lifted_field(a, *i) {
                    return Register::N(n);
                }
            }
            ExprKind::Const(c) if want.is_none() => {
                if let Some(n) = self.pinned(c) {
                    return Register::N(n);
                }
            }
            _ => {}
        }
        let d = self.result(e, want);
        let mark = self.top;
        match &e.kind {
            ExprKind::Const(c) => match d {
                Register::N(d) => self.load_bits(d, constant::bits(c).unwrap_or_default()),
                Register::V(d) => {
                    let value = constant::value(self.program, e).unwrap_or_default();
                    self.load(d, value);
                }
                Register::None => {}
            },
            ExprKind::Cell(cell) => self.read_cell(*cell, d),
            ExprKind::Global(id) => self.read_slowly(d, |d| Op::Global { d, id: id.0 }),
            ExprKind::Token(id) => self.read_slowly(d, |d| Op::Token { d, id: id.0 }),
            ExprKind::ServiceCell(service, cell) => {
                let (service, cell) = (*service, *cell as u16);
                self.read_slowly(d, |d| Op::ReadService { d, service, cell });
            }
            ExprKind::Unary(op, a) => self.unary(*op, a, d),
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b, e.ty, d),
            ExprKind::And(..) | ExprKind::Or(..) | ExprKind::Is(..) => {
                let d = self.number(d);
                let (no, end) = (self.label(), self.label());
                self.jump_if(e, false, no);
                self.emit(Op::Int { d, k: 1 });
                self.jump(end);
                self.place(no);
                self.emit(Op::Int { d, k: 0 });
                self.place(end);
            }
            ExprKind::Convert(conversion, a) => return self.convert(*conversion, a, e.ty, d, mark),
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                let d = self.value(d);
                if let Some(value) = constant::value(self.program, e) {
                    self.load(d, value);
                } else {
                    let (at, n) = self.values_in_a_row(parts);
                    self.emit(Op::Struct { d, at, n });
                }
            }
            ExprKind::Variant(case, parts) => match d {
                Register::N(d) => self.emit(Op::Int { d, k: *case as i32 }),
                _ => {
                    let d = self.value(d);
                    if let Some(value) = constant::value(self.program, e) {
                        self.load(d, value);
                    } else {
                        let (at, n) = self.values_in_a_row(parts);
                        self.emit(Op::Enum {
                            d,
                            at,
                            n,
                            case: *case,
                        });
                    }
                }
            },
            ExprKind::Field(a, i)
                if matches!(
                    self.program.types.get(underlying(self.program, a.ty)),
                    Ty::Service(..)
                ) =>
            {
                // A cell of a service that code holds in its hands, by its number in the implementation.
                let s = self.value_of(a);
                self.read_slowly(d, |d| Op::CellIn {
                    d,
                    s,
                    cell: mosaic_ir::CellId(*i),
                });
            }
            ExprKind::Field(a, i) => {
                let s = self.value_of(a);
                self.read_field(d, s, *i, s >= mark.values);
            }
            ExprKind::None => {
                let d = self.value(d);
                self.load(d, Value::None);
            }
            ExprKind::Some(a) => {
                let d = self.value(d);
                self.value_into(a, d);
                self.wrap(d, a.ty);
            }
            ExprKind::List(items) => self.list(e, items, d),
            ExprKind::Map(entries) => {
                let d = self.value(d);
                if let Some(value) = constant::value(self.program, e) {
                    self.load(d, value);
                } else {
                    let map = self.new_value();
                    self.load(map, Value::Map(Map::new()));
                    for some in entries.chunks(AT_ONCE) {
                        let mark = self.top;
                        let (at, n) = self.values_in_a_row(some.iter().flat_map(|(k, v)| [k, v]));
                        self.emit(Op::MapAdd { map, at, n: n / 2 });
                        self.top = mark;
                    }
                    self.emit(Op::Move { d, s: map });
                }
            }
            ExprKind::Concat(parts) => {
                let d = self.value(d);
                let (at, mut n) = (self.top.values, 0);
                for part in parts {
                    let d = self.new_value();
                    self.value_into(part, d);
                    self.leave_number(d);
                    n += 1;
                }
                self.emit(Op::Concat { d, at, n });
            }
            ExprKind::If(cond, then, or_else) => {
                let (no, end) = (self.label(), self.label());
                self.jump_if(cond, false, no);
                self.top = mark;
                self.branch(then, d);
                if let Some(or_else) = or_else {
                    self.jump(end);
                    self.place(no);
                    self.branch(or_else, d);
                    self.place(end);
                } else {
                    self.place(no);
                    self.place(end);
                }
            }
            ExprKind::Match(value, arms) => {
                // What a guard can do doesn't change the value that is looked at.
                let guards: Vec<&Expr> = arms.iter().filter_map(|a| a.guard.as_ref()).collect();
                let s = self.operand(value, &guards);
                let end = self.label();
                let above = self.top;
                for arm in arms {
                    let next = self.label();
                    self.pattern(&arm.pattern, s, value.ty, next);
                    if let Some(guard) = &arm.guard {
                        self.jump_if(guard, false, next);
                    }
                    self.top = above;
                    self.branch(&arm.body, d);
                    self.jump(end);
                    self.place(next);
                }
                self.broken("no arm of a `match` matches");
                self.place(end);
            }
            ExprKind::Try { value, wrap } => self.try_(value, *wrap, d, e.ty),
            ExprKind::Panic(message) => {
                let s = self.value_of(message);
                self.emit(Op::Panic { s });
            }
            ExprKind::CheckRefined(id, a) => {
                let d = self.value(d);
                let value = self.get(a);
                let condition = self.program.refined[*id].condition;
                let holds = if can_stop(self.program, condition, &|_| false) {
                    let s = self.new_value();
                    self.close(s, value, a.ty);
                    let d = self.new_number();
                    self.emit(Op::Holds { d, s, condition });
                    d
                } else {
                    let (n, v) = (self.top.numbers, self.top.values);
                    let param = self.fresh(self.repr(a.ty));
                    self.copy(param, value);
                    self.emit_call(Op::Call {
                        func: condition,
                        hops: 0,
                        n,
                        v,
                    });
                    self.chunk.size.numbers = self.chunk.size.numbers.max(n + 1);
                    n
                };
                let (no, end) = (self.label(), self.label());
                self.emit(Op::IfNot { s: holds, to: no.0 });
                self.close(d, value, a.ty);
                self.wrap(d, a.ty);
                self.jump(end);
                self.place(no);
                self.load(d, Value::None);
                self.place(end);
            }
            ExprKind::Quantifier(q) => {
                let d = self.number(d);
                self.quantifier(q, d);
            }
            ExprKind::Emit(event, args) => {
                let (v, n) = self.values_in_a_row(args);
                self.emit(Op::Emit {
                    event: *event,
                    v,
                    n,
                });
            }
            ExprKind::Reload(cell) => self.emit(Op::Reload { cell: *cell }),
            ExprKind::Known(cell) => {
                let d = self.value(d);
                self.emit(Op::Known { d, cell: *cell });
            }
            ExprKind::Closure(..)
            | ExprKind::Background(..)
            | ExprKind::ViewBlock(_)
            | ExprKind::MakeView(_)
            | ExprKind::MakeService(..)
            | ExprKind::Json(..)
            | ExprKind::Render(_) => {
                let d = self.value(d);
                self.make(e, d);
            }
            ExprKind::CallTrait { .. } => {
                self.broken("a trait function is still called after specialization")
            }
            ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecSelf
            | ExprKind::SpecStateIs(..) => {
                self.broken("this has a meaning only in a spec");
            }
            ExprKind::Error => self.broken("the checker has reported this as wrong"),
            ExprKind::Local(_)
            | ExprKind::Block(..)
            | ExprKind::Call(..)
            | ExprKind::CallMut(..)
            | ExprKind::CallValue(..)
            | ExprKind::CallService(..)
            | ExprKind::Await(_)
            | ExprKind::Spawn(_) => unreachable!("compiled above"),
        }
        self.top = mark;
        d
    }

    /// One of several ways to a result.
    fn branch(&mut self, e: &'p Expr, d: Register) {
        let mark = self.top;
        if d == Register::None {
            self.run(e);
        } else {
            self.put(e, d);
        }
        self.top = mark;
    }

    fn read_slowly(&mut self, d: Register, op: impl FnOnce(V) -> Op) {
        match d {
            Register::V(d) => self.emit(op(d)),
            _ => {
                let v = self.new_value();
                self.emit(op(v));
                self.open_into(d, v);
            }
        }
    }

    fn read_cell(&mut self, cell: mosaic_ir::CellId, d: Register) {
        let (comp, _) = self.home.expect("cells are used only in components");
        if !self.source.facts.is_plain(self.program, comp, cell) {
            self.read_slowly(d, |d| Op::ReadCell { d, cell });
            return;
        }
        let (hops, i) = self.cell_place(cell);
        match d {
            Register::None => {}
            Register::N(d) => self.emit(Op::CellN { d, hops, i }),
            Register::V(d) => self.emit(Op::Cell { d, hops, i }),
        }
    }

    fn list(&mut self, e: &'p Expr, items: &'p [Expr], d: Register) {
        let d = self.value(d);
        if let Some(value) = constant::value(self.program, e) {
            self.load(d, value);
            return;
        }
        let ty = self.program.types.get(underlying(self.program, e.ty));
        if items.len() <= AT_ONCE && !matches!(ty, Ty::Set(_) | Ty::List(TypeTable::UINT8)) {
            let (at, n) = self.values_in_a_row(items);
            self.emit(Op::List { d, at, n });
            return;
        }
        let list = self.new_value();
        let is_set = matches!(ty, Ty::Set(_));
        self.load(
            list,
            match ty {
                Ty::Set(_) => Value::Set(Set::new()),
                Ty::List(TypeTable::UINT8) => Value::List(List::new_bytes()),
                _ => Value::List(List::new()),
            },
        );
        for some in items.chunks(AT_ONCE) {
            let mark = self.top;
            let (at, n) = self.values_in_a_row(some);
            self.emit(if is_set {
                Op::SetAdd { set: list, at, n }
            } else {
                Op::Extend { list, at, n }
            });
            self.top = mark;
        }
        self.emit(Op::Move { d, s: list });
    }

    fn unary(&mut self, op: UnaryOp, a: &'p Expr, d: Register) {
        let d = self.number(d);
        let s = self.number_of(a);
        let ty = self.program.types.get(underlying(self.program, a.ty));
        self.emit(match (op, ty) {
            (UnaryOp::Not, Ty::Int(ty)) => Op::NotBits { ty: *ty, d, s },
            (UnaryOp::Not, _) => Op::Not { d, s },
            (UnaryOp::Neg, Ty::Int(ty)) => Op::Neg { ty: *ty, d, s },
            (UnaryOp::Neg, Ty::Dim(Dim::Bytes)) => Op::Neg {
                ty: IntTy::I64,
                d,
                s,
            },
            (UnaryOp::Neg, _) => Op::NegF { d, s },
        });
    }

    /// The least integer constant that fits in an instruction.
    pub(super) fn small(e: &Expr) -> Option<i32> {
        match &e.kind {
            ExprKind::Const(mosaic_ir::Const::Int(v)) => i32::try_from(*v).ok(),
            ExprKind::Const(mosaic_ir::Const::Bool(v)) => Some(i32::from(*v)),
            ExprKind::Const(mosaic_ir::Const::Char(v)) => i32::try_from(u32::from(*v)).ok(),
            ExprKind::Variant(case, _) => i32::try_from(*case).ok(),
            _ => None,
        }
    }

    fn binary(&mut self, op: BinaryOp, a: &'p Expr, b: &'p Expr, ty: TyId, d: Register) {
        let d = self.number(d);
        let left = self.program.types.get(underlying(self.program, a.ty));
        // Constants on the right are part of the instruction where there is one for it.
        if let (Ty::Int(IntTy::I32), Some(k)) = (left, Self::small(b)) {
            let with = match op {
                BinaryOp::Add => Some((k, false)),
                BinaryOp::Sub => k.checked_neg().map(|k| (k, false)),
                BinaryOp::Mul => Some((k, true)),
                _ => None,
            };
            if let Some((k, mul)) = with {
                let a = self.number_of(a);
                self.emit(if mul {
                    Op::MulK { d, a, k }
                } else {
                    Op::AddK { d, a, k }
                });
                return;
            }
        }
        let first = self.operand(a, &[b]);
        let second = self.get(b);
        self.operate(op, a.ty, b.ty, ty, first, second, d);
    }

    /// Emits a two-sided operator on types that have been checked.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn operate(
        &mut self,
        op: BinaryOp,
        left: TyId,
        right: TyId,
        ty: TyId,
        a: Register,
        b: Register,
        d: N,
    ) {
        let Repr::Number(class) = self.repr(left) else {
            self.operate_on_values(op, left, a, b, d);
            return;
        };
        let (a, b) = (self.number(a), self.number(b));
        let left_ty = self.program.types.get(underlying(self.program, left));
        use BinaryOp as B;
        if matches!(op, B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge) {
            self.emit(compare(class, op, d, a, b));
            return;
        }
        match left_ty {
            Ty::Int(int) => self.emit(match (op, int) {
                (B::Add, IntTy::I32) => Op::Add { d, a, b },
                (B::Sub, IntTy::I32) => Op::Sub { d, a, b },
                (B::Mul, IntTy::I32) => Op::Mul { d, a, b },
                (B::Div, IntTy::I32) => Op::Div { d, a, b },
                (B::Rem, IntTy::I32) => Op::Rem { d, a, b },
                (B::Shl, IntTy::I32) => Op::Shl { d, a, b },
                (B::Shr, IntTy::I32) => Op::Shr { d, a, b },
                (B::Add, IntTy::I64) => Op::Add64 { d, a, b },
                (B::Sub, IntTy::I64) => Op::Sub64 { d, a, b },
                (B::Mul, IntTy::I64) => Op::Mul64 { d, a, b },
                (B::BitAnd, _) => Op::And { d, a, b },
                (B::BitOr, _) => Op::Or { d, a, b },
                (B::BitXor, _) => Op::Xor { d, a, b },
                (op, ty) => Op::Integer {
                    op,
                    ty: *ty,
                    d,
                    a,
                    b,
                },
            }),
            Ty::Dim(Dim::Bytes) => {
                let other = self.program.types.get(underlying(self.program, right));
                self.emit(match (op, other) {
                    (B::Div, Ty::Dim(_)) => Op::BytesRatio { d, a, b },
                    (B::Mul | B::Div, _) => Op::BytesScale { op, d, a, b },
                    _ => Op::Bytes { op, d, a, b },
                });
            }
            _ => {
                match op {
                    B::Add | B::Sub => self.sum(op == B::Sub, d, a, b),
                    B::Mul => self.emit(Op::MulF { d, a, b }),
                    B::Div => self.emit(Op::DivF { d, a, b }),
                    _ => self.emit(Op::RemF { d, a, b }),
                }
                if *self.program.types.get(underlying(self.program, ty)) == Ty::Float32 {
                    self.emit(Op::Narrow { d, s: d });
                }
            }
        }
    }

    fn operate_on_values(&mut self, op: BinaryOp, ty: TyId, a: Register, b: Register, d: N) {
        if self.repr(ty) == Repr::Void {
            let k = i32::from(!matches!(op, BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Gt));
            self.emit(Op::Int { d, k });
            return;
        }
        let (a, b) = (self.value(a), self.value(b));
        match op {
            BinaryOp::Eq | BinaryOp::Ne => {
                let by_memory = self.source.facts.equals_itself[ty];
                self.emit(Op::EqV { d, a, b, by_memory });
                if op == BinaryOp::Ne {
                    self.emit(Op::Not { d, s: d });
                }
            }
            _ => self.emit(Op::Compare { op, d, a, b }),
        }
    }

    /// Conversions that change nothing give the register of what is converted.
    fn convert(
        &mut self,
        conversion: Conversion,
        a: &'p Expr,
        to: TyId,
        d: Register,
        mark: crate::code::Size,
    ) -> Register {
        let from = self.program.types.get(underlying(self.program, a.ty));
        let narrow = *self.program.types.get(underlying(self.program, to)) == Ty::Float32;
        match conversion {
            Conversion::IntToInt | Conversion::Retag | Conversion::Refine => {
                self.put(a, d);
            }
            Conversion::IntToFloat => {
                let (d, s) = (self.number(d), self.number_of(a));
                self.emit(match from {
                    Ty::Int(IntTy::U64) => Op::FromUInt64 { d, s, narrow },
                    _ => Op::FromInt { d, s, narrow },
                });
            }
            Conversion::FloatToFloat => {
                self.put(a, d);
                if narrow {
                    let d = self.number(d);
                    self.emit(Op::Narrow { d, s: d });
                }
            }
            Conversion::FromNever => self.run(a),
            Conversion::ToString => {
                let how = match from {
                    Ty::Bool => Text::Bool,
                    Ty::Char => Text::Char,
                    Ty::Color => Text::Color,
                    Ty::Int(IntTy::U64) => Text::UInt64,
                    Ty::Int(_) => Text::Int,
                    Ty::Dim(dim) => match dim {
                        Dim::Px => Text::Px,
                        Dim::Fr => Text::Fr,
                        Dim::Deg => Text::Deg,
                        Dim::Duration => Text::Duration,
                        Dim::Ratio => Text::Ratio,
                        Dim::Bytes => Text::Bytes,
                    },
                    Ty::Float => Text::Float,
                    Ty::Float32 => Text::Float32,
                    _ => {
                        self.put(a, d);
                        self.top = mark;
                        return d;
                    }
                };
                let (d, s) = (self.value(d), self.number_of(a));
                self.emit(Op::ToText { d, s, how });
            }
            Conversion::TextView => {
                let (d, s) = (self.value(d), self.value_of(a));
                self.emit(Op::TextView { d, s });
            }
            Conversion::Wrap => {
                let d = self.value(d);
                self.value_into(a, d);
                self.wrap(d, a.ty);
            }
        }
        self.top = mark;
        d
    }

    /// `e?`
    fn try_(&mut self, value: &'p Expr, wrap: Option<u32>, d: Register, ty: TyId) {
        let s = self.value_of(value);
        let fine = self.label();
        let is_optional = matches!(
            self.program.types.get(underlying(self.program, value.ty)),
            Ty::Optional(_)
        );
        if is_optional {
            self.emit(Op::IfSome { s, to: fine.0 });
            let none = self.new_value();
            self.load(none, Value::None);
            self.leave(Register::V(none));
            self.place(fine);
            if can_be_none(self.program, ty) {
                let d = self.value(d);
                self.emit(Op::Unwrap { d, s });
            } else {
                match d {
                    Register::V(d) => self.copy(Register::V(d), Register::V(s)),
                    _ => self.open_into(d, s),
                }
            }
            return;
        }
        // `.ok` is the first case of a `Result`.
        self.emit(Op::IfCase {
            s,
            case: 0,
            to: fine.0,
        });
        let error = self.new_value();
        self.emit(Op::Payload { d: error, s, i: 0 });
        if let Some(case) = wrap {
            self.emit(Op::Enum {
                d: error,
                at: error,
                n: 1,
                case,
            });
        }
        self.emit(Op::Enum {
            d: error,
            at: error,
            n: 1,
            case: 1,
        });
        self.leave(Register::V(error));
        self.place(fine);
        match d {
            Register::None => {}
            Register::N(d) => self.emit(Op::PayloadN { d, s, i: 0 }),
            Register::V(d) => self.emit(Op::Payload { d, s, i: 0 }),
        }
    }

    /// Goes through every combination, the last name fastest, until the answer is known.
    fn quantifier(&mut self, q: &'p Quantifier, d: N) {
        let (known, end) = (self.label(), self.label());
        self.rounds(q, known);
        self.emit(Op::Int {
            d,
            k: i32::from(!q.exists),
        });
        self.jump(end);
        self.place(known);
        self.emit(Op::Int {
            d,
            k: i32::from(q.exists),
        });
        self.place(end);
    }

    /// The loops of `forall` and `exists`. They jump to `known` at the first item that decides it, and go on below if none does. Gives the
    /// register of the list or set, and the items.
    pub(super) fn rounds(&mut self, q: &'p Quantifier, known: Label) -> (V, Vec<Among>) {
        let domain = self.new_value();
        self.value_into(&q.domain, domain);
        let is_set = matches!(
            self.program
                .types
                .get(underlying(self.program, q.domain.ty)),
            Ty::Set(_)
        );
        let mut nexts = Vec::new();
        let mut items = Vec::new();
        for name in &q.names {
            let i = self.new_number();
            self.emit(Op::Int { d: i, k: 0 });
            let (head, done) = (self.label(), self.label());
            self.place(head);
            let mark = self.top;
            let item = self.new_value();
            self.emit(if is_set {
                Op::NextInSet {
                    d: item,
                    set: domain,
                    i,
                    to: done.0,
                }
            } else {
                Op::NextItem {
                    d: item,
                    list: domain,
                    i,
                    to: done.0,
                }
            });
            self.open_into(self.registers[*name], item);
            self.top = mark;
            nexts.push((head, done));
            items.push(Among {
                name: Some(self.locals[*name].name),
                ty: self.locals[*name].ty,
                value: self.registers[*name],
                next: (!is_set).then_some(i),
            });
        }
        let innermost = nexts.last().map(|n| n.0);
        if let (Some(filter), Some(head)) = (&q.filter, innermost) {
            self.jump_if(filter, false, head);
        }
        self.jump_if(&q.body, q.exists, known);
        for (head, done) in nexts.into_iter().rev() {
            self.emit(Op::Again { to: head.0 });
            self.place(done);
        }
        (domain, items)
    }
}

/// The instruction that compares two numbers.
fn compare(class: Class, op: BinaryOp, d: N, a: N, b: N) -> Op {
    use BinaryOp as B;
    // `a > b` is `b < a`, also with NaN.
    let (op, a, b) = match op {
        B::Gt => (B::Lt, b, a),
        B::Ge => (B::Le, b, a),
        op => (op, a, b),
    };
    match (class, op) {
        (Class::Float, B::Eq) => Op::EqF { d, a, b },
        (Class::Float, B::Ne) => Op::NeF { d, a, b },
        (Class::Float, B::Lt) => Op::LtF { d, a, b },
        (Class::Float, _) => Op::LeF { d, a, b },
        (_, B::Eq) => Op::Eq { d, a, b },
        (_, B::Ne) => Op::Ne { d, a, b },
        (Class::UInt64, B::Lt) => Op::LtU { d, a, b },
        (Class::UInt64, _) => Op::LeU { d, a, b },
        (_, B::Lt) => Op::Lt { d, a, b },
        _ => Op::Le { d, a, b },
    }
}

/// Whether evaluating an expression can change a local.
pub(super) fn changes(e: &Expr, local: LocalId) -> bool {
    struct Find(LocalId, bool);
    impl Visitor for Find {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::CallMut(_, _, place, _) = &e.kind {
                self.1 |= place.root == PlaceRoot::Local(self.0);
            }
            if !self.1 {
                read::walk_expr(self, e);
            }
        }
        fn stmt(&mut self, s: &mosaic_ir::Stmt) {
            if let StmtKind::Assign(place, _) | StmtKind::AssignOp(_, place, _) = &s.kind {
                self.1 |= place.root == PlaceRoot::Local(self.0);
            }
            read::walk_stmt(self, s);
        }
    }
    let mut find = Find(local, false);
    find.expr(e);
    find.1
}
