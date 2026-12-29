//! Components and functions for programs in other languages: what is around them in the C of a library. `border.rs` says what they look like there.
//!
//! An instance has a block that the other program holds, a `mos_guest`. Setting a property puts the value there, where it waits until something else
//! happens. `runtime/include/mosaic/library.h` says when it goes on, and `view.h` beside it what every library can do.

use std::fmt::Write;

use mosaic_ir::{FuncId, LocalId};

use super::Views;
use super::border::{Border, Event, Exported, Taken, number};
use super::flag_of;
use super::plan::{How, Plan, Source};
use super::site::Site;
use super::text::Text;
use crate::context::Param;
use crate::exports::{Exports, last, part};
use crate::file::Pieces;
use crate::items::{Item, Needs};
use crate::types::owners::address;

impl<'c, 'p> Views<'c, 'p> {
    /// Everything that the other program calls.
    pub(super) fn define_exports(&self, out: &mut Pieces, exports: &Exports) {
        let border = Border::of(self.cx, exports);
        out.push("\n#include \"mosaic/view.h\"\n\n");
        out.push(&border.declarations());
        for comp in &border.comps {
            if let Some(plan) = self.plan_of(comp.id) {
                self.define_exported(out, &border, comp, plan);
            }
        }
        for func in &border.funcs {
            self.define_exported_func(out, &border, *func);
        }
    }

    fn define_exported(&self, out: &mut Pieces, border: &Border, comp: &Exported, plan: &Plan<'p>) {
        let cx = self.cx;
        let (name, mut needs) = (&comp.name, Needs::default());
        let mut text = format!("struct {name} {{\n  mos_guest guest;\n");
        for prop in &comp.props {
            let ty = cx.ty(&mut needs, prop.ty).to_owned();
            _ = writeln!(
                text,
                "  {};",
                super::declared(&ty, &format!("prop_{}", prop.field))
            );
        }
        for event in &comp.events {
            let event_name = &event.name;
            _ = writeln!(
                text,
                "  void (*on_{event_name})({});\n  void *context_{event_name};",
                border.heard(event)
            );
        }
        text.push_str("};\n");
        out.need_all(cx, &needs);
        out.push(&text);
        for (at, event) in comp.events.iter().enumerate() {
            self.define_heard(out, border, comp, event, at);
        }
        if !comp.events.is_empty() {
            let all = comp
                .events
                .iter()
                .map(|event| format!("{name}_hears_{}", event.name));
            let all: Vec<String> = all.collect();
            out.need(cx, Item::Inst(plan.id));
            out.push(&format!(
                "static const {}_events {name}_events_heard = {{{}}};\n",
                plan.name,
                all.join(", ")
            ));
        }
        self.define_make(out, comp, plan);
        self.define_update(out, comp, plan);
        self.define_waiting(out, border, comp);
        self.define_setters(out, border, comp);
    }

    /// Passes an event on.
    fn define_heard(
        &self,
        out: &mut Pieces,
        border: &Border,
        comp: &Exported,
        event: &Event,
        at: usize,
    ) {
        let (cx, name, mut needs) = (self.cx, &comp.name, Needs::default());
        let (mut params, mut args) = (String::new(), String::new());
        let (mut make, mut free) = (String::new(), String::new());
        for (i, (_, ty, way)) in event.params.iter().enumerate() {
            _ = write!(params, ", {}p{i}", cx.param_ty(&mut needs, *ty));
            let value = if cx.layouts.get(*ty).by_pointer() {
                format!("(*p{i})")
            } else {
                format!("p{i}")
            };
            _ = write!(args, ", {}", border.give(way, &value, "mos_foreign_text"));
            if let Some((made, freed)) = border.items(way, &value, "mos_foreign_text") {
                make += &made;
                free += &freed;
            }
        }
        let of = &cx.program.comps[comp.id];
        let place = if args.contains(", at)") || make.contains(", at)") {
            format!("  mos_at at = {};\n", cx.at(of.span))
        } else {
            String::new()
        };
        debug_assert_eq!(of.events.len(), comp.events.len(), "event {at}");
        out.need_all(cx, &needs);
        let event = &event.name;
        out.push_function(&format!(
            "static void {name}_hears_{event}(void *cx{params}) {{
  {name} *view = cx;
  if (!view->on_{event}) return;
{place}{make}  mos_guest_calls++;
  view->on_{event}(view->context_{event}{args});
  mos_guest_calls--;
{free}}}\n"
        ));
    }

    /// The function that makes the instance with what waits.
    fn define_make(&self, out: &mut Pieces, comp: &Exported, plan: &Plan<'p>) {
        let name = &comp.name;
        let mut t = Text::new(self);
        t.need(Item::Frame(plan.id, 0));
        t.need(Item::Inst(plan.id));
        let site = Site::new(self, plan, 0);
        let mut given = Vec::new();
        for prop in &comp.props {
            let default = plan.comp.props.iter().find(|p| p.cell == prop.cell);
            let Some(code) = default.and_then(|p| p.default.as_ref()) else {
                continue;
            };
            if let How::Given(bit) = plan.cells[prop.cell].how {
                given.push(format!("(guest->given & {} ? {bit} : 0)", number(prop.bit)));
                continue;
            }
            let body = t.aside(1, |t| {
                let value = t.value(&site, code, "value");
                t.line(&format!("view->prop_{} = {};", prop.field, value.text));
            });
            t.braces(
                &format!("if (!(guest->given & {}))", number(prop.bit)),
                &body,
            );
        }
        let mut args = vec!["NULL".to_owned(), "0".into(), "root".into(), "0".into()];
        if !plan.events.is_empty() {
            args.push(format!("&{name}_events_heard"));
        }
        if plan.is_dressed {
            args.push("NULL".into());
        }
        if !plan.events.is_empty() || plan.is_dressed {
            args.push("view".into());
        }
        if plan.has_given() {
            args.push(if given.is_empty() {
                "0".into()
            } else {
                given.join(" | ")
            });
        }
        for prop in &plan.comp.props {
            let ours = comp.props.iter().find(|p| p.cell == prop.cell);
            args.push(match ours {
                Some(prop) => format!("view->prop_{}", prop.field),
                None => "MOS_NO_VIEW".into(),
            });
        }
        t.line(&format!(
            "return &{}({})->inst.frame;",
            plan.new,
            args.join(", ")
        ));
        out.problems.append(&mut t.problems);
        out.need_all(self.cx, &t.needs);
        let view = if crate::code::function::mentions(&t.out, "view") {
            format!("  {name} *view = ({name} *)guest;\n")
        } else {
            "  MOS_UNUSED(guest);\n".into()
        };
        out.push_function(&format!(
            "static mos_frame *{name}_make(mos_guest *guest, mos_node root) {{\n{view}{}}}\n",
            t.out
        ));
    }

    /// The function that gives an instance other values.
    fn define_update(&self, out: &mut Pieces, comp: &Exported, plan: &Plan<'p>) {
        if comp.props.is_empty() {
            return;
        }
        let (name, mut needs, mut body) = (&comp.name, Needs::default(), String::new());
        needs.add(Item::Inst(plan.id));
        for prop in &comp.props {
            needs.add(Item::Setter(plan.id, prop.cell));
            let (of, value) = (&plan.cells[prop.cell], format!("view->prop_{}", prop.field));
            let changed = format!("changed & {}", number(prop.bit));
            let set = format!("{}(self, {value})", of.set);
            let How::Given(bit) = of.how else {
                _ = writeln!(body, "  if ({changed}) {set};");
                continue;
            };
            // Until now it had its default.
            let source = Source::Cell(prop.cell);
            let place = format!("self->{}", of.field);
            let flag = format!("self->{}", flag_of(plan, prop.cell));
            let first = self.set_new(&mut needs, prop.ty, &place, &flag, &value);
            let told = format!(
                "mos_props_changed(&self->inst, {}, {})",
                plan.bit_names(plan.dirty_of(source)),
                plan.bit_names(plan.stales(source))
            );
            _ = writeln!(
                body,
                "  if ({changed} && self->given & {bit}) {{\n    {set};\n  }} else if ({changed}) {{\n    self->given |= {bit};\n    {first};\n    {told};\n  }}"
            );
        }
        out.need_all(self.cx, &needs);
        out.push_function(&format!(
            "static void {name}_update(mos_guest *guest, uint64_t changed) {{
  {name} *view = ({name} *)guest;
  {0} *self = ({0} *)guest->frame;
{body}  mos_frame_update(guest->frame);
}}\n",
            plan.name
        ));
    }

    /// The function that ends values which were never used, and the functions around the instance.
    fn define_waiting(&self, out: &mut Pieces, border: &Border, comp: &Exported) {
        let (name, mut needs, mut body) = (&comp.name, Needs::default(), String::new());
        let mut needed = 0;
        for prop in &comp.props {
            if border.is_needed(comp.id, prop.cell) {
                needed |= prop.bit;
            }
            if let Some(drop) =
                self.cx
                    .drop(&mut needs, prop.ty, &format!("view->prop_{}", prop.field))
            {
                _ = writeln!(body, "  if (waiting & {}) {drop};", number(prop.bit));
            }
        }
        out.need_all(self.cx, &needs);
        if !body.is_empty() {
            out.push_function(&format!(
                "static void {name}_drop(mos_guest *guest, uint64_t waiting) {{\n  {name} *view = ({name} *)guest;\n{body}}}\n"
            ));
        }
        let or_null = |is_there: bool, end: &str| {
            if is_there {
                format!("{name}_{end}")
            } else {
                "NULL".into()
            }
        };
        let (update, drop) = (
            or_null(!comp.props.is_empty(), "update"),
            or_null(!body.is_empty(), "drop"),
        );
        out.push(&format!(
            "static const mos_guest_kind {name}_guest = {{sizeof({name}), {}, {name}_make, {update}, {drop}}};\n",
            number(needed)
        ));
        out.push_function(&format!(
            "{name} *{name}_new(void) {{ return ({name} *)mos_guest_new(&{name}_guest, &app); }}
void {name}_free({name} *view) {{ mos_guest_free((mos_guest *)view); }}
mosaic_view *{name}_view({name} *view) {{ return (mosaic_view *)view; }}\n"
        ));
        for event in &comp.events {
            let (event, heard) = (&event.name, border.heard(event));
            out.push(&format!(
                "void {name}_on_{event}({name} *view, void (*call)({heard}), void *context) {{ view->on_{event} = call, view->context_{event} = context; }}\n"
            ));
        }
    }

    fn define_setters(&self, out: &mut Pieces, border: &Border, comp: &Exported) {
        let (cx, name) = (self.cx, &comp.name);
        for prop in &comp.props {
            let mut needs = Needs::default();
            let param = prop.param();
            let mut taken = Taken::default();
            border.take(&mut needs, prop.ty, &prop.way, &param, "made", &mut taken);
            let ty = cx.ty(&mut needs, prop.ty).to_owned();
            let drop = cx.drop(&mut needs, prop.ty, "made");
            let is_empty = border.begins_empty(&prop.way);
            let declare = super::declared(&ty, if is_empty { "made = {0}" } else { "made" });
            let mut body = taken.text(&declare, drop.as_deref(), &|_| "return false;".into());
            let place = format!("view->prop_{}", prop.field);
            let bit = number(prop.bit);
            if let Some(drop) = cx.drop(&mut needs, prop.ty, &place) {
                _ = writeln!(body, "  if (mos_guest_waits(&view->guest, {bit})) {drop};");
            }
            out.need_all(cx, &needs);
            out.push_function(&format!(
                "bool {name}_set_{}({name} *view, {}) {{\n{body}  {place} = made;\n  mos_guest_set(&view->guest, {bit});\n  return true;\n}}\n",
                prop.name,
                border.param(&param, &prop.way)
            ));
        }
    }

    /// A function that C calls, around one of the program.
    fn define_exported_func(&self, out: &mut Pieces, border: &Border, func: FuncId) {
        let cx = self.cx;
        let (of, mut needs) = (&cx.program.funcs[func], Needs::default());
        needs.add(Item::Func(func));
        let shown = last(of.name);
        let (mut body, mut args, mut after) = (String::new(), Vec::new(), String::new());
        for (p, how) in (0..of.params).zip(cx.params(func)) {
            let local = &of.locals[LocalId(p)];
            let Some(way) = border.way(local.ty) else {
                continue;
            };
            let (value, made) = (part(local.name.as_str()), format!("made_{p}"));
            let mut taken = Taken::default();
            border.take(&mut needs, local.ty, &way, &value, &made, &mut taken);
            let ty = cx.ty(&mut needs, local.ty).to_owned();
            let stop = |what: &str| {
                let quote = crate::code::quoted;
                format!(
                    "mos_stop_argument({}, {}, {}, at);",
                    quote(&shown),
                    quote(what),
                    quote(local.name.as_str())
                )
            };
            let is_empty = border.begins_empty(&way);
            let declare = super::declared(
                &ty,
                &format!("{made}{}", if is_empty { " = {0}" } else { "" }),
            );
            body += &taken.text(&declare, None, &stop);
            if *how == Param::Lent {
                if let Some(drop) = cx.drop(&mut needs, local.ty, &made) {
                    _ = writeln!(after, "  {drop};");
                }
                let by_pointer = cx.layouts.get(local.ty).by_pointer();
                args.push(if by_pointer { address(&made) } else { made });
            } else {
                args.push(made);
            }
        }
        let call = format!("{}({})", cx.funcs[func], args.join(", "));
        let ret = border
            .way(of.ret)
            .filter(|_| !cx.is_unit(of.ret) && !cx.is_never(of.ret));
        match ret {
            Some(way) => {
                let ty = cx.result_ty(&mut needs, of.ret);
                _ = writeln!(body, "  {ty}result = {call};\n{after}  mos_call_end();");
                let given = border.give(&way, "result", "mos_call_gives");
                _ = writeln!(body, "  return {given};");
            }
            None => _ = writeln!(body, "  {call};\n{after}  mos_call_end();"),
        }
        if crate::code::function::mentions(&body, "at") {
            body.insert_str(0, &format!("  mos_at at = {};\n", cx.at(of.span)));
        }
        out.need_all(cx, &needs);
        out.push_function(&format!(
            "{} {{\n  mos_call_begin(&app);\n{body}}}\n",
            border.func_head(func)
        ));
    }
}
