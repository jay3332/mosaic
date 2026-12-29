//! Compiles functions and expressions to the instructions in [`crate::code`].
//!
//! Every local has a register of its own. Results on the way are kept above them, as on a stack: whoever needs one allocates it, and gives
//! back all that were allocated after it.

mod branch;
mod call;
pub(crate) mod constant;
mod expr;
mod fuse;
mod item;
mod moves;
mod place;
mod stmt;

use mosaic_base::{IndexVec, Span};
use mosaic_ir::{
    BlockId, CellId, CompId, Expr, ExprKind, Func, FuncBody, FuncId, Local, LocalId, Program,
    StmtKind, TyId,
};

use crate::cells::{Facts, can_be_none};
use crate::code::{Among, Chunk, Class, N, Op, Pc, Register, Repr, Size, V};
use crate::intrinsics;
use crate::{Trap, Value};

/// What the compiler needs of a program.
#[derive(Clone, Copy)]
pub(crate) struct Source<'p> {
    pub program: &'p Program,
    pub facts: &'p Facts,
}

/// Where code runs, which says what cells it can use.
pub(crate) type Home = Option<(CompId, BlockId)>;

/// Compiles a function of any kind.
pub(crate) fn function(source: Source<'_>, id: FuncId) -> Result<Chunk, Trap> {
    compile_function(source, id, false)
}

/// Compiles a `mount`: the `defer`s directly in its body stay when it has ended.
pub(crate) fn mount(source: Source<'_>, id: FuncId) -> Result<Chunk, Trap> {
    compile_function(source, id, true)
}

fn compile_function(source: Source<'_>, id: FuncId, mount: bool) -> Result<Chunk, Trap> {
    let func = &source.program.funcs[id];
    let mut c = Compiler::new(source, func.owner, &func.locals);
    c.chunk.name = func.name.as_str().to_owned();
    c.span = func.span;
    c.mount = mount;
    c.chunk.inout = func.inout_self;
    c.chunk.is_async = func.is_async;
    c.returns(func.ret);
    let (captures, params) = (func.captures as usize, func.params as usize);
    if func.inout_self {
        let this = source.facts.repr(func.locals.raw[captures].ty);
        c.chunk.result_at = u16::from(this.is_number() == c.ret.is_number() && c.ret != Repr::Void);
    }
    let locals = func.locals.iter_enumerated();
    for (id, local) in locals.skip(captures).take(params) {
        let register = c.local(id);
        c.chunk.params.push(match register {
            Register::None => Repr::Void,
            _ => source.facts.repr(local.ty),
        });
    }
    for local in 0..captures {
        let register = c.local(LocalId(local as u32));
        c.chunk.captures.push(register);
    }
    match &func.body {
        FuncBody::Expr(body) => {
            for local in captures + params..func.locals.len() {
                c.local(LocalId(local as u32));
            }
            c.above_locals = c.top;
            c.body(body);
        }
        FuncBody::Intrinsic(name) => c.library(id, name.as_str())?,
        FuncBody::Extern(..) => c.foreign(id),
        FuncBody::Kernel(kernel) => c.kernel(func, source.program.kernels[*kernel].reference),
        FuncBody::None => c.broken("a function without behavior was called"),
    }
    Ok(c.finish())
}

/// Compiles an expression that runs on its own. Its result is always a value.
pub(crate) fn expression(
    source: Source<'_>,
    home: Home,
    locals: &IndexVec<LocalId, Local>,
    expr: &Expr,
) -> Chunk {
    let mut c = Compiler::new(source, home, locals);
    for local in locals.indices() {
        c.local(local);
    }
    c.above_locals = c.top;
    c.span = expr.span;
    let d = c.new_value();
    c.value_into(expr, d);
    c.emit(Op::RetV { s: d });
    c.finish()
}

/// Compiles the call of an `async computed`. Its result is the task, which belongs to the instance that evaluates it.
pub(crate) fn awaited(
    source: Source<'_>,
    home: Home,
    locals: &IndexVec<LocalId, Local>,
    call: &Expr,
) -> Chunk {
    let mut c = Compiler::new(source, home, locals);
    for local in locals.indices() {
        c.local(local);
    }
    c.above_locals = c.top;
    c.span = call.span;
    let d = c.new_value();
    c.task(call, d);
    c.emit(Op::RetV { s: d });
    c.finish()
}

/// Compiles what is evaluated before the call of an `async computed`: its arguments. Nothing if they are only constants and names of its inputs,
/// which are looked at anyway.
pub(crate) fn arguments(
    source: Source<'_>,
    home: Home,
    locals: &IndexVec<LocalId, Local>,
    call: &Expr,
    inputs: &[CellId],
) -> Option<Chunk> {
    let is_known = |e: &Expr| match &e.kind {
        ExprKind::Const(_) | ExprKind::None | ExprKind::Local(_) => true,
        ExprKind::Cell(id) => inputs.contains(id),
        _ => false,
    };
    if given(call).iter().all(is_known) && !matches!(call.kind, ExprKind::Block(..)) {
        return None;
    }
    let mut c = Compiler::new(source, home, locals);
    for local in locals.indices() {
        c.local(local);
    }
    c.above_locals = c.top;
    c.span = call.span;
    let d = c.new_value();
    let mut call = call;
    // Arguments in another order than the parameters stand in front of the call.
    while let ExprKind::Block(stmts, Some(value)) = &call.kind {
        stmts.iter().for_each(|s| c.stmt(s));
        call = value;
    }
    given(call).iter().for_each(|e| c.value_into(e, d));
    c.emit(Op::RetV { s: d });
    Some(c.finish())
}

/// What a call gives to the function.
fn given(call: &Expr) -> &[Expr] {
    match &call.kind {
        ExprKind::Call(_, _, args)
        | ExprKind::CallService(_, _, args)
        | ExprKind::CallValue(_, args)
        | ExprKind::Background(_, args) => args,
        _ => &[],
    }
}

/// Compiles a test whether the one parameter, a value of type `ty`, matches a pattern. Gives a `bool`.
pub(crate) fn matching(
    source: Source<'_>,
    home: Home,
    pattern: &mosaic_ir::Pattern,
    ty: TyId,
) -> Chunk {
    let locals = IndexVec::new();
    let mut c = Compiler::new(source, home, &locals);
    let s = c.new_value();
    c.chunk.params.push(Repr::Value);
    let subject = c.open(s, ty);
    let (fail, d) = (c.label(), c.new_number());
    c.pattern(pattern, subject, ty, fail);
    c.emit(Op::Int { d, k: 1 });
    c.returns_bool(d);
    c.place(fail);
    c.emit(Op::Int { d, k: 0 });
    c.returns_bool(d);
    c.finish()
}

/// A place in the instructions that isn't known yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Label(u32);

struct Compiler<'p> {
    source: Source<'p>,
    program: &'p Program,
    home: Home,
    locals: &'p IndexVec<LocalId, Local>,
    registers: IndexVec<LocalId, Register>,
    /// While compiling, jumps hold the number of a label.
    chunk: Chunk,
    /// The first registers that nothing uses.
    top: Size,
    labels: Vec<Option<Pc>>,
    /// The last place at which something can arrive from elsewhere.
    fence: Pc,
    /// `defer`s that would run if the function were left now, the last one last.
    defers: Vec<u32>,
    every_defer: Vec<Deferred<'p>>,
    loops: Vec<Loop>,
    /// Constants that are in registers while the outermost loop runs.
    pinned: Option<Pinned>,
    /// Fields that are in registers during some statements.
    lifted: Option<item::Lifted>,
    /// Calls, with the first value register above their arguments.
    arguments: Vec<(Pc, V)>,
    /// Waiting instructions with the last `defer` that is active there.
    waits: Vec<(Pc, u32)>,
    span: Span,
    ret: Repr,
    /// A `mount` keeps the `defer`s that stand directly in its body: these.
    mount: bool,
    mount_defers: Vec<&'p Expr>,
    /// The items of the `forall`s around an `expect`.
    among: Vec<Among>,
    /// Expressions that are worked out already, and where.
    known: Vec<(&'p Expr, Register)>,
    above_locals: Size,
}

struct Deferred<'p> {
    code: &'p Expr,
    /// The one that runs after it.
    next: Option<u32>,
    /// Where it runs when the call is cancelled.
    cleanup: Option<Label>,
}

/// Numbers that are loaded once in front of a loop.
struct Pinned {
    /// The registers for them.
    first: N,
    bits: Vec<u64>,
    /// The instruction that loads them.
    load: Pc,
}

struct Loop {
    leave: Label,
    next: Label,
    /// How many `defer`s are around it.
    defers: usize,
}

impl<'p> Compiler<'p> {
    fn new(source: Source<'p>, home: Home, locals: &'p IndexVec<LocalId, Local>) -> Self {
        Self {
            source,
            program: source.program,
            home,
            locals,
            registers: locals.iter().map(|_| Register::None).collect(),
            chunk: Chunk {
                result: Repr::Value,
                ..Chunk::default()
            },
            top: Size::default(),
            labels: Vec::new(),
            fence: 0,
            defers: Vec::new(),
            every_defer: Vec::new(),
            loops: Vec::new(),
            pinned: None,
            lifted: None,
            waits: Vec::new(),
            arguments: Vec::new(),
            span: Span::default(),
            ret: Repr::Value,
            mount: false,
            mount_defers: Vec::new(),
            among: Vec::new(),
            known: Vec::new(),
            above_locals: Size::default(),
        }
    }

    // Instructions

    fn emit(&mut self, op: Op) {
        self.chunk.ops.push(op);
        self.chunk.spans.push(self.span);
    }

    fn here(&self) -> Pc {
        self.chunk.ops.len() as Pc
    }

    fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() as u32 - 1)
    }

    /// The label stands for what comes next.
    fn place(&mut self, label: Label) {
        self.fence = self.here();
        self.labels[label.0 as usize] = Some(self.fence);
    }

    /// Going back takes a tick, so that a loop that never ends can be stopped, also when `continue` begins it again.
    fn jump(&mut self, to: Label) {
        let is_back = self.labels[to.0 as usize].is_some();
        let to = to.0;
        self.emit(if is_back {
            Op::Again { to }
        } else {
            Op::Jump { to }
        });
    }

    /// Something that a checked program doesn't have.
    fn broken(&mut self, message: &str) {
        let k = self.constant(Value::str(message));
        self.emit(Op::Broken { k });
    }

    fn finish(mut self) -> Chunk {
        self.cleanups();
        moves::shorten(&mut self.chunk, &mut self.labels, &self.arguments);
        let labels = self.labels;
        let at = |label: Pc| labels[label as usize].expect("every label has a place");
        for op in &mut self.chunk.ops {
            if let Some(to) = op.target() {
                *to = at(*to);
            }
        }
        for (_, to) in &mut self.chunk.cleanups {
            *to = at(*to);
        }
        // Results of calls can lie above everything else.
        self.chunk.size.numbers = self.chunk.size.numbers.saturating_add(2);
        self.chunk.size.values = self.chunk.size.values.saturating_add(2);
        self.chunk
    }

    // Registers

    fn repr(&self, ty: TyId) -> Repr {
        self.source.facts.repr(ty)
    }

    fn new_number(&mut self) -> N {
        let register = self.top.numbers;
        self.top.numbers = register
            .checked_add(1)
            .expect("fewer than 65536 numbers in a function");
        self.chunk.size.numbers = self.chunk.size.numbers.max(self.top.numbers);
        register
    }

    fn new_value(&mut self) -> V {
        let register = self.top.values;
        self.top.values = register
            .checked_add(1)
            .expect("fewer than 65536 values in a function");
        self.chunk.size.values = self.chunk.size.values.max(self.top.values);
        register
    }

    fn fresh(&mut self, repr: Repr) -> Register {
        match repr {
            Repr::Void => Register::None,
            Repr::Number(_) => Register::N(self.new_number()),
            Repr::Value => Register::V(self.new_value()),
        }
    }

    /// Gives a local its register.
    fn local(&mut self, id: LocalId) -> Register {
        let register = self.fresh(self.repr(self.locals[id].ty));
        self.registers[id] = register;
        register
    }

    /// `register` if there is one. What never gives a value has none, but the code after it is compiled as well.
    fn number(&mut self, register: Register) -> N {
        match register {
            Register::N(n) => n,
            _ => self.new_number(),
        }
    }

    fn value(&mut self, register: Register) -> V {
        match register {
            Register::V(v) => v,
            _ => self.new_value(),
        }
    }

    fn copy(&mut self, d: Register, s: Register) {
        match (d, s) {
            (Register::N(d), Register::N(s)) if d != s => self.emit(Op::CopyN { d, s }),
            (Register::V(d), Register::V(s)) if d != s => self.emit(Op::Copy { d, s }),
            _ => {}
        }
    }

    /// Makes a value of what is in a register.
    fn close(&mut self, d: V, s: Register, ty: TyId) {
        match (s, self.repr(ty)) {
            (Register::N(s), Repr::Number(class)) => self.emit(Op::Box { d, s, class }),
            (Register::V(s), _) => {
                if d != s {
                    self.emit(Op::Copy { d, s });
                }
            }
            _ => self.load(d, Value::Void),
        }
    }

    /// The register that code for a type expects, for something that is a value.
    fn open(&mut self, s: V, ty: TyId) -> Register {
        match self.repr(ty) {
            Repr::Void => Register::None,
            Repr::Number(_) => {
                let d = self.new_number();
                self.emit(Op::Unbox { d, s });
                Register::N(d)
            }
            Repr::Value => Register::V(s),
        }
    }

    /// Puts what is in a value into a register for its type.
    fn open_into(&mut self, d: Register, s: V) {
        match d {
            Register::None => {}
            Register::N(d) => self.emit(Op::Unbox { d, s }),
            Register::V(d) => {
                if d != s {
                    self.emit(Op::Move { d, s });
                }
            }
        }
    }

    /// Wraps a value into an optional of `inner`.
    fn wrap(&mut self, d: V, inner: TyId) {
        if can_be_none(self.program, inner) {
            self.emit(Op::Some { d, s: d });
        }
    }

    // Leaving

    fn returns(&mut self, ty: TyId) {
        self.ret = self.repr(ty);
        self.chunk.result = self.ret;
    }

    fn returns_bool(&mut self, d: N) {
        let v = self.new_value();
        self.emit(Op::Box {
            d: v,
            s: d,
            class: Class::Bool,
        });
        self.emit(Op::RetV { s: v });
    }

    fn body(&mut self, body: &'p Expr) {
        if self.mount
            && let ExprKind::Block(stmts, value) = &body.kind
        {
            // Its `defer`s stay active until the end.
            self.mount_defers = stmts
                .iter()
                .filter_map(|s| match &s.kind {
                    StmtKind::Defer(code) => Some(code),
                    _ => None,
                })
                .collect();
            stmts.iter().for_each(|s| self.stmt(s));
            if let Some(value) = value {
                self.run(value);
            }
            self.leave(Register::None);
            return;
        }
        let result = self.get(body);
        self.leave(result);
    }

    /// Calls the reference with the parameters of a kernel.
    fn kernel(&mut self, func: &Func, reference: FuncId) {
        let window = self.top;
        let params: Vec<Register> =
            self.registers.raw[..(func.captures + func.params) as usize].to_vec();
        for (register, repr) in params.into_iter().zip(self.chunk.params.clone()) {
            let d = self.fresh(repr);
            self.copy(d, register);
        }
        self.emit_call(Op::Call {
            func: reference,
            hops: 0,
            n: window.numbers,
            v: window.values,
        });
        self.top = window;
        let result = self.fresh(self.ret);
        self.leave(result);
    }

    /// The parameters as values, one after the other.
    fn params_as_values(&mut self, func: &Func) -> (V, u16) {
        let at = self.top.values;
        for i in 0..func.params {
            let local = LocalId(func.captures + i);
            let d = self.new_value();
            self.close(d, self.registers[local], func.locals[local].ty);
        }
        (at, func.params as u16)
    }

    fn library(&mut self, id: FuncId, name: &str) -> Result<(), Trap> {
        let func = &self.program.funcs[id];
        let (v, n) = self.params_as_values(func);
        let normalized = mosaic_ir::intrinsics::normalized(name);
        if normalized == "list.map_async" {
            self.emit(Op::MapAsync { v });
            self.waits_here();
        } else if normalized == "first_of" {
            self.emit(Op::First { v });
            self.waits_here();
        } else {
            let what = intrinsics::find(name).ok_or_else(|| {
                Trap::new(
                    crate::Code::Unsupported,
                    format!("the library function `{name}` doesn't exist"),
                )
            })?;
            let k = self.library_index(id, what);
            match what {
                intrinsics::Intrinsic::Now(_) => self.emit(Op::Library { k, v, n }),
                intrinsics::Intrinsic::Later(_) => {
                    self.emit(Op::LibraryLater { k, v, n });
                    self.waits_here();
                }
            }
        }
        // What a mutating function changed comes first.
        let result = v + u16::from(func.inout_self);
        if func.inout_self {
            let this = self.registers[LocalId(func.captures)];
            self.open_into(this, v);
        }
        let result = self.open(result, func.ret);
        self.leave(result);
        Ok(())
    }

    fn foreign(&mut self, id: FuncId) {
        let func = &self.program.funcs[id];
        let (v, n) = self.params_as_values(func);
        self.emit(Op::Foreign { func: id, v, n });
        let result = self.open(v, func.ret);
        self.leave(result);
    }

    /// The instruction before can wait: remembers what has to run when the call is cancelled there.
    fn waits_here(&mut self) {
        if let Some(last) = self.defers.last() {
            self.waits.push((self.here() - 1, *last));
        }
    }

    // Cells

    fn cell_place(&self, cell: CellId) -> (u8, u16) {
        let (comp, block) = self.home.expect("cells are used only in components");
        let place = self.source.facts.places[comp][cell];
        (
            crate::cells::hops(self.program, comp, block, place.block),
            place.index,
        )
    }
}
