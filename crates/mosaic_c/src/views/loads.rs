//! `watch`, `async computed` and the title of a page.

use mosaic_ir::stops::{args_can_stop, before_call, cell_can_stop, value_can_stop};
use mosaic_ir::{CellId, CellKind, CompId, Expr, ExprKind};

use super::Views;
use super::frame::Writer;
use super::inst::{links_of, provides};
use super::plan::{LoadPlan, Provides, Remembered};
use super::site::Site;
use super::text::{Text, not};
use crate::code::args::Want;
use crate::code::function::mentions;
use crate::code::value::Fx;
use crate::items::{Item, Needs, Op};

impl<'c, 'p> Views<'c, 'p> {
    /// Whether working out a value in a component could stop the program, also in a cell that it reads.
    pub(super) fn value_can_stop(&self, comp: CompId, value: &Expr) -> bool {
        let is_safe = |e: &Expr| self.cx.proofs.is_safe(e);
        value_can_stop(self.cx.program, comp, value, &is_safe, &|_| false)
    }

    /// The same for the value of a cell.
    pub(super) fn cell_can_stop(&self, comp: CompId, cell: CellId) -> bool {
        let is_safe = |e: &Expr| self.cx.proofs.is_safe(e);
        cell_can_stop(self.cx.program, comp, cell, &is_safe)
    }
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// Adds a function that `mos_has_value` can call. Its name.
    fn look_up(&mut self, part: &str, mut t: Text<'v, 'c, 'p>) -> String {
        let name = self.named(part);
        t.needs.add(Item::Inst(self.plan.id));
        let mut start = String::new();
        if mentions(&t.out, "self") {
            start = format!("  {0} *self = ({0} *)i;\n", self.plan.name);
        } else if !mentions(&t.out, "i") && !mentions(&t.out, "f") {
            start = "  MOS_UNUSED(i);\n".into();
        }
        if mentions(&t.out, "f") {
            start.push_str("  mos_frame *f = &i->frame;\n");
        }
        // Variables of the program may have this name too.
        if !t.out.contains("*)into = ") {
            start.push_str("  MOS_UNUSED(into);\n");
        }
        let head = format!("static void {name}(mos_inst *i, void *into)");
        self.add(&head, &start, t);
        name
    }

    /// Gives the title that the instance says for its window.
    pub(super) fn title(&mut self) -> Text<'v, 'c, 'p> {
        let (views, plan) = (self.views, self.plan);
        let mut t = Text::new(views);
        let Some(title) = plan.title() else {
            return t;
        };
        if super::plan::waits(views.cx, plan.id, title) {
            t.line("if (!self->has_size) return NULL;");
        }
        t.mark(title.expr.span);
        let value = t.value(&Site::new(views, plan, 0), title, "title");
        t.line(&format!("return {};", value.text));
        t
    }

    /// Starts each `watch` whose value is another one.
    pub(super) fn watch(&mut self) -> Text<'v, 'c, 'p> {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let mut t = Text::new(views);
        if plan.comp.watches.is_empty() {
            return t;
        }
        t.line("bool started = false;");
        let site = Site::new(views, plan, 0);
        for (i, watch) in plan.comp.watches.iter().enumerate() {
            let seen = format!("self->{}", plan.watches[i]);
            let waits = super::plan::waits(cx, plan.id, &watch.value);
            let is_async = cx.program.funcs[watch.func].is_async;
            let deeper = 1 + usize::from(waits);
            let look = views
                .value_can_stop(plan.id, &watch.value.expr)
                .then(|| self.watched(i));
            let body = t.aside(deeper, |t| {
                t.mark(watch.value.expr.span);
                let ty = watch.value.expr.ty;
                let c_type = t.ty(ty);
                let now = "now".to_owned();
                if let Some(look) = &look {
                    t.line(&format!("{c_type}{now};"));
                    t.line(&format!(
                        "if (!mos_has_value(i, {look}, &{now})) mos_put_off(i, {look});"
                    ));
                } else {
                    let value = t.value(&site, &watch.value, "value");
                    t.line(&format!("{c_type}{now} = {};", value.text));
                }
                let same = cx.op(&mut t.needs, Op::Same, ty, &seen, &now);
                let drop = cx.drop(&mut t.needs, ty, &now);
                let changed = t.aside(1, |t| {
                    let set = cx.set(&mut t.needs, ty, &seen, &now);
                    t.line(&format!("{set};"));
                    t.line(&format!("mos_due({});", cx.at(watch.value.expr.span)));
                    if is_async {
                        t.line(&format!("mos_run_stop(&{seen}_run);"));
                        let call = self.start_plain(t, watch.func);
                        t.line(&format!("mos_run_go(&{seen}_run, i, {call}, NULL);"));
                    } else {
                        let call = self.call_with(t, watch.func, &[]);
                        t.line(&format!("{call};"));
                    }
                    t.line("started = true;");
                });
                let start = if look.is_some() { "else if" } else { "if" };
                t.braces(&format!("{start} ({})", not(&same)), &changed);
                if let Some(drop) = drop {
                    t.line(&format!("else {drop};"));
                }
            });
            if waits {
                let body = format!("{0}if (self->has_size) {{\n{body}{0}}}\n", "    ");
                t.line("{");
                t.out.push_str(&body);
                t.line("}");
            } else {
                t.line("{");
                t.out.push_str(&body);
                t.line("}");
            }
        }
        t.line("return started;");
        t
    }

    /// The function that works out what the `watch` at `i` looks at, which could stop the program. Its name.
    fn watched(&mut self, i: usize) -> String {
        let (views, plan) = (self.views, self.plan);
        let watch = &plan.comp.watches[i];
        let mut t = Text::new(views);
        t.mark(watch.value.expr.span);
        let value = t.value(&Site::new(views, plan, 0), &watch.value, "value");
        let c_type = t.ty(value.ty);
        t.line(&format!("{c_type}found = {};", value.text));
        t.line(&format!("if (into) *({c_type}*)into = found;"));
        if let Some(drop) = views.cx.drop(&mut t.needs, value.ty, "found") {
            t.line(&format!("else {drop};"));
        }
        self.look_up(&format!("{}_now", plan.watches[i]), t)
    }

    /// The functions that look whether an `async computed` can start, for what could stop the program before it runs: one for the value of each such
    /// input, and one for everything together.
    fn looks(&mut self, load: &LoadPlan, call: &'p mosaic_ir::Code) {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let site = Site::new(views, plan, 0);
        let inputs = self.inputs_that_stop(load);
        for i in &inputs {
            let mut t = Text::new(views);
            let now = site.read_text(&mut t, load.inputs[*i]);
            t.line(&format!("(void)({now});"));
            self.look_up(&format!("{}_input_{i}", load.name), t);
        }
        let is_safe = |e: &Expr| cx.proofs.is_safe(e);
        let args = args_can_stop(cx.program, plan.id, &call.expr, &load.inputs, &is_safe);
        if inputs.is_empty() && !args {
            return;
        }
        let mut t = Text::new(views);
        for i in inputs {
            let now = site.read_text(&mut t, load.inputs[i]);
            t.line(&format!("(void)({now});"));
        }
        if args {
            t.mark(call.expr.span);
            t.code(&site, call, &mut |f| {
                f.enter();
                let (before, args) = before_call(&call.expr);
                for stmt in before {
                    f.stmts(std::slice::from_ref(stmt));
                }
                for arg in args {
                    // Making a function does nothing yet.
                    if matches!(arg.kind, ExprKind::Closure(..)) {
                        continue;
                    }
                    let val = f.wanted(arg, Want::Lent);
                    f.stmt(&format!("(void)({})", val.text), val.fx);
                }
                f.leave();
            });
        }
        self.look_up(&format!("{}_ready", load.name), t);
    }

    /// Which inputs may have no value, because working them out could stop the program.
    fn inputs_that_stop(&self, load: &LoadPlan) -> Vec<usize> {
        (load.inputs.iter().enumerate())
            .filter(|(_, cell)| self.views.cell_can_stop(self.plan.id, **cell))
            .map(|(i, _)| i)
            .collect()
    }

    /// The call of an async function without parameters or result.
    pub(super) fn start_plain(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        func: mosaic_ir::FuncId,
    ) -> String {
        let call = self.call_with(t, func, &[]);
        (call.strip_prefix("mos_task_own(&self->inst, "))
            .and_then(|rest| rest.strip_suffix(')'))
            .map_or(call.clone(), str::to_owned)
    }

    /// Starts each `async computed` whose inputs differ.
    pub(super) fn fetch(&mut self) -> Text<'v, 'c, 'p> {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let mut t = Text::new(views);
        if plan.loads.is_empty() {
            return t;
        }
        t.line("bool started = false;");
        let site = Site::new(views, plan, 0);
        for load in &plan.loads {
            let span = plan.comp.cells[load.cell].span;
            let cell_field = &plan.cells[load.cell].field;
            let any = self.is_due(&mut t, &site, load);
            let start = self.named(&format!("{}_start", load.name));
            let ready = self.named(&format!("{}_ready", load.name));
            let may_stop = mentions(&self.before, &ready);
            let mut body = t.aside(1 + usize::from(may_stop), |t| {
                t.line(&format!("mos_due_load({});", cx.at(span)));
                t.line(&format!("{start}(self);"));
                t.line("started = true;");
            });
            if may_stop {
                let late = self.named(&format!("{}_late_start", load.name));
                let inner = body;
                body = t.aside(1, |t| {
                    t.line(&format!(
                        "if (!mos_has_value(i, {ready}, NULL)) mos_put_off(i, {late});"
                    ));
                    t.braces("else", &inner);
                });
            }
            if load.only_computes {
                let begins = format!(
                    "if (self->reload_{cell_field} || !mos_may_go_on(&self->{0}_late, &self->inst, &self->{0}_run, {1:?}))",
                    load.name,
                    mosaic_ir::OUTDATED_FOR
                );
                let inner = body;
                body = t.aside(1, |t| t.braces(&begins, &inner));
            }
            let size = if load.waits { "self->has_size && " } else { "" };
            t.braces(
                &if size.is_empty() {
                    format!("if ({any})")
                } else {
                    format!("if ({size}({any}))")
                },
                &body,
            );
            if load.only_computes {
                t.line(&format!("else mos_is_current(&self->{}_late);", load.name));
            }
        }
        t.line("return started;");
        t
    }

    /// Whether an `async computed` has to run again: its inputs aren't what they were, or somebody asks for it.
    fn is_due(&self, t: &mut Text<'v, 'c, 'p>, site: &Site<'v, 'c, 'p>, load: &LoadPlan) -> String {
        let (plan, cx) = (self.plan, self.views.cx);
        let mut tests = vec![format!("self->reload_{}", plan.cells[load.cell].field)];
        if load.waits {
            tests.push(format!("!self->{}_started", load.name));
        }
        for (i, cell) in load.inputs.iter().enumerate() {
            let ty = plan.comp.cells[*cell].ty;
            let now = site.read_text(t, *cell);
            let old = format!("self->{}_for_{i}", load.name);
            let differs = not(&cx.op(&mut t.needs, Op::Unchanged, ty, &old, &now));
            tests.push(if self.views.cell_can_stop(plan.id, *cell) {
                let look = self.named(&format!("{}_input_{i}", load.name));
                let lacks = format!("self->lacks_{}_for_{i}", load.name);
                format!(
                    "(mos_has_value(&self->inst, {look}, NULL) ? {lacks} || {differs} : !{lacks})"
                )
            } else {
                differs
            });
        }
        tests.join(" || ")
    }

    /// For each `async computed` the function that starts it, and the one that takes the result.
    pub(super) fn loads(&mut self) {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        for load in &plan.loads {
            let cell = &plan.comp.cells[load.cell];
            let CellKind::Async { call, fallible, .. } = &cell.kind else {
                continue;
            };
            self.looks(load, call);
            let site = Site::new(views, plan, 0);
            let place = site.place(load.cell);
            let changed = plan.changed(load.cell);
            let result = match cx.program.types.get(cx.layouts.base(call.expr.ty)) {
                mosaic_ir::Ty::Task(of) => *of,
                _ => call.expr.ty,
            };
            // The result has arrived.
            let mut t = Text::new(views);
            let c_type = t.ty(result);
            t.line(&format!(
                "{0} *self = ({0} *)(void *)((char *)run - offsetof({0}, {1}_run));",
                plan.name, load.name
            ));
            let is_unit = cx.is_unit(result);
            t.line(&if is_unit {
                "MOS_UNUSED(result);".to_owned()
            } else {
                format!("{c_type}value = *({c_type}*)result;")
            });
            if load.only_computes {
                t.line(&format!("mos_is_current(&self->{}_late);", load.name));
                let any = self.is_due(&mut t, &site, load);
                t.line(&format!("bool is_outdated = {any};"));
            }
            t.code(&site, call, &mut |f| {
                use crate::code::value::{Own, Val};
                let layouts = &cx.layouts;
                let take = |ty| {
                    let own = if layouts.get(ty).counted {
                        Own::Given
                    } else {
                        Own::Plain
                    };
                    (ty, own)
                };
                let store = |f: &mut crate::code::Fun<'_, 'p>, case: u32, val: Val, ty| {
                    let set = |f: &mut crate::code::Fun<'_, 'p>, val: Val| {
                        let made = f.variant_of(case, vec![val], cell.ty);
                        let set = cx.set(&mut f.needs, cell.ty, &place, &made.text);
                        f.stmt(&set, made.fx);
                    };
                    if !load.only_computes {
                        return set(f, val);
                    }
                    // One that is outdated is still loading, for what its inputs are now.
                    let drop = cx.drop(&mut f.needs, ty, &val.text);
                    let ((), good) = f.inside(|f| {
                        f.enter();
                        set(f, val);
                        f.leave();
                    });
                    f.braces("if (!is_outdated)", &good);
                    if let Some(drop) = drop {
                        f.line(&format!("else {drop};"));
                    }
                };
                let ready = |f: &mut crate::code::Fun<'_, 'p>, text: &str, ty| {
                    let (_, own) = take(ty);
                    if let Some(last) = load.last {
                        let last_ty = plan.comp.cells[last].ty;
                        let copy = cx.copy(&mut f.needs, ty, text);
                        let some = f.some_of(Val::one(copy, Fx::NONE).owned_by(own), ty, last_ty);
                        let set = cx.set(&mut f.needs, last_ty, &site.place(last), &some.text);
                        f.stmt(&set, some.fx);
                    }
                    let is_unit = cx.is_unit(ty);
                    let vals = if is_unit { "0" } else { text };
                    let val = Val {
                        is_place: true,
                        ..Val::one(vals, Fx::NONE).owned_by(own)
                    };
                    store(f, 2, val, ty);
                };
                if !*fallible {
                    ready(f, "value", result);
                    return;
                }
                let mosaic_ir::Ty::Enum(id, _) = *cx.program.types.get(layouts.base(result)) else {
                    return;
                };
                let cases = &cx.program.enums[id].cases;
                let names = crate::types::layout::members(cases.iter().map(|c| c.name.as_str()));
                let ok_ty = cases[0].payload.first().map(|p| p.1);
                let err_ty = cases[1].payload[0].1;
                let ok = layouts.case_name(id, 0).to_owned();
                let ((), good) = f.inside(|f| {
                    f.enter();
                    match ok_ty {
                        Some(ty) => ready(f, &format!("value.as.{}", names[0]), ty),
                        None => ready(f, "0", mosaic_ir::TypeTable::VOID),
                    }
                    f.leave();
                });
                let ((), bad) = f.inside(|f| {
                    f.enter();
                    let (_, own) = take(err_ty);
                    let val = Val {
                        is_place: true,
                        ..Val::one(format!("value.as.{}", names[1]), Fx::NONE).owned_by(own)
                    };
                    store(f, 1, val, err_ty);
                    f.leave();
                });
                f.braces(&format!("if (value.tag == {ok})"), &good);
                f.braces("else", &bad);
            });
            let cells: Vec<_> = [load.cell].into_iter().chain(load.last).collect();
            if let Some(text) = plan.changed_all(&cells) {
                t.line(&format!("{text};"));
            }
            if load.only_computes {
                t.line("if (is_outdated) mos_changed(&self->inst, 0, 0);");
            }
            t.needs.add(Item::Inst(plan.id));
            let told = self.named(&format!("{}_told", load.name));
            self.add(
                &format!("static void {told}(mos_run *run, void *result)"),
                "",
                t,
            );
            // Starting it.
            let mut t = Text::new(views);
            let cell_field = &plan.cells[load.cell].field;
            t.line(&format!("self->reload_{cell_field} = false;"));
            if load.only_computes {
                t.line(&format!("mos_is_current(&self->{}_late);", load.name));
            }
            t.line(&format!("mos_run_stop(&self->{}_run);", load.name));
            let loading = views.loading(&mut t.needs, cell.ty);
            let set = cx.set(&mut t.needs, cell.ty, &place, &loading);
            t.line(&format!("{set};"));
            if load.waits {
                t.line(&format!("self->{}_started = true;", load.name));
            }
            for (i, input) in load.inputs.iter().enumerate() {
                let ty = plan.comp.cells[*input].ty;
                let now = site.read_text(&mut t, *input);
                let copy = cx.copy(&mut t.needs, ty, &now);
                let field = format!("self->{}_for_{i}", load.name);
                let flag = format!("self->has_{}_for_{i}", load.name);
                let set = views.set_new(&mut t.needs, ty, &field, &flag, &copy);
                if views.cell_can_stop(plan.id, *input) {
                    let look = self.named(&format!("{}_input_{i}", load.name));
                    let lacks = format!("self->lacks_{}_for_{i}", load.name);
                    t.line(&format!(
                        "{lacks} = !mos_has_value(&self->inst, {look}, NULL);"
                    ));
                    let set = t.aside(1, |t| t.line(&format!("{set};")));
                    t.braces(&format!("if (!{lacks})"), &set);
                } else {
                    t.line(&format!("{set};"));
                }
            }
            if let Some(text) = &changed {
                t.line(&format!("{text};"));
            }
            let run = format!("&self->{}_run", load.name);
            let (out, given) = if is_unit {
                (None, "NULL")
            } else {
                t.line(&format!("{c_type}result;"));
                (Some("&result"), "&result")
            };
            t.code(&site, call, &mut |f| {
                f.enter();
                if let Some((text, fx)) = f.start_call(&call.expr, out) {
                    f.stmt(&format!("mos_task *call = {text}"), fx);
                    f.stmt(
                        &format!("mos_run_go({run}, &self->inst, call, {given})"),
                        Fx {
                            acts: true,
                            changes: true,
                            ..Fx::NONE
                        },
                    );
                }
                f.leave();
            });
            t.needs.extend(&{
                let mut needs = Needs::default();
                cx.ty(&mut needs, result);
                needs
            });
            let start = self.named(&format!("{}_start", load.name));
            self.function(&format!("void {start}({} *self)", plan.name), t, &[]);
            if mentions(&self.before, &self.named(&format!("{}_ready", load.name))) {
                let mut t = Text::new(views);
                t.line(&format!("mos_due_load({});", cx.at(cell.span)));
                t.line(&format!("{start}(self);"));
                self.look_up(&format!("{}_late_start", load.name), t);
            }
        }
    }

    /// For each context whose value the instance computes when it has to, the function that gives it.
    pub(super) fn given_functions(&mut self) {
        let (views, plan) = (self.views, self.plan);
        let site = Site::new(views, plan, 0);
        let mut all = Vec::new();
        provides(&self.frame().views, &mut |piece| {
            if let Provides::Context(context, code) = piece.what
                && plan.gives.contains_key(&piece.pos)
            {
                all.push((context, code, piece.pos, piece.name.clone()));
            }
        });
        for (context, code, pos, name) in all {
            let mut t = Text::new(views);
            t.need(Item::Context(context));
            let bit = plan.gives.get(&pos).copied().unwrap_or(0);
            let place = format!("self->{name}.value");
            let from = plan.gives_from.get(&pos).cloned().unwrap_or_default();
            let mark = plan.mark_of(Remembered::Given(pos), bit);
            let bit_name = plan.bit_names(bit);
            let clear = match &mark {
                None => format!("f->stale &= ~(uint32_t){bit_name};"),
                Some(mark) => format!("{mark} = false;"),
            };
            let can_stop = views.value_can_stop(plan.id, &code.expr);
            let compute = |t: &mut Text<'v, 'c, 'p>| {
                if !can_stop {
                    t.line(&clear);
                }
                for look in links_of(plan, &from) {
                    t.line(&format!("{look};"));
                }
                let value = t.value(&site, code, "value");
                let value = if can_stop {
                    t.after(value, &clear)
                } else {
                    value
                };
                let flag = format!("self->{name}.has");
                views.store_computed(t, value, &place, &flag, Some(bit), plan);
            };
            let body = if can_stop {
                // Whoever asks before the views are updated gets what was there, if there is nothing new.
                let mut now = Text::new(views);
                now.need(Item::Context(context));
                compute(&mut now);
                let look = self.look_up(&format!("{name}_now"), now);
                t.aside(1, |t| t.line(&format!("mos_has_value(i, {look}, NULL);")))
            } else {
                t.aside(1, compute)
            };
            if mark.is_some() {
                t.line(&super::cells::mark_all("self->inst.frame", &bit_name));
            }
            t.line(&match &mark {
                None => format!("if (f->stale & {bit_name}) {{"),
                Some(mark) => format!("if ({mark}) {{"),
            });
            t.out.push_str(&body);
            t.line("}");
            let ty = code.expr.ty;
            let by_pointer = views.cx.layouts.get(ty).by_pointer();
            t.line(&format!(
                "return {}{place};",
                if by_pointer { "&" } else { "" }
            ));
            let ret = views.cx.param_ty(&mut t.needs, ty);
            let head = format!("static {ret}{}(mos_inst *i)", views.get_context(plan, pos));
            let start = self.start(&mut t, "(void *)i", &[]);
            self.add(&head, &start, t);
        }
    }
}
