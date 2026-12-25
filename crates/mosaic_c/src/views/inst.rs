//! Instances and other frames: their structs, the functions that make them, their cells, and what else the core asks them.

use std::fmt::Write;

use mosaic_ir::{CellId, CellKind, CompId, CompKind};

use super::frame::Writer;
use super::plan::{
    Frame, FrameKind, How, LayerPiece, LinkTo, Piece, Plan, Provides, Source, UsePiece, Yield,
};
use super::site::Site;
use super::text::Text;
use super::{Views, declared, flag_of};
use crate::code::value::Fx;
use crate::file::Pieces;
use crate::items::{Item, Needs, Op};

/// The bit in `dirty` that only says that something has changed which no view looks at.
pub(super) const NOTED: u32 = 1 << 30;

impl<'p> Plan<'p> {
    /// Whether the views, or somebody who follows the instance, have to hear of changes.
    pub fn updates(&self) -> bool {
        !self.dirty.is_empty() || !self.gives.is_empty()
    }

    /// The bits that a source gets in `dirty` when it changes: those of the views, and one for what only `watch` and provided values look at.
    pub fn dirty_of(&self, source: Source) -> u32 {
        let views = self.dirty.get(&source).copied().unwrap_or(0);
        let is_given = self.gives_from.values().any(|from| from.contains(&source));
        views | if is_given { NOTED } else { 0 }
    }

    /// The same for something outside of the instance, which can't tell it in another way.
    fn follow_of(&self, source: Source) -> (u32, u32) {
        let (dirty, stale) = (self.dirty_of(source), self.stales(source));
        if self.comp.implements.is_some() {
            // Functions of a service can depend on it in any way.
            return (self.any(), stale);
        }
        let is_seen = self.seen.contains(&source) || stale != 0;
        (dirty | if is_seen { NOTED } else { 0 }, stale)
    }

    /// The bit of a service that says that anything in it has changed.
    pub fn any(&self) -> u32 {
        let n = self.comp.implements.as_ref().map_or(0, |i| i.cells.len());
        1 << n.min(29)
    }

    /// Whether whoever makes an instance has to say which properties are given.
    pub fn has_given(&self) -> bool {
        self.cells.iter().any(|c| matches!(c.how, How::Given(_)))
    }

    /// The properties for `X_new` in their order: `value` gives those that the use has.
    pub fn arguments<'v, 'c>(
        &self,
        views: &'v Views<'c, 'p>,
        t: &mut Text<'v, 'c, 'p>,
        mut value: impl FnMut(CellId) -> Option<String>,
    ) -> Vec<String> {
        let mut args = Vec::new();
        let mut given = 0;
        for prop in &self.comp.props {
            let ty = self.comp.cells[prop.cell].ty;
            let bit = match self.cells[prop.cell].how {
                How::Given(bit) => bit,
                _ => 0,
            };
            args.push(match value(prop.cell) {
                Some(text) => {
                    given |= bit;
                    text
                }
                None if bit != 0 => views.zero(&mut t.needs, ty),
                None => match (&prop.default, views.plan_of(self.id)) {
                    // It is the same for all, so whoever makes the instance can say it.
                    (Some(code), Some(plan)) => {
                        let site = Site::new(views, plan, 0);
                        t.value(&site, code, "value").text
                    }
                    _ => views.zero(&mut t.needs, ty),
                },
            });
        }
        if self.has_given() {
            args.insert(0, given.to_string());
        }
        args
    }

    /// Where the instance itself is what a position is in, the conditions under which a piece at this position is there.
    fn conditions(&self, pos: u32) -> Vec<String> {
        fn find(views: &[Piece], pos: u32, out: &mut Vec<String>) -> bool {
            views.iter().any(|piece| match piece {
                Piece::Node(node) => find(&node.children, pos, out),
                Piece::Choice(choice) => choice.branches.iter().enumerate().any(|(i, branch)| {
                    let found = find(&branch.views, pos, out);
                    if found {
                        out.push(format!("self->{} == {}", choice.name, i + 1));
                    }
                    found
                }),
                Piece::Provide(provide) => provide.pos == pos || find(&provide.views, pos, out),
                _ => false,
            })
        }
        let mut out = Vec::new();
        find(&self.frames[0].views, pos, &mut out);
        out.reverse();
        out
    }
}

/// Calls `look` with every `provide` in the views of a frame.
fn provides<'a, 'p>(
    views: &'a [Piece<'p>],
    look: &mut dyn FnMut(&'a super::plan::ProvidePiece<'p>),
) {
    super::codes::each_provide(views, look);
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    // Making -------------------------------------------------------------------------------------------------------------

    pub(super) fn new_instance(&mut self, make: Text<'v, 'c, 'p>, has_show: bool) {
        let (views, plan) = (self.views, self.plan);
        let mut t = Text::new(views);
        t.needs.extend(&make.needs);
        let name = &plan.name;
        let kind = &plan.comp.kind;
        let node = if matches!(kind, CompKind::Service) {
            "0"
        } else {
            "parent"
        };
        t.line(&format!(
            "{name} *self = mos_frame_new(&{name}_kind, MOS_FRAME_INST, up, pos, {node});"
        ));
        t.line("mos_frame *f = &self->inst.frame;");
        if let Some(implements) = &plan.comp.implements
            && views.only(implements.service).is_none()
        {
            t.need(Item::Table(plan.id));
            t.line(&format!("self->calls = &{name}_calls;"));
        }
        if !plan.events.is_empty() {
            t.line("self->on = on;");
        }
        if plan.is_dressed {
            t.line("self->dress = dress;");
        }
        if !plan.events.is_empty() || plan.is_dressed {
            t.line("self->cx = cx;");
        }
        if plan.has_given() {
            t.line("self->given = given;");
        }
        let site = Site::new(views, plan, 0);
        for prop in &plan.comp.props {
            let field = crate::names::local(plan.comp.cells[prop.cell].name.as_str());
            let place = site.place(prop.cell);
            t.line(&format!("{place} = {field};"));
            let ty = plan.comp.cells[prop.cell].ty;
            if let How::Given(bit) = plan.cells[prop.cell].how
                && views.needs_flag(ty)
            {
                let flag = flag_of(plan, prop.cell);
                t.line(&format!("self->{flag} = given & {bit};"));
            }
        }
        // What is around it.
        for (to, field) in &plan.links {
            self.link(&mut t, *to, field);
        }
        if plan.uses_size {
            let around = plan.link(LinkTo::Around).unwrap_or("around");
            t.line(&format!("self->size = (mos_size){{self->{around}->now.window_width, self->{around}->now.window_height}};"));
        }
        let stale = plan.all_stale();
        if stale != 0 {
            t.line(&format!("f->stale = {};", plan.bit_names(stale)));
        }
        for (cell, of) in plan.comp.cells.iter_enumerated() {
            if matches!(of.kind, CellKind::LastValue(_)) {
                let none = views.cx.none(of.ty);
                t.line(&format!("{} = {none};", site.place(cell)));
            }
        }
        for (cell, of) in plan.comp.cells.iter_enumerated() {
            if let CellKind::State(code) = &of.kind {
                t.mark(code.expr.span);
                let value = t.value(&site, code, of.name.as_str());
                t.line(&format!("{} = {};", site.place(cell), value.text));
            }
        }
        for load in plan.loads.iter() {
            t.line(&format!(
                "self->{}_run.told = {};",
                load.name,
                self.named(&format!("{}_told", load.name))
            ));
            if !load.waits {
                t.line(&format!(
                    "{}(self);",
                    self.named(&format!("{}_start", load.name))
                ));
            }
        }
        self.fill(&mut t, &make.out, has_show);
        self.behind(&mut t);
        for (i, watch) in plan.comp.watches.iter().enumerate() {
            if watch.value.needs_size {
                continue;
            }
            t.mark(watch.value.expr.span);
            let value = t.value(&site, &watch.value, "seen");
            t.line(&format!("self->{} = {};", plan.watches[i], value.text));
        }
        let gives = plan.gives.values().fold(0, |all, bit| all | bit);
        if gives != 0 {
            t.line(&format!(
                "f->dirty &= ~(uint32_t){};",
                plan.bit_names(gives)
            ));
        }
        t.line("return self;");
        self.problems.extend(make.problems);
        t.needs.extend(&make.needs);
        t.needs.add(Item::Inst(plan.id));
        let mut needs = Needs::default();
        let head = views.new_head(&mut needs, plan);
        t.needs.extend(&needs);
        let unused = self.unused(&t.out, &head);
        self.add(&format!("static {head}"), &unused, t);
    }

    /// Marks parameters that a function doesn't look at.
    fn unused(&self, body: &str, head: &str) -> String {
        let inside = head.split_once('(').map_or("", |(_, rest)| rest);
        let mut text = String::new();
        for param in inside.trim_end_matches(')').split(", ") {
            let name = param.rsplit([' ', '*']).next().unwrap_or("");
            let name = match param.contains("(*") {
                true if param.starts_with("void (*dress)") => "dress",
                true => continue,
                false if param == "mos_node root)" => continue,
                false => name,
            };
            if !name.is_empty() && !crate::code::function::mentions(body, name) {
                _ = writeln!(text, "  MOS_UNUSED({name});");
            }
        }
        text
    }

    /// Follows something around the instance.
    fn link(&mut self, t: &mut Text<'v, 'c, 'p>, to: LinkTo, field: &str) {
        let (views, plan) = (self.views, self.plan);
        let program = views.cx.program;
        let (start, source, map) = match to {
            LinkTo::Around => {
                let mut map: Vec<(u32, u32)> = vec![(0, 0); 6];
                for (cell, of) in plan.cells.iter_enumerated() {
                    if let How::Around(_, n) = of.how {
                        map[n as usize] = plan.follow_of(Source::Cell(cell));
                    }
                }
                let theme = plan.follow_of(Source::Theme);
                let reads_theme = super::codes::uses_of(views.cx, plan.id).theme;
                if reads_theme {
                    map[5] = theme;
                }
                (
                    "mos_around_of(up)".to_owned(),
                    format!("self->{field}->source"),
                    map,
                )
            }
            LinkTo::Context(context) => {
                t.need(Item::Context(context));
                let mut entry = (0, 0);
                for (cell, of) in plan.cells.iter_enumerated() {
                    if of.how == How::Context(context) {
                        let (dirty, stale) = plan.follow_of(Source::Cell(cell));
                        entry = (entry.0 | dirty, entry.1 | stale);
                    }
                }
                let name = &views.context_names[context];
                (
                    format!("{name}_use(up, pos)"),
                    format!("self->{field}->source"),
                    vec![entry],
                )
            }
            LinkTo::Service(service) => {
                t.need(Item::Service(service));
                let cells = program.services[service].cells.len();
                let mut map = vec![(0, 0); cells + 1];
                for (cell, of) in plan.cells.iter_enumerated() {
                    if let How::Service(of, n) = of.how
                        && of == service
                    {
                        let entry = &mut map[n as usize];
                        let (dirty, stale) = plan.follow_of(Source::Cell(cell));
                        *entry = (entry.0 | dirty, entry.1 | stale);
                    }
                }
                map[cells] = plan.follow_of(Source::Service(service));
                (
                    format!("{}(up, pos)", views.use_name(service)),
                    format!("self->{field}->source"),
                    map,
                )
            }
        };
        t.line(&format!("self->{field} = {start};"));
        if map.iter().all(|entry| *entry == (0, 0)) {
            return;
        }
        let table = self.named(&format!("{field}_cells"));
        let entries: Vec<String> = (map.iter())
            .map(|(dirty, stale)| {
                format!("{{{}, {}}}", plan.bit_names(*dirty), plan.bit_names(*stale))
            })
            .collect();
        self.before.push_str(&format!(
            "static const mos_follow {table}[] = {{{}}};\n",
            super::style::wrapped(&entries)
        ));
        t.line(&format!(
            "mos_follow_start(&self->link_{field}, &{source}, &self->inst, {table});"
        ));
    }

    pub(super) fn new_shown(&mut self, make: Text<'v, 'c, 'p>, has_show: bool) {
        let (views, plan) = (self.views, self.plan);
        let frame = self.frame();
        let name = &frame.name;
        let outer = &plan.frames[frame.up];
        let mut t = Text::new(views);
        t.need(Item::Shown(plan.id, self.at as u32));
        let params = views.block_params(plan, frame);
        if params.is_empty() {
            t.line(&format!("{} *{} = of;", outer.name, outer.var()));
        } else {
            t.line(&format!("const {name}_value *v = of;"));
            t.line(&format!("{} *{} = v->self;", outer.name, outer.var()));
        }
        t.line(&format!(
            "{name} *{} = mos_shown_new(&{name}_kind, (mos_view){{&{name}_view, of}}, {}, &{}->shows, up, pos, parent);",
            frame.var(),
            outer.var(),
            outer.var()
        ));
        t.line(&format!("mos_frame *f = {};", frame.as_frame()));
        for cell in &params {
            let ty = plan.comp.cells[*cell].ty;
            let field = &plan.cells[*cell].field;
            let value = views.cx.copy(&mut t.needs, ty, &format!("v->{field}"));
            t.line(&format!("{}->{field} = {value};", frame.var()));
        }
        self.fill(&mut t, &make.out, has_show);
        t.line("return f;");
        t.needs.extend(&make.needs);
        t.needs.add(Item::Inst(plan.id));
        self.problems.extend(make.problems);
        if !params.is_empty() {
            self.value_functions(&params);
        }
        let head = "void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before";
        let unused = self.unused(&t.out, &format!("({head})"));
        self.add(
            &format!("static mos_frame *{name}_make({head})"),
            &unused,
            t,
        );
    }

    // What the core calls ------------------------------------------------------------------------------------------------

    /// The functions that only instances have, with their names in the kind.
    pub(super) fn instance_functions(&mut self) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        let (views, plan) = (self.views, self.plan);
        self.loads();
        let mut add = |this: &mut Self, part: &str, ret: &str, t: Text<'v, 'c, 'p>| {
            if t.out.is_empty() {
                return;
            }
            let name = this.named(part);
            let mut t = t;
            t.needs.add(Item::Inst(plan.id));
            let mut start = String::new();
            if crate::code::function::mentions(&t.out, "self") {
                start = format!("  {} *self = ({} *)i;\n", plan.name, plan.name);
            }
            if crate::code::function::mentions(&t.out, "f") {
                start.push_str("  mos_frame *f = &i->frame;\n");
            }
            let (params, others): (&str, &[&str]) = match part {
                "tell" => (", uint32_t cells", &["cells"]),
                "resized" => (", mos_size size", &["size"]),
                _ => ("", &[]),
            };
            for name in others {
                if !crate::code::function::mentions(&t.out, name) {
                    _ = writeln!(start, "  MOS_UNUSED({name});");
                }
            }
            if start.is_empty() {
                start = "  MOS_UNUSED(i);\n".into();
            }
            this.add(
                &format!("static {ret} {name}(mos_inst *i{params})"),
                &start,
                t,
            );
            entries.push((part.to_owned(), name));
        };
        let t = self.watch();
        add(self, "watch", "bool", t);
        let t = self.fetch();
        add(self, "fetch", "bool", t);
        let t = self.spread();
        add(self, "spread", "bool", t);
        let t = self.tell();
        add(self, "tell", "void", t);
        let t = self.resized();
        add(self, "resized", "void", t);
        if !plan.comp.mounts.is_empty() {
            let mut t = Text::new(views);
            for mount in &plan.comp.mounts {
                let text = t.aside(0, |t| {
                    let call = self.call_with(t, *mount, &[]);
                    t.line(&format!("{call};"));
                });
                self.scoped(&mut t, &text);
            }
            if let Some(entry) = self.of_kind("mounted", "", &[], t) {
                entries.push(entry);
            }
        }
        entries
    }

    /// Puts braces around statements that have variables of their own.
    fn scoped(&self, t: &mut Text<'v, 'c, 'p>, text: &str) {
        if text.trim_end().contains('\n') {
            t.line("{");
            text.split_inclusive('\n').for_each(|line| {
                t.out.push_str("  ");
                t.out.push_str(line);
            });
            t.line("}");
        } else {
            t.out.push_str(text);
        }
    }

    /// Starts each `watch` whose value is another one.
    fn watch(&mut self) -> Text<'v, 'c, 'p> {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let mut t = Text::new(views);
        if plan.comp.watches.is_empty() {
            return t;
        }
        t.line("bool started = false;");
        let site = Site::new(views, plan, 0);
        for (i, watch) in plan.comp.watches.iter().enumerate() {
            let seen = format!("self->{}", plan.watches[i]);
            let waits = watch.value.needs_size;
            let is_async = cx.program.funcs[watch.func].is_async;
            let deeper = 1 + usize::from(waits);
            let body = t.aside(deeper, |t| {
                t.mark(watch.value.expr.span);
                let value = t.value(&site, &watch.value, "now");
                let ty = value.ty;
                let now = if value.text.ends_with("now_") || value.text.starts_with("now_") {
                    value.text
                } else {
                    let c_type = t.ty(ty);
                    t.line(&format!("{c_type}now = {};", value.text));
                    "now".to_owned()
                };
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
                t.braces(&format!("if (!{same})"), &changed);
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

    /// The call of an async function without parameters or result.
    fn start_plain(&mut self, t: &mut Text<'v, 'c, 'p>, func: mosaic_ir::FuncId) -> String {
        let call = self.call_with(t, func, &[]);
        (call.strip_prefix("mos_task_own(&self->inst, "))
            .and_then(|rest| rest.strip_suffix(')'))
            .map_or(call.clone(), str::to_owned)
    }

    /// Starts each `async computed` whose inputs differ.
    fn fetch(&mut self) -> Text<'v, 'c, 'p> {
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
            let mut tests = vec![format!("self->reload_{cell_field}")];
            if load.waits {
                tests.push(format!("!self->{}_started", load.name));
            }
            for (i, cell) in load.inputs.iter().enumerate() {
                let ty = plan.comp.cells[*cell].ty;
                let now = site.read_text(&mut t, *cell);
                let old = format!("self->{}_for_{i}", load.name);
                let same = cx.op(&mut t.needs, Op::Same, ty, &old, &now);
                tests.push(format!("!{same}"));
            }
            let start = self.named(&format!("{}_start", load.name));
            let body = t.aside(1, |t| {
                t.line(&format!("mos_due({});", cx.at(span)));
                t.line(&format!("{start}(self);"));
                t.line("started = true;");
            });
            let size = if load.waits { "self->has_size && " } else { "" };
            let any = tests.join(" || ");
            t.braces(
                &if size.is_empty() {
                    format!("if ({any})")
                } else {
                    format!("if ({size}({any}))")
                },
                &body,
            );
        }
        t.line("return started;");
        t
    }

    /// For each `async computed` the function that starts it, and the one that takes the result.
    fn loads(&mut self) {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        for load in &plan.loads {
            let cell = &plan.comp.cells[load.cell];
            let CellKind::Async { call, fallible, .. } = &cell.kind else {
                continue;
            };
            let site = Site::new(views, plan, 0);
            let place = site.place(load.cell);
            let changed = plan.changed(load.cell);
            let result = call.expr.ty;
            // The result has arrived.
            let mut t = Text::new(views);
            let c_type = t.ty(result);
            t.line(&format!(
                "{0} *self = ({0} *)(void *)((char *)run - offsetof({0}, {1}_run));",
                plan.name, load.name
            ));
            t.line(&format!("{c_type}value = *({c_type}*)result;"));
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
                let store = |f: &mut crate::code::Fun<'_, 'p>, case: u32, val: Val| {
                    let made = f.variant_of(case, vec![val], cell.ty);
                    let set = cx.set(&mut f.needs, cell.ty, &place, &made.text);
                    f.stmt(&set, made.fx);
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
                    store(f, 2, val);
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
                    store(f, 1, val);
                    f.leave();
                });
                f.braces(&format!("if (value.tag == {ok})"), &good);
                f.braces("else", &bad);
            });
            if let Some(text) = &changed {
                t.line(&format!("{text};"));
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
                t.line(&format!("{set};"));
            }
            if let Some(text) = &changed {
                t.line(&format!("{text};"));
            }
            let run = format!("&self->{}_run", load.name);
            t.line(&format!("{c_type}result;"));
            t.code(&site, call, &mut |f| {
                f.enter();
                if let Some((text, fx)) = f.start_call(&call.expr, Some("&result")) {
                    f.stmt(&format!("mos_task *call = {text}"), fx);
                    f.stmt(
                        &format!("mos_run_go({run}, &self->inst, call, &result)"),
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
        }
    }

    /// For each context that the instance provides, the function that gives its value, which it computes when it has to.
    pub(super) fn given_functions(&mut self) {
        let (views, plan) = (self.views, self.plan);
        let site = Site::new(views, plan, 0);
        let mut all = Vec::new();
        provides(&self.frame().views, &mut |piece| {
            if let Provides::Context(context, code) = piece.what {
                all.push((context, code, piece.pos, piece.name.clone()));
            }
        });
        for (context, code, pos, name) in all {
            let mut t = Text::new(views);
            t.need(Item::Context(context));
            let bit = plan.gives.get(&pos).copied().unwrap_or(0);
            let place = format!("self->{name}.value");
            let from = plan.gives_from.get(&pos).cloned().unwrap_or_default();
            let body = t.aside(1, |t| {
                t.line(&format!("f->stale &= ~(uint32_t){};", plan.bit_names(bit)));
                for look in links_of(plan, &from) {
                    t.line(&format!("{look};"));
                }
                let value = t.value(&site, code, "value");
                let flag = format!("self->{name}.has");
                views.store_computed(t, value, &place, &flag, Some(bit), plan);
            });
            t.line(&format!("if (f->stale & {}) {{", plan.bit_names(bit)));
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

    /// Tells the followers of a service, or of contexts, which cells have changed.
    fn spread(&mut self) -> Text<'v, 'c, 'p> {
        let plan = self.plan;
        let mut t = Text::new(self.views);
        if plan.comp.implements.is_some() {
            let body = t.aside(1, |t| {
                for (cell, bit) in &plan.stale {
                    if !plan.tells.contains_key(cell) {
                        continue;
                    }
                    t.need(Item::Computed(plan.id, *cell));
                    let get = &plan.cells[*cell].get;
                    t.line(&format!(
                        "if (f->stale & {}) {get}(self);",
                        plan.bit_names(*bit)
                    ));
                }
            });
            t.braces("if (self->source.links)", &body);
            let mask = plan.any() | (plan.any() - 1);
            t.line(&format!(
                "return mos_source_changed(&self->source, f->dirty & {});",
                plan.bit_names(mask)
            ));
            return t;
        }
        if plan.gives.is_empty() {
            return t;
        }
        t.line("bool news = false;");
        provides(&plan.frames[0].views, &mut |piece| {
            let Some(bit) = plan.gives.get(&piece.pos) else {
                return;
            };
            let bit = plan.bit_names(*bit);
            let get = self.views.get_context(plan, piece.pos);
            let mut test = plan.conditions(piece.pos);
            test.push(format!("f->stale & {bit}"));
            t.line(&format!("if ({}) {get}(i);", test.join(" && ")));
            t.line(&format!(
                "if (f->dirty & {bit}) news |= mos_source_changed(&self->{}.source, 1);",
                piece.name
            ));
        });
        t.line("return news;");
        t
    }

    /// Tells them that cells may have changed.
    fn tell(&mut self) -> Text<'v, 'c, 'p> {
        let plan = self.plan;
        let mut t = Text::new(self.views);
        if plan.comp.implements.is_some() {
            let any = plan.any();
            let computed = plan.tells.values().fold(0, |all, bit| all | bit) & !any;
            if computed != 0 {
                t.line(&format!(
                    "if (cells & {}) cells |= {};",
                    plan.bit_names(computed),
                    plan.bit_names(any)
                ));
            }
            t.line(&format!(
                "mos_source_stale(&self->source, cells & {});",
                plan.bit_names(any | (any - 1))
            ));
            return t;
        }
        provides(&plan.frames[0].views, &mut |piece| {
            if let Some(bit) = plan.gives.get(&piece.pos) {
                t.line(&format!(
                    "if (cells & {}) mos_source_stale(&self->{}.source, 1);",
                    plan.bit_names(*bit),
                    piece.name
                ));
            }
        });
        t
    }

    /// The size of the root view is known, or another one.
    fn resized(&mut self) -> Text<'v, 'c, 'p> {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let mut t = Text::new(views);
        if !plan.uses_size {
            return t;
        }
        t.line("if (self->has_size && size.width == self->size.width && size.height == self->size.height) return;");
        t.line("self->size = size;");
        let site = Site::new(views, plan, 0);
        let body = t.aside(1, |t| {
            for (i, watch) in plan.comp.watches.iter().enumerate() {
                if !watch.value.needs_size {
                    continue;
                }
                // There was nothing to compare with.
                let stale = plan.all_stale();
                if stale != 0 {
                    t.line(&format!("f->stale |= {};", plan.bit_names(stale)));
                }
                let value = t.value(&site, &watch.value, "seen");
                let seen = &plan.watches[i];
                let place = format!("self->{seen}");
                let flag = format!("self->has_{seen}");
                let set = views.set_new(&mut t.needs, value.ty, &place, &flag, &value.text);
                t.line(&format!("{set};"));
            }
            t.line("self->has_size = true;");
        });
        t.braces("if (!self->has_size)", &body);
        let mut stale = plan.stales(Source::Width);
        for (cell, of) in plan.comp.cells.iter_enumerated() {
            if matches!(of.kind, CellKind::SelfHeight) {
                stale |= plan.stales(Source::Cell(cell));
            }
        }
        let mut dirty = self.size_bits();
        if plan.gives.values().any(|bit| stale & bit != 0) {
            dirty |= NOTED;
        }
        t.line(&format!(
            "mos_changed(i, {}, {});",
            plan.bit_names(dirty),
            plan.bit_names(stale)
        ));
        t
    }

    /// What views in this frame get for contexts and services that it provides.
    pub(super) fn provided(&mut self) -> Vec<(String, String)> {
        let (views, plan) = (self.views, self.plan);
        let mut t = Text::new(views);
        let var = self.frame().var();
        let mut found = Vec::new();
        provides(&self.frame().views, &mut |piece| found.push(piece));
        if found.is_empty() {
            return Vec::new();
        }
        // The innermost one comes last.
        for piece in found.into_iter().rev() {
            let (to, is_service) = match piece.what {
                Provides::Context(id, _) => (LinkTo::Context(id), false),
                Provides::Service(id, _) => (LinkTo::Service(id), true),
            };
            let Some(number) = views.number(to) else {
                continue;
            };
            let test = format!(
                "if (id == {number} && pos > {} && pos < {})",
                piece.pos, piece.end
            );
            let field = format!("{var}->{}", piece.name);
            if !is_service {
                t.line(&format!("{test} return &{field};"));
                continue;
            }
            let Provides::Service(_, provided) = piece.what else {
                continue;
            };
            let Some(child) = views.plan_of(provided.comp) else {
                continue;
            };
            let body = t.aside(1, |t| {
                let make = t.aside(1, |t| {
                    t.need(Item::Frame(provided.comp, 0));
                    let site = Site::new(views, plan, self.at);
                    let mut args = vec!["f".to_owned(), piece.pos.to_string()];
                    args.extend(self.props(t, child, &provided.props, &site));
                    t.line(&format!("{field} = {}({});", child.new, args.join(", ")));
                });
                t.braces(&format!("if (!{field})"), &make);
                t.line(&format!("return {field};"));
            });
            t.braces(&test, &body);
        }
        t.line("return NULL;");
        let start = self.start(&mut t, "f", &["pos", "id"]);
        let name = self.named("provided");
        self.add(
            &format!("static const void *{name}(mos_frame *f, uint32_t pos, uint32_t id)"),
            &start,
            t,
        );
        vec![("provided".into(), name)]
    }

    /// Ends everything that the frame has.
    pub(super) fn drop_cells(&mut self) -> Text<'v, 'c, 'p> {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let mut t = Text::new(views);
        let frame = self.frame();
        let var = frame.var();
        if self.is_instance() {
            for load in &plan.loads {
                for (i, input) in load.inputs.iter().enumerate() {
                    let ty = plan.comp.cells[*input].ty;
                    let field = format!("self->{}_for_{i}", load.name);
                    let flag = format!("self->has_{}_for_{i}", load.name);
                    if let Some(drop) = views.drop_new(&mut t.needs, ty, &field, &flag) {
                        t.line(&format!("{drop};"));
                    }
                }
            }
            for (i, watch) in plan.comp.watches.iter().enumerate() {
                let ty = watch.value.expr.ty;
                let field = format!("self->{}", plan.watches[i]);
                let drop = if watch.value.needs_size {
                    let flag = format!("self->has_{}", plan.watches[i]);
                    views.drop_new(&mut t.needs, ty, &field, &flag)
                } else {
                    cx.drop(&mut t.needs, ty, &field)
                };
                if let Some(drop) = drop {
                    t.line(&format!("{drop};"));
                }
            }
        }
        provides(&frame.views, &mut |piece| {
            if let Provides::Context(context, _) = piece.what {
                let ty = cx.program.contexts[context].ty;
                let place = format!("{var}->{}", piece.name);
                let drop = views.drop_new(
                    &mut t.needs,
                    ty,
                    &format!("{place}.value"),
                    &format!("{place}.has"),
                );
                if let Some(drop) = drop {
                    t.line(&format!("{drop};"));
                }
            }
        });
        let cells: Vec<CellId> = self.own_cells().collect();
        for cell in cells.into_iter().rev() {
            let of = &plan.comp.cells[cell];
            let place = format!("{var}->{}", plan.cells[cell].field);
            if matches!(of.kind, CellKind::SelfWidth | CellKind::SelfHeight)
                || plan.cells[cell].how == How::Fresh
            {
                continue;
            }
            let drop = if views.can_be_missing(plan, cell) {
                let flag = format!("{var}->{}", flag_of(plan, cell));
                views.drop_new(&mut t.needs, of.ty, &place, &flag)
            } else {
                cx.drop(&mut t.needs, of.ty, &place)
            };
            if let Some(drop) = drop {
                t.line(&format!("{drop};"));
            }
        }
        if self.is_instance() {
            for (to, field) in plan.links.iter().rev() {
                t.line(&format!(
                    "if (self->link_{field}.to) mos_follow_end(&self->link_{field});"
                ));
                t.line(&match to {
                    LinkTo::Around => format!("mos_around_drop(self->{field});"),
                    LinkTo::Context(context) => {
                        format!("{}_leave(self->{field});", views.context_names[*context])
                    }
                    LinkTo::Service(_) => format!("mos_frame_drop(&self->{field}->inst.frame);"),
                });
            }
        }
        if frame.kind == FrameKind::Shown {
            t.line(&format!("mos_shown_drop(&{var}->shown);"));
        }
        t
    }
}

/// The links that some sources come through, as far as they are followed.
fn links_of(plan: &Plan, sources: &std::collections::BTreeSet<Source>) -> Vec<String> {
    let mut found = Vec::new();
    for source in sources {
        let to = match source {
            Source::Service(service) => LinkTo::Service(*service),
            Source::Theme => LinkTo::Around,
            Source::Width => continue,
            Source::Cell(cell) => match plan.cells[*cell].how {
                How::Around(..) => LinkTo::Around,
                How::Context(context) => LinkTo::Context(context),
                How::Service(service, _) => LinkTo::Service(service),
                _ => continue,
            },
        };
        let Some(link) = plan.link(to) else { continue };
        let line = format!("mos_look(&self->link_{link})");
        if !found.contains(&line) {
            found.push(line);
        }
    }
    found
}

impl<'c, 'p> Views<'c, 'p> {
    /// The empty `Load`.
    fn loading(&self, needs: &mut Needs, ty: mosaic_ir::TyId) -> String {
        let cx = self.cx;
        let layout = cx.layouts.get(ty);
        let mosaic_ir::Ty::Enum(id, _) = *cx.program.types.get(cx.layouts.base(ty)) else {
            return "0".into();
        };
        let tag = cx.layouts.case_name(id, 0);
        if layout.is_aggregate() {
            format!("({}){{.tag = {tag}}}", cx.ty(needs, ty))
        } else {
            needs.add(Item::Cases(id));
            tag.to_owned()
        }
    }

    /// Whether the field of a cell can be there without a value.
    fn can_be_missing(&self, plan: &Plan<'p>, cell: CellId) -> bool {
        matches!(
            plan.cells[cell].how,
            How::Computed | How::Given(_) | How::Let
        ) || matches!(plan.comp.cells[cell].kind, CellKind::Bound)
    }

    /// `App *App_new(mos_frame *up, uint32_t pos, …)`
    pub(super) fn new_head(&self, needs: &mut Needs, plan: &Plan<'p>) -> String {
        needs.add(Item::InstName(plan.id));
        let mut params = vec!["mos_frame *up".to_owned(), "uint32_t pos".to_owned()];
        match plan.comp.kind {
            CompKind::Service => {}
            CompKind::View => {
                params.push("mos_node parent".into());
                params.push("mos_node before".into());
            }
            _ => params.push("mos_node parent".into()),
        }
        if !plan.events.is_empty() {
            params.push(format!("const {}_events *on", plan.name));
        }
        if plan.is_dressed {
            params.push(DRESS.into());
        }
        if !plan.events.is_empty() || plan.is_dressed {
            params.push("void *cx".into());
        }
        if plan.has_given() {
            params.push("uint32_t given".into());
        }
        for prop in &plan.comp.props {
            let of = &plan.comp.cells[prop.cell];
            let c_type = self.cx.ty(needs, of.ty).to_owned();
            params.push(declared(&c_type, &crate::names::local(of.name.as_str())));
        }
        format!("{} *{}({})", plan.name, plan.new, params.join(", "))
    }

    /// `void Row_set_name(Row *self, mos_str given)`
    pub(super) fn setter_head(&self, needs: &mut Needs, plan: &Plan<'p>, cell: CellId) -> String {
        needs.add(Item::InstName(plan.id));
        let c_type = self.cx.ty(needs, plan.comp.cells[cell].ty).to_owned();
        format!(
            "void {}({} *self, {})",
            plan.cells[cell].set,
            plan.name,
            declared(&c_type, "given")
        )
    }

    pub(super) fn define_setter(&self, out: &mut Pieces, comp: CompId, cell: CellId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let cx = self.cx;
        let mut needs = Needs::default();
        let head = self.setter_head(&mut needs, plan, cell);
        needs.add(Item::Inst(comp));
        let ty = plan.comp.cells[cell].ty;
        let place = format!("self->{}", plan.cells[cell].field);
        let source = Source::Cell(cell);
        let (dirty, stale) = (plan.dirty_of(source), plan.stales(source));
        let same = cx.op(&mut needs, Op::Same, ty, &place, "given");
        let mut text = String::new();
        match cx.drop(&mut needs, ty, "given") {
            Some(drop) => _ = writeln!(text, "  if ({same}) {{\n    {drop};\n    return;\n  }}"),
            None => _ = writeln!(text, "  if ({same}) return;"),
        }
        _ = writeln!(text, "  {};", cx.set(&mut needs, ty, &place, "given"));
        if dirty != 0 || stale != 0 || plan.seen.contains(&source) {
            _ = writeln!(
                text,
                "  mos_props_changed(&self->inst, {}, {});",
                plan.bit_names(dirty),
                plan.bit_names(stale)
            );
        }
        out.need_all(cx, &needs);
        out.push_function(&format!("static {head} {{\n{text}}}\n"));
    }

    /// `int32_t App_total(App *self)`
    pub(super) fn computed_head(&self, needs: &mut Needs, plan: &Plan<'p>, cell: CellId) -> String {
        needs.add(Item::InstName(plan.id));
        let of = &plan.cells[cell];
        let ty = plan.comp.cells[cell].ty;
        let frame = &plan.frames[of.frame];
        let ret = if matches!(of.how, How::Computed | How::Given(_)) {
            self.cx.param_ty(needs, ty)
        } else {
            self.cx.result_ty(needs, ty)
        };
        format!("{ret}{}({} *{})", of.get, frame.name, frame.var())
    }

    /// The function that gives a cell which is computed from others.
    pub(super) fn define_computed(&self, out: &mut Pieces, comp: CompId, cell: CellId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let cx = self.cx;
        let of = &plan.cells[cell];
        let code = match &plan.comp.cells[cell].kind {
            CellKind::Computed(code) | CellKind::Let(code) => Some(code),
            _ => (plan.comp.props.iter())
                .find(|p| p.cell == cell)
                .and_then(|p| p.default.as_ref()),
        };
        let Some(code) = code else { return };
        let mut t = Text::new(self);
        t.need(Item::Inst(comp));
        let head = self.computed_head(&mut t.needs, plan, cell);
        let site = Site::new(self, plan, of.frame);
        t.mark(code.expr.span);
        if !matches!(of.how, How::Computed | How::Given(_)) {
            let value = t.value(&site, code, "value");
            t.line(&format!("return {};", value.text));
        } else {
            let bit = plan.stale.get(&cell).copied().unwrap_or(0);
            let bit_name = plan.bit_names(bit);
            let place = site.place(cell);
            let flag = format!("self->{}", flag_of(plan, cell));
            let given = match of.how {
                How::Given(given) => format!(" && !(self->given & {given})"),
                _ => String::new(),
            };
            let from = plan.from.get(&cell).cloned().unwrap_or_default();
            let tells = plan.tells.get(&cell).map(|bit| bit | plan.any());
            let body = t.aside(1, |t| {
                t.line(&format!("self->inst.frame.stale &= ~(uint32_t){bit_name};"));
                for look in links_of(plan, &from) {
                    t.line(&format!("{look};"));
                }
                let value = t.value(&site, code, "value");
                self.store_computed(t, value, &place, &flag, tells, plan);
            });
            t.line(&format!(
                "if (self->inst.frame.stale & {bit_name}{given}) {{"
            ));
            t.out.push_str(&body);
            t.line("}");
            let by_pointer = cx.layouts.get(plan.comp.cells[cell].ty).by_pointer();
            t.line(&format!(
                "return {}{place};",
                if by_pointer { "&" } else { "" }
            ));
        }
        let start = plan.frames_around(&mut t.needs, of.frame, &t.out);
        let var = plan.frames[of.frame].var();
        let unused = if crate::code::function::mentions(&t.out, var)
            || crate::code::function::mentions(&start, var)
        {
            String::new()
        } else {
            format!("  MOS_UNUSED({var});\n")
        };
        out.problems.append(&mut t.problems);
        out.need_all(cx, &t.needs);
        out.push_function(&format!("static {head} {{\n{unused}{start}{}}}\n", t.out));
    }

    /// Stores a value that was computed. When `tells` has bits, others hear of it if it is another one.
    pub(super) fn store_computed<'v>(
        &'v self,
        t: &mut Text<'v, 'c, 'p>,
        value: super::text::Value,
        place: &str,
        flag: &str,
        tells: Option<u32>,
        plan: &Plan<'p>,
    ) {
        let cx = self.cx;
        let Some(bits) = tells else {
            let set = self.set_new(&mut t.needs, value.ty, place, flag, &value.text);
            t.line(&format!("{set};"));
            return;
        };
        let layout = cx.layouts.get(value.ty);
        let c_type = t.ty(value.ty);
        t.line(&format!("{c_type}now = {};", value.text));
        let same = cx.op(&mut t.needs, Op::Same, value.ty, place, "now");
        let is_there = if self.needs_flag(value.ty) {
            format!("{flag} && ")
        } else if layout.counted && layout.is_pointer() {
            format!("{place} && ")
        } else if layout.counted {
            format!("{place}.kind && ")
        } else {
            String::new()
        };
        let set = self.set_new(&mut t.needs, value.ty, place, flag, "now");
        let drop = cx.drop(&mut t.needs, value.ty, "now");
        let body = t.aside(1, |t| {
            t.line(&format!("{set};"));
            t.line(&format!(
                "self->inst.frame.dirty |= {};",
                plan.bit_names(bits)
            ));
        });
        let is_opt = matches!(layout.repr, crate::types::layout::Repr::Opt(_));
        let is_there = if is_opt { String::new() } else { is_there };
        t.braces(&format!("if (!({is_there}{same}))"), &body);
        if let Some(drop) = drop {
            t.line(&format!("else {drop};"));
        }
    }

    // Structs ------------------------------------------------------------------------------------------------------------

    pub(super) fn define_names(&self, out: &mut Pieces, comp: CompId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let mut text = String::new();
        for frame in &plan.frames {
            let name = &frame.name;
            _ = writeln!(text, "typedef struct {name} {name};");
            if frame.kind == FrameKind::Shown && !self.block_params(plan, frame).is_empty() {
                _ = writeln!(text, "typedef struct {name}_value {name}_value;");
            }
        }
        if !plan.events.is_empty() {
            let name = &plan.name;
            _ = writeln!(text, "typedef struct {name}_events {name}_events;");
        }
        out.push(&text);
    }

    pub(super) fn define_structs(&self, out: &mut Pieces, comp: CompId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let cx = self.cx;
        let mut needs = Needs::default();
        needs.add(Item::InstName(comp));
        let written = self.written(plan);
        let mut text = String::new();
        if !plan.events.is_empty() {
            let mut lines = String::new();
            for (event, name) in plan.comp.events.iter().zip(&plan.events) {
                let mut params = String::from("void *cx");
                for (_, ty) in &event.params {
                    let c_type = cx.param_ty(&mut needs, *ty);
                    _ = write!(params, ", {}", c_type.trim_end());
                }
                _ = writeln!(lines, "  void (*{name})({params});");
            }
            _ = writeln!(text, "struct {}_events {{\n{lines}}};", plan.name);
        }
        for (at, frame) in plan.frames.iter().enumerate().rev() {
            if frame.kind == FrameKind::Item {
                text.push_str(&self.list_struct(&mut needs, plan, at));
            }
            if frame.kind == FrameKind::Shown {
                let params = self.block_params(plan, frame);
                if !params.is_empty() {
                    let outer = &plan.frames[frame.up];
                    let mut lines = format!("  uint32_t owners;\n  {} *self;\n", outer.name);
                    for cell in &params {
                        let c_type = cx.ty(&mut needs, plan.comp.cells[*cell].ty).to_owned();
                        let field = &plan.cells[*cell].field;
                        _ = writeln!(lines, "  {};", declared(&c_type, field));
                    }
                    _ = writeln!(text, "struct {}_value {{\n{lines}}};", frame.name);
                }
            }
            let mut lines = Vec::new();
            match frame.kind {
                FrameKind::Inst => self.instance_fields(&mut needs, plan, &mut lines),
                FrameKind::Item => lines.push("mos_block block".to_owned()),
                FrameKind::Shown => lines.push("mos_shown shown".to_owned()),
            }
            self.cell_fields(&mut needs, plan, at, &mut lines);
            if at == 0 {
                self.other_fields(&mut needs, plan, &mut lines);
            }
            if (plan.frames.iter()).any(|f| f.kind == FrameKind::Shown && f.up == at) {
                lines.push("mos_shows shows".into());
            }
            let nodes: Vec<&str> = (written.get(at).iter())
                .flat_map(|w| w.nodes.iter().map(String::as_str))
                .collect();
            if !nodes.is_empty() {
                lines.push(format!("mos_node {}", nodes.join(", ")));
            }
            self.piece_fields(&mut needs, plan, frame, &frame.views, &mut lines);
            let body: String = lines.iter().map(|l| format!("  {l};\n")).collect();
            _ = writeln!(text, "struct {} {{\n{body}}};", frame.name);
        }
        out.need_all(cx, &needs);
        out.push(&text);
    }

    /// The first fields of an instance.
    fn instance_fields(&self, needs: &mut Needs, plan: &Plan<'p>, lines: &mut Vec<String>) {
        lines.push("mos_inst inst".into());
        if let Some(implements) = &plan.comp.implements {
            if self.only(implements.service).is_none() {
                let name = &self.service_names[implements.service];
                needs.add(Item::Calls(implements.service));
                lines.push(format!("const {name}_calls *calls"));
            }
            lines.push("mos_source source".into());
        }
        if !plan.events.is_empty() {
            lines.push(format!("const {}_events *on", plan.name));
        }
        if plan.is_dressed {
            lines.push(DRESS.into());
        }
        if !plan.events.is_empty() || plan.is_dressed {
            lines.push("void *cx".into());
        }
        if plan.has_given() {
            lines.push("uint32_t given".into());
        }
        if plan.uses_size {
            lines.push("mos_size size".into());
            lines.push("bool has_size".into());
        }
        for (to, field) in &plan.links {
            lines.push(match to {
                LinkTo::Around => format!("mos_around *{field}"),
                LinkTo::Context(context) => {
                    needs.add(Item::Context(*context));
                    format!("{} *{field}", self.context_names[*context])
                }
                LinkTo::Service(service) => {
                    format!("{} *{field}", self.service_ty(needs, *service))
                }
            });
            lines.push(format!("mos_link link_{field}"));
        }
    }

    fn cell_fields(&self, needs: &mut Needs, plan: &Plan<'p>, at: usize, lines: &mut Vec<String>) {
        for (cell, of) in plan.comp.cells.iter_enumerated() {
            let how = &plan.cells[cell];
            if how.frame != at
                || how.field.is_empty()
                || how.how == How::Fresh
                || matches!(of.kind, CellKind::SelfWidth | CellKind::SelfHeight)
            {
                continue;
            }
            let c_type = self.cx.ty(needs, of.ty).to_owned();
            lines.push(declared(&c_type, &how.field));
            if self.can_be_missing(plan, cell) && self.needs_flag(of.ty) {
                lines.push(format!("bool {}", flag_of(plan, cell)));
            }
        }
    }

    /// What `watch` and `async computed` need.
    fn other_fields(&self, needs: &mut Needs, plan: &Plan<'p>, lines: &mut Vec<String>) {
        let cx = self.cx;
        for (watch, name) in plan.comp.watches.iter().zip(&plan.watches) {
            let ty = watch.value.expr.ty;
            let c_type = cx.ty(needs, ty).to_owned();
            lines.push(declared(&c_type, name));
            if watch.value.needs_size && self.needs_flag(ty) {
                lines.push(format!("bool has_{name}"));
            }
            if cx.program.funcs[watch.func].is_async {
                lines.push(format!("mos_run {name}_run"));
            }
        }
        for load in &plan.loads {
            lines.push(format!("bool reload_{}", plan.cells[load.cell].field));
            lines.push(format!("mos_run {}_run", load.name));
            if load.waits {
                lines.push(format!("bool {}_started", load.name));
            }
            for (i, input) in load.inputs.iter().enumerate() {
                let ty = plan.comp.cells[*input].ty;
                let c_type = cx.ty(needs, ty).to_owned();
                lines.push(declared(&c_type, &format!("{}_for_{i}", load.name)));
                if self.needs_flag(ty) {
                    lines.push(format!("bool has_{}_for_{i}", load.name));
                }
            }
        }
    }

    fn layer_fields(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        layer: &LayerPiece<'p>,
        lines: &mut Vec<String>,
    ) {
        for gesture in &layer.gestures {
            self.use_fields(needs, plan, gesture, lines);
        }
        if let Some(wait) = &layer.wait {
            lines.push(format!("mos_frame *{wait}"));
        }
    }

    fn use_fields(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        usage: &UsePiece<'p>,
        lines: &mut Vec<String>,
    ) {
        let Some(child) = self.plan_of(usage.usage.comp) else {
            return;
        };
        needs.add(Item::InstName(child.id));
        lines.push(format!("{} *{}", child.name, usage.name));
        if let Some(outer) = &usage.outer {
            if child.frames[0].yields != Yield::One {
                lines.push(format!("uint32_t {}_layer", usage.name));
            }
            self.layer_fields(needs, plan, outer, lines);
        }
    }

    fn piece_fields(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        frame: &Frame<'p>,
        views: &[Piece<'p>],
        lines: &mut Vec<String>,
    ) {
        for piece in views {
            match piece {
                Piece::Node(node) => {
                    self.layer_fields(needs, plan, &node.layer, lines);
                    if let Some(inner) = &node.inner {
                        self.use_fields(needs, plan, inner, lines);
                    }
                    self.piece_fields(needs, plan, frame, &node.children, lines);
                }
                Piece::Comp(usage) => self.use_fields(needs, plan, usage, lines),
                Piece::Choice(choice) => {
                    lines.push(format!("uint8_t {}", choice.name));
                    for branch in &choice.branches {
                        self.piece_fields(needs, plan, frame, &branch.views, lines);
                    }
                }
                Piece::For(each) => {
                    if each.lazy {
                        let list = format!("{}_list", plan.frames[each.frame].name);
                        lines.push(format!("mos_lazy {}", each.name));
                        lines.push(format!("struct {list} {}_in", each.name));
                    } else {
                        lines.push(format!("mos_each {}", each.name));
                    }
                }
                Piece::Slot(slot) => lines.push(format!("mos_slot {}", slot.name)),
                Piece::Provide(provide) => {
                    match provide.what {
                        Provides::Context(context, _) => {
                            needs.add(Item::Context(context));
                            lines.push(format!("{} {}", self.context_names[context], provide.name));
                        }
                        Provides::Service(_, of) => {
                            if let Some(child) = self.plan_of(of.comp) {
                                needs.add(Item::InstName(child.id));
                                lines.push(format!("{} *{}", child.name, provide.name));
                            }
                        }
                    }
                    self.piece_fields(needs, plan, frame, &provide.views, lines);
                }
            }
        }
    }

    /// The parameters of a block that is shown.
    pub(super) fn block_params(&self, plan: &Plan<'p>, frame: &Frame<'p>) -> Vec<CellId> {
        match (frame.kind, frame.block) {
            (FrameKind::Shown, Some(block)) => plan.comp.blocks[block].params.clone(),
            _ => Vec::new(),
        }
    }
}

/// The function that a use of a component gives, which is called with each new root view, and with 0 before one goes.
pub(super) const DRESS: &str = "void (*dress)(void *cx, mos_frame *at, mos_node root)";
