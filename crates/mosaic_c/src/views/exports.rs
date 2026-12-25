//! Components and functions for programs in other languages: what is around them in the C of a library, and its header.
//!
//! An instance has a block that the other program holds, a `mos_guest`. Setting a property puts the value there, where it waits until something else
//! happens. `runtime/include/mosaic/library.h` says when it goes on, and `view.h` beside it what every library can do.

use std::fmt::Write;

use mosaic_base::Diagnostic;
use mosaic_ir::{CellId, CompId, FuncId, LocalId, StructId, Ty, TyId};

use super::Views;
use super::flag_of;
use super::plan::{How, Plan, Source};
use super::site::Site;
use super::text::Text;
use crate::code::externs::c::Wire;
use crate::context::{Cx, Param};
use crate::exports::{Exports, last, part};
use crate::file::Pieces;
use crate::items::{Item, Needs};
use crate::types::layout::Repr;
use crate::types::owners::address;

/// What every library can do, as C programs see it.
const VIEW: &str = include_str!("../../runtime/include/mosaic/view.h");

/// A property that can be set from outside.
struct Property {
    cell: CellId,
    /// Its name, and that of the parameter and the field.
    name: String,
    field: String,
    ty: TyId,
    wire: Wire,
    bit: u64,
}

/// An event with its parameters.
struct Event {
    name: String,
    params: Vec<(String, TyId, Wire)>,
}

/// A component in C.
struct Exported {
    id: CompId,
    name: String,
    props: Vec<Property>,
    events: Vec<Event>,
}

/// What the header declares.
pub(crate) struct Border<'c, 'p> {
    cx: &'c Cx<'p>,
    exports: &'c Exports,
    comps: Vec<Exported>,
    funcs: Vec<FuncId>,
    /// Functions that C can't call.
    others: Vec<FuncId>,
    /// The structs that cross, each after those in it.
    structs: Vec<StructId>,
    /// Properties and events that can't be there.
    pub wrong: Vec<Diagnostic>,
}

impl<'c, 'p> Border<'c, 'p> {
    pub fn of(cx: &'c Cx<'p>, exports: &'c Exports) -> Self {
        let mut border = Self {
            cx,
            exports,
            comps: Vec::new(),
            funcs: Vec::new(),
            others: Vec::new(),
            structs: Vec::new(),
            wrong: Vec::new(),
        };
        for comp in &exports.comps {
            let made = border.comp(*comp);
            border.comps.push(made);
        }
        for func in &exports.funcs {
            if border.fits(*func) {
                border.funcs.push(*func);
            } else {
                border.others.push(*func);
            }
        }
        border
    }

    /// How a type crosses. Handles don't: the library couldn't know when to close them.
    fn wire(&mut self, ty: TyId) -> Option<Wire> {
        let wire = self.cx.wire(ty)?;
        let mut inside = Vec::new();
        self.cx.inside(&wire, "", &mut inside);
        if inside
            .iter()
            .any(|(wire, _)| matches!(wire, Wire::Handle { .. }))
        {
            return None;
        }
        self.note(&wire);
        Some(wire)
    }

    fn note(&mut self, wire: &Wire) {
        let Wire::Struct(id) = *wire else { return };
        if self.structs.contains(&id) {
            return;
        }
        let cx = self.cx;
        let fields = cx.program.structs[id].fields.iter();
        fields
            .filter_map(|f| cx.wire(f.ty))
            .for_each(|wire| self.note(&wire));
        self.structs.push(id);
    }

    fn comp(&mut self, id: CompId) -> Exported {
        let program = self.cx.program;
        let comp = &program.comps[id];
        let mut made = Exported {
            id,
            name: self.exports.comp_name(program, id),
            props: Vec::new(),
            events: Vec::new(),
        };
        for prop in &comp.props {
            let cell = &comp.cells[prop.cell];
            let is_view = matches!(
                self.cx.layouts.get(cell.ty).repr,
                Repr::View | Repr::OptView
            );
            if is_view && cell.name == "children" {
                continue;
            }
            let what = format!("the property `{}` of `{}`", cell.name, comp.name);
            let Some(wire) = self.wire(cell.ty) else {
                self.wrong.push(self.cant(cell.span, &what, cell.ty));
                continue;
            };
            if made.props.len() == 64 {
                let message = format!(
                    "`{}` has more than 64 properties, which C can't set",
                    comp.name
                );
                self.wrong
                    .push(Diagnostic::error("export.type", cell.span, message));
                break;
            }
            made.props.push(Property {
                cell: prop.cell,
                name: crate::names::plain(cell.name.as_str()),
                field: part(cell.name.as_str()),
                ty: cell.ty,
                wire,
                bit: 1 << made.props.len(),
            });
        }
        for event in &comp.events {
            let mut params = Vec::new();
            for (name, ty) in &event.params {
                let what = format!("`{name}` of the event `{}` of `{}`", event.name, comp.name);
                match self.wire(*ty) {
                    Some(wire) => params.push((part(name.as_str()), *ty, wire)),
                    None => self.wrong.push(self.cant(comp.span, &what, *ty)),
                }
            }
            made.events.push(Event {
                name: crate::names::plain(event.name.as_str()),
                params,
            });
        }
        made
    }

    fn cant(&self, span: mosaic_base::Span, what: &str, ty: TyId) -> Diagnostic {
        let ty = mosaic_ir::print::ty(self.cx.program, ty);
        let message = format!("{what} has the type `{ty}`, which C has nothing like");
        Diagnostic::error("export.type", span, message)
    }

    /// Whether C can call a function.
    fn fits(&mut self, func: FuncId) -> bool {
        let cx = self.cx;
        let of = &cx.program.funcs[func];
        let ret = cx.is_unit(of.ret)
            || cx.is_never(of.ret)
            || matches!(self.wire(of.ret), Some(wire) if !matches!(wire, Wire::Items(_)));
        let mut params = of.locals.iter().take(of.params as usize);
        ret && params.all(|param| self.wire(param.ty).is_some())
    }

    /// A type in the header, with a space behind it.
    fn c_type(&self, wire: &Wire) -> String {
        match wire {
            Wire::Struct(id) => self.exports.name_of(self.cx.program.structs[*id].name) + " ",
            _ => self.cx.wire_ty(wire),
        }
    }

    /// `const double *points, size_t points_count`
    fn param(&self, name: &str, wire: &Wire) -> String {
        let one = format!("{}{name}", self.c_type(wire));
        if matches!(wire, Wire::Items(_)) {
            format!("{one}, size_t {name}_count")
        } else {
            one
        }
    }

    /// The parameters of the function that hears an event.
    fn heard(&self, event: &Event) -> String {
        let mut all = "void *context".to_owned();
        for (name, _, wire) in &event.params {
            _ = write!(all, ", {}", self.param(name, wire));
        }
        all
    }

    fn func_head(&self, func: FuncId) -> String {
        let of = &self.cx.program.funcs[func];
        let ret = self.cx.wire(of.ret);
        let ret = ret.map_or("void ".to_owned(), |wire| self.c_type(&wire));
        let params = of.locals.iter().take(of.params as usize);
        let params: Vec<String> = params
            .filter_map(|p| Some(self.param(&part(p.name.as_str()), &self.cx.wire(p.ty)?)))
            .collect();
        let params = if params.is_empty() {
            "void".into()
        } else {
            params.join(", ")
        };
        format!("{ret}{}({params})", self.exports.name_of(of.name))
    }

    /// What is in the header besides [`VIEW`].
    fn declarations(&self) -> String {
        let (cx, mut out) = (self.cx, String::new());
        for id in &self.structs {
            let (of, name) = (&cx.program.structs[*id], self.c_type(&Wire::Struct(*id)));
            _ = writeln!(out, "typedef struct {name}{{");
            for field in &of.fields {
                if let Some(wire) = cx.wire(field.ty) {
                    _ = writeln!(
                        out,
                        "  {}{};",
                        self.c_type(&wire),
                        part(field.name.as_str())
                    );
                }
            }
            _ = writeln!(out, "}} {};\n", name.trim_end());
        }
        for comp in &self.comps {
            self.declare_comp(comp, &mut out);
        }
        if !self.funcs.is_empty() {
            out.push_str(
                "// Texts in a result stay until one of these functions is called again.\n",
            );
            for func in &self.funcs {
                _ = writeln!(out, "{};", self.func_head(*func));
            }
            out.push('\n');
        }
        for func in &self.others {
            let name = last(cx.program.funcs[*func].name);
            _ = writeln!(
                out,
                "// `{name}` takes or gives something that C has nothing like."
            );
        }
        out
    }

    fn declare_comp(&self, comp: &Exported, out: &mut String) {
        let (name, of) = (&comp.name, &self.cx.program.comps[comp.id]);
        let needed: Vec<String> = (comp.props.iter())
            .filter(|prop| self.is_needed(comp.id, prop.cell))
            .map(|prop| format!("`{}`", prop.name))
            .collect();
        _ = writeln!(
            out,
            "// `{}`{}",
            of.name,
            match needed.as_slice() {
                [] => String::new(),
                all => format!(", which is there as soon as it has {}", all.join(", ")),
            }
        );
        _ = writeln!(out, "typedef struct {name} {name};");
        _ = writeln!(out, "{name} *{name}_new(void);");
        _ = writeln!(out, "void {name}_free({name} *view); // null does nothing");
        _ = writeln!(out, "mosaic_view *{name}_view({name} *view);");
        if !comp.props.is_empty() {
            _ = writeln!(
                out,
                "// False when the value can't be one of the property, which keeps the one it has."
            );
        }
        for prop in &comp.props {
            _ = writeln!(
                out,
                "bool {name}_set_{}({name} *view, {});",
                prop.name,
                self.param(&prop.param(), &prop.wire)
            );
        }
        if !comp.events.is_empty() {
            _ = writeln!(out, "// `call` gets `context`, and null hears nothing.");
        }
        for event in &comp.events {
            _ = writeln!(
                out,
                "void {name}_on_{}({name} *view, void (*call)({}), void *context);",
                event.name,
                self.heard(event)
            );
        }
        out.push('\n');
    }

    fn is_needed(&self, comp: CompId, cell: CellId) -> bool {
        let mut props = self.cx.program.comps[comp].props.iter();
        props.any(|prop| prop.cell == cell && prop.default.is_none())
    }

    /// The whole header.
    pub fn header(&self) -> String {
        let name = &self.exports.name;
        let guard = format!("{}_H", crate::names::plain(name).to_uppercase());
        let mut view = VIEW.to_owned();
        let (from, to) = (view.find("//:windows\n"), view.find("//:end\n"));
        if let (Some(from), Some(to), false) = (from, to, self.exports.has_windows) {
            view.replace_range(from..to, "");
        }
        let view = view.replace("//:windows\n", "").replace("//:end\n", "");
        format!(
            "// {name}, a library made by the Mosaic compiler. Don't change this file.\n\n{view}
#ifndef {guard}
#define {guard}

#include <stddef.h>

#ifdef __cplusplus
extern \"C\" {{
#endif

{}
#ifdef __cplusplus
}}
#endif
#endif
",
            self.declarations()
        )
    }

    /// Every name that the other program can use, for the linker.
    pub fn symbols(&self) -> Vec<String> {
        let mut view = VIEW.to_owned();
        if let (Some(from), false) = (view.find("//:windows\n"), self.exports.has_windows) {
            view.truncate(from);
        }
        let mut all: Vec<String> = Vec::new();
        for line in view
            .lines()
            .filter(|line| line.contains(");") && !line.starts_with(['/', '#', ' ']))
        {
            let name = line
                .split('(')
                .next()
                .and_then(|head| head.rsplit([' ', '*']).next());
            all.extend(name.map(str::to_owned));
        }
        for comp in &self.comps {
            let name = &comp.name;
            all.extend(["new", "free", "view"].map(|end| format!("{name}_{end}")));
            all.extend(
                comp.props
                    .iter()
                    .map(|prop| format!("{name}_set_{}", prop.name)),
            );
            all.extend(
                comp.events
                    .iter()
                    .map(|event| format!("{name}_on_{}", event.name)),
            );
        }
        let funcs = self.funcs.iter().map(|func| &self.cx.program.funcs[*func]);
        all.extend(funcs.map(|func| self.exports.name_of(func.name)));
        all
    }

    // Values ---------------------------------------------------------------------------------------------------------------

    /// Turns a value of the program into one for C, for as long as the program has it. Uses the variable `at`.
    fn give(&self, wire: &Wire, value: &str, text: &str) -> String {
        match wire {
            Wire::Text { optional: false } => format!("{text}({value}, at)"),
            Wire::Text { optional: true } => format!("{value} ? {text}({value}, at) : NULL"),
            Wire::Items(_) => format!("{value}->at, {value}->head.count"),
            Wire::Struct(id) => {
                let fields = self.cx.program.structs[*id].fields.iter().enumerate();
                let fields: Vec<String> = fields
                    .filter_map(|(i, field)| {
                        let place =
                            format!("{value}.{}", self.cx.layouts.field_name(*id, i as u32));
                        Some(self.give(&self.cx.wire(field.ty)?, &place, text))
                    })
                    .collect();
                format!(
                    "({}){{{}}}",
                    self.c_type(wire).trim_end(),
                    fields.join(", ")
                )
            }
            // A count beside a list is only for results of foreign functions.
            Wire::Plain(_) | Wire::Handle { .. } | Wire::Copied { .. } => value.to_owned(),
        }
    }

    /// Writes how a value of C becomes one of the program in `to`: first what can be said about it before anything is made, then how it is made, and
    /// at last what a refinement asks. `fail` gives the statement for when it can't be one.
    fn take(
        &self,
        needs: &mut Needs,
        ty: TyId,
        wire: &Wire,
        value: &str,
        to: &str,
        out: &mut Taken,
    ) {
        let cx = self.cx;
        let before = &mut out.before;
        match wire {
            Wire::Plain(_) => {
                if matches!(cx.layouts.get(ty).repr, Repr::Char) {
                    before.push((
                        format!("!mos_foreign_char({value})"),
                        "a number that isn't a character",
                    ));
                }
                out.make.push(format!("{to} = {value};"));
            }
            Wire::Text { optional } => {
                let there = if *optional {
                    format!("{value} && ")
                } else {
                    String::new()
                };
                before.push((
                    format!("{there}!mos_foreign_is_text({value})"),
                    if *optional {
                        "a text that isn't UTF-8"
                    } else {
                        "null or a text that isn't UTF-8"
                    },
                ));
                let or_null = if *optional {
                    (format!("{value} ? "), " : NULL")
                } else {
                    (String::new(), "")
                };
                out.make.push(format!(
                    "{to} = {}mos_foreign_string({value}){};",
                    or_null.0, or_null.1
                ));
            }
            Wire::Struct(id) => {
                for (i, field) in cx.program.structs[*id].fields.iter().enumerate() {
                    if let Some(wire) = cx.wire(field.ty) {
                        let value = format!("{value}.{}", part(field.name.as_str()));
                        let to = format!("{to}.{}", cx.layouts.field_name(*id, i as u32));
                        self.take(needs, field.ty, &wire, &value, &to, out);
                    }
                }
            }
            Wire::Items(_) => {
                let count = format!("{value}_count");
                before.push((
                    format!("{count} > INT32_MAX"),
                    "a list with more than 2147483647 items",
                ));
                before.push((format!("{count} && !{value}"), "null, and items,"));
                let name = cx.ty(needs, ty).to_owned();
                let item = match cx.layouts.get(ty).repr {
                    Repr::List(item) => item,
                    _ => ty,
                };
                let is_char = matches!(cx.layouts.get(item).repr, Repr::Char);
                if is_char {
                    out.each.push((
                        count.clone(),
                        format!("!mos_foreign_char({value}[i])"),
                        "a number that isn't a character",
                    ));
                }
                out.make
                    .push(format!("{to} = {name}_new((uint32_t){count});"));
                out.make.push(format!(
                    "if ({count}) memcpy({to}->at, {value}, {count} * sizeof *{to}->at), {to}->head.count = (uint32_t){count};"
                ));
                if let Ty::Refined(id) = *cx.program.types.get(item) {
                    let test = cx.accepts(needs, id, &format!("{to}->at[i]"));
                    out.refined.push((Some(count), format!("!{test}")));
                }
            }
            Wire::Handle { .. } | Wire::Copied { .. } => {}
        }
        if let Ty::Refined(id) = *cx.program.types.get(ty) {
            let test = cx.accepts(needs, id, to);
            out.refined.push((None, format!("!{test}")));
        }
    }
}

impl Property {
    /// The name of the parameter that has its value.
    fn param(&self) -> String {
        if self.field == "view" {
            "view_".into()
        } else {
            self.field.clone()
        }
    }
}

/// How a value is taken. See [`Border::take`].
#[derive(Default)]
struct Taken {
    /// Conditions that say it is wrong, and what it is then.
    before: Vec<(String, &'static str)>,
    /// The same for the items of a list, with their count.
    each: Vec<(String, String, &'static str)>,
    /// Statements.
    make: Vec<String>,
    /// Conditions for the value that was made, for each item if there is a count.
    refined: Vec<(Option<String>, String)>,
}

impl Taken {
    /// The statements: `fail` gives what happens with a wrong value, and `drop` ends the one that was made.
    fn text(&self, declare: &str, drop: Option<&str>, fail: &dyn Fn(&str) -> String) -> String {
        let mut out = String::new();
        for (wrong, what) in &self.before {
            _ = writeln!(out, "  if ({wrong}) {}", fail(what));
        }
        for (count, wrong, what) in &self.each {
            _ = writeln!(
                out,
                "  for (size_t i = 0; i < {count}; i++) {{\n    if ({wrong}) {}\n  }}",
                fail(what)
            );
        }
        let mut make = self.make.as_slice();
        // `mos_str made = …;`
        let first = make
            .first()
            .and_then(|line| Some((declare, line.split_once(" = ")?)));
        match first {
            Some((declare, (to, value))) if declare.ends_with(to) => {
                _ = writeln!(out, "  {declare} = {value}");
                make = &make[1..];
            }
            _ => _ = writeln!(out, "  {declare};"),
        }
        for line in make {
            _ = writeln!(out, "  {line}");
        }
        for (count, wrong) in &self.refined {
            let fail = fail("a value that its type doesn't allow");
            let then = drop.map_or(fail.clone(), |drop| {
                format!("{{\n    {drop};\n    {fail}\n  }}")
            });
            _ = match count {
                None => writeln!(out, "  if ({wrong}) {then}"),
                Some(count) => writeln!(
                    out,
                    "  for (size_t i = 0; i < {count}; i++) {{\n    if (!({wrong})) continue;\n    {}{fail}\n  }}",
                    drop.map_or(String::new(), |drop| format!("{drop};\n    "))
                ),
            };
        }
        out
    }
}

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
        for (i, (_, ty, wire)) in event.params.iter().enumerate() {
            _ = write!(params, ", {}p{i}", cx.param_ty(&mut needs, *ty));
            let value = if cx.layouts.get(*ty).by_pointer() {
                format!("(*p{i})")
            } else {
                format!("p{i}")
            };
            _ = write!(args, ", {}", border.give(wire, &value, "mos_foreign_text"));
        }
        let of = &cx.program.comps[comp.id];
        let place = if args.contains(", at)") {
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
{place}  mos_guest_calls++;
  view->on_{event}(view->context_{event}{args});
  mos_guest_calls--;
}}\n"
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
            border.take(&mut needs, prop.ty, &prop.wire, &param, "made", &mut taken);
            let ty = cx.ty(&mut needs, prop.ty).to_owned();
            let drop = cx.drop(&mut needs, prop.ty, "made");
            let is_struct = matches!(prop.wire, Wire::Struct(_));
            let declare = super::declared(&ty, if is_struct { "made = {0}" } else { "made" });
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
                border.param(&param, &prop.wire)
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
            let Some(wire) = cx.wire(local.ty) else {
                continue;
            };
            let (value, made) = (part(local.name.as_str()), format!("made_{p}"));
            let mut taken = Taken::default();
            border.take(&mut needs, local.ty, &wire, &value, &made, &mut taken);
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
            let is_struct = matches!(wire, Wire::Struct(_));
            let declare = super::declared(
                &ty,
                &format!("{made}{}", if is_struct { " = {0}" } else { "" }),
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
        let ret = cx
            .wire(of.ret)
            .filter(|_| !cx.is_unit(of.ret) && !cx.is_never(of.ret));
        match ret {
            Some(wire) => {
                let ty = cx.result_ty(&mut needs, of.ret);
                _ = writeln!(body, "  {ty}result = {call};\n{after}  mos_call_end();");
                let given = border.give(&wire, "result", "mos_call_gives");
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

/// A set of properties in C.
fn number(bits: u64) -> String {
    match bits {
        0..=9 => bits.to_string(),
        _ if bits > u64::from(u32::MAX) => format!("0x{bits:X}u"),
        _ => format!("0x{bits:X}"),
    }
}
