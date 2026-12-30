//! Instructions that do more than a few steps.

use std::rc::Rc;

use mosaic_ir::{CompId, FuncBody, FuncId, JsonOp, ServiceId, Ty, TyId};

use super::{Next, Runtime, too_deep};
use crate::cells::underlying;
use crate::code::{Chunk, Expect, Op, Pc, Register, Repr, bits};
use crate::context::{Cx, Outside};
use crate::foreign;
use crate::instance::Scope;
use crate::intrinsics::{Intrinsic, Wait};
use crate::proofs;
use crate::stack::Frame;
use crate::task::{Body, Pending, State, Task, Told};
use crate::trap::{Asked, Given, Item, Items};
use crate::value::{Block, Callee, Closure, View};
use crate::views::Made;
use crate::{Code, Fields, Trap, Value};

/// Where a call has its arguments, counted from the start of the stack.
#[derive(Clone, Copy)]
struct Window {
    n: u32,
    v: u32,
}

impl Runtime {
    /// What to tell about an `expect` that failed. `base` is where the registers of the call begin.
    #[cold]
    fn not_true(&self, expect: &Expect, (nb, vb): (usize, usize)) -> Trap {
        let written = |register: Register, ty: TyId| {
            let value = match register {
                Register::None => Value::Void,
                Register::N(n) => match self.facts.repr(ty) {
                    Repr::Number(class) => class.value(self.stack.numbers[nb + n as usize]),
                    _ => Value::Void,
                },
                Register::V(v) => self.stack.values[vb + v as usize].clone(),
            };
            crate::value::show(&self.program, ty, &value)
        };
        let mut trap = Trap::new(Code::TestExpect, "this isn't true");
        if let Some(sides) = &expect.sides {
            trap = trap.with_sides(sides.map(|(register, ty)| written(register, ty)));
        }
        if let Some(asked) = &expect.asked {
            let func = self.program.funcs[asked.func].name.as_str();
            let func = func.split('<').next().unwrap_or(func);
            let given = asked.given.iter().map(|given| Given {
                span: given.span,
                value: written(given.value, given.ty),
                is_constant: given.is_constant,
            });
            trap = trap.with_asked(Asked {
                func: func.rsplit('.').next().unwrap_or(func).to_owned(),
                given: given.collect(),
            });
        }
        if let Some((list, ty)) = expect.tried {
            let list = &self.stack.values[vb + list as usize];
            let mut first = Vec::new();
            let mut show = |ty: TyId, value: &Value| {
                first.push(crate::value::show(&self.program, ty, value));
            };
            let count = match self.program.types.get(underlying(&self.program, ty)) {
                Ty::Set(ty) => {
                    let set = list.as_set();
                    set.iter()
                        .take(Items::SHOWN)
                        .for_each(|item| show(*ty, item));
                    set.len()
                }
                Ty::List(ty) => {
                    let list = list.as_list();
                    (0..Items::SHOWN)
                        .map_while(|i| list.get(i))
                        .for_each(|item| show(*ty, &item));
                    list.len()
                }
                _ => 0,
            };
            trap = trap.with_items(Items::NoneOf { count, first });
        } else if !expect.among.is_empty() {
            let among = expect.among.iter().map(|item| Item {
                name: item.name.map(|name| name.as_str().to_owned()),
                value: written(item.value, item.ty),
                at: item.next.map(|next| {
                    (self.stack.numbers[nb + next as usize] as usize).saturating_sub(1)
                }),
            });
            trap = trap.with_items(Items::For(among.collect()));
        }
        trap
    }

    /// An instruction that the loop doesn't do itself. `base` is where the registers of the call begin.
    #[inline(never)]
    #[allow(clippy::too_many_lines)]
    pub(super) fn slow(
        &mut self,
        op: Op,
        chunk: &Rc<Chunk>,
        scope: Option<&Rc<Scope>>,
        (nb, vb): (usize, usize),
    ) -> Result<Next, Trap> {
        let window = |n: u16, v: u16| Window {
            n: (nb + n as usize) as u32,
            v: (vb + v as usize) as u32,
        };
        let here = || scope.expect("code with cells has an instance");
        let set = |rt: &mut Self, d: u16, value: Value| {
            rt.stack.values[vb + d as usize] = value;
            Ok(Next::Same)
        };
        match op {
            Op::ReadCell { d, cell } => {
                let value = self.read_cell(here(), cell)?;
                set(self, d, value)
            }
            Op::Known { d, cell } => {
                let value = Value::option(self.known_cell(here(), cell));
                set(self, d, value)
            }
            Op::Global { d, id } => {
                let value = self.global(mosaic_ir::GlobalId(id))?;
                set(self, d, value)
            }
            Op::Token { d, id } => {
                let value = self.token_at(scope, mosaic_ir::TokenId(id))?;
                set(self, d, value)
            }
            Op::ReadService { d, service, cell } => {
                let instance = self.service_for(scope, service)?;
                let value = self.read_service_cell(&instance, cell.into())?;
                set(self, d, value)
            }
            Op::CellIn { d, s, cell } => {
                let instance = self.stack.values[vb + s as usize].as_service().clone();
                let value = self.read_cell(&instance, cell)?;
                set(self, d, value)
            }
            Op::Reload { cell } => {
                self.reload(here(), cell);
                Ok(Next::Same)
            }

            Op::CallAsync {
                func,
                awaited,
                n,
                v,
            } => {
                let callee = self.compiled(func)?;
                let to = self.scope_for(func, scope);
                self.call_async(callee, to, scope, window(n, v), awaited, &[])
            }
            Op::CallValue { f, n, v, awaited } => {
                let closure = match self.stack.values[vb + f as usize].clone() {
                    Value::Func(closure) => closure,
                    // A view block without parameters is already what a call of it gives.
                    block @ Value::View(_) if n == 0 => return set(self, v, block),
                    other => {
                        let kind = other.kind();
                        return Err(Trap::new(Code::Unsupported, format!("{kind} was called")));
                    }
                };
                match closure.callee {
                    Callee::Func(func) => {
                        let callee = self.compiled(func)?;
                        let to = closure.scope.clone();
                        self.call_at(callee, to, scope, window(n, v), awaited, &closure.captures)
                    }
                    Callee::Block(block) => {
                        let home = closure
                            .scope
                            .as_ref()
                            .expect("view blocks are in components");
                        let params = &self.program.comps[home.plan.comp].blocks[block].params;
                        let cells = &self.program.comps[home.plan.comp].cells;
                        let reprs: Vec<Repr> = params
                            .iter()
                            .map(|cell| self.facts.repr(cells[*cell].ty))
                            .collect();
                        let args = self.take_args(&reprs, window(n, v));
                        let view = Block {
                            block,
                            scope: home.clone(),
                            args: Fields::from(args),
                        };
                        set(self, v, Value::View(Rc::new(View::Block(view))))
                    }
                    Callee::Once => self.call_once(&closure, window(n, v)),
                }
            }
            Op::CallService {
                service,
                method,
                n,
                v,
                awaited,
            } => {
                let instance = self.service_for(scope, ServiceId(service.into()))?;
                let func = self.method(&instance, method.into())?;
                let callee = self.compiled(func)?;
                self.call_at(callee, Some(instance), scope, window(n, v), awaited, &[])
            }
            Op::CallIn {
                f,
                func,
                n,
                v,
                awaited,
            } => {
                let instance = self.stack.values[vb + f as usize].as_service().clone();
                let callee = self.compiled(func)?;
                self.call_at(callee, Some(instance), scope, window(n, v), awaited, &[])
            }
            Op::LibraryLater { k, v, n } => {
                self.wait_for_library(chunk, scope, k, vb + v as usize, n)
            }
            Op::Foreign { func, v, n } => {
                let at = vb + v as usize;
                let args: Vec<Value> = self.stack.values[at..at + n as usize]
                    .iter_mut()
                    .map(Value::take)
                    .collect();
                let span = self.span_here(chunk);
                if self.program.funcs[func].is_async {
                    let wait = foreign::start(
                        &mut Cx {
                            runtime: self,
                            outside: Outside::Nothing,
                            scope,
                            func,
                            span,
                        },
                        func,
                        &args,
                    )?;
                    return self.wait_for(wait, func, scope, at);
                }
                let value = foreign::call(
                    &mut Cx {
                        runtime: self,
                        outside: Outside::Nothing,
                        scope,
                        func,
                        span,
                    },
                    func,
                    &args,
                )?;
                set(self, v, value)
            }
            Op::MapAsync { v } => self.map_async(vb + v as usize),
            Op::First { v } => self.first_of(vb + v as usize),
            Op::Emit { event, v, n } => {
                let at = vb + v as usize;
                let mut args: Vec<Value> = self.stack.values[at..at + n as usize]
                    .iter_mut()
                    .map(Value::take)
                    .collect();
                self.emit(here(), event, &mut args)?;
                Ok(Next::Same)
            }

            Op::Closure {
                d,
                func,
                at,
                n,
                hops,
            } => {
                let at = vb + at as usize;
                let captures = Fields::take(&mut self.stack.values[at..at + n as usize]);
                let scope = scope.map(|scope| scope.out(hops).clone());
                set(
                    self,
                    d,
                    Value::Func(Rc::new(Closure {
                        callee: Callee::Func(func),
                        captures,
                        scope,
                    })),
                )
            }
            Op::Background {
                d,
                func,
                at,
                n,
                awaited,
            } => {
                let at = vb + at as usize;
                let captures = Fields::take(&mut self.stack.values[at..at + n as usize]);
                let task = self.new_task(scope, awaited);
                self.begin_work(&task, func, captures, scope)?;
                set(self, d, Value::Task(task))
            }
            Op::Block {
                d,
                block,
                hops,
                is_view,
            } => {
                let home = here().out(hops).clone();
                let value = if is_view {
                    Value::View(Rc::new(View::Block(Block {
                        block,
                        scope: home,
                        args: Fields::default(),
                    })))
                } else {
                    let callee = Callee::Block(block);
                    Value::Func(Rc::new(Closure {
                        callee,
                        captures: Fields::default(),
                        scope: Some(home),
                    }))
                };
                set(self, d, value)
            }
            Op::MakeView { d, k, at } => {
                let usage = chunk.uses[k as usize].clone();
                let at = vb + at as usize;
                let given = self.stack.values[at..at + usage.given as usize]
                    .iter_mut()
                    .map(Value::take)
                    .collect();
                let made = Made {
                    usage,
                    scope: scope.cloned(),
                    given,
                };
                set(self, d, Value::View(Rc::new(View::Comp(Rc::new(made)))))
            }
            Op::MakeService { d, k, at } => {
                let (comp, cells) = chunk.services[k as usize].clone();
                let at = vb + at as usize;
                let values: Vec<Value> = self.stack.values[at..at + cells.len()]
                    .iter_mut()
                    .map(Value::take)
                    .collect();
                let instance =
                    self.make_service_now(comp, cells.into_iter().zip(values).collect())?;
                set(self, d, Value::Service(instance))
            }
            Op::Render { d, k, at } => {
                let render = &chunk.renders[k as usize];
                let at = vb + at as usize;
                let values: Vec<Value> = self.stack.values[at..at + render.values() as usize]
                    .iter_mut()
                    .map(Value::take)
                    .collect();
                let view = self.render(render, values, scope)?;
                set(self, d, view)
            }
            Op::Json { d, s, k } => {
                let (what, ty) = chunk.json[k as usize];
                let value = self.stack.values[vb + s as usize].take();
                let span = self.span_here(chunk);
                let mut cx = Cx {
                    runtime: self,
                    outside: Outside::Nothing,
                    scope,
                    func: FuncId(0),
                    span,
                };
                let value = match what {
                    JsonOp::Encode => {
                        crate::json::encode(&cx, ty, &value, false, Default::default())?
                    }
                    JsonOp::Decode => {
                        let mosaic_ir::Ty::Enum(id, _) = cx.ty(ty) else {
                            return Err(Trap::new(
                                Code::Unsupported,
                                "`decode` doesn't give a `Result`",
                            ));
                        };
                        let ty = cx.program().enums[*id].cases[0].payload[0].1;
                        crate::json::decode(&mut cx, ty, value.as_str(), Default::default())?
                    }
                };
                set(self, d, value)
            }
            Op::Holds { d, s, condition } => {
                let value = self.stack.values[vb + s as usize].clone();
                let span = self.span_here(chunk);
                let mut cx = Cx {
                    runtime: self,
                    outside: Outside::Nothing,
                    scope: None,
                    func: condition,
                    span,
                };
                let holds = foreign::holds(&mut cx, condition, &value)?;
                self.stack.numbers[nb + d as usize] = holds.into();
                Ok(Next::Same)
            }

            Op::Keep { cleanup } => {
                let frame = self.stack.frames.last_mut().expect("a frame runs");
                let task = frame.task.clone().expect("what has `defer`s is a task");
                // Between two `defer`s of a call that is over.
                if task.state.get() != State::Running {
                    if self.stops.is_none() {
                        frame.pc = cleanup;
                        return Ok(Next::Frame);
                    }
                    let (saved, _) = self.stack.save(cleanup);
                    task.body.replace(Body::Defers(saved));
                    return Ok(Next::Leave);
                }
                let (saved, _) = self.stack.save(cleanup);
                task.body.replace(Body::Defers(saved));
                if let Some(owner) = &task.owner {
                    owner.inst().mounted.borrow_mut().push(task.clone());
                }
                self.finish(&task, Value::Void)?;
                Ok(Next::Leave)
            }
            Op::Cleaned => {
                self.stack.unwind(self.stack.frames.len() - 1);
                Ok(Next::Leave)
            }
            Op::Await { at, n } => self.await_tasks(chunk, vb + at as usize, n.into()),
            Op::Panic { s } => {
                let message = self.stack.values[vb + s as usize].as_str().clone();
                Err(Trap::new(Code::Panic, message.as_str()))
            }
            Op::Expect { s, k } => {
                if self.stack.numbers[nb + s as usize] != 0 {
                    return Ok(Next::Same);
                }
                Err(self.not_true(&chunk.expects[k as usize], (nb, vb)))
            }
            Op::Proved { s, ty } => {
                let value = self.stack.values[vb + s as usize].clone();
                let span = self.span_here(chunk);
                let mut cx = Cx {
                    runtime: self,
                    outside: Outside::Nothing,
                    scope,
                    func: FuncId(0),
                    span,
                };
                proofs::look(&mut cx, ty, &value)?;
                Ok(Next::Same)
            }
            Op::Broken { k } => Err(Trap::new(
                Code::Unsupported,
                chunk.values[k as usize].as_str().as_str(),
            )),
            other => unreachable!("{other:?} belongs to the loop"),
        }
    }

    fn span_here(&self, chunk: &Chunk) -> mosaic_base::Span {
        let pc = self
            .stack
            .frames
            .last()
            .map_or(0, |frame| frame.pc as usize);
        chunk
            .spans
            .get(pc.wrapping_sub(1))
            .copied()
            .unwrap_or_default()
    }

    /// The function of a service instance that implements a method.
    pub(crate) fn method(&self, instance: &Scope, method: usize) -> Result<FuncId, Trap> {
        let implements = self.program.comps[instance.plan.comp].implements.as_ref();
        implements
            .and_then(|i| i.methods.get(method).copied())
            .ok_or_else(|| {
                Trap::new(
                    Code::Unsupported,
                    "the implementation of a service lacks a function",
                )
            })
    }

    /// A function called by name from somewhere in its component runs in the block that it belongs to.
    pub(crate) fn scope_for(&self, func: FuncId, scope: Option<&Rc<Scope>>) -> Option<Rc<Scope>> {
        let scope = scope?;
        Some(match self.program.funcs[func].owner {
            Some((comp, block)) if comp == scope.plan.comp => scope.at_block(block).clone(),
            _ => scope.clone(),
        })
    }

    /// Makes values of the arguments of a call.
    fn take_args(&mut self, reprs: &[Repr], at: Window) -> Vec<Value> {
        let (mut n, mut v) = (at.n as usize, at.v as usize);
        let mut args = Vec::with_capacity(reprs.len());
        for repr in reprs {
            args.push(match repr {
                Repr::Void => Value::Void,
                Repr::Number(class) => {
                    n += 1;
                    class.value(self.stack.numbers[n - 1])
                }
                Repr::Value => {
                    v += 1;
                    self.stack.values[v - 1].take()
                }
            });
        }
        args
    }

    /// Calls any function whose arguments are in place.
    fn call_at(
        &mut self,
        callee: Rc<Chunk>,
        to: Option<Rc<Scope>>,
        from: Option<&Rc<Scope>>,
        at: Window,
        awaited: bool,
        captures: &[Value],
    ) -> Result<Next, Trap> {
        if callee.is_async {
            return self.call_async(callee, to, from, at, awaited, captures);
        }
        if self.stack.frames.len() >= self.most_calls {
            return Err(too_deep());
        }
        self.stack.reserve(at.n, at.v, &callee);
        self.capture(&callee, captures, (at.n, at.v));
        self.stack.frames.push(Frame {
            chunk: callee,
            pc: 0,
            n: at.n,
            v: at.v,
            scope: to,
            task: None,
            is_last: false,
        });
        Ok(Next::Frame)
    }

    /// Calls an `async` function. The caller goes on when it waits or has ended, and gets the task.
    fn call_async(
        &mut self,
        callee: Rc<Chunk>,
        to: Option<Rc<Scope>>,
        from: Option<&Rc<Scope>>,
        at: Window,
        awaited: bool,
        captures: &[Value],
    ) -> Result<Next, Trap> {
        if self.stack.frames.len() >= self.most_calls {
            return Err(too_deep());
        }
        // One that isn't awaited belongs to the instance whose function it is. What an `async computed` calls is awaited too, though by no
        // task: it belongs to the instance that has the cell. A function outside of any instance runs for its caller.
        let owner = if awaited { from } else { to.as_ref().or(from) };
        let task = self.new_task(owner, awaited);
        self.stack.reserve(at.n, at.v, &callee);
        self.capture(&callee, captures, (at.n, at.v));
        self.stack.frames.push(Frame {
            chunk: callee,
            pc: 0,
            n: at.n,
            v: at.v,
            scope: to,
            task: Some(task),
            is_last: false,
        });
        Ok(Next::Frame)
    }

    /// A task for what the last frame calls. If it is awaited, it belongs to the task that waits, if there is one, and otherwise to an
    /// instance.
    fn new_task(&mut self, owner: Option<&Rc<Scope>>, awaited: bool) -> Rc<Task> {
        let caller = self.stack.frames.last();
        let caller = caller.and_then(|frame| frame.task.as_ref());
        if let Some(caller) = caller.filter(|_| awaited) {
            return Task::call_of(caller);
        }
        let task = Task::new(owner.map(|scope| scope.instance().clone()));
        self.give_owner(&task);
        task
    }

    /// Calls a function that is worked out at most once. A frame that does so ends in [`end_task`](Self::end_task), which keeps the value.
    fn call_once(&mut self, closure: &Closure, at: Window) -> Result<Next, Trap> {
        let (inner, known) = closure.as_once();
        let Callee::Func(func) = inner.callee else {
            return Err(Trap::new(
                Code::Unsupported,
                "only a lambda has a result to keep",
            ));
        };
        let callee = self.compiled(func)?;
        if known.is_done() {
            let value = known.value.borrow().clone();
            self.put_result(&callee, at, value);
            return Ok(Next::Same);
        }
        if self.stack.frames.len() >= self.most_calls {
            return Err(too_deep());
        }
        self.stack.reserve(at.n, at.v, &callee);
        self.capture(&callee, &inner.captures, (at.n, at.v));
        self.stack.frames.push(Frame {
            chunk: callee,
            pc: 0,
            n: at.n,
            v: at.v,
            scope: inner.scope.clone(),
            task: Some(known.clone()),
            is_last: false,
        });
        Ok(Next::Frame)
    }

    /// Puts the result of a function to where its caller expects it.
    fn put_result(&mut self, callee: &Chunk, at: Window, value: Value) {
        let result = callee.result_at as usize;
        match callee.result {
            Repr::Void => {}
            Repr::Number(_) => self.stack.numbers[at.n as usize + result] = bits(&value),
            Repr::Value => self.stack.values[at.v as usize + result] = value,
        }
    }

    /// The call that ran is gone from the stack, because it has ended or waits. Gives its task to the caller.
    fn hand_over(&mut self, frame: &Frame, task: &Rc<Task>) -> Result<Next, Trap> {
        if frame.is_last {
            return Ok(Next::Leave);
        }
        self.check_owner(task)?;
        self.stack.values[frame.v as usize] = Value::Task(task.clone());
        Ok(Next::Frame)
    }

    /// The end of an `async` function, or of one that is [called once](Self::call_once).
    pub(super) fn end_task(&mut self, op: Op) -> Result<Next, Trap> {
        let depth = self.stack.frames.len() - 1;
        let frame = &self.stack.frames[depth];
        let (n, v) = (frame.n as usize, frame.v as usize);
        let value = match (op, frame.chunk.result) {
            (Op::RetN { s }, Repr::Number(class)) => {
                class.value(self.stack.numbers[n + s as usize])
            }
            (Op::RetV { s }, _) => self.stack.values[v + s as usize].take(),
            _ => Value::Void,
        };
        let size = frame.chunk.size.values as usize;
        self.stack.values[v..v + size].fill_with(Value::default);
        let mut frame = self.stack.frames.pop().expect("a frame runs");
        let task = frame
            .task
            .take()
            .expect("an `async` function runs as a task");
        if task.told.get() == Told::Once {
            task.value.replace(value.clone());
            task.state.set(State::Done);
            let at = Window {
                n: frame.n,
                v: frame.v,
            };
            self.put_result(&frame.chunk, at, value);
            return Ok(Next::Frame);
        }
        self.finish(&task, value)?;
        self.hand_over(&frame, &task)
    }

    /// Lets the last frame wait. It goes on at `pc`.
    pub(super) fn pause(&mut self, pc: Pc, pending: Option<Pending>) -> Result<Next, Trap> {
        let (saved, mut frame) = self.stack.save(pc);
        let task = frame
            .task
            .take()
            .ok_or_else(|| Trap::new(Code::Unsupported, "only `async` functions can wait"))?;
        task.body.replace(Body::Code(saved));
        task.pending.replace(pending);
        task.state.set(State::Waiting);
        self.hand_over(&frame, &task)
    }

    /// Continues with the results of tasks, or waits for them.
    fn await_tasks(&mut self, chunk: &Chunk, at: usize, count: usize) -> Result<Next, Trap> {
        let task = self
            .stack
            .frames
            .last()
            .and_then(|frame| frame.task.clone());
        let task =
            task.ok_or_else(|| Trap::new(Code::Unsupported, "only `async` functions can wait"))?;
        let mut left = 0;
        for value in &self.stack.values[at..at + count] {
            let other = value.as_task();
            if !other.is_done() {
                left += 1;
                other.awaiters.borrow_mut().push(task.clone());
            }
        }
        if left > 0 {
            task.left.set(left);
            let pc = self.stack.frames.last().map_or(0, |frame| frame.pc) - 1;
            debug_assert!(matches!(chunk.ops[pc as usize], Op::Await { .. }));
            return self.pause(pc, None);
        }
        for value in &mut self.stack.values[at..at + count] {
            let other = value.as_task().clone();
            *value = other.value.borrow().clone();
            task.calls
                .borrow_mut()
                .retain(|call| !Rc::ptr_eq(call, &other));
        }
        Ok(Next::Same)
    }

    fn wait_for_library(
        &mut self,
        chunk: &Chunk,
        scope: Option<&Rc<Scope>>,
        k: u32,
        at: usize,
        count: u16,
    ) -> Result<Next, Trap> {
        let library = chunk.library[k as usize];
        let Intrinsic::Later(run) = library.what else {
            unreachable!("it was compiled as one that waits")
        };
        let mut args: Vec<Value> = self.stack.values[at..at + count as usize]
            .iter_mut()
            .map(Value::take)
            .collect();
        let span = self.span_here(chunk);
        let wait = run(
            &mut Cx {
                runtime: self,
                outside: Outside::Nothing,
                scope,
                func: library.func,
                span,
            },
            &mut args,
        )?;
        self.wait_for(wait, library.func, scope, at)
    }

    /// Waits for something outside of the program. The result goes to the value register `at`.
    fn wait_for(
        &mut self,
        wait: Wait,
        func: FuncId,
        scope: Option<&Rc<Scope>>,
        at: usize,
    ) -> Result<Next, Trap> {
        let frame = self.stack.frames.last().expect("a frame runs");
        let (pc, base) = (frame.pc, frame.v as usize);
        let task = frame
            .task
            .clone()
            .ok_or_else(|| Trap::new(Code::Unsupported, "only `async` functions can wait"))?;
        task.result_at.set((at - base) as u16);
        let pending = self.begin_waiting(&task, wait, func, scope)?;
        self.pause(pc, Some(pending))
    }

    /// Calls a library function whose arguments start at the value register `at`, counted from the start of the stack.
    pub(super) fn call_library(
        &mut self,
        chunk: &Chunk,
        scope: Option<&Rc<Scope>>,
        k: u32,
        at: usize,
        count: u16,
        outside: &mut Outside<'_>,
    ) -> Result<(), Trap> {
        let library = chunk.library[k as usize];
        let Intrinsic::Now(run) = library.what else {
            unreachable!("it was compiled as one that doesn't wait")
        };
        // The function can call others, which move the stack, so its arguments are taken out of there.
        let mut few: [Value; 4] = Default::default();
        let mut many;
        let count = count as usize;
        let args = if count <= few.len() {
            for (arg, register) in few.iter_mut().zip(&mut self.stack.values[at..at + count]) {
                *arg = register.take();
            }
            &mut few[..count]
        } else {
            many = self.stack.values[at..at + count]
                .iter_mut()
                .map(Value::take)
                .collect::<Vec<_>>();
            &mut many[..]
        };
        let span = self.span_here(chunk);
        let mut cx = Cx {
            runtime: self,
            outside: outside.again(),
            scope,
            func: library.func,
            span,
        };
        let result = run(&mut cx, args)?;
        if library.mutating {
            self.stack.values[at] = args[0].take();
            self.stack.values[at + 1] = result;
        } else {
            self.stack.values[at] = result;
        }
        Ok(())
    }

    /// Calls a function value and gives its result, or its task if it is `async`.
    pub(crate) fn call_closure(
        &mut self,
        closure: &Closure,
        args: &mut [Value],
        outside: &mut Outside<'_>,
    ) -> Result<Value, Trap> {
        match closure.callee {
            Callee::Func(func) => {
                let chunk = self.compiled(func)?;
                if chunk.is_async {
                    let owner = closure.scope.as_ref().map(|scope| scope.instance().clone());
                    let task = self.start_task(
                        chunk,
                        closure.scope.clone(),
                        &closure.captures,
                        args,
                        owner,
                    )?;
                    return Ok(Value::Task(task));
                }
                self.call_chunk(
                    chunk,
                    closure.scope.clone(),
                    &closure.captures,
                    args,
                    outside,
                )
            }
            Callee::Block(block) => {
                let scope = closure
                    .scope
                    .clone()
                    .expect("view blocks are in components");
                Ok(Value::View(Rc::new(View::Block(Block {
                    block,
                    scope,
                    args: Fields::take(args),
                }))))
            }
            Callee::Once => {
                let (inner, known) = closure.as_once();
                if !known.is_done() {
                    let value = self.call_closure(inner, args, outside)?;
                    known.value.replace(value);
                    known.state.set(State::Done);
                }
                let value = known.value.borrow().clone();
                Ok(value)
            }
        }
    }

    /// Runs a function that isn't awaited, such as a handler. If it is `async`, it becomes a task of the instance.
    pub(crate) fn call_func(
        &mut self,
        func: FuncId,
        scope: Option<&Rc<Scope>>,
        args: &mut [Value],
    ) -> Result<Option<Rc<Task>>, Trap> {
        let chunk = self.compiled(func)?;
        let to = self.scope_for(func, scope);
        if chunk.is_async {
            let owner = scope.map(|scope| scope.instance().clone());
            return self.start_task(chunk, to, &[], args, owner).map(Some);
        }
        self.call_chunk(chunk, to, &[], args, &mut Outside::Nothing)?;
        Ok(None)
    }

    /// Compiles a function unless that was done before.
    #[cold]
    pub(crate) fn compiled(&mut self, func: FuncId) -> Result<Rc<Chunk>, Trap> {
        if let Some(chunk) = self.code.get(func) {
            return Ok(chunk.clone());
        }
        let program = self.program.clone();
        let source = crate::compile::Source {
            program: &program,
            facts: &self.facts,
        };
        if matches!(program.funcs[func].body, FuncBody::None) {
            let name = program.funcs[func].name;
            return Err(Trap::new(
                Code::Unsupported,
                format!("`{name}` has no behavior"),
            ));
        }
        let chunk = Rc::new(crate::compile::function(source, func)?);
        self.code.set(func, chunk.clone());
        Ok(chunk)
    }

    /// The plan of a component.
    pub(crate) fn plan(&mut self, comp: CompId) -> Result<Rc<crate::plan::CompPlan>, Trap> {
        let program = self.program.clone();
        let source = crate::compile::Source {
            program: &program,
            facts: &self.facts,
        };
        self.plans.get(source, comp)
    }

    /// Fills the registers of a new frame and runs it as a task up to its first wait.
    pub(crate) fn run_task(
        &mut self,
        task: &Rc<Task>,
        chunk: Rc<Chunk>,
        scope: Option<Rc<Scope>>,
        captures: &[Value],
        args: &mut [Value],
    ) -> Result<(), Trap> {
        let top = self.stack.top();
        self.push(chunk, scope, captures, args, top);
        self.stack.frames.last_mut().expect("just pushed").task = Some(task.clone());
        self.run(&mut Outside::Nothing)
    }
}
