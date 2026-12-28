//! Calls, tasks, and values that are made of code.

use mosaic_ir::{
    Expr, ExprKind, Func, FuncBody, FuncId, IntTy, LocalId, Place, Ty, TyId,
    intrinsics::{is_from_library, normalized},
};

use super::Compiler;
use crate::cells::hops;
use crate::code::{Library, N, Op, Register, Repr, V};
use crate::intrinsics::{self, Intrinsic};

impl<'p> Compiler<'p> {
    /// Compiles a call or `await`. With `awaited`, the task that an `async` call gives belongs to the one that waits for it.
    pub(super) fn call(&mut self, e: &'p Expr, want: Option<Register>, awaited: bool) -> Register {
        match &e.kind {
            ExprKind::Call(func, _, args) => self.call_function(*func, args, e.ty, want, awaited),
            ExprKind::CallMut(func, _, place, args) => {
                self.call_mut(*func, place, args, e.ty, want)
            }
            ExprKind::CallValue(callee, args) => {
                let after: Vec<&Expr> = args.iter().collect();
                let start = self.top;
                let f = self.operand(callee, &after);
                let f = self.value(f);
                let window = self.window(args.iter());
                self.emit_call(Op::CallValue {
                    f,
                    n: window.0,
                    v: window.1,
                    awaited,
                });
                let result = self.result_at(window, 0, e.ty, want);
                if want.is_none() {
                    self.close_gap(start, result, e.ty)
                } else {
                    result
                }
            }
            ExprKind::CallService(service, method, args) => {
                let window = self.window(args.iter());
                self.emit_call(Op::CallService {
                    service: service.0 as u16,
                    method: *method as u16,
                    n: window.0,
                    v: window.1,
                    awaited,
                });
                self.result_at(window, 0, e.ty, want)
            }
            ExprKind::Await(task) => self.wait(task, e.ty, want),
            _ => unreachable!("only calls"),
        }
    }

    /// Evaluates arguments to where the called function has its parameters.
    fn window(&mut self, args: impl Iterator<Item = &'p Expr>) -> (u16, u16) {
        let window = (self.top.numbers, self.top.values);
        for arg in args {
            let d = self.fresh(self.repr(arg.ty));
            let mark = self.top;
            if d == Register::None {
                self.run(arg)
            } else {
                self.put(arg, d)
            }
            self.top = mark;
        }
        window
    }

    /// Calls a function with one value, and says where its `bool` is.
    pub(super) fn asks(&mut self, f: V, value: Register, ty: TyId) -> N {
        let window = (self.top.numbers, self.top.values);
        let d = self.fresh(self.repr(ty));
        // It is shown if the answer is no.
        self.copy(d, value);
        self.emit_call(Op::CallValue {
            f,
            n: window.0,
            v: window.1,
            awaited: false,
        });
        (self.top.numbers, self.top.values) = window;
        self.new_number()
    }

    /// Emits a call, and notes how many values it gets: all above the window.
    pub(super) fn emit_call(&mut self, op: Op) {
        self.arguments.push((self.here(), self.top.values));
        self.emit(op);
    }

    /// Where the result of a call is found, or `want` after moving it there. `skip` registers of the same kind are in front of it.
    fn result_at(
        &mut self,
        window: (u16, u16),
        skip: Skip,
        ty: TyId,
        want: Option<Register>,
    ) -> Register {
        (self.top.numbers, self.top.values) = window;
        let repr = self.repr(ty);
        for _ in 0..skip {
            self.fresh(repr);
        }
        let result = self.fresh(repr);
        match want {
            Some(d) => {
                self.shift(d, result);
                (self.top.numbers, self.top.values) = window;
                d
            }
            None => result,
        }
    }

    /// Moves a result down to where evaluating the call began, not to leave a hole where the function or service was.
    fn close_gap(&mut self, start: crate::code::Size, result: Register, ty: TyId) -> Register {
        if start == self.top {
            return result;
        }
        self.top = start;
        let d = self.fresh(self.repr(ty));
        self.shift(d, result);
        d
    }

    /// Moves something that isn't needed any more where it is.
    fn shift(&mut self, d: Register, s: Register) {
        match (d, s) {
            (Register::V(d), Register::V(s)) if d != s => self.emit(Op::Move { d, s }),
            (d, s) => self.copy(d, s),
        }
    }

    fn call_function(
        &mut self,
        id: FuncId,
        args: &'p [Expr],
        ty: TyId,
        want: Option<Register>,
        awaited: bool,
    ) -> Register {
        let func = &self.program.funcs[id];
        if args.len() > func.params as usize
            && let [service, args @ ..] = args
        {
            // A function of a service that code holds in its hands, such as `clock.advance(1s)` in a test: it runs in that instance.
            let start = self.top;
            let after: Vec<&Expr> = args.iter().collect();
            let f = self.operand(service, &after);
            let f = self.value(f);
            let window = self.window(args.iter());
            self.emit_call(Op::CallIn {
                f,
                func: id,
                n: window.0,
                v: window.1,
                awaited,
            });
            let result = self.result_at(window, 0, ty, want);
            return if want.is_none() {
                self.close_gap(start, result, ty)
            } else {
                result
            };
        }
        if func.is_async {
            let window = self.window(args.iter());
            self.emit_call(Op::CallAsync {
                func: id,
                awaited,
                n: window.0,
                v: window.1,
            });
            return self.result_at(window, 0, ty, want);
        }
        if self.source.facts.quick_math
            && let Some(quick) = intrinsics::quick_math(func.name.as_str())
            && is_from_library(func)
        {
            return self.call_native(id, quick, args, ty, want);
        }
        match &func.body {
            FuncBody::Intrinsic(name) => self.call_library(id, name.as_str(), args, ty, want),
            FuncBody::Kernel(kernel) => {
                let reference = self.program.kernels[*kernel].reference;
                self.call_function(reference, args, ty, want, awaited)
            }
            FuncBody::Extern(..) => {
                let start = self.top;
                let (v, n) = self.values_in_a_row(args);
                self.emit(Op::Foreign { func: id, v, n });
                self.result_from_value(start, v, ty, want)
            }
            _ if self.sorts_by_key(id, args) => self.sort_by_key(id, args, ty, want),
            _ => {
                let window = self.window(args.iter());
                self.emit_call(Op::Call {
                    func: id,
                    hops: self.hops_to(func),
                    n: window.0,
                    v: window.1,
                });
                self.result_at(window, 0, ty, want)
            }
        }
    }

    /// Whether this is what `list.sorted(by: …)` does in the library, with keys that can be worked out before: a call of `List.sorted_with` with
    /// its function `(a, b) => by(a).compare(by(b))`. It has another form after optimizing, so it is known by its name.
    fn sorts_by_key(&self, id: FuncId, args: &[Expr]) -> bool {
        let program = self.program;
        let sort = &program.funcs[id];
        let [_, order] = args else { return false };
        let ExprKind::Closure(order, captures) = &order.kind else {
            return false;
        };
        let order = &program.funcs[*order];
        let [by] = &captures[..] else { return false };
        let Ty::Func { ret: key, .. } = program.types.get(by.ty) else {
            return false;
        };
        // Nobody else can put functions into the file of the library.
        sort.name.as_str().split('<').next() == Some("List.sorted_with")
            && order.name.as_str().split('<').next() == Some("List.sorted.lambda")
            && sort.span.file == order.span.file
            && intrinsics::sorting::has_order(program, *key)
    }

    /// Sorts at once if the function that gives the keys allows it, and lets the library do it otherwise.
    fn sort_by_key(
        &mut self,
        id: FuncId,
        args: &'p [Expr],
        ty: TyId,
        want: Option<Register>,
    ) -> Register {
        let window = self.window(args.iter());
        let above = self.top;
        let (v, _) = (self.new_value(), self.new_value());
        for i in 0..2 {
            self.copy(Register::V(v + i), Register::V(window.1 + i));
        }
        let k = self.library_index(id, intrinsics::sorting::BY_KEY);
        self.emit(Op::Library { k, v, n: 2 });
        let (by_library, done) = (self.label(), self.label());
        self.emit(Op::IfNone {
            s: v,
            to: by_library.0,
        });
        let result = Register::V(window.1);
        self.shift(result, Register::V(v));
        self.emit(Op::Jump { to: done.0 });
        self.place(by_library);
        self.top = above;
        self.emit_call(Op::Call {
            func: id,
            hops: 0,
            n: window.0,
            v: window.1,
        });
        self.place(done);
        self.result_at(window, 0, ty, want)
    }

    /// How many blocks the code of a function is outside of here.
    fn hops_to(&self, func: &Func) -> u8 {
        match (self.home, func.owner) {
            (Some((comp, from)), Some((owner, to))) if comp == owner => {
                hops(self.program, comp, from, Some(to))
            }
            _ => 0,
        }
    }

    /// A result that is a value but may be wanted as a number.
    fn result_from_value(
        &mut self,
        start: crate::code::Size,
        v: V,
        ty: TyId,
        want: Option<Register>,
    ) -> Register {
        self.top = start;
        let repr = self.repr(ty);
        if want.is_none() && repr == Repr::Value && v == start.values {
            return Register::V(self.new_value());
        }
        let d = want.unwrap_or_else(|| self.fresh(repr));
        self.chunk.size.values = self.chunk.size.values.max(v + 1);
        self.open_into(d, v);
        d
    }

    pub(super) fn library_index(&mut self, func: FuncId, what: Intrinsic) -> u32 {
        self.chunk.library.push(Library {
            func,
            what,
            mutating: self.program.funcs[func].inout_self,
        });
        self.chunk.library.len() as u32 - 1
    }

    fn call_library(
        &mut self,
        id: FuncId,
        name: &str,
        args: &'p [Expr],
        ty: TyId,
        want: Option<Register>,
    ) -> Register {
        let name = normalized(name);
        // Those worth an instruction of their own.
        if let [a, rest @ ..] = args {
            let start = self.top;
            let d = want.unwrap_or_else(|| self.fresh(self.repr(ty)));
            let mark = self.top;
            if self.instruction(&name, a, rest, d) {
                self.top = mark;
                return d;
            }
            self.top = start;
        }
        let Some(what @ Intrinsic::Now(_)) = intrinsics::find(&name) else {
            self.broken(&format!("the library function `{name}` doesn't exist"));
            return want.unwrap_or_else(|| self.fresh(self.repr(ty)));
        };
        self.call_native(id, what, args, ty, want)
    }

    fn call_native(
        &mut self,
        id: FuncId,
        what: Intrinsic,
        args: &'p [Expr],
        ty: TyId,
        want: Option<Register>,
    ) -> Register {
        let start = self.top;
        let (v, n) = self.values_in_a_row(args);
        let k = self.library_index(id, what);
        self.emit(Op::Library { k, v, n });
        self.result_from_value(start, v, ty, want)
    }

    fn instruction(&mut self, name: &str, a: &'p Expr, rest: &'p [Expr], d: Register) -> bool {
        match (name, rest, d) {
            ("list.at", [i], _) => {
                let above = self.top.values;
                let list = self.operand(a, &[i]);
                let (list, i) = (self.value(list), self.number_of(i));
                self.read_item(d, list, i, list >= above);
            }
            ("list.count", [], Register::N(d)) => {
                let s = self.value_of(a);
                self.emit(Op::Count { d, s });
            }
            ("string.count", [], Register::N(d)) => {
                let s = self.value_of(a);
                self.emit(Op::TextCount { d, s });
            }
            ("map.get", [key], Register::V(d)) => {
                let map = self.operand(a, &[key]);
                let map = self.value(map);
                let k = self.new_value();
                self.value_into(key, k);
                self.emit(Op::MapGet { d, map, key: k });
            }
            ("wrapping_add" | "wrapping_sub" | "wrapping_mul", [b], Register::N(d))
                if matches!(self.program.types.get(a.ty), Ty::Int(IntTy::I32)) =>
            {
                let first = self.operand(a, &[b]);
                let (a, b) = (self.number(first), self.number_of(b));
                self.emit(match name {
                    "wrapping_add" => Op::WrapAdd { d, a, b },
                    "wrapping_sub" => Op::WrapSub { d, a, b },
                    _ => Op::WrapMul { d, a, b },
                });
            }
            _ => return false,
        }
        true
    }

    fn call_mut(
        &mut self,
        id: FuncId,
        place: &'p Place,
        args: &'p [Expr],
        ty: TyId,
        want: Option<Register>,
    ) -> Register {
        let func = &self.program.funcs[id];
        let start = self.top;
        let target = self.target(place, args);
        let library = match &func.body {
            FuncBody::Intrinsic(name) => Some(normalized(name.as_str())),
            _ => None,
        };
        if let (Some("list.push"), Some(list), [item]) =
            (library.as_deref(), self.in_place(&target), args)
        {
            if let Repr::Number(class) = self.repr(item.ty) {
                let s = self.number_of(item);
                self.emit(Op::PushN { list, s, class });
            } else {
                let s = self.new_value();
                self.value_into(item, s);
                self.emit(Op::Push { list, s });
            }
            self.top = start;
            return Register::None;
        }
        let watched = self.is_watched(&target, id, args);
        let this = func.locals[LocalId(func.captures)].ty;
        let window = (self.top.numbers, self.top.values);
        let result;
        if let Some(name) = library {
            let Some(what @ Intrinsic::Now(_)) = intrinsics::find(&name) else {
                self.broken(&format!("the library function `{name}` doesn't exist"));
                return want.unwrap_or_else(|| self.fresh(self.repr(ty)));
            };
            let v = self.new_value();
            let (_, n) = self.values_in_a_row(args);
            match self.repr(this) {
                Repr::Value => self.take(&target, Register::V(v), watched),
                _ => {
                    let register = self.fresh(self.repr(this));
                    self.take(&target, register, watched);
                    self.close(v, register, this);
                }
            }
            let k = self.library_index(id, what);
            self.emit(Op::Library { k, v, n: n + 1 });
            // The result came in where the first argument was, or behind the only one.
            self.top.values = v + 1;
            let r = self.new_value();
            self.write_value(&target, v);
            result = self.open(r, ty);
        } else {
            let own = self.fresh(self.repr(this));
            self.window(args.iter());
            self.take(&target, own, watched);
            self.emit_call(Op::Call {
                func: id,
                hops: self.hops_to(func),
                n: window.0,
                v: window.1,
            });
            let skip = usize::from(
                self.repr(this) == self.repr(ty)
                    || matches!(
                        (self.repr(this), self.repr(ty)),
                        (Repr::Number(_), Repr::Number(_))
                    ),
            );
            // `own` stays in the window until it is written back.
            let r = self.result_at(window, skip, ty, None);
            let above = self.top;
            match own {
                Register::V(v) => {
                    self.top.values = self.top.values.max(v + 1);
                    self.write_value(&target, v);
                }
                other => {
                    let v = self.new_value();
                    self.close(v, other, this);
                    self.write_value(&target, v);
                }
            }
            self.top = above;
            result = r;
        }
        match want {
            Some(d) => {
                self.shift(d, result);
                self.top = start;
                d
            }
            None => {
                self.top = start;
                let d = self.fresh(self.repr(ty));
                self.shift(d, result);
                d
            }
        }
    }

    // Tasks

    /// `await task`, where a tuple waits for all of its tasks.
    fn wait(&mut self, task: &'p Expr, ty: TyId, want: Option<Register>) -> Register {
        let start = self.top;
        let at = self.top.values;
        if let ExprKind::Tuple(tasks) = &task.kind {
            for task in tasks {
                let d = self.new_value();
                self.task(task, d);
            }
            let n = tasks.len() as u16;
            self.emit(Op::Await { at, n });
            self.waits_here();
            self.emit(Op::Struct { d: at, at, n });
        } else {
            let d = self.new_value();
            self.task(task, d);
            self.emit(Op::Await { at, n: 1 });
            self.waits_here();
        }
        self.result_from_value(start, at, ty, want)
    }

    /// Evaluates what is waited for. A call that gives the task belongs to the one that waits.
    pub(super) fn task(&mut self, e: &'p Expr, d: V) {
        let mark = self.top;
        match &e.kind {
            ExprKind::Call(..) | ExprKind::CallValue(..) | ExprKind::CallService(..) => {
                let outer = std::mem::replace(&mut self.span, e.span);
                self.call(e, Some(Register::V(d)), true);
                self.span = outer;
            }
            ExprKind::Block(stmts, Some(value))
                if !stmts
                    .iter()
                    .any(|s| matches!(s.kind, mosaic_ir::StmtKind::Defer(_))) =>
            {
                stmts.iter().for_each(|s| self.stmt(s));
                self.task(value, d);
            }
            ExprKind::Background(func, captures) => {
                let outer = std::mem::replace(&mut self.span, e.span);
                self.background(*func, captures, true, d);
                self.span = outer;
            }
            _ => self.value_into(e, d),
        }
        self.top = mark;
    }

    /// Starts a work in the background.
    fn background(&mut self, func: FuncId, captures: &'p [Expr], awaited: bool, d: V) {
        let (at, n) = self.values_in_a_row(captures);
        self.emit(Op::Background {
            d,
            func,
            at,
            n,
            awaited,
        });
    }

    // Values made of code

    pub(super) fn make(&mut self, e: &'p Expr, d: V) {
        match &e.kind {
            ExprKind::Closure(func, captures) => {
                let (at, n) = self.values_in_a_row(captures);
                let hops = self.hops_to(&self.program.funcs[*func]);
                self.emit(Op::Closure {
                    d,
                    func: *func,
                    at,
                    n,
                    hops,
                });
            }
            ExprKind::Background(func, captures) => self.background(*func, captures, false, d),
            ExprKind::ViewBlock(block) => {
                let (comp, from) = self.home.expect("view blocks are in components");
                let parent = self.program.comps[comp].blocks[*block].parent;
                let hops = hops(self.program, comp, from, parent);
                self.emit(Op::Block {
                    d,
                    block: *block,
                    hops,
                    is_view: !matches!(self.program.types.get(e.ty), Ty::Func { .. }),
                });
            }
            ExprKind::MakeService(comp, props) => {
                let (at, _) = self.values_in_a_row(props.iter().map(|(_, e)| e));
                let k = self.chunk.services.len() as u32;
                self.chunk
                    .services
                    .push((*comp, props.iter().map(|(cell, _)| *cell).collect()));
                self.emit(Op::MakeService { d, k, at });
            }
            ExprKind::MakeView(usage) => {
                let (made, codes) = match crate::plan::made(self.source, usage) {
                    Ok(made) => made,
                    Err(trap) => {
                        self.broken(trap.message());
                        return;
                    }
                };
                let (at, _) = self.values_in_a_row(codes);
                let k = self.chunk.uses.len() as u32;
                self.chunk.uses.push(made);
                self.emit(Op::MakeView { d, k, at });
            }
            ExprKind::Json(op, a) => {
                let ty = match op {
                    mosaic_ir::JsonOp::Encode => a.ty,
                    mosaic_ir::JsonOp::Decode => e.ty,
                };
                let s = self.new_value();
                self.value_into(a, s);
                let k = self.chunk.json.len() as u32;
                self.chunk.json.push((*op, ty));
                self.emit(Op::Json { d, s, k });
            }
            ExprKind::Render(render) => self.render(render, d),
            _ => unreachable!("other expressions aren't made here"),
        }
    }

    /// Everything that `render` needs, in the order of the source: properties, services, contexts, size.
    fn render(&mut self, render: &'p mosaic_ir::Render, d: V) {
        let mut plan = crate::code::Render {
            comp: render.comp,
            props: render.props.iter().map(|(cell, _)| *cell).collect(),
            services: Vec::new(),
            contexts: render
                .contexts
                .iter()
                .map(|(context, _)| *context)
                .collect(),
            sized: render.size.is_some(),
        };
        let at = self.top.values;
        self.values_in_a_row(render.props.iter().map(|(_, e)| e));
        for (service, value) in &render.services {
            if let ExprKind::MakeService(comp, props) = &value.kind {
                // Made when it is first needed.
                self.values_in_a_row(props.iter().map(|(_, e)| e));
                let cells = props.iter().map(|(cell, _)| *cell).collect();
                plan.services.push((*service, Some((*comp, cells))));
            } else {
                self.values_in_a_row([value]);
                plan.services.push((*service, None));
            }
        }
        self.values_in_a_row(render.contexts.iter().map(|(_, e)| e));
        if let Some((width, height)) = &render.size {
            self.values_in_a_row([width, height]);
        }
        let k = self.chunk.renders.len() as u32;
        self.chunk.renders.push(plan);
        self.emit(Op::Render { d, k, at });
    }
}

type Skip = usize;
