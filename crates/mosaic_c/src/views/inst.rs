//! Instances and other frames: their structs, the functions that make them, their cells, and what else the core asks them.

use std::fmt::Write;

use mosaic_abi::Interaction;
use mosaic_ir::{CellId, CellKind, CompKind};

use super::build::{BITS, FACTS, THEME};
use super::frame::Writer;
use super::plan::{How, LinkTo, Piece, Plan, Provides, Remembered, Source};
use super::site::Site;
use super::structs::DRESS;
use super::text::Text;
use super::{Views, flag_of};
use crate::items::{Item, Needs};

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
    pub(super) fn follow_of(&self, source: Source) -> (u32, u32) {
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
pub(super) fn provides<'a, 'p>(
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
            let field = crate::names::property(plan.comp.cells[prop.cell].name.as_str());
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
            if plan.may_stop != 0 {
                t.line(&format!("self->heard = {};", plan.bit_names(plan.may_stop)));
            }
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
                let field = &plan.cells[load.cell].field;
                t.line(&format!("self->reload_{field} = true;"));
            }
        }
        if plan.loads.iter().any(|load| !load.waits) {
            t.line("mos_loads_new(&self->inst);");
        }
        self.fill(&mut t, &make.out, has_show);
        self.behind(&mut t);
        for (i, watch) in plan.comp.watches.iter().enumerate() {
            if super::plan::waits(views.cx, plan.id, &watch.value) {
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
        t.without_unused_frame();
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
        let inside = inside.trim_end_matches(')').replace(DRESS, "dress");
        let mut text = String::new();
        for param in inside.split(", ") {
            let name = param.rsplit([' ', '*']).next().unwrap_or("");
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
                let mut map: Vec<(u32, u32)> = vec![(0, 0); FACTS];
                for (cell, of) in plan.cells.iter_enumerated() {
                    if let How::Around(_, n) = of.how {
                        map[n as usize] = plan.follow_of(Source::Cell(cell));
                    }
                }
                let theme = plan.follow_of(Source::Theme);
                let reads_theme = super::codes::uses_of(views.cx, plan.id).theme;
                if reads_theme {
                    map[THEME] = theme;
                }
                // A service asks whether these are so for any window.
                let is_everywhere = plan.comp.implements.is_some()
                    && (plan.cells.iter()).any(|of| {
                        matches!(
                            of.how,
                            How::Around("visible" | "active" | "typing" | "full_screen", _)
                        )
                    });
                let start = if is_everywhere {
                    "mos_around_everywhere()"
                } else {
                    "mos_around_of(up, pos)"
                };
                (start.to_owned(), format!("self->{field}->source"), map)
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
                // Cells beyond the bits of a frame share the last one.
                let last = program.services[service].cells.len().min(BITS as usize - 1);
                let mut map = vec![(0, 0); last + 1];
                for (cell, of) in plan.cells.iter_enumerated() {
                    if let How::Service(of, n) = of.how
                        && of == service
                    {
                        let entry = &mut map[(n as usize).min(last)];
                        let (dirty, stale) = plan.follow_of(Source::Cell(cell));
                        *entry = (entry.0 | dirty, entry.1 | stale);
                    }
                }
                let (dirty, stale) = plan.follow_of(Source::Service(service));
                map[last] = (map[last].0 | dirty, map[last].1 | stale);
                let found = format!("&{}(up, pos)->inst", views.use_name(service));
                let kept = if views.roots.tests.is_some() {
                    format!("mos_test_keep({found}, &self->inst)")
                } else {
                    format!("mos_frame_keep({found}.frame)")
                };
                (kept, format!("self->{field}->source"), map)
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
        let around = plan.frames_around(&mut t.needs, frame.up, &make.out);
        t.out.push_str(&around);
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
                "states" => (", uint32_t holds", &["holds"]),
                "seek" => (", mos_node root", &["root"]),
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
        let t = self.states();
        add(self, "states", "void", t);
        let t = self.seek();
        add(self, "seek", "bool", t);
        let t = self.title();
        add(self, "title", "mos_str", t);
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
    pub(super) fn scoped(&self, t: &mut Text<'v, 'c, 'p>, text: &str) {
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

    /// Tells the followers of a service, or of contexts, which cells have changed.
    fn spread(&mut self) -> Text<'v, 'c, 'p> {
        let plan = self.plan;
        let mut t = Text::new(self.views);
        if plan.comp.implements.is_some() {
            let body = t.aside(1, |t| {
                for (cell, bit) in &plan.stale {
                    let Some(tells) = plan.tells.get(cell) else {
                        continue;
                    };
                    let mark = plan.mark_of(Remembered::Cell(*cell), *bit);
                    if plan.may_stop & bit != 0 {
                        let bit = plan.bit_names(*bit);
                        let test = match mark {
                            None => format!("f->stale & {bit} & ~self->heard"),
                            Some(mark) => {
                                format!("(f->stale & {bit} || {mark}) && !(self->heard & {bit})")
                            }
                        };
                        t.line(&format!(
                            "if ({test}) self->heard |= {bit}, f->dirty |= {};",
                            plan.bit_names(tells | plan.any())
                        ));
                        continue;
                    }
                    t.need(Item::Computed(plan.id, *cell));
                    let get = &plan.cells[*cell].get;
                    t.line(&format!(
                        "if (f->stale & {}{}) {get}(self);",
                        plan.bit_names(*bit),
                        mark.map_or(String::new(), |mark| format!(" || {mark}"))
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
            let mark = plan.mark_of(Remembered::Given(piece.pos), *bit);
            let bit = plan.bit_names(*bit);
            let get = self.views.get_context(plan, piece.pos);
            let mut test = plan.conditions(piece.pos);
            test.push(match mark {
                None => format!("f->stale & {bit}"),
                Some(mark) => format!("(f->stale & {bit} || {mark})"),
            });
            let can_stop = matches!(piece.what, Provides::Context(_, code) if self.views.value_can_stop(plan.id, &code.expr));
            if can_stop {
                let now = self.named(&format!("{}_now", piece.name));
                test.push(format!("!mos_has_value(i, {now}, NULL)"));
                t.line(&format!(
                    "if ({}) mos_put_off(i, {now});",
                    test.join(" && ")
                ));
            } else {
                t.line(&format!("if ({}) {get}(i);", test.join(" && ")));
            }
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
                if !super::plan::waits(cx, plan.id, &watch.value) {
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

    /// The pointer, a press or the focus came to the root view or left it.
    fn states(&self) -> Text<'v, 'c, 'p> {
        let plan = self.plan;
        let mut t = Text::new(self.views);
        for (cell, what) in &plan.states {
            let source = Source::Cell(*cell);
            let place = format!("self->{}", plan.cells[*cell].field);
            t.line(&format!(
                "if ({place} != (holds >> {} & 1)) {place} = !{place}, mos_changed(i, {}, {});",
                interaction(*what),
                plan.bit_names(plan.dirty_of(source)),
                plan.bit_names(plan.stales(source))
            ));
        }
        t
    }

    /// The root view is what a function or a slot gives, and can be another one now.
    fn seek(&self) -> Text<'v, 'c, 'p> {
        let mut t = Text::new(self.views);
        if !self.plan.seeks_root() {
            return t;
        }
        t.line("if (root == self->asked) return false;");
        t.line("self->asked = root;");
        let watch = t.aside(1, |t| {
            self.watch_states(t, "root", false);
            t.line("return false;");
        });
        t.braces("if (root)", &watch);
        let cells = self.plan.states.iter();
        let holds: Vec<String> = cells
            .map(|(cell, _)| format!("self->{}", self.plan.cells[*cell].field))
            .collect();
        t.line(&format!("if (!({})) return false;", holds.join(" || ")));
        t.line(&format!("{}(i, 0);", self.named("states")));
        t.line("return true;");
        t
    }

    /// What views in this frame get for contexts and services that it provides.
    pub(super) fn provided(&mut self) -> Vec<(String, String)> {
        let (views, plan) = (self.views, self.plan);
        let mut t = Text::new(views);
        let var = self.frame().var();
        let mut found = Vec::new();
        provides(&self.frame().views, &mut |piece| found.push(piece));
        let mut spots: Vec<_> = (plan.spots.iter().enumerate())
            .filter(|(_, spot)| spot.frame == self.at)
            .collect();
        // The innermost one of those around a place starts last.
        spots.sort_by_key(|(_, spot)| std::cmp::Reverse((spot.pos, std::cmp::Reverse(spot.end))));
        let looks_around = views.cx.services.looks_around();
        // In the place of the frame that provides it: see `provider` in `mosaic/inst.h`.
        let itself = (plan.comp.implements.as_ref())
            .filter(|_| looks_around && self.is_instance())
            .and_then(|implements| views.number(LinkTo::Service(implements.service)));
        if let Some(number) = itself {
            t.line(&format!("if (id == {number}) return f;"));
        }
        if found.is_empty() && spots.is_empty() && itself.is_none() {
            return Vec::new();
        }
        for (at, spot) in spots {
            let around = plan.around(Some(at));
            t.line(&format!(
                "if (id == (uint32_t)MOS_AROUND_ID && {around} && pos >= {} && pos < {}) return {around};",
                spot.pos, spot.end
            ));
        }
        let mut providers = Text::new(views);
        // The innermost one comes last.
        for piece in found.into_iter().rev() {
            let (to, is_service) = match piece.what {
                Provides::Context(id, _) => (LinkTo::Context(id), false),
                Provides::Service(id, _) => (LinkTo::Service(id), true),
            };
            let Some(number) = views.number(to) else {
                continue;
            };
            let mut test = format!("if (id == {number} && pos > {}", piece.pos);
            if views.level_of(plan.id).is_none() {
                _ = write!(test, " && pos < {}", piece.end);
            }
            test.push(')');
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
            providers.line(&format!(
                "if ({field} && pos > {} && pos < {}) return (mos_frame *){field};",
                piece.pos, piece.end
            ));
        }
        t.line("return NULL;");
        let mut entries = Vec::new();
        if looks_around && !providers.out.is_empty() {
            providers.line("return NULL;");
            let start = self.start(&mut providers, "f", &["pos"]);
            let name = self.named("provider");
            self.add(
                &format!("static mos_frame *{name}(mos_frame *f, uint32_t pos)"),
                &start,
                providers,
            );
            entries.push(("provider".into(), name));
        }
        let start = self.start(&mut t, "f", &["pos", "id"]);
        let name = self.named("provided");
        self.add(
            &format!("static const void *{name}(mos_frame *f, uint32_t pos, uint32_t id)"),
            &start,
            t,
        );
        entries.push(("provided".into(), name));
        entries
    }
}

/// `MOS_IS_HOVERED`
pub(super) fn interaction(what: Interaction) -> String {
    format!("MOS_IS_{}", what.name().to_uppercase())
}

/// The links that some sources come through, as far as they are followed.
pub(super) fn links_of(plan: &Plan, sources: &std::collections::BTreeSet<Source>) -> Vec<String> {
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
