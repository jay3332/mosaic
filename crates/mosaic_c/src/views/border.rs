//! What crosses the border between a library and a program in another language: names, types, the header, and how values are given and taken.

use std::fmt::Write;

use mosaic_base::Diagnostic;
use mosaic_ir::{CellId, CompId, EnumId, FuncId, StructId, Ty, TyId};

use crate::code::externs::c::Wire;
use crate::context::Cx;
use crate::exports::{Exports, last, part};
use crate::items::Needs;
use crate::types::layout::Repr;

/// What every library can do, as C programs see it.
const VIEW: &str = include_str!("../../runtime/include/mosaic/view.h");

/// How a value crosses.
#[derive(Clone, Debug)]
pub(super) enum Way {
    /// As it is, in this type of C.
    Plain(&'static str),
    /// `const char *`, or null when it is an optional.
    Text { optional: bool },
    /// An enum without payloads, as one of C with the same cases.
    Enum(EnumId),
    /// A struct with the same fields.
    Struct(StructId),
    /// An optional: a pointer to the value, or null.
    Maybe(TyId, Box<Way>),
    /// A list: a pointer to the items, and a count.
    Many(TyId, Box<Way>),
}

/// A property that can be set from outside.
pub(super) struct Property {
    pub(super) cell: CellId,
    /// Its name, and that of the parameter and the field.
    pub(super) name: String,
    pub(super) field: String,
    pub(super) ty: TyId,
    pub(super) way: Way,
    pub(super) bit: u64,
}

/// An event with its parameters.
pub(super) struct Event {
    pub(super) name: String,
    pub(super) params: Vec<(String, TyId, Way)>,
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
    /// The enums that cross.
    pub(super) enums: Vec<EnumId>,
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
            enums: Vec::new(),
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
        border.same_types();
        border
    }

    /// How a type crosses, if it can.
    pub(super) fn way(&self, ty: TyId) -> Option<Way> {
        let (cx, base) = (self.cx, self.cx.layouts.base(ty));
        let inside = |ty: TyId| Some(Box::new(self.way(ty)?));
        Some(match &cx.layouts.get(base).repr {
            Repr::Case { .. } => match cx.program.types.get(base) {
                Ty::Enum(of, _) => Way::Enum(*of),
                _ => return None,
            },
            Repr::OptBool | Repr::OptCase { .. } | Repr::Opt(_) => {
                match cx.program.types.get(base) {
                    Ty::Optional(of) => {
                        let way = inside(*of)?;
                        // A list in it has no place for its count.
                        if matches!(*way, Way::Many(..)) {
                            return None;
                        }
                        Way::Maybe(*of, way)
                    }
                    _ => return None,
                }
            }
            Repr::List(of) => {
                let way = inside(*of)?;
                if matches!(*way, Way::Many(..)) {
                    return None;
                }
                Way::Many(*of, way)
            }
            Repr::Struct(id) => {
                for field in &cx.program.structs[*id].fields {
                    self.way(field.ty)
                        .filter(|way| !matches!(way, Way::Many(..)))?;
                }
                Way::Struct(*id)
            }
            // Handles don't cross: the library couldn't know when to close them.
            _ => match cx.wire(base)? {
                Wire::Plain(ty) => Way::Plain(ty),
                Wire::Text { optional } => Way::Text { optional },
                _ => return None,
            },
        })
    }

    /// The same, and notes the types that the header needs for it.
    fn noted(&mut self, ty: TyId) -> Option<Way> {
        let way = self.way(ty)?;
        self.note(&way);
        Some(way)
    }

    fn note(&mut self, way: &Way) {
        match way {
            Way::Plain(_) | Way::Text { .. } => {}
            Way::Maybe(_, of) | Way::Many(_, of) => self.note(of),
            Way::Enum(id) => {
                if !self.enums.contains(id) {
                    self.enums.push(*id);
                }
            }
            Way::Struct(id) => {
                if self.structs.contains(id) {
                    return;
                }
                let fields = &self.cx.program.structs[*id].fields;
                let ways: Vec<Way> = fields.iter().filter_map(|f| self.way(f.ty)).collect();
                ways.iter().for_each(|way| self.note(way));
                self.structs.push(*id);
            }
        }
    }

    /// Whether something in it is a pointer to a value that is only there during a call.
    fn has_loose(&self, way: &Way) -> bool {
        match way {
            Way::Plain(_) | Way::Text { .. } | Way::Enum(_) => false,
            Way::Maybe(..) => true,
            Way::Many(_, of) => self.has_loose(of),
            Way::Struct(id) => {
                let mut fields = self.cx.program.structs[*id].fields.iter();
                fields.any(|f| self.way(f.ty).is_some_and(|way| self.has_loose(&way)))
            }
        }
    }

    /// Two types in the header with one name.
    fn same_types(&mut self) {
        let program = self.cx.program;
        let enums = self.enums.iter().map(|id| &program.enums[*id]);
        let structs = self.structs.iter().map(|id| &program.structs[*id]);
        let all = (enums.map(|of| (of.name, of.span))).chain(structs.map(|of| (of.name, of.span)));
        let mut seen: Vec<(String, mosaic_base::Span)> = Vec::new();
        for (name, span) in all {
            let name = self.exports.name_of(name);
            if let Some((_, first)) = seen.iter().find(|(other, _)| *other == name) {
                let message = format!("two types of the library are called `{name}` in C");
                let wrong = Diagnostic::error("export.name", span, message)
                    .label(*first, "the first one is here");
                self.wrong.push(wrong);
            } else {
                seen.push((name, span));
            }
        }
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
            let Some(way) = self.noted(cell.ty) else {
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
                way,
                bit: 1 << made.props.len(),
            });
        }
        for event in &comp.events {
            let mut params = Vec::new();
            for (name, ty) in &event.params {
                let what = format!("`{name}` of the event `{}` of `{}`", event.name, comp.name);
                // An item of a list is made one after the other, and nothing in it can point to what is gone by then.
                let way = (self.way(*ty))
                    .filter(|way| !(matches!(way, Way::Many(..)) && self.has_loose(way)));
                match way {
                    Some(way) => {
                        self.note(&way);
                        params.push((part(name.as_str()), *ty, way));
                    }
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
        let params = of.locals.iter().take(of.params as usize);
        let mut ways: Vec<Way> = Vec::new();
        for param in params {
            match self.way(param.ty) {
                Some(way) => ways.push(way),
                None => return false,
            }
        }
        if !cx.is_unit(of.ret) && !cx.is_never(of.ret) {
            match self.way(of.ret) {
                Some(way) if !matches!(way, Way::Many(..)) && !self.has_loose(&way) => {
                    ways.push(way);
                }
                _ => return false,
            }
        }
        ways.iter().for_each(|way| self.note(way));
        true
    }

    /// A type in the header, with a space behind it unless it is a pointer.
    pub(super) fn c_type(&self, way: &Way) -> String {
        let program = self.cx.program;
        match way {
            Way::Plain(ty) => format!("{ty} "),
            Way::Text { .. } => "const char *".into(),
            Way::Enum(id) => self.exports.name_of(program.enums[*id].name) + " ",
            Way::Struct(id) => self.exports.name_of(program.structs[*id].name) + " ",
            Way::Maybe(_, of) | Way::Many(_, of) => match &**of {
                Way::Text { .. } => "const char *const *".into(),
                of => format!("const {}*", self.c_type(of)),
            },
        }
    }

    /// `const double *points, size_t points_count`
    pub(super) fn param(&self, name: &str, way: &Way) -> String {
        let one = format!("{}{name}", self.c_type(way));
        if matches!(way, Way::Many(..)) {
            format!("{one}, size_t {name}_count")
        } else {
            one
        }
    }

    /// The constants of an enum in the header: `MUSIC_KIND_SONG`.
    fn cases(&self, id: EnumId) -> Vec<String> {
        let of = &self.cx.program.enums[id];
        let name = self.exports.name_of(of.name);
        let cases = of.cases.iter();
        cases
            .map(|case| {
                format!("{name}_{}", crate::exports::snake(case.name.as_str())).to_uppercase()
            })
            .collect()
    }

    /// The parameters of the function that hears an event.
    pub(super) fn heard(&self, event: &Event) -> String {
        let mut all = "void *context".to_owned();
        for (name, _, way) in &event.params {
            _ = write!(all, ", {}", self.param(name, way));
        }
        all
    }

    pub(super) fn func_head(&self, func: FuncId) -> String {
        let of = &self.cx.program.funcs[func];
        let ret = self.way(of.ret);
        let ret = ret.map_or("void ".to_owned(), |way| self.c_type(&way));
        let params = of.locals.iter().take(of.params as usize);
        let params: Vec<String> = params
            .filter_map(|p| Some(self.param(&part(p.name.as_str()), &self.way(p.ty)?)))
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
        for id in &self.enums {
            let name = self.c_type(&Way::Enum(*id));
            _ = writeln!(
                out,
                "typedef enum {name}{{\n  {},\n}} {};\n",
                self.cases(*id).join(",\n  "),
                name.trim_end()
            );
        }
        for id in &self.structs {
            let (of, name) = (&cx.program.structs[*id], self.c_type(&Way::Struct(*id)));
            _ = writeln!(out, "typedef struct {name}{{");
            for field in &of.fields {
                if let Some(way) = self.way(field.ty) {
                    let or_null = if matches!(way, Way::Maybe(..)) {
                        " // or null"
                    } else {
                        ""
                    };
                    _ = writeln!(
                        out,
                        "  {}{};{or_null}",
                        self.c_type(&way),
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
        if (comp.props.iter()).any(|prop| matches!(prop.way, Way::Maybe(..))) {
            _ = writeln!(
                out,
                "// An optional number, enum or struct is a pointer to it, or null for none."
            );
        }
        for prop in &comp.props {
            _ = writeln!(
                out,
                "bool {name}_set_{}({name} *view, {});",
                prop.name,
                self.param(&prop.param(), &prop.way)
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

    /// Turns a value of the program into one for C, for as long as the program has it, and until the end of the block for what an optional points to.
    /// Uses the variable `at`. For a list, `value` with `_all` behind it has the items, unless they are the same in C.
    pub(super) fn give(&self, way: &Way, value: &str, text: &str) -> String {
        match way {
            Way::Plain(_) => value.to_owned(),
            Way::Text { optional: false } => format!("{text}({value}, at)"),
            Way::Text { optional: true } => format!("{value} ? {text}({value}, at) : NULL"),
            Way::Enum(_) => format!("({}){value}", self.c_type(way).trim_end()),
            Way::Maybe(of, inside) => {
                let there = match self.none(*of) {
                    None => format!("{value}.has"),
                    Some(none) => format!("{value} != {none}"),
                };
                let value = match self.none(*of) {
                    None => format!("{value}.value"),
                    Some(_) => value.to_owned(),
                };
                let given = self.give(inside, &value, text);
                match &**inside {
                    Way::Struct(_) => format!("{there} ? &{given} : NULL"),
                    _ => format!(
                        "{there} ? &({}){{{given}}} : NULL",
                        self.c_type(inside).trim_end()
                    ),
                }
            }
            Way::Many(_, of) if matches!(**of, Way::Plain(_)) => {
                format!("{value}->at, {value}->head.count")
            }
            Way::Many(..) => format!("{value}_all, {value}->head.count"),
            Way::Struct(id) => {
                let fields = self.cx.program.structs[*id].fields.iter().enumerate();
                let fields: Vec<String> = fields
                    .filter_map(|(i, field)| {
                        let place =
                            format!("{value}.{}", self.cx.layouts.field_name(*id, i as u32));
                        Some(self.give(&self.way(field.ty)?, &place, text))
                    })
                    .collect();
                format!("({}){{{}}}", self.c_type(way).trim_end(), fields.join(", "))
            }
        }
    }

    /// The value that stands for `none` in an optional of this type, if it isn't a struct with `has`.
    fn none(&self, of: TyId) -> Option<&'static str> {
        match self.cx.layouts.get(self.cx.layouts.base(of)).repr {
            Repr::Bool => Some("2"),
            Repr::Case { wide: false } => Some("UINT8_MAX"),
            Repr::Case { wide: true } => Some("UINT16_MAX"),
            _ => None,
        }
    }

    /// Statements around a call that gives C this list: they make the items, and free them.
    pub(super) fn items(&self, way: &Way, value: &str, text: &str) -> Option<(String, String)> {
        let Way::Many(_, of) = way else { return None };
        if matches!(**of, Way::Plain(_)) {
            return None;
        }
        let ty = self.c_type(of);
        let size = format!("{value}->head.count * sizeof *{value}_all");
        let make = format!(
            "  {ty}*{value}_all = {value}->head.count ? mos_alloc({size}) : NULL;\n  for (uint32_t i = 0; i < {value}->head.count; i++) {value}_all[i] = {};\n",
            self.give(of, &format!("{value}->at[i]"), text)
        );
        let free = format!("  if ({value}_all) mos_free((void *){value}_all, {size});\n");
        Some((make, free))
    }

    /// Whether a value of the program begins with everything set to 0, because it is made in parts.
    pub(super) fn begins_empty(&self, way: &Way) -> bool {
        match way {
            Way::Struct(_) => true,
            Way::Maybe(of, _) => self.none(*of).is_none(),
            _ => false,
        }
    }

    /// Writes how a value of C becomes one of the program in `to`: first what can be said about it before anything is made, then how it is made, and
    /// at last what a refinement asks.
    pub(super) fn take(
        &self,
        needs: &mut Needs,
        ty: TyId,
        way: &Way,
        value: &str,
        to: &str,
        out: &mut Taken,
    ) {
        let cx = self.cx;
        let before = &mut out.before;
        match way {
            Way::Plain(_) => {
                if matches!(cx.layouts.get(cx.layouts.base(ty)).repr, Repr::Char) {
                    before.push((
                        format!("!mos_foreign_char({value})"),
                        "a number that isn't a character",
                    ));
                }
                out.make.push(format!("{to} = {value};"));
            }
            Way::Enum(id) => {
                let count = cx.program.enums[*id].cases.len();
                before.push((
                    format!("(uint32_t){value} >= {count}"),
                    "a number that no case has",
                ));
                let name = cx.ty(needs, ty).to_owned();
                out.make
                    .push(format!("{to} = ({}){value};", name.trim_end()));
            }
            Way::Text { optional } => {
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
            Way::Struct(id) => {
                for (i, field) in cx.program.structs[*id].fields.iter().enumerate() {
                    if let Some(way) = self.way(field.ty) {
                        let value = format!("{value}.{}", part(field.name.as_str()));
                        let to = format!("{to}.{}", cx.layouts.field_name(*id, i as u32));
                        self.take(needs, field.ty, &way, &value, &to, out);
                    }
                }
            }
            Way::Maybe(of, inside) => {
                let none = self.none(*of);
                let place = match none {
                    None => format!("{to}.value"),
                    Some(_) => to.to_owned(),
                };
                let mut one = Taken::default();
                self.take(needs, *of, inside, &format!("(*{value})"), &place, &mut one);
                let there = |wrong: String| format!("{value} && ({wrong})");
                let checks = one.before.into_iter();
                before.extend(checks.map(|(wrong, what)| (there(wrong), what)));
                match none {
                    None => out.make.push(format!("{to}.has = {value} != NULL;")),
                    Some(none) => out.make.push(format!("{to} = {none};")),
                }
                out.make
                    .push(format!("if ({value}) {{ {} }}", one.make.join(" ")));
                let refined = one.refined.into_iter();
                out.refined
                    .extend(refined.map(|(count, wrong)| (count, there(wrong))));
            }
            Way::Many(item, inside) => {
                let count = format!("{value}_count");
                before.push((
                    format!("{count} > INT32_MAX"),
                    "a list with more than 2147483647 items",
                ));
                before.push((format!("{count} && !{value}"), "null, and items,"));
                let name = cx.ty(needs, ty).to_owned();
                let (from, place) = (format!("{value}[i]"), format!("{to}->at[i]"));
                let mut one = Taken::default();
                self.take(needs, *item, inside, &from, &place, &mut one);
                let checks = one.before.into_iter();
                out.each
                    .extend(checks.map(|(wrong, what)| (count.clone(), wrong, what)));
                out.make
                    .push(format!("{to} = {name}_new((uint32_t){count});"));
                if matches!(**inside, Way::Plain(_)) {
                    out.make.push(format!(
                        "if ({count}) memcpy({to}->at, {value}, {count} * sizeof *{to}->at), {to}->head.count = (uint32_t){count};"
                    ));
                } else {
                    if self.begins_empty(inside) {
                        let empty = cx.ty(needs, *item).trim_end().to_owned();
                        one.make.insert(0, format!("{place} = ({empty}){{0}};"));
                    }
                    // An empty list is one that everybody has, and nobody writes to.
                    out.make.push(format!(
                        "for (size_t i = 0; i < {count}; i++) {{ {} }}",
                        one.make.join(" ")
                    ));
                    out.make.push(format!(
                        "if ({count}) {to}->head.count = (uint32_t){count};"
                    ));
                }
                let refined = one.refined.into_iter();
                out.refined
                    .extend(refined.map(|(_, wrong)| (Some(count.clone()), wrong)));
            }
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
