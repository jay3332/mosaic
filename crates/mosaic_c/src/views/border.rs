//! What crosses the border between a library and a program in another language: names, types, the header, and how values are given and taken.

use std::fmt::Write;

use mosaic_base::Diagnostic;
use mosaic_ir::{CellId, CompId, FuncId, StructId, Ty, TyId};

use crate::code::externs::c::Wire;
use crate::context::Cx;
use crate::exports::{Exports, last, part};
use crate::items::Needs;
use crate::types::layout::Repr;

/// What every library can do, as C programs see it.
const VIEW: &str = include_str!("../../runtime/include/mosaic/view.h");

/// A property that can be set from outside.
pub(super) struct Property {
    pub(super) cell: CellId,
    /// Its name, and that of the parameter and the field.
    pub(super) name: String,
    pub(super) field: String,
    pub(super) ty: TyId,
    pub(super) wire: Wire,
    pub(super) bit: u64,
}

/// An event with its parameters.
pub(super) struct Event {
    pub(super) name: String,
    pub(super) params: Vec<(String, TyId, Wire)>,
}

/// A component in C.
pub(super) struct Exported {
    pub(super) id: CompId,
    pub(super) name: String,
    pub(super) props: Vec<Property>,
    pub(super) events: Vec<Event>,
}

/// What the header declares.
pub(crate) struct Border<'c, 'p> {
    pub(super) cx: &'c Cx<'p>,
    pub(super) exports: &'c Exports,
    pub(super) comps: Vec<Exported>,
    pub(super) funcs: Vec<FuncId>,
    /// Functions that C can't call.
    pub(super) others: Vec<FuncId>,
    /// The structs that cross, each after those in it.
    pub(super) structs: Vec<StructId>,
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
    pub(super) fn c_type(&self, wire: &Wire) -> String {
        match wire {
            Wire::Struct(id) => self.exports.name_of(self.cx.program.structs[*id].name) + " ",
            _ => self.cx.wire_ty(wire),
        }
    }

    /// `const double *points, size_t points_count`
    pub(super) fn param(&self, name: &str, wire: &Wire) -> String {
        let one = format!("{}{name}", self.c_type(wire));
        if matches!(wire, Wire::Items(_)) {
            format!("{one}, size_t {name}_count")
        } else {
            one
        }
    }

    /// The parameters of the function that hears an event.
    pub(super) fn heard(&self, event: &Event) -> String {
        let mut all = "void *context".to_owned();
        for (name, _, wire) in &event.params {
            _ = write!(all, ", {}", self.param(name, wire));
        }
        all
    }

    pub(super) fn func_head(&self, func: FuncId) -> String {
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
    pub(super) fn declarations(&self) -> String {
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

    pub(super) fn is_needed(&self, comp: CompId, cell: CellId) -> bool {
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
    pub(super) fn give(&self, wire: &Wire, value: &str, text: &str) -> String {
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
            // A count beside a list is only for results of foreign functions, and a function value only for their arguments.
            Wire::Plain(_)
            | Wire::Handle { .. }
            | Wire::Copied { .. }
            | Wire::Case { .. }
            | Wire::Called(_) => value.to_owned(),
        }
    }

    /// Writes how a value of C becomes one of the program in `to`: first what can be said about it before anything is made, then how it is made, and
    /// at last what a refinement asks. `fail` gives the statement for when it can't be one.
    pub(super) fn take(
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
            // An enum of a header is only for its own block.
            Wire::Handle { .. } | Wire::Copied { .. } | Wire::Case { .. } | Wire::Called(_) => {}
        }
        if let Ty::Refined(id) = *cx.program.types.get(ty) {
            let test = cx.accepts(needs, id, to);
            out.refined.push((None, format!("!{test}")));
        }
    }
}

impl Property {
    /// The name of the parameter that has its value.
    pub(super) fn param(&self) -> String {
        if self.field == "view" {
            "view_".into()
        } else {
            self.field.clone()
        }
    }
}

/// How a value is taken. See [`Border::take`].
#[derive(Default)]
pub(super) struct Taken {
    /// Conditions that say it is wrong, and what it is then.
    pub(super) before: Vec<(String, &'static str)>,
    /// The same for the items of a list, with their count.
    pub(super) each: Vec<(String, String, &'static str)>,
    /// Statements.
    pub(super) make: Vec<String>,
    /// Conditions for the value that was made, for each item if there is a count.
    pub(super) refined: Vec<(Option<String>, String)>,
}

impl Taken {
    /// The statements: `fail` gives what happens with a wrong value, and `drop` ends the one that was made.
    pub(super) fn text(
        &self,
        declare: &str,
        drop: Option<&str>,
        fail: &dyn Fn(&str) -> String,
    ) -> String {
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

/// A set of properties in C.
pub(super) fn number(bits: u64) -> String {
    match bits {
        0..=9 => bits.to_string(),
        _ if bits > u64::from(u32::MAX) => format!("0x{bits:X}u"),
        _ => format!("0x{bits:X}"),
    }
}
