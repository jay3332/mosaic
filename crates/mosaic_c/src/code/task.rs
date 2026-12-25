//! Async functions: a struct with what is needed after a wait, a function that goes on from one wait to the next, one that ends what is alive
//! when the task is cancelled, and one that starts it. See "Async functions" in the README of the core.

use std::fmt::Write;

use mosaic_ir::{CompId, Expr, ExprKind, FuncBody, FuncId, Program, StmtKind, Ty, TyId};

use super::args::Want;
use super::call::want;
use super::function::{Made, Shape, mentions, owner_named};
use super::value::{Fx, Own, Stops, Val};
use super::{Dest, Fun, Key, flow, tidy};
use crate::analysis::target;
use crate::context::Param;
use crate::items::Item;

/// How many calls one `await` can wait for, together with those in its arguments: one bit each in `got`.
const MOST: u32 = 32;

/// A call that was started for an `await`.
struct Call {
    /// The place of its result.
    place: String,
    ty: TyId,
    /// Its number in `got`.
    bit: u32,
}

/// What an async function has beside its text.
#[derive(Default)]
pub struct Task {
    /// The type of the struct.
    pub frame: String,
    /// Its variables: type and name.
    pub fields: Vec<(String, String)>,
    /// For each wait, how what is alive then is ended, and whether that has variables of its own.
    ends: Vec<(String, bool)>,
    /// The calls of the outermost `await` that is being translated, also those in arguments: only then, one waits while others go on.
    calls: Vec<Call>,
    /// How many of its bits are used.
    bits: u32,
    /// How many `await`s are being translated that have calls going on.
    open: u32,
    /// The code of the `defer`s that run only when the instance is removed: those directly in the body of a `mount`.
    lasting: Vec<*const Expr>,
}

impl Task {
    /// Forgets everything for another round.
    pub fn again(&mut self) {
        self.fields.clear();
        self.ends.clear();
        self.calls.clear();
        (self.bits, self.open) = (0, 0);
    }
}

/// The `defer`s directly in the body of a `mount`, which run only when the instance is removed.
pub(crate) fn lasting(program: &Program, func: FuncId) -> Vec<*const Expr> {
    let of = &program.funcs[func];
    let is_mount = |comp: CompId| program.comps[comp].mounts.contains(&func);
    let (true, FuncBody::Expr(body)) = (of.owner.is_some_and(|(comp, _)| is_mount(comp)), &of.body)
    else {
        return Vec::new();
    };
    let ExprKind::Block(stmts, _) = &body.kind else {
        return Vec::new();
    };
    let defers = stmts.iter().filter_map(|stmt| match &stmt.kind {
        StmtKind::Defer(body) => Some(std::ptr::from_ref(body)),
        _ => None,
    });
    defers.collect()
}

/// Translates an async function.
pub(super) fn lower<'p>(mut fun: Fun<'_, 'p>, shape: &Shape<'p>, body: &'p Expr) -> Made {
    let cx = fun.cx;
    let name = &shape.name;
    let frame = format!("{name}_frame");
    let has_result = !cx.is_unit(shape.ret);
    fun.task = Some(Task {
        frame: frame.clone(),
        lasting: shape
            .func
            .map_or(Vec::new(), |func| lasting(cx.program, func)),
        ..Task::default()
    });
    loop {
        let head = shape.head(cx, &mut fun.needs);
        let params = fun.params(shape, true);
        fun.indent = 3;
        // What it captured stays as long as it runs.
        if let (Some(ty), true) = (shape.value, shape.has_data()) {
            let slot = fun.slots.len();
            fun.slots.push(super::Slot {
                ty,
                place: "f->fn".into(),
                key: Key::Temp(0),
                born: u32::MAX,
                is_live: true,
            });
            if let Some(scope) = fun.scopes.first_mut() {
                scope.ends.insert(0, super::End::Slot(slot));
            }
        }
        let own = shape.instance.as_ref().filter(|_| shape.value.is_none());
        if let (Some(instance), Some(scope)) = (own.filter(|i| i.is_block), fun.scopes.first_mut())
        {
            scope.ends.insert(0, super::End::Frame);
            fun.frame_end = Some(format!(
                "mos_frame_drop({});",
                instance.frame_of(&format!("f->{}", instance.name))
            ));
        }
        fun.eval_to(body, &Dest::Return);
        while !fun.scopes.is_empty() {
            fun.leave();
        }
        if fun.again() {
            continue;
        }
        let task = fun.task.take().unwrap_or_default();
        let result = cx.ty(&mut fun.needs, shape.ret).to_owned();
        let mut text = format!("typedef struct {frame} {{\n  mos_task task;\n");
        if has_result {
            _ = writeln!(text, "  {result} result;");
        }
        if let (Some(ty), true) = (shape.value, shape.has_data()) {
            _ = writeln!(text, "  {} fn;", cx.ty(&mut fun.needs, ty));
        }
        if let Some(instance) = own {
            _ = writeln!(text, "  {};", instance.param());
        }
        for (ty, name) in &task.fields {
            _ = writeln!(
                text,
                "  {ty}{}{name};",
                if ty.ends_with('*') { "" } else { " " }
            );
        }
        _ = writeln!(text, "}} {frame};");
        _ = writeln!(text, "static bool {name}_run(mos_task *task) {{");
        fun.out = tidy::unread(&fun.out).into_owned();
        let around = fun.frames_around(shape, &fun.out.clone());
        if mentions(&fun.out, "f") || mentions(&around, "f") {
            _ = writeln!(text, "  {frame} *f = ({frame} *)task;");
        }
        text.push_str(&around);
        let ends = if fun.is_dead { "" } else { "  return true;\n" };
        if task.ends.is_empty() {
            let body: String = fun
                .out
                .lines()
                .map(|l| {
                    if l.starts_with('\u{1}') {
                        format!("{l}\n")
                    } else {
                        format!("{}\n", l.strip_prefix("    ").unwrap_or(l))
                    }
                })
                .collect();
            if !mentions(&body, "task") && !mentions(&fun.out, "f") && !mentions(&around, "f") {
                text.push_str("  MOS_UNUSED(task);\n");
            }
            _ = writeln!(text, "{body}{ends}}}");
        } else {
            let body = tidy::labels(&format!("    case 0:;\n{}", fun.out));
            _ = write!(
                text,
                "  switch (task->state) {{\n{body}  }}\n{}}}\n",
                if ends.is_empty() {
                    "  return true;\n"
                } else {
                    ends
                }
            );
        }
        let ends_text: String = task.ends.iter().map(|(end, _)| end.as_str()).collect();
        let around = fun.frames_around(shape, &ends_text);
        let cancel = write_cancel(&mut text, name, &frame, &around, &task.ends);
        let drop = drop_result(&mut fun, shape.ret);
        let (at, size) = if has_result {
            (
                format!("offsetof({frame}, result)"),
                format!("sizeof({result})"),
            )
        } else {
            ("0".into(), "0".into())
        };
        _ = writeln!(
            text,
            "static const mos_task_kind {} = {{sizeof({frame}), {at}, {size}, {name}_run, {cancel}, {drop}}};",
            kind_name(shape)
        );
        fun.write_start(&mut text, shape, &params, &head, has_result);
        return Made {
            text,
            needs: fun.needs,
            problems: fun.problems,
        };
    }
}

/// The name of what the core knows about a task. A function value has a kind of its own.
fn kind_name(shape: &Shape) -> String {
    format!(
        "{}{}_kind",
        shape.name,
        if shape.value.is_some() { "_task" } else { "" }
    )
}

/// Writes the function that ends what is alive at each wait, and gives its name.
fn write_cancel(
    text: &mut String,
    name: &str,
    frame: &str,
    around: &str,
    ends: &[(String, bool)],
) -> String {
    if ends.iter().all(|(end, _)| end.is_empty()) {
        return "NULL".into();
    }
    let uses_frame = mentions(around, "f") || ends.iter().any(|(end, _)| mentions(end, "f"));
    let pointer = if uses_frame {
        format!("  {frame} *f = ({frame} *)task;\n")
    } else {
        String::new()
    };
    _ = write!(
        text,
        "static void {name}_cancel(mos_task *task) {{\n{pointer}{around}  switch (task->state) {{\n"
    );
    let mut written = vec![false; ends.len()];
    for (i, (end, declares)) in ends.iter().enumerate() {
        if written[i] || end.is_empty() {
            continue;
        }
        for (j, (other, _)) in ends.iter().enumerate().skip(i) {
            if other == end {
                written[j] = true;
                _ = write!(
                    text,
                    "    case {}:{}",
                    j + 1,
                    if ends[j + 1..].iter().any(|(o, _)| o == end) {
                        "\n"
                    } else {
                        ""
                    }
                );
            }
        }
        if *declares {
            _ = write!(text, " {{\n{end}      break;\n    }}\n");
        } else {
            _ = write!(text, "\n{end}      break;\n");
        }
    }
    text.push_str("  }\n}\n");
    format!("{name}_cancel")
}

/// The function that ends a result which nobody takes.
fn drop_result(fun: &mut Fun, ty: TyId) -> String {
    if !fun.cx.layouts.get(ty).counted {
        return "NULL".into();
    }
    fun.need(Item::ResultDrop(fun.cx.layouts.base(ty)));
    fun.cx.result_drop_name(ty)
}

impl<'p> Fun<'_, 'p> {
    /// Declares the frames that a part of the task names, from the one that is in its struct.
    fn frames_around(&mut self, shape: &Shape<'p>, body: &str) -> String {
        self.frames_from(shape, "f->fn", body)
    }

    /// The same, given the way to the function value if it is one.
    fn frames_from(&mut self, shape: &Shape<'p>, value: &str, body: &str) -> String {
        let Some(instance) = &shape.instance else {
            return String::new();
        };
        let host = self.host;
        let around = host.prologue(&mut self.needs, body);
        if !mentions(body, &instance.name) && !mentions(&around, &instance.name) {
            return around;
        }
        let from = if shape.value.is_some() {
            format!("((const {}_data *){value})", shape.name)
        } else {
            "f".to_owned()
        };
        format!(
            "  {} = {from}->{};\n{around}",
            instance.param(),
            instance.name
        )
    }

    /// The function that others call: puts the arguments into the struct and runs until the first wait.
    fn write_start(
        &mut self,
        text: &mut String,
        shape: &Shape<'p>,
        params: &[(mosaic_ir::LocalId, String)],
        head: &str,
        has_result: bool,
    ) {
        let mut fields = format!(".task = {{.kind = &{}}}", kind_name(shape));
        if let (Some(ty), true) = (shape.value, shape.has_data()) {
            let ty = self.cx.ty(&mut self.needs, ty).to_owned();
            _ = write!(fields, ", .fn = {ty}_keep(({ty})fn)");
        }
        if let (Some(instance), None) = (&shape.instance, shape.value) {
            let name = &instance.name;
            if instance.is_block {
                _ = write!(
                    fields,
                    ", .{name} = mos_frame_keep({})",
                    instance.frame_of(name)
                );
            } else {
                _ = write!(fields, ", .{name} = {name}");
            }
        }
        let mut unused = String::new();
        if shape.value.is_some() && !shape.has_data() {
            unused.push_str("  MOS_UNUSED(fn);\n");
        }
        for (p, (id, name)) in params.iter().enumerate() {
            let ty = self.locals[*id].ty;
            let layout = self.cx.layouts.get(ty);
            let place = if shape.params[p] == Param::Lent && layout.by_pointer() {
                format!("*{name}")
            } else {
                name.clone()
            };
            let value = if shape.params[p] == Param::Lent {
                self.cx.copy(&mut self.needs, ty, &place)
            } else {
                place
            };
            _ = write!(fields, ", .{name} = {value}");
        }
        _ = write!(
            text,
            "{}{head} {{\n{unused}  {}_frame f = {{{fields}}};\n",
            if shape.is_public { "" } else { "static " },
            shape.name
        );
        let mut go = "mos_task_go(&f.task)".to_owned();
        if let (Some(of), Some(_)) = (&shape.instance, shape.value) {
            // When nobody waits for it, it belongs to the instance that made the value, and not to the one that calls it.
            let frames = self.frames_from(shape, "fn", "self user");
            text.push_str(&frames);
            go = format!("mos_task_of({}, {go})", owner_named(&of.name));
        }
        if has_result {
            text.push_str(&format!(
                "  mos_task *call = {go};\n  if (!call) *out = f.result;\n  return call;\n}}\n"
            ));
        } else {
            if shape.value.is_some() {
                text.push_str("  MOS_UNUSED(out);\n");
            }
            text.push_str(&format!("  return {go};\n}}\n"));
        }
    }

    /// The end of an async function, with its result.
    pub(crate) fn finish_task(&mut self, val: Val, is_unit: bool) {
        if !is_unit {
            let val = self.owned(val, self.ret);
            self.stmt(&format!("f->result = {}", val.text), val.fx);
        } else if val.fx.is_active() {
            self.stmt(&format!("(void)({})", val.text), val.fx);
        }
        if !self.is_dead && self.rests() {
            return;
        }
        self.end_until(0);
        self.line("return true;");
        self.is_dead = true;
    }

    /// The end of a `mount` whose own `defer`s wait until its instance is removed. False if there are none.
    fn rests(&mut self) -> bool {
        let lasting = self.task.as_ref().map_or(&[][..], |task| &task.lasting);
        let stays = |end: &super::End| match end {
            super::End::Defer(body) => lasting.iter().any(|of| std::ptr::eq(*of, *body)),
            _ => false,
        };
        let Some(last) = self
            .scopes
            .iter()
            .rposition(|scope| scope.ends.iter().any(stays))
        else {
            return false;
        };
        self.end_until(last + 1);
        if self.is_dead {
            return true;
        }
        self.waits += 1;
        let inner = self.scopes.split_off(last + 1);
        let number = self.note_ends(&[]);
        self.scopes.extend(inner);
        self.line(&format!("return mos_rest(task, {number});"));
        self.is_dead = true;
        true
    }

    /// Notes what has to end when the task is cancelled here, and gives the number of this state.
    fn note_ends(&mut self, calls: &[Option<Call>]) -> usize {
        let slots = self.slots.clone();
        let (indent, is_dead) = (std::mem::replace(&mut self.indent, 3), self.is_dead);
        let ((), ends) = self.aside(|f| {
            for call in calls.iter().rev().flatten() {
                f.drop_result_of(call.ty, &call.place, call.bit);
            }
            f.end_until(0);
        });
        self.is_dead = is_dead;
        self.indent = indent;
        self.slots = slots;
        self.task.as_mut().map_or(0, |task| {
            task.ends.push((ends.text, ends.declares));
            task.ends.len()
        })
    }

    /// `await a()`, or `await (a(), b())`
    pub(crate) fn await_(&mut self, of: &'p Expr, e: &'p Expr) -> Val {
        let nothing = Val::constant("0", Own::Plain);
        let is_many = matches!(of.kind, ExprKind::Tuple(_));
        let tasks = match &of.kind {
            ExprKind::Tuple(parts) => parts.as_slice(),
            _ => std::slice::from_ref(of),
        };
        if self.task.is_none() {
            self.problem(e.span, "`await` outside of an async function");
            return nothing;
        }
        if tasks.is_empty() {
            return nothing;
        }
        let leaves = |t: &&Expr| self.flow.get(t) & (flow::RETURNS | flow::BREAKS) != 0;
        if let Some(late) = tasks.iter().skip(1).find(leaves) {
            // The calls before it would go on without anybody to belong to.
            self.problem(late.span, "leaving the function or a loop in the arguments of a later call isn't supported: do it before, with `let`");
            return nothing;
        }
        // The last call whose arguments wait. Those before it go on then.
        let waits = tasks.iter().rposition(|t| self.flow.awaits(t)).unwrap_or(0);
        if waits > 0 {
            self.enter();
        }
        let mut calls: Vec<Option<Call>> = Vec::new();
        let mut bits = 0;
        for (i, task) in tasks.iter().enumerate() {
            let ty = self.task_result(task.ty);
            let (name, key) = self.temp();
            let place = if self.cx.is_unit(ty) {
                None
            } else {
                self.learned.framed.insert(key);
                let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
                Some(self.declare(&name, key, &c_type).0)
            };
            let out = place.as_ref().map(|p| format!("&{p}"));
            self.enter();
            let started = self.start_call(task, out.as_deref());
            let bit = self.next_bit();
            if bit >= MOST {
                self.problem(
                    e.span,
                    format!("one `await` can wait for {MOST} calls at most"),
                );
            }
            // What never gets there is still translated to the end, because the scopes have to fit.
            let (call, fx) = started.unwrap_or_default();
            if i == 0 {
                // Not before the arguments are there: they can wait too.
                self.begin_wait();
            }
            let at = match &place {
                None => "0".to_owned(),
                Some(_) => {
                    let frame = self.task.as_ref().map_or("", |t| &t.frame);
                    format!("offsetof({frame}, {name})")
                }
            };
            self.stmt(&format!("mos_wait_for(task, {bit}, {at}, {call})"), fx);
            self.leave();
            bits |= 1u32.checked_shl(bit).unwrap_or(0);
            let call = place.map(|place| Call { place, ty, bit });
            if i < waits
                && let Some(call) = &call
            {
                self.keep_call(call);
            }
            calls.push(call);
        }
        if waits > 0 {
            // From now on they are ended with the others.
            self.scopes.pop();
        }
        self.end_wait(waits > 0, bits);
        if self.is_dead {
            return nothing;
        }
        self.wait(&calls);
        self.fx = self.fx.and(Fx {
            stops: Stops::Any,
            acts: true,
            sees: true,
            changes: true,
            ..Fx::NONE
        });
        let own = |f: &Self, ty| match f.cx.layouts.get(ty).counted {
            true => Own::Given,
            false => Own::Plain,
        };
        if !is_many {
            return match calls.pop().flatten() {
                Some(call) => Val::place(call.place, own(self, call.ty), Fx::NONE),
                None => nothing,
            };
        }
        let name = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let values: Vec<String> = (calls.iter().enumerate())
            .filter_map(|(i, call)| Some(format!("._{i} = {}", call.as_ref()?.place)))
            .collect();
        if values.is_empty() {
            return Val {
                is_place: true,
                ..Val::one(format!("({name}){{0}}"), Fx::NONE)
            };
        }
        let own = own(self, e.ty);
        Val {
            is_place: true,
            ..Val::one(format!("({name}){{{}}}", values.join(", ")), Fx::NONE).owned_by(own)
        }
    }

    /// The number of the next wait.
    fn next_wait(&self) -> usize {
        self.task.as_ref().map_or(0, |t| t.ends.len()) + 1
    }

    fn next_bit(&mut self) -> u32 {
        self.task.as_mut().map_or(0, |t| {
            t.bits += 1;
            t.bits - 1
        })
    }

    /// Writes what stands before the first call of an `await`.
    fn begin_wait(&mut self) {
        let number = self.next_wait();
        let is_inside = self.task.as_ref().is_some_and(|t| t.open > 0);
        let start = if is_inside { "inside" } else { "start" };
        self.line(&format!("mos_wait_{start}(task, {number});"));
        if let Some(task) = &mut self.task {
            task.open += 1;
        }
    }

    /// Writes what stands after the last one. `bits` are those of all of them, which matter when some were put aside.
    fn end_wait(&mut self, had_waits: bool, bits: u32) {
        if had_waits {
            let number = self.next_wait();
            self.line(&format!("mos_wait_rest(task, {number}, {bits:#x});"));
        }
        if let Some(task) = &mut self.task {
            task.open -= 1;
            if task.open == 0 {
                task.bits = 0;
            }
        }
    }

    /// Notes a call that goes on while others are started, so that its result ends with the task.
    fn keep_call(&mut self, call: &Call) {
        let Some(task) = &mut self.task else { return };
        let id = task.calls.len();
        task.calls.push(Call {
            place: call.place.clone(),
            ..*call
        });
        if let Some(scope) = self.scopes.last_mut() {
            scope.ends.push(super::End::Call(id));
        }
    }

    /// Ends the result of a call that was going on, if it is there.
    pub(super) fn drop_call(&mut self, id: usize) {
        let Some(call) = self.task.as_ref().and_then(|t| t.calls.get(id)) else {
            return;
        };
        let (ty, place, bit) = (call.ty, call.place.clone(), call.bit);
        self.drop_result_of(ty, &place, bit);
    }

    fn drop_result_of(&mut self, ty: TyId, place: &str, bit: u32) {
        if let Some(drop) = self.cx.drop(&mut self.needs, ty, place) {
            let end = if bit == 31 { "u" } else { "" };
            let bit = 1u32.checked_shl(bit).unwrap_or(0);
            self.line(&format!("if (task->got & {bit}{end}) {drop};"));
        }
    }

    /// Writes the place where the function stops until everything is there, and what has to end when it never goes on.
    fn wait(&mut self, calls: &[Option<Call>]) {
        self.line("if (task->waiting) return false;");
        self.line("MOS_FALLTHROUGH;");
        self.waits += 1;
        let number = self.note_ends(calls);
        self.indent -= 1;
        self.raw(&format!("case {number}:;"));
        self.indent += 1;
    }

    /// The type of what a task gives.
    fn task_result(&self, ty: TyId) -> TyId {
        match self.cx.program.types.get(self.cx.layouts.base(ty)) {
            Ty::Task(of) => *of,
            _ => ty,
        }
    }

    /// The text that starts a call of an async function and gives its `mos_task *`. `out` is where the result goes.
    pub(crate) fn start_call(&mut self, e: &'p Expr, out: Option<&str>) -> Option<(String, Fx)> {
        match &e.kind {
            ExprKind::Block(stmts, Some(value)) => {
                self.stmts(stmts);
                self.start_call(value, out)
            }
            ExprKind::Call(func, _, args) => self.start_function(*func, args, out, e),
            ExprKind::CallValue(callee, args) => {
                self.value_call(callee, args, Some(out.unwrap_or("NULL")))
            }
            ExprKind::CallService(service, index, args) => {
                self.start_service(*service, *index, args, out, e)
            }
            _ => {
                let val = self.wanted(e, Want::Lent);
                if self.is_dead {
                    return None;
                }
                Some((
                    format!("mos_handle_wait({}, {})", val.text, out.unwrap_or("NULL")),
                    val.fx.and(Fx {
                        acts: true,
                        ..Fx::NONE
                    }),
                ))
            }
        }
    }

    pub(crate) fn start_function(
        &mut self,
        func: FuncId,
        args: &'p [Expr],
        out: Option<&str>,
        e: &'p Expr,
    ) -> Option<(String, Fx)> {
        if args.len() > self.cx.program.funcs[func].params as usize {
            return self.call_of_value(func, args, out);
        }
        match &self.cx.program.funcs[func].body {
            FuncBody::Intrinsic(name) if !crate::services::is_test_service(name.as_str()) => {
                return self.start_intrinsic(name.as_str(), args, out, e);
            }
            FuncBody::Extern(library, index) => {
                return self.start_extern(*library, *index, args, e);
            }
            _ => {}
        }
        let callee = target(self.cx.program, func);
        let params = self.cx.params(callee);
        let wants: Vec<_> = args
            .iter()
            .zip(params)
            .map(|(a, p)| (a, want(*p)))
            .collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return None;
        }
        let fx = self.fx_of(callee);
        let (texts, args_fx) = self.arguments(params, vals, args, fx);
        let mut all = Vec::new();
        if self.cx.has_instance(callee) {
            let host = self.host;
            all.extend(host.instance(self, callee));
        }
        all.extend(texts);
        all.extend(out.map(str::to_owned));
        self.need(Item::Func(callee));
        Some((
            format!("{}({})", self.cx.funcs[callee], all.join(", ")),
            args_fx.and(fx),
        ))
    }

    /// Whether this calls an async function, which starts a task when nobody awaits the call.
    pub(crate) fn starts_task(&self, e: &Expr) -> bool {
        crate::services::is_async_call(self.cx.program, e)
    }

    /// Starts a task whose result nobody wants. False if this does something else.
    pub(crate) fn starts_quietly(&mut self, e: &'p Expr) -> bool {
        let of = match &e.kind {
            ExprKind::Spawn(of) => of,
            _ => e,
        };
        let host = self.host;
        if !self.starts_task(of) || !self.cx.is_unit(self.task_result(of.ty)) {
            return false;
        }
        let Some(owner) = host.task_owner(self, of) else {
            return false;
        };
        self.enter();
        if let Some((call, fx)) = self.start_call(of, None) {
            self.stmt(&format!("mos_task_own({owner}, {call})"), fx);
        }
        self.leave();
        true
    }

    /// `spawn f()`: a task that belongs to the instance.
    pub(crate) fn spawn(&mut self, of: &'p Expr, e: &'p Expr) -> Val {
        let host = self.host;
        let Some(owner) = host.task_owner(self, of) else {
            self.problem(e.span, "`spawn` needs a component that the task belongs to");
            return Val::constant("0", Own::Plain);
        };
        let ty = self.task_result(of.ty);
        let is_unit = self.cx.is_unit(ty);
        let (name, _) = self.temp();
        self.enter();
        if !is_unit {
            let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
            self.declared += 1;
            self.line(&format!("{c_type} {name};"));
        }
        let out = (!is_unit).then(|| format!("&{name}"));
        let Some((call, fx)) = self.start_call(of, out.as_deref()) else {
            self.leave();
            return Val::constant("0", Own::Plain);
        };
        // The arguments are evaluated before the struct for the task is there, so a stop leaves nothing behind.
        let (kind, result) = if is_unit {
            ("NULL".to_owned(), "NULL".to_owned())
        } else {
            (
                format!("&{}", self.cx.kind(&mut self.needs, ty)),
                format!("&{name}"),
            )
        };
        let (task, _) = self.temp();
        self.declared += 1;
        self.stmt(&format!("mos_task *{task} = {call}"), fx);
        self.leave();
        Val::given(
            format!("mos_handle_new({owner}, {task}, {result}, {kind})"),
            Fx::NONE,
        )
    }
}
