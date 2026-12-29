//! One function: from the low form to Cranelift's.

use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    self, AbiParam, Block, BlockArg, InstBuilder, MemFlagsData, Signature, StackSlot,
    StackSlotData, StackSlotKind, TrapCode, Type, Value, types,
};
use cranelift_frontend::{FunctionBuilder, Switch, Variable};
use cranelift_module::{DataId, FuncId, Module as Output};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::IntTy;
use mosaic_low::core::Core;
use mosaic_low::form::{
    Arg, Binary, Call, Callee, Checked, Compare, Convert, DataId as LowData, FnId, Func, LayoutId,
    Module, Name, Num, Op, Pass, Place, Sign, Stmt, StmtKind, Ty, Unary, VarId,
};

/// Copies that are shorter are written out.
const SHORT: u32 = 64;
/// The count of owners that is never changed.
const STATIC: i64 = 0xffff_ffff;

/// Nothing goes along to a block, because variables do that.
const NOTHING: &[BlockArg] = &[];

/// Where everything is in the output.
pub(crate) struct Ids {
    pub funcs: IndexVec<FnId, FuncId>,
    pub data: IndexVec<LowData, DataId>,
    /// What the core has, once it was needed.
    pub core: Vec<(Core, Found)>,
}
#[derive(Clone, Copy)]
pub(crate) enum Found {
    Func(FuncId),
    Data(DataId),
}

pub(crate) const fn type_of(num: Num) -> Type {
    match num {
        Num::I8 => types::I8,
        Num::I16 => types::I16,
        Num::I32 => types::I32,
        Num::I64 | Num::Ptr => types::I64,
        Num::F32 => types::F32,
        Num::F64 => types::F64,
    }
}

/// A signature by the convention of the system.
pub(crate) fn signature(out: &impl Output, sign: &Sign) -> Signature {
    let param = |pass: &Pass| {
        let param = AbiParam::new(type_of(pass.num));
        match pass.num {
            Num::I8 | Num::I16 | Num::I32 if pass.signed => param.sext(),
            Num::I8 | Num::I16 | Num::I32 => param.uext(),
            _ => param,
        }
    };
    let mut all = out.make_signature();
    all.params.extend(sign.params.iter().map(param));
    all.returns.extend(sign.result.iter().map(param));
    all
}

#[derive(Clone, Copy)]
enum Home {
    /// Set in several places. For each of these, Cranelift keeps a list of all blocks, so in a large function there may not be many.
    Register(Variable),
    /// Set in one place, which comes before each that reads it, and that is still ahead.
    Unset,
    /// Set in one place, to this.
    Once(Value),
    /// A piece of the stack.
    Piece(StackSlot),
}

/// A block or a loop: where `Leave` and `Continue` go.
struct Around {
    after: Block,
    next: Option<Block>,
}

pub(crate) struct Writer<'a, M: Output> {
    pub module: &'a Module,
    pub func: &'a Func,
    pub out: &'a mut M,
    pub ids: &'a mut Ids,
    pub b: FunctionBuilder<'a>,
    homes: IndexVec<VarId, Home>,
    around: Vec<Around>,
    at: u32,
}

impl<'a, M: Output> Writer<'a, M> {
    pub fn new(
        module: &'a Module,
        func: &'a Func,
        out: &'a mut M,
        ids: &'a mut Ids,
        b: FunctionBuilder<'a>,
    ) -> Self {
        Self {
            module,
            func,
            out,
            ids,
            b,
            homes: IndexVec::new(),
            around: Vec::new(),
            at: 0,
        }
    }

    /// Writes the whole function.
    pub fn write(mut self) {
        let entry = self.b.create_block();
        self.b.append_block_params_for_function_params(entry);
        self.b.switch_to_block(entry);
        self.b.seal_block(entry);
        // Parameters are set already.
        let mut sets: Vec<u32> = (0..self.func.vars.len())
            .map(|i| u32::from(i < self.func.sign.params.len()))
            .collect();
        count_sets(&self.func.body, &mut sets);
        for (var, sets) in self.func.vars.iter().zip(sets) {
            let home = match var.ty {
                Ty::Num(_) | Ty::At(_) if sets < 2 => Home::Unset,
                Ty::Num(num) => Home::Register(self.b.declare_var(type_of(num))),
                Ty::At(_) => Home::Register(self.b.declare_var(types::I64)),
                Ty::In(layout, count) => {
                    let layout = &self.module.layouts[layout];
                    let (size, align) = (layout.size * count, layout.align.max(8).trailing_zeros());
                    let slot = StackSlotData::new(StackSlotKind::ExplicitSlot, size, align as u8);
                    Home::Piece(self.b.create_sized_stack_slot(slot))
                }
            };
            self.homes.push(home);
        }
        for (i, value) in self.b.block_params(entry).to_vec().into_iter().enumerate() {
            self.set(VarId::new(i), value);
        }
        let func = self.func;
        self.inside(&func.body, None);
        let config = self.out.target_config();
        self.b.finalize(config);
    }

    // Values -------------------------------------------------------------------------------------------------------------

    fn set(&mut self, var: VarId, value: Value) {
        match self.homes[var] {
            Home::Register(home) => self.b.def_var(home, value),
            Home::Unset => self.homes[var] = Home::Once(value),
            Home::Once(_) | Home::Piece(_) => unreachable!("it was counted"),
        }
    }

    fn number_of(&self, var: VarId) -> Num {
        match self.func.vars[var].ty {
            Ty::Num(num) => num,
            _ => Num::Ptr,
        }
    }

    fn int(&mut self, num: Num, value: i64) -> Value {
        // The bits beyond the type have to be 0.
        let value = match num.size() {
            1 => i64::from(value as u8),
            2 => i64::from(value as u16),
            4 => i64::from(value as u32),
            _ => value,
        };
        self.b.ins().iconst(type_of(num), value)
    }

    fn arg(&mut self, arg: Arg, num: Num) -> Value {
        match arg {
            Arg::Var(var) | Arg::Give(var) | Arg::Out(var) => match self.homes[var] {
                Home::Register(home) => self.b.use_var(home),
                Home::Once(value) => value,
                Home::Unset => unreachable!("`mosaic_low::check` finds it"),
                Home::Piece(slot) => self.b.ins().stack_addr(types::I64, slot, 0),
            },
            Arg::Int(value) => self.int(num, value),
            Arg::Float(value) if num == Num::F32 => self.b.ins().f32const(value as f32),
            Arg::Float(value) => self.b.ins().f64const(value),
            Arg::Of(name) => self.address_of(name),
            Arg::Here => self.int(Num::I32, self.at.into()),
        }
    }

    fn address_of(&mut self, name: Name) -> Value {
        let found = match name {
            Name::Func(id) => Found::Func(self.ids.funcs[id]),
            Name::Data(id) => Found::Data(self.ids.data[id]),
            Name::Core(core) => self.core(core),
        };
        match found {
            Found::Func(id) => {
                let func = self.out.declare_func_in_func(id, self.b.func);
                self.b.ins().func_addr(types::I64, func)
            }
            Found::Data(id) => {
                let data = self.out.declare_data_in_func(id, self.b.func);
                self.b.ins().symbol_value(types::I64, data)
            }
        }
    }

    fn core(&mut self, core: Core) -> Found {
        crate::memory::core_id(self.out, self.ids, core)
    }

    fn flags() -> MemFlagsData {
        MemFlagsData::trusted()
    }

    /// The address and offset of a place.
    fn place(&mut self, place: Place) -> (Value, i32) {
        let base = self.arg(place.base, Num::Ptr);
        let Some((index, size)) = place.index else {
            return (base, place.at);
        };
        let offset = match index {
            Arg::Int(index) => self.int(Num::I64, index * i64::from(size)),
            _ => {
                let index = self.arg(index, Num::I32);
                let index = self.b.ins().uextend(types::I64, index);
                match size {
                    1 => index,
                    _ if size.is_power_of_two() => {
                        let by = self
                            .b
                            .ins()
                            .iconst(types::I64, i64::from(size.trailing_zeros()));
                        self.b.ins().ishl(index, by)
                    }
                    _ => {
                        let by = self.b.ins().iconst(types::I64, i64::from(size));
                        self.b.ins().imul(index, by)
                    }
                }
            }
        };
        (self.b.ins().iadd(base, offset), place.at)
    }

    fn address(&mut self, place: Place) -> Value {
        let (base, at) = self.place(place);
        if at == 0 {
            return base;
        }
        let at = self.b.ins().iconst(types::I64, i64::from(at));
        self.b.ins().iadd(base, at)
    }

    fn call(&mut self, call: &Call) -> Option<Value> {
        let sign = match &call.to {
            Callee::Func(id) => self.module.funcs[*id].sign.clone(),
            Callee::Core(core) => core.sign().expect("only functions are called"),
            Callee::Value(_, sign) => sign.clone(),
        };
        let args: Vec<_> = (call.args.iter().zip(&sign.params))
            .map(|(arg, pass)| self.arg(*arg, pass.num))
            .collect();
        let inst = match &call.to {
            Callee::Value(code, _) => {
                let code = self.arg(*code, Num::Ptr);
                let signature = signature(self.out, &sign);
                let signature = self.b.import_signature(signature);
                self.b.ins().call_indirect(signature, code, &args)
            }
            to => {
                let id = match to {
                    Callee::Func(id) => self.ids.funcs[*id],
                    Callee::Core(core) => match self.core(*core) {
                        Found::Func(id) => id,
                        Found::Data(_) => unreachable!("only functions are called"),
                    },
                    Callee::Value(..) => unreachable!("handled above"),
                };
                let func = self.out.declare_func_in_func(id, self.b.func);
                self.b.ins().call(func, &args)
            }
        };
        self.b.inst_results(inst).first().copied()
    }

    // Operations ---------------------------------------------------------------------------------------------------------

    fn op(&mut self, op: &Op, num: Num) -> Value {
        match op {
            Op::Is(a) => self.arg(*a, num),
            Op::Address(place) => self.address(*place),
            Op::Load(num, place) => {
                let (base, at) = self.place(*place);
                self.b.ins().load(type_of(*num), Self::flags(), base, at)
            }
            Op::Unary(how, num, a) => {
                let a = self.arg(*a, *num);
                match how {
                    Unary::Negate if num.is_float() => self.b.ins().fneg(a),
                    Unary::Negate => self.b.ins().ineg(a),
                    Unary::Sqrt => self.b.ins().sqrt(a),
                    Unary::Floor => self.b.ins().floor(a),
                }
            }
            Op::Binary(how, num, a, b) => self.binary(*how, *num, *a, *b),
            Op::Checked(how, int, a, b) => self.checked(*how, *int, *a, *b),
            Op::Compare(how, num, a, b) => {
                let (a, b) = (self.arg(*a, *num), self.arg(*b, *num));
                self.compare(*how, *num, a, b)
            }
            Op::Choose(test, a, b) => {
                let test = self.arg(*test, Num::I8);
                let (a, b) = (self.arg(*a, num), self.arg(*b, num));
                self.b.ins().select(test, a, b)
            }
            Op::Convert(how, from, to, a) => {
                let a = self.arg(*a, *from);
                self.convert(*how, *from, type_of(*to), a)
            }
            Op::Keep { block, may_be_null } => {
                let block = self.arg(*block, Num::Ptr);
                self.keep(block, *may_be_null);
                block
            }
            Op::Call(call) => self.call(call).expect("a call that gives something"),
            Op::Frame => self.b.ins().get_stack_pointer(types::I64),
        }
    }

    fn compare(&mut self, how: Compare, num: Num, a: Value, b: Value) -> Value {
        if num.is_float() {
            let how = match how {
                Compare::Equal => FloatCC::Equal,
                Compare::NotEqual => FloatCC::NotEqual,
                Compare::Less | Compare::LessUnsigned => FloatCC::LessThan,
                Compare::AtMost | Compare::AtMostUnsigned => FloatCC::LessThanOrEqual,
            };
            return self.b.ins().fcmp(how, a, b);
        }
        let how = match how {
            Compare::Equal => IntCC::Equal,
            Compare::NotEqual => IntCC::NotEqual,
            Compare::Less => IntCC::SignedLessThan,
            Compare::LessUnsigned => IntCC::UnsignedLessThan,
            Compare::AtMost => IntCC::SignedLessThanOrEqual,
            Compare::AtMostUnsigned => IntCC::UnsignedLessThanOrEqual,
        };
        self.b.ins().icmp(how, a, b)
    }

    fn binary(&mut self, how: Binary, num: Num, a: Arg, b: Arg) -> Value {
        let (a, b) = (self.arg(a, num), self.arg(b, num));
        let ins = self.b.ins();
        if num.is_float() {
            return match how {
                Binary::Add => ins.fadd(a, b),
                Binary::Sub => ins.fsub(a, b),
                Binary::Mul => ins.fmul(a, b),
                Binary::Divide => ins.fdiv(a, b),
                _ => unreachable!("bits of floats"),
            };
        }
        match how {
            Binary::Add => ins.iadd(a, b),
            Binary::Sub => ins.isub(a, b),
            Binary::Mul => ins.imul(a, b),
            Binary::Divide => ins.sdiv(a, b),
            Binary::DivideUnsigned => ins.udiv(a, b),
            Binary::Rest => ins.srem(a, b),
            Binary::RestUnsigned => ins.urem(a, b),
            Binary::And => ins.band(a, b),
            Binary::Or => ins.bor(a, b),
            Binary::Xor => ins.bxor(a, b),
            Binary::ShiftLeft => ins.ishl(a, b),
            Binary::ShiftRight => ins.sshr(a, b),
            Binary::ShiftRightUnsigned => ins.ushr(a, b),
        }
    }

    fn checked(&mut self, how: Checked, int: IntTy, a: Arg, b: Arg) -> Value {
        let num = Num::of(int);
        let (a, b) = (self.arg(a, num), self.arg(b, num));
        let ins = self.b.ins();
        let (value, is_wrong) = match (how, int.signed()) {
            (Checked::Add, true) => ins.sadd_overflow(a, b),
            (Checked::Sub, true) => ins.ssub_overflow(a, b),
            (Checked::Mul, true) => ins.smul_overflow(a, b),
            (Checked::Add, false) => ins.uadd_overflow(a, b),
            (Checked::Sub, false) => ins.usub_overflow(a, b),
            (Checked::Mul, false) => ins.umul_overflow(a, b),
        };
        self.stop(is_wrong, |w| {
            let how = Call {
                to: Callee::Core(Core::mos_stop_overflow),
                args: vec![Arg::Here],
            };
            w.call(&how);
        });
        value
    }

    fn convert(&mut self, how: Convert, from: Num, to: Type, a: Value) -> Value {
        let ins = self.b.ins();
        match how {
            Convert::Signed => ins.sextend(to, a),
            Convert::Unsigned => ins.uextend(to, a),
            Convert::Cut => ins.ireduce(to, a),
            Convert::FromSigned => ins.fcvt_from_sint(to, a),
            Convert::FromUnsigned => ins.fcvt_from_uint(to, a),
            Convert::Float if from == Num::F32 => ins.fpromote(to, a),
            Convert::Float => ins.fdemote(to, a),
        }
    }

    // Owners -------------------------------------------------------------------------------------------------------------

    /// Writes to a block from here on. All jumps to it are there.
    fn go_on_in(&mut self, block: Block) {
        self.b.switch_to_block(block);
        self.b.seal_block(block);
    }

    /// Runs `go` if a condition holds.
    fn when(&mut self, test: Value, go: impl FnOnce(&mut Self)) {
        let (inside, after) = (self.b.create_block(), self.b.create_block());
        self.b.ins().brif(test, inside, NOTHING, after, NOTHING);
        self.go_on_in(inside);
        go(self);
        self.b.ins().jump(after, NOTHING);
        self.go_on_in(after);
    }

    fn keep(&mut self, block: Value, may_be_null: bool) {
        if may_be_null {
            return self.when(block, |w| w.keep(block, false));
        }
        let owners = self.b.ins().load(types::I32, Self::flags(), block, 0);
        let fixed = self.b.ins().iconst(types::I32, STATIC);
        let is_counted = self.b.ins().icmp(IntCC::NotEqual, owners, fixed);
        // Adds 0 to what is static, so there is nothing to jump over. Static blocks can be in memory that nobody writes to.
        self.when(is_counted, |w| {
            let one = w.b.ins().iconst(types::I32, 1);
            let owners = w.b.ins().iadd(owners, one);
            w.b.ins().store(Self::flags(), owners, block, 0);
        });
    }

    fn release(&mut self, block: Value, may_be_null: bool, free: &Call) {
        if may_be_null {
            return self.when(block, |w| w.release(block, false, free));
        }
        let owners = self.b.ins().load(types::I32, Self::flags(), block, 0);
        let one = self.b.ins().iconst(types::I32, 1);
        let is_last = self.b.ins().icmp(IntCC::Equal, owners, one);
        let (last, others, after) = (
            self.b.create_block(),
            self.b.create_block(),
            self.b.create_block(),
        );
        self.b.ins().brif(is_last, last, NOTHING, others, NOTHING);
        self.go_on_in(last);
        self.call(free);
        self.b.ins().jump(after, NOTHING);
        self.go_on_in(others);
        let fixed = self.b.ins().iconst(types::I32, STATIC);
        let is_counted = self.b.ins().icmp(IntCC::NotEqual, owners, fixed);
        self.when(is_counted, |w| {
            let one = w.b.ins().iconst(types::I32, 1);
            let owners = w.b.ins().isub(owners, one);
            w.b.ins().store(Self::flags(), owners, block, 0);
        });
        self.b.ins().jump(after, NOTHING);
        self.go_on_in(after);
    }

    fn copy(&mut self, to: Place, from: Place, of: LayoutId) {
        let layout = &self.module.layouts[of];
        let ((to, to_at), (from, from_at)) = (self.place(to), self.place(from));
        if layout.size > SHORT {
            let mut address = |base, at: i32| match at {
                0 => base,
                _ => {
                    let at = self.b.ins().iconst(types::I64, i64::from(at));
                    self.b.ins().iadd(base, at)
                }
            };
            let (to, from) = (address(to, to_at), address(from, from_at));
            let size = self.b.ins().iconst(types::I64, i64::from(layout.size));
            let config = self.out.target_config();
            self.b.call_memcpy(config, to, from, size);
            return;
        }
        // Reading several small parts at once would wait for those that were just written, so the pieces are as large as the alignment.
        let mut piece = if layout.align < 4 { 8 } else { layout.align };
        let (mut at, mut values) = (0, Vec::new());
        // What isn't aligned to its size must be read as such.
        let flags = MemFlagsData::new().with_notrap();
        while at < layout.size {
            while piece > layout.size - at {
                piece /= 2;
            }
            let ty = match piece {
                1 => types::I8,
                2 => types::I16,
                4 => types::I32,
                _ => types::I64,
            };
            let value = self.b.ins().load(ty, flags, from, from_at + at as i32);
            values.push((value, at));
            at += piece;
        }
        for (value, at) in values {
            self.b.ins().store(flags, value, to, to_at + at as i32);
        }
    }

    // Statements ---------------------------------------------------------------------------------------------------------

    /// Runs `how`, which never comes back, if a condition holds.
    fn stop(&mut self, when: Value, how: impl FnOnce(&mut Self)) {
        let (stop, next) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(stop);
        self.b.ins().brif(when, stop, NOTHING, next, NOTHING);
        self.go_on_in(stop);
        how(self);
        self.trap();
        self.go_on_in(next);
    }

    fn trap(&mut self) {
        self.b.ins().trap(TrapCode::unwrap_user(1));
    }

    /// Statements, and then a jump, unless the last one leaves already. Nothing gets to the end if there is nowhere to go.
    fn inside(&mut self, stmts: &[Stmt], after: impl Into<Option<Block>>) {
        self.stmts(stmts);
        let leaves = stmts.last().is_some_and(|stmt| match &stmt.kind {
            StmtKind::Stop { when, .. } => when.is_none(),
            StmtKind::Return(_) | StmtKind::Leave(_) | StmtKind::Continue(_) => true,
            _ => false,
        });
        match after.into() {
            _ if leaves => {}
            Some(after) => _ = self.b.ins().jump(after, NOTHING),
            None => self.trap(),
        }
    }

    fn stmts(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.at = stmt.at;
            self.b.set_srcloc(ir::SourceLoc::new(stmt.at));
            self.stmt(stmt);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Set(var, op) => {
                let value = self.op(op, self.number_of(*var));
                self.set(*var, value);
            }
            StmtKind::Store(num, place, arg) => {
                let value = self.arg(*arg, *num);
                let (base, at) = self.place(*place);
                self.b.ins().store(Self::flags(), value, base, at);
            }
            StmtKind::Copy { to, from, of } => self.copy(*to, *from, *of),
            StmtKind::Full(_) | StmtKind::Empty(_) => {}
            StmtKind::Call(call) => _ = self.call(call),
            StmtKind::Stop { when: None, how } => {
                self.call(how);
                self.trap();
            }
            StmtKind::Stop {
                when: Some(when),
                how,
            } => {
                let when = self.arg(*when, Num::I8);
                self.stop(when, |w| _ = w.call(how));
            }
            StmtKind::Release {
                block,
                may_be_null,
                free,
            } => {
                let block = self.arg(Arg::Var(*block), Num::Ptr);
                self.release(block, *may_be_null, free);
            }
            StmtKind::If(test, a, b) => {
                let test = self.arg(*test, Num::I8);
                let (yes, no, after) = (
                    self.b.create_block(),
                    self.b.create_block(),
                    self.b.create_block(),
                );
                self.b.ins().brif(test, yes, NOTHING, no, NOTHING);
                self.go_on_in(yes);
                self.inside(a, after);
                self.go_on_in(no);
                self.inside(b, after);
                self.go_on_in(after);
            }
            StmtKind::Switch(on, num, cases, other) => {
                let on = self.arg(*on, *num);
                let after = self.b.create_block();
                let mut switch = Switch::new();
                let mut blocks = Vec::new();
                for (numbers, body) in cases {
                    let block = self.b.create_block();
                    for number in numbers {
                        let bits = 64 - num.size() * 8;
                        switch.set_entry(((*number as u64) << bits >> bits).into(), block);
                    }
                    blocks.push((block, body));
                }
                let last = self.b.create_block();
                blocks.push((last, other));
                switch.emit(&mut self.b, on, last);
                for (block, body) in blocks {
                    self.go_on_in(block);
                    self.inside(body, after);
                }
                self.go_on_in(after);
            }
            StmtKind::Block(body) => {
                let after = self.b.create_block();
                self.around.push(Around { after, next: None });
                self.inside(body, after);
                self.around.pop();
                self.go_on_in(after);
            }
            StmtKind::Loop { body, next } => {
                let (head, step, after) = (
                    self.b.create_block(),
                    self.b.create_block(),
                    self.b.create_block(),
                );
                self.b.ins().jump(head, NOTHING);
                self.b.switch_to_block(head);
                self.around.push(Around {
                    after,
                    next: Some(step),
                });
                self.inside(body, step);
                self.around.pop();
                self.go_on_in(step);
                self.inside(next, head);
                self.b.seal_block(head);
                self.go_on_in(after);
            }
            StmtKind::Leave(depth) => {
                let after = self.around[self.around.len() - 1 - *depth as usize].after;
                self.b.ins().jump(after, NOTHING);
            }
            StmtKind::Continue(depth) => {
                let around = &self.around[self.around.len() - 1 - *depth as usize];
                let next = around.next.expect("a loop");
                self.b.ins().jump(next, NOTHING);
            }
            StmtKind::Return(arg) => {
                let values: Vec<_> = match (arg, self.func.sign.result) {
                    (Some(arg), Some(pass)) => vec![self.arg(*arg, pass.num)],
                    _ => Vec::new(),
                };
                self.b.ins().return_(&values);
            }
        }
    }
}

/// Counts in how many places each variable is set.
fn count_sets(stmts: &[Stmt], sets: &mut [u32]) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Set(var, _) => sets[var.index()] += 1,
            StmtKind::If(_, a, b) | StmtKind::Loop { body: a, next: b } => {
                count_sets(a, sets);
                count_sets(b, sets);
            }
            StmtKind::Switch(_, _, cases, other) => {
                cases.iter().for_each(|(_, body)| count_sets(body, sets));
                count_sets(other, sets);
            }
            StmtKind::Block(body) => count_sets(body, sets),
            _ => {}
        }
    }
}
