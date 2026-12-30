//! Functions of libraries that are written in C. A block becomes a C file of its own, which includes the header and has one small function for each
//! foreign one, so that names of the header can't clash with names of the program. The program calls these through functions that check what
//! comes back. See chapter 18 of the specification.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use mosaic_ir::{
    BinaryOp, Count, EnumId, ExternId, FuncBody, FuncId, LocalId, Memory, OpaqueId, StructId, Ty,
    TyId,
};

use super::Library;
use super::called::FROM_C;
use crate::code::quoted;
use crate::context::Cx;
use crate::file::{File, Pieces};
use crate::items::Needs;
use crate::types::layout::Repr;

/// How a value crosses the border.
#[derive(Clone, Debug)]
pub(crate) enum Wire {
    /// As it is, in this type of C.
    Plain(&'static str),
    /// `const char *`, or null when it is an optional.
    Text { optional: bool },
    /// A pointer to items of this type, and a count.
    Items(&'static str),
    /// The same from C, with a count that is given beside it, or null when it is an optional.
    Copied { item: &'static str, optional: bool },
    /// `void *`
    Handle { of: OpaqueId, optional: bool },
    /// A struct with the same fields.
    Struct(StructId),
    /// `int32_t`: the position of the case, or -1 for a number that no case has, which is `none` for an optional.
    Case { of: EnumId, optional: bool },
    /// A function value of this type: a `void *` that stands for it, next to a function that C calls.
    Called(TyId),
}

/// The types in the header that an `out` parameter can have, when the function in it gives the type of what it points to.
type OutTypes<'a> = &'a dyn Fn(&Wire, &dyn Fn(&Wire, bool) -> String) -> Vec<String>;

/// One foreign function.
pub(super) struct Foreign<'p> {
    library: ExternId,
    pub func: FuncId,
    /// Its name in the library.
    pub name: &'p str,
    /// Whether it is a constant, which stands there without parentheses.
    is_const: bool,
    /// The name of the function that calls it.
    pub link_name: String,
    /// Names, types and how they cross, in the order of the library. The flag says that it is an `out` parameter.
    pub params: Vec<(String, TyId, Wire, bool)>,
    /// The result without `out` parameters.
    pub ret: Option<(TyId, Wire)>,
    /// What is known about the memory behind a value that C gives, by the name of its variable, which is `given` for the result.
    memory: BTreeMap<String, Memory>,
    /// How many handles the call gets that those which it gives keep open.
    pub above: usize,
    /// Which parameters C goes on using. Empty when there are none.
    pub keeps: &'p [bool],
}

impl Foreign<'_> {
    /// How many items are behind a value that C gives.
    pub(super) fn count(&self, value: &str) -> Option<&Count> {
        self.memory.get(value)?.count.as_ref()
    }

    /// Whether the library frees the memory behind a value that C gives.
    pub(super) fn is_freed(&self, value: &str) -> bool {
        let memory = self.memory.get(value);
        memory.is_some_and(|memory| memory.free.is_some())
    }

    /// Statements that free the memory behind values that C gave, after they were copied.
    pub(super) fn frees(&self, place: impl Fn(&str) -> String) -> String {
        let mut out = String::new();
        for (value, memory) in &self.memory {
            if let Some(free) = &memory.free {
                let place = place(value);
                _ = writeln!(out, "  if ({place}) {}({place});", self.free_name(free));
            }
        }
        out
    }

    /// The function that calls one of the library that frees memory.
    fn free_name(&self, free: &str) -> String {
        format!(
            "mos_foreign{}_free_{}",
            self.library.0,
            crate::names::plain(free)
        )
    }

    /// The names of the functions in C that free memory.
    fn all_frees(&self) -> impl Iterator<Item = &str> {
        self.memory
            .values()
            .filter_map(|memory| memory.free.as_deref())
    }

    /// Whether C gets a pointer to a number with 64 bits. Two types of C have as many, and pointers to them don't fit each other.
    fn points_to_64_bits(&self) -> bool {
        self.params.iter().any(|(_, _, wire, is_out)| match wire {
            Wire::Plain(ty) => *is_out && other_64_bits(ty).is_some(),
            Wire::Items(ty) | Wire::Copied { item: ty, .. } => other_64_bits(ty).is_some(),
            _ => false,
        })
    }

    /// Whether the call has the other type with 64 bits in it. Where C gets a function, all types are compared with those in the header.
    fn names_64_bits(&self) -> bool {
        let mut params = self.params.iter();
        let is_called = params.any(|(_, _, wire, _)| matches!(wire, Wire::Called(_)));
        let gives = matches!(self.ret, Some((_, Wire::Copied { item, .. })) if other_64_bits(item).is_some());
        gives || is_called || self.points_to_64_bits() || self.writes_addresses()
    }

    /// Whether C writes an address of memory to a place that it gets.
    fn writes_addresses(&self) -> bool {
        self.params.iter().any(|(_, _, wire, is_out)| {
            *is_out && matches!(wire, Wire::Text { .. } | Wire::Copied { .. })
        })
    }

    /// How everything crosses that it takes and gives.
    fn wires(&self) -> impl Iterator<Item = &Wire> {
        self.params
            .iter()
            .map(|p| &p.2)
            .chain(self.ret.as_ref().map(|r| &r.1))
    }
}

impl<'p> Cx<'p> {
    /// How a type crosses the border to C.
    pub(crate) fn wire(&self, ty: TyId) -> Option<Wire> {
        let base = self.layouts.base(ty);
        Some(match &self.layouts.get(base).repr {
            Repr::Bool => Wire::Plain("bool"),
            Repr::Int(int) => Wire::Plain(match int {
                mosaic_ir::IntTy::I8 => "int8_t",
                mosaic_ir::IntTy::I16 => "int16_t",
                mosaic_ir::IntTy::I32 => "int32_t",
                mosaic_ir::IntTy::I64 => "int64_t",
                mosaic_ir::IntTy::U8 => "uint8_t",
                mosaic_ir::IntTy::U16 => "uint16_t",
                mosaic_ir::IntTy::U32 => "uint32_t",
                mosaic_ir::IntTy::U64 => "uint64_t",
            }),
            Repr::F64 => Wire::Plain("double"),
            Repr::F32 => Wire::Plain("float"),
            Repr::Char | Repr::Color => Wire::Plain("uint32_t"),
            Repr::Str => Wire::Text { optional: false },
            Repr::Foreign(of) => Wire::Handle {
                of: *of,
                optional: false,
            },
            Repr::OptPointer(of) => match &self.layouts.get(*of).repr {
                Repr::Str => Wire::Text { optional: true },
                Repr::Foreign(of) => Wire::Handle {
                    of: *of,
                    optional: true,
                },
                _ => return None,
            },
            Repr::List(of) => match self.wire(*of)? {
                Wire::Plain(ty) => Wire::Items(ty),
                _ => return None,
            },
            Repr::Case { .. } | Repr::OptCase { .. } => {
                let (of, optional) = match self.program.types.get(base) {
                    Ty::Optional(of) => (self.layouts.base(*of), true),
                    _ => (base, false),
                };
                match self.program.types.get(of) {
                    Ty::Enum(of, _) if self.program.enums[*of].foreign.is_some() => {
                        Wire::Case { of: *of, optional }
                    }
                    _ => return None,
                }
            }
            Repr::Struct(id) => {
                for field in &self.program.structs[*id].fields {
                    self.wire(field.ty)
                        .filter(|w| !matches!(w, Wire::Items(_)))?;
                }
                Wire::Struct(*id)
            }
            _ => return None,
        })
    }

    /// How something crosses that C gives. A list needs a count.
    fn given_wire(&self, ty: TyId, memory: Option<&Memory>) -> Option<Wire> {
        let base = self.layouts.base(ty);
        let (list, optional) = match self.layouts.get(base).repr {
            Repr::OptPointer(of) => (of, true),
            _ => (base, false),
        };
        let Repr::List(of) = self.layouts.get(list).repr else {
            return self.wire(ty);
        };
        memory?.count.as_ref()?;
        match self.wire(of)? {
            Wire::Plain(item) => Some(Wire::Copied { item, optional }),
            _ => None,
        }
    }

    /// The signature of a function for C. `None` when it has a type that C can't get.
    pub(super) fn foreign(&self, library: ExternId, index: u32) -> Option<Foreign<'p>> {
        let program = self.program;
        let entry = &program.externs[library].funcs[index as usize];
        let func = &program.funcs[entry.func];
        let outs = entry.outs.iter().filter(|out| **out).count();
        let name = entry.foreign.as_deref().unwrap_or(func.name.as_str());
        // The parts of the result: the one of the function, then the `out` parameters.
        let is_none = |ty: TyId| self.is_unit(ty) || self.is_never(ty);
        let parts: Vec<TyId> = match program.types.get(func.ret) {
            Ty::Tuple(parts) if outs > 0 => parts.to_vec(),
            _ if is_none(func.ret) => Vec::new(),
            _ => vec![func.ret],
        };
        let has_ret = parts.len() > outs;
        let ret = if has_ret {
            Some((parts[0], self.given_wire(parts[0], entry.memory.first())?))
        } else {
            None
        };
        let mut memory = BTreeMap::new();
        if has_ret && let Some(known) = entry.memory.first() {
            memory.insert("given".to_owned(), known.clone());
        }
        let mut known = entry.memory.iter().skip(usize::from(has_ret));
        let mut given = (0..func.params).map(|p| &func.locals[LocalId(func.captures + p)]);
        let mut out_types = parts.iter().skip(usize::from(has_ret));
        let mut params = Vec::new();
        let count = entry.outs.len().max(func.params as usize + outs);
        for p in 0..count {
            let is_out = entry.outs.get(p).copied().unwrap_or(false);
            let (name, ty) = if is_out {
                ("", *out_types.next()?)
            } else {
                given.next().map(|l| (l.name.as_str(), l.ty))?
            };
            let name = crate::names::plain(if name.is_empty() { "x" } else { name });
            let name = format!("{name}_{p}");
            let wire = if is_out {
                let known = known.next();
                memory.extend(known.map(|known| (name.clone(), known.clone())));
                self.given_wire(ty, known)?
            } else {
                self.wire(ty).or_else(|| self.called_wire(ty))?
            };
            params.push((name, ty, wire, is_out));
        }
        Some(Foreign {
            library,
            func: entry.func,
            name,
            is_const: entry.is_const,
            link_name: format!(
                "mos_foreign{}_{}",
                library.0,
                crate::names::plain(func.name.as_str())
            ),
            params,
            ret,
            memory,
            above: 0,
            keeps: &entry.keeps,
        })
    }

    /// The struct that crosses the border.
    fn wire_name(&self, id: StructId) -> String {
        format!(
            "mos_foreign_{}",
            crate::names::plain(self.program.structs[id].name.as_str())
        )
    }

    pub(crate) fn wire_ty(&self, wire: &Wire) -> String {
        match wire {
            Wire::Plain(ty) => format!("{ty} "),
            Wire::Text { .. } => "const char *".into(),
            Wire::Items(ty) | Wire::Copied { item: ty, .. } => format!("const {ty} *"),
            Wire::Handle { .. } | Wire::Called(_) => "void *".into(),
            Wire::Struct(id) => format!("{} ", self.wire_name(*id)),
            Wire::Case { .. } => "int32_t ".into(),
        }
    }

    /// The type of an enum in C.
    pub(super) fn case_ty(&self, of: EnumId) -> &str {
        let foreign = self.program.enums[of].foreign.as_ref();
        foreign.map_or("int", |foreign| &foreign.ty)
    }

    /// The enums that cross, also in structs.
    fn enums_of(&self, wire: &Wire, found: &mut BTreeSet<EnumId>) {
        match wire {
            Wire::Case { of, .. } => _ = found.insert(*of),
            Wire::Called(ty) => {
                for wire in self.called_parts(*ty).0 {
                    self.enums_of(&wire, found);
                }
            }
            Wire::Struct(id) => {
                for field in &self.program.structs[*id].fields {
                    if let Some(wire) = self.wire(field.ty) {
                        self.enums_of(&wire, found);
                    }
                }
            }
            _ => {}
        }
    }

    /// Two functions that turn the position of a case into its number and back. Only the header knows the numbers. Two names can have the same
    /// one: then the first case has it. The assertions before them only hold for constants whose number the type has.
    fn case_text(&self, id: ExternId, of: EnumId) -> String {
        let declared = &self.program.enums[of];
        let Some(foreign) = &declared.foreign else {
            return String::new();
        };
        let (ty, at) = (&foreign.ty, of.0);
        let mut text = String::new();
        if let Some((_, line)) = self.line(declared.span)
            && let Some(path) = self.extern_file(id)
        {
            _ = writeln!(text, "#line {line} {}", quoted(&path));
        }
        for name in &foreign.names {
            let message = quoted(&format!("`{name}` is no constant that fits in `{ty}`"));
            _ = write!(
                text,
                "_Static_assert(__builtin_constant_p({name}) && (__typeof__({name}))({ty})({name}) == ({name}), {message}); "
            );
        }
        _ = write!(
            text,
            "__attribute__((unused)) static {ty} mos_case{at}_to(int32_t which) {{ switch (which) {{"
        );
        let last = foreign.names.len().saturating_sub(1);
        for (i, name) in foreign.names.iter().enumerate() {
            let label = match i == last {
                true => "default:".to_owned(),
                false => format!("case {i}:"),
            };
            _ = write!(text, " {label} return ({ty})({name});");
        }
        _ = write!(
            text,
            " }} }}\n__attribute__((unused)) static int32_t mos_case{at}_from({ty} value) {{"
        );
        for (i, name) in foreign.names.iter().enumerate() {
            _ = write!(text, " if (value == ({ty})({name})) return {i};");
        }
        text.push_str(" return -1; }\n");
        text
    }

    /// Declares the structs that a function needs, each once.
    fn wire_structs(&self, wires: &[&Wire], done: &mut Vec<StructId>, out: &mut String) {
        for wire in wires {
            let Wire::Struct(id) = wire else { continue };
            if done.contains(id) {
                continue;
            }
            let fields: Vec<_> = self.program.structs[*id]
                .fields
                .iter()
                .filter_map(|f| self.wire(f.ty))
                .collect();
            self.wire_structs(&fields.iter().collect::<Vec<_>>(), done, out);
            done.push(*id);
            _ = writeln!(out, "typedef struct {} {{", self.wire_name(*id));
            for (field, wire) in fields.iter().enumerate() {
                _ = writeln!(
                    out,
                    "  {}{};",
                    self.wire_ty(wire),
                    self.layouts.field_name(*id, field as u32)
                );
            }
            _ = writeln!(out, "}} {};", self.wire_name(*id));
        }
    }

    /// Whether C can get everything that a function takes and gives.
    pub(super) fn fits_c(&self, library: ExternId, index: u32) -> bool {
        self.foreign(library, index).is_some()
    }

    /// The first line of the function that calls a foreign one.
    fn link_head(&self, foreign: &Foreign) -> String {
        let mut params = Vec::new();
        for (name, _, wire, is_out) in &foreign.params {
            let ty = self.wire_ty(wire);
            params.push(match wire {
                Wire::Struct(_) if !is_out => format!("const {ty}*{name}"),
                _ if *is_out => format!("{ty}*{name}"),
                _ => format!("{ty}{name}"),
            });
            if matches!(wire, Wire::Items(_)) {
                params.push(format!("uint32_t {name}_count"));
            }
            if foreign.count(name).is_some() {
                params.push(format!("int64_t *{name}_count"));
            }
        }
        if foreign.count("given").is_some() {
            params.push("int64_t *given_count".into());
        }
        let ret = match &foreign.ret {
            Some((_, wire @ Wire::Struct(_))) => {
                params.push(format!("{}*result", self.wire_ty(wire)));
                "void ".into()
            }
            Some((_, wire)) => self.wire_ty(wire),
            None => "void ".into(),
        };
        if params.is_empty() {
            params.push("void".into());
        }
        format!("{ret}{}({})", foreign.link_name, params.join(", "))
    }

    /// The function that closes a handle: its place, and the name of the one that calls it.
    pub(crate) fn close_name(&self, of: OpaqueId) -> Option<(ExternId, u32, String)> {
        self.handle_name(of, self.program.opaques[of].close?, "close")
    }

    /// The same for the function that ends calls with a handle.
    pub(crate) fn cancel_name(&self, of: OpaqueId) -> Option<(ExternId, u32, String)> {
        self.handle_name(of, self.program.opaques[of].cancel?, "cancel")
    }

    fn handle_name(
        &self,
        of: OpaqueId,
        func: FuncId,
        what: &str,
    ) -> Option<(ExternId, u32, String)> {
        let FuncBody::Extern(library, index) = self.program.funcs[func].body else {
            return None;
        };
        let start = if self.is_linked(library) {
            "rust"
        } else {
            "foreign"
        };
        let name = crate::names::plain(self.program.opaques[of].name.as_str());
        let name = format!("mos_{start}{}_{what}_{name}", library.0);
        Some((library, index, name))
    }

    /// The functions for a type of handles.
    pub(super) fn handle_names(&self, of: OpaqueId) -> Vec<(ExternId, u32, String)> {
        let names = [self.close_name(of), self.cancel_name(of)];
        names.into_iter().flatten().collect()
    }

    /// Turns a value of the program into one for the library. `call` is the `mos_foreign_call` that gets the handles, for an async function.
    pub(super) fn to_wire(&self, wire: &Wire, value: &str, call: Option<&str>) -> String {
        let get = || {
            call.map_or_else(
                || format!("mos_foreign_get({value}, at)"),
                |call| format!("mos_foreign_lend({value}, {call}, at)"),
            )
        };
        match wire {
            Wire::Plain(_) | Wire::Case { .. } | Wire::Called(_) => value.to_owned(),
            Wire::Text { optional: false } => format!("mos_foreign_text({value}, at)"),
            Wire::Text { optional: true } => {
                format!("{value} ? mos_foreign_text({value}, at) : NULL")
            }
            Wire::Items(_) | Wire::Copied { .. } => format!("{value}->at"),
            Wire::Handle {
                optional: false, ..
            } => get(),
            Wire::Handle { optional: true, .. } => {
                format!("{value} ? {} : NULL", get())
            }
            Wire::Struct(id) => {
                let name = self.wire_name(*id);
                let fields: Vec<_> = self.program.structs[*id]
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        let place = format!("{value}.{}", self.layouts.field_name(*id, i as u32));
                        self.wire(f.ty)
                            .map_or(place.clone(), |w| self.to_wire(&w, &place, call))
                    })
                    .collect();
                format!("({name}){{{}}}", fields.join(", "))
            }
        }
    }

    /// Statements that check a value of the library and store it in `to`.
    pub(super) fn take_wire(
        &self,
        needs: &mut Needs,
        foreign: &Foreign,
        ty: TyId,
        wire: &Wire,
        value: &str,
        to: &str,
    ) -> String {
        let mut out = String::new();
        let shown = match self.program.types.get(ty) {
            Ty::Refined(id) => self.program.refined[*id].name.as_str().to_owned(),
            _ => mosaic_ir::print::ty(self.program, ty).to_string(),
        };
        let stop = |what: &str| {
            format!(
                "mos_stop_result({}, {}, {}, at);",
                quoted(self.program.funcs[foreign.func].name.as_str()),
                quoted(what),
                quoted(&shown)
            )
        };
        match wire {
            Wire::Plain(_) => {
                if matches!(self.layouts.get(ty).repr, Repr::Char) {
                    _ = writeln!(
                        out,
                        "  if (!mos_foreign_char({value})) {}",
                        stop("a number that isn't a character")
                    );
                }
                _ = writeln!(out, "  {to} = {value};");
            }
            Wire::Text { optional } | Wire::Copied { optional, .. }
                if foreign.count(value).is_some() =>
            {
                let copy = match wire {
                    Wire::Copied { .. } => format!(
                        "({})mos_foreign_list({value}, {value}_count, sizeof *{value})",
                        self.layouts.name(ty)
                    ),
                    _ => format!("mos_foreign_counted({value}, {value}_count)"),
                };
                _ = writeln!(out, "  if ({value}_count < 0) {}", stop("a negative count"));
                if *optional {
                    _ = writeln!(out, "  {to} = {value} ? {copy} : NULL;");
                } else {
                    // Nothing can be anywhere.
                    _ = writeln!(
                        out,
                        "  if (!{value} && {value}_count) {}\n  {to} = {copy};",
                        stop("null")
                    );
                }
            }
            Wire::Text { optional } => {
                if *optional {
                    _ = writeln!(
                        out,
                        "  {to} = {value} ? mos_foreign_string({value}) : NULL;"
                    );
                } else {
                    _ = writeln!(
                        out,
                        "  if (!{value}) {}\n  {to} = mos_foreign_string({value});",
                        stop("null")
                    );
                }
            }
            Wire::Handle { of, optional } => {
                let close = self
                    .close_name(*of)
                    .map_or("NULL".to_owned(), |(_, _, name)| name);
                let new = match foreign.above {
                    0 => format!("mos_foreign_new({value}, {close})"),
                    count => format!("mos_foreign_from({value}, {close}, mos_above, {count})"),
                };
                let new = match self.cancel_name(*of) {
                    Some((_, _, cancel)) => format!("mos_foreign_with({new}, {cancel})"),
                    None => new,
                };
                if *optional {
                    _ = writeln!(out, "  {to} = {value} ? {new} : NULL;");
                } else {
                    _ = writeln!(out, "  if (!{value}) {}\n  {to} = {new};", stop("null"));
                }
            }
            Wire::Struct(id) => {
                for (i, field) in self.program.structs[*id].fields.iter().enumerate() {
                    let name = self.layouts.field_name(*id, i as u32);
                    if let Some(wire) = self.wire(field.ty) {
                        let (value, to) = (format!("{value}.{name}"), format!("{to}.{name}"));
                        out += &self.take_wire(needs, foreign, field.ty, &wire, &value, &to);
                    }
                }
            }
            Wire::Case { optional, .. } => {
                let name = self.layouts.name(ty);
                if *optional {
                    let none = self.none(ty);
                    _ = writeln!(out, "  {to} = {value} < 0 ? {none} : ({name}){value};");
                } else {
                    let stop = stop("a number that no case has");
                    _ = writeln!(out, "  if ({value} < 0) {stop}\n  {to} = ({name}){value};");
                }
            }
            Wire::Items(_) | Wire::Copied { .. } | Wire::Called(_) => {}
        }
        if let Ty::Refined(id) = *self.program.types.get(ty) {
            let test = self.accepts(needs, id, to);
            _ = writeln!(out, "  if (!{test}) {}", stop("a value"));
        }
        out
    }

    /// The function that the program calls: gives the arguments the form that C wants, and checks the result.
    pub(super) fn define_c(&self, out: &mut Pieces, func: FuncId, library: ExternId, index: u32) {
        let Some(mut foreign) = self.foreign(library, index) else {
            return;
        };
        if self.program.funcs[func].is_async {
            self.define_c_later(out, func, &mut foreign);
            return self.use_c(out, library, index, &foreign);
        }
        let above = self.above(&mut foreign, func, |name, ty| self.value_of(name, ty));
        let f = &self.program.funcs[func];
        let mut needs = Needs::default();
        let ret = self.result_ty(&mut needs, f.ret);
        self.declare_c(out, &foreign);
        let mut params = Vec::new();
        let (mut body, mut args, mut after) = (String::new(), Vec::new(), String::new());
        // What the call leaves behind, and the values that it gives.
        let (mut end, mut given) = (String::new(), Vec::new());
        let ret_name = self.layouts.name(f.ret).to_owned();
        let parts =
            foreign.params.iter().filter(|p| p.3).count() + usize::from(foreign.ret.is_some());
        let part = |i: usize| {
            if parts == 1 {
                "result".to_owned()
            } else {
                format!("result._{i}")
            }
        };
        let mut next = usize::from(foreign.ret.is_some());
        for (p, (name, ty, wire, is_out)) in foreign.params.iter().enumerate() {
            let wire_ty = self.wire_ty(wire);
            if *is_out {
                _ = writeln!(
                    body,
                    "  {wire_ty}{name} = {};",
                    if matches!(wire, Wire::Struct(_)) {
                        "{0}"
                    } else {
                        "0"
                    }
                );
                args.push(format!("&{name}"));
                if foreign.count(name).is_some() {
                    _ = writeln!(body, "  int64_t {name}_count = 0;");
                    args.push(format!("&{name}_count"));
                }
                after += &self.take_wire(&mut needs, &foreign, *ty, wire, name, &part(next));
                given.push((wire, part(next)));
                next += 1;
                continue;
            }
            params.push(format!("{}{name}", self.param_ty(&mut needs, *ty)));
            let value = self.value_of(name, *ty);
            if self.is_closed_by(func, wire) {
                args.push(format!("mos_foreign_take({value}, at)"));
                _ = writeln!(end, "  mos_foreign_closed({value});");
                continue;
            }
            match wire {
                Wire::Called(of) => {
                    let new = self.new_called(&mut needs, func, *of, &value, foreign.is_kept(p));
                    _ = writeln!(body, "  mos_callback *{name}_c = {new};");
                    args.push(format!("mos_callback_number({name}_c)"));
                    _ = writeln!(end, "  mos_callback_over({name}_c);");
                }
                Wire::Plain(_) | Wire::Case { .. } => args.push(value),
                Wire::Items(_) => {
                    args.extend([format!("{value}->at"), format!("{value}->head.count")])
                }
                // One that stops has to do so before the function is called.
                _ => {
                    _ = writeln!(
                        body,
                        "  {wire_ty}{name}_c = {};",
                        self.to_wire(wire, &value, None)
                    );
                    args.push(if matches!(wire, Wire::Struct(_)) {
                        format!("&{name}_c")
                    } else {
                        format!("{name}_c")
                    });
                }
            }
        }
        params.push("mos_at at".into());
        if foreign.count("given").is_some() {
            _ = writeln!(body, "  int64_t given_count = 0;");
            args.push("&given_count".into());
        }
        let mut call = String::new();
        match &foreign.ret {
            Some((ty, wire @ Wire::Struct(_))) => {
                _ = writeln!(body, "  {}given;", self.wire_ty(wire));
                args.push("&given".into());
                _ = writeln!(call, "  {}({});", foreign.link_name, args.join(", "));
                let first = self.take_wire(&mut needs, &foreign, *ty, wire, "given", &part(0));
                after.insert_str(0, &first);
                given.push((wire, part(0)));
            }
            Some((ty, wire)) => {
                _ = writeln!(
                    call,
                    "  {}given = {}({});",
                    self.wire_ty(wire),
                    foreign.link_name,
                    args.join(", ")
                );
                let first = self.take_wire(&mut needs, &foreign, *ty, wire, "given", &part(0));
                after.insert_str(0, &first);
                given.push((wire, part(0)));
            }
            None => _ = writeln!(call, "  {}({});", foreign.link_name, args.join(", ")),
        }
        let mut text = format!(
            "static {ret}{}({}) {{\n  MOS_UNUSED(at);\n{body}{call}",
            self.funcs[func],
            params.join(", ")
        );
        after += &foreign.frees(str::to_owned);
        let place = |name: &str, ty| self.value_of(name, ty);
        let callback = |name: &str| format!("{name}_c");
        end.insert_str(0, &self.holds(&foreign, func, &given, place, callback));
        if parts > 0 {
            _ = write!(
                text,
                "  {ret_name} result;\n{above}{after}{end}  return result;\n"
            );
        } else {
            text += &end;
        }
        text.push_str("}\n");
        out.need_all(self, &needs);
        out.push_function(&text);
        self.use_c(out, library, index, &foreign);
    }

    /// Declares what is in the file for the library: the function, its types, and what closes its handles.
    pub(super) fn declare_c(&self, out: &mut Pieces, foreign: &Foreign) {
        let mut text = String::new();
        let wires: Vec<&Wire> = foreign.wires().collect();
        self.wire_structs(&wires, out.wires(), &mut text);
        _ = writeln!(text, "{};", self.link_head(foreign));
        for of in self.handles_of(foreign) {
            for (_, _, name) in self.handle_names(of) {
                if out.declare_foreign(&name) {
                    _ = writeln!(text, "void {name}(void *handle);");
                }
            }
        }
        for free in foreign.all_frees() {
            let free = foreign.free_name(free);
            if out.declare_foreign(&free) {
                _ = writeln!(text, "void {free}(const void *memory);");
            }
        }
        out.push(&text);
    }

    /// Notes what the file for the library has to have.
    fn use_c(&self, out: &mut Pieces, library: ExternId, index: u32, foreign: &Foreign) {
        out.use_foreign(library, index);
        for of in self.handles_of(foreign) {
            for (library, index, _) in self.handle_names(of) {
                out.use_foreign(library, index);
            }
        }
    }

    /// The types of all handles that a function takes or gives, also inside of structs.
    fn handles_of(&self, foreign: &Foreign) -> Vec<OpaqueId> {
        let mut inside = Vec::new();
        for wire in foreign.wires() {
            self.inside(wire, "", &mut inside);
        }
        let of = |(wire, _): (Wire, String)| match wire {
            Wire::Handle { of, .. } => Some(of),
            _ => None,
        };
        inside.into_iter().filter_map(of).collect()
    }

    /// Finds the handles that a call gets, if it gives one: that keeps them open. `place` tells where an argument is, and what comes back is
    /// a statement that lists them as `mos_above`.
    pub(super) fn above(
        &self,
        foreign: &mut Foreign,
        func: FuncId,
        place: impl Fn(&str, TyId) -> String,
    ) -> String {
        let is_handle = |(wire, _): &(Wire, String)| matches!(wire, Wire::Handle { .. });
        let mut gives = Vec::new();
        let mut given = Vec::new();
        if let Some((_, wire)) = &foreign.ret {
            self.inside(wire, "", &mut gives);
        }
        for (name, ty, wire, is_out) in &foreign.params {
            if *is_out {
                self.inside(wire, "", &mut gives);
            } else if !self.is_closed_by(func, wire) {
                self.inside(wire, &place(name, *ty), &mut given);
            }
        }
        given.retain(is_handle);
        if given.is_empty() || !gives.iter().any(is_handle) {
            return String::new();
        }
        foreign.above = given.len();
        let given: Vec<String> = given.into_iter().map(|(_, place)| place).collect();
        format!(
            "  const mos_foreign mos_above[] = {{{}}};\n",
            given.join(", ")
        )
    }

    /// The value of a parameter. Large ones come as a pointer.
    pub(super) fn value_of(&self, name: &str, ty: TyId) -> String {
        if self.layouts.get(ty).by_pointer() {
            format!("(*{name})")
        } else {
            name.to_owned()
        }
    }

    /// Whether a function is the one that closes the handles of a type.
    pub(super) fn is_closed_by(&self, func: FuncId, wire: &Wire) -> bool {
        matches!(wire, Wire::Handle { of, optional: false } if self.program.opaques[*of].close == Some(func))
    }

    /// The memory and handles in a value of a library, with their places.
    pub(crate) fn inside(&self, wire: &Wire, place: &str, found: &mut Vec<(Wire, String)>) {
        match wire {
            Wire::Struct(id) => {
                for (i, field) in self.program.structs[*id].fields.iter().enumerate() {
                    if let Some(wire) = self.wire(field.ty) {
                        let name = self.layouts.field_name(*id, i as u32);
                        self.inside(&wire, &format!("{place}.{name}"), found);
                    }
                }
            }
            Wire::Text { .. } | Wire::Copied { .. } | Wire::Handle { .. } => {
                found.push((wire.clone(), place.to_owned()));
            }
            Wire::Plain(_) | Wire::Items(_) | Wire::Case { .. } | Wire::Called(_) => {}
        }
    }

    /// The C file that calls a library.
    pub(super) fn c_library(&self, id: ExternId, funcs: &BTreeSet<u32>) -> Library {
        let library = &self.program.externs[id];
        let own = self.extern_file(id);
        let local = self.local_path(id);
        let mut text = format!(
            "// Made by the Mosaic compiler: calls of the functions of {}.\n#include <limits.h>\n#include <stdbool.h>\n#include <stdint.h>\n#include <string.h>\n\n#include {}\n\n{WARNINGS}\n",
            library.source,
            local
                .as_ref()
                .map_or_else(|| format!("<{}>", library.source), |path| quoted(path)),
        );
        let all: Vec<Foreign> = funcs
            .iter()
            .filter_map(|index| self.foreign(id, *index))
            .collect();
        let mut done = Vec::new();
        for foreign in &all {
            self.wire_structs(&foreign.wires().collect::<Vec<_>>(), &mut done, &mut text);
        }
        let mut enums = BTreeSet::new();
        for wire in all.iter().flat_map(Foreign::wires) {
            self.enums_of(wire, &mut enums);
        }
        for of in enums {
            text.push_str(&self.case_text(id, of));
        }
        if all.iter().any(|foreign| foreign.names_64_bits()) {
            _ = writeln!(text, "{OTHER_64_BITS}");
        }
        let counts = |foreign: &Foreign| {
            let mut memory = foreign.memory.values();
            memory.any(|memory| matches!(memory.count, Some(Count::Binary(..))))
        };
        if all.iter().any(counts) {
            _ = writeln!(text, "{COUNTED}");
        }
        if all.iter().any(Foreign::has_called) {
            _ = writeln!(text, "{FROM_C}");
        }
        for foreign in &all {
            if foreign.points_to_64_bits() {
                text.push_str(&self.which_64_bits(foreign));
            }
            if foreign.writes_addresses() {
                text.push_str(&self.no_buffers(foreign));
            }
            let (functions, asks) = self.called_text(foreign);
            text.push_str(&functions);
            if let Some((_, line)) = self.line(self.program.funcs[foreign.func].span)
                && let Some(path) = &own
            {
                _ = writeln!(text, "#line {line} {}", quoted(path));
            }
            text.push_str(&asks);
            text.push_str(&self.link_text(foreign));
        }
        let mut freed = BTreeSet::new();
        for foreign in &all {
            for free in foreign
                .all_frees()
                .filter(|free| freed.insert((*free).to_owned()))
            {
                let name = foreign.free_name(free);
                _ = writeln!(
                    text,
                    "void {name}(const void *memory);\nvoid {name}(const void *memory) {{ (void){free}((void *)(uintptr_t)memory); }}"
                );
            }
        }
        let opaques = self.program.opaques.iter_enumerated();
        let names = opaques.flat_map(|(of, opaque)| {
            let names = self.handle_names(of).into_iter();
            names.map(move |name| (opaque, name))
        });
        for (opaque, (library, index, name)) in names {
            if library == id && funcs.contains(&index) {
                let run = self.program.externs[id].funcs[index as usize]
                    .foreign
                    .as_deref()
                    .unwrap_or(
                        self.program.funcs[self.program.externs[id].funcs[index as usize].func]
                            .name
                            .as_str(),
                    );
                _ = writeln!(
                    text,
                    "void {name}(void *handle);\nvoid {name}(void *handle) {{ (void){run}(({})handle); }}",
                    opaque.foreign.as_deref().unwrap_or("void *")
                );
            }
        }
        self.library_with(
            id,
            funcs,
            File {
                name: format!("foreign_{}.c", id.0),
                text,
            },
        )
    }

    /// The type of a handle in C.
    pub(super) fn foreign_ty(&self, of: OpaqueId) -> String {
        let foreign = self.program.opaques[of].foreign.clone();
        foreign.unwrap_or_else(|| "void *".into())
    }

    /// The types that a function can have in the header when `out` gives those of an `out` parameter, of which any can be there.
    fn types_in_header(&self, foreign: &Foreign, out: OutTypes<'_>) -> Vec<String> {
        let has_count = foreign.params.iter().any(|p| matches!(p.2, Wire::Items(_)));
        let ty = |wire: &Wire, is_other: bool| match wire {
            Wire::Plain(ty) => other_64_bits(ty).filter(|_| is_other).unwrap_or(*ty).into(),
            Wire::Text { .. } => "const char *".into(),
            Wire::Items(ty) | Wire::Copied { item: ty, .. } => {
                format!("const {} *", other_64_bits(ty).unwrap_or(*ty))
            }
            Wire::Handle { of, .. } => self.foreign_ty(*of),
            Wire::Struct(id) => self.program.structs[*id].name.as_str().to_owned(),
            Wire::Case { of, .. } => self.case_ty(*of).to_owned(),
            Wire::Called(_) => "void *".into(),
        };
        let mut fits: Vec<String> = Vec::new();
        for count in &COUNTS[..if has_count { COUNTS.len() } else { 1 }] {
            // Those that aren't behind a pointer may have either type.
            for is_other in [true, false] {
                let mut all = vec![Vec::new()];
                for (_, _, wire, is_out) in &foreign.params {
                    let mut next = match wire {
                        _ if *is_out => out(wire, &ty),
                        Wire::Called(_) => self.forms(wire, false),
                        _ => vec![ty(wire, is_other)],
                    };
                    if matches!(wire, Wire::Items(_)) {
                        next[0] = format!("{}, {count}", next[0]);
                    }
                    all = all
                        .iter()
                        .flat_map(|before: &Vec<String>| {
                            next.iter()
                                .map(|next| [&before[..], std::slice::from_ref(next)].concat())
                        })
                        .collect();
                }
                let ret = match &foreign.ret {
                    None => vec!["void".to_owned()],
                    Some((_, wire @ (Wire::Text { .. } | Wire::Copied { .. }))) => {
                        behind(wire).to_vec()
                    }
                    Some((_, wire)) => vec![ty(wire, is_other)],
                };
                for (ret, params) in ret.iter().flat_map(|ret| all.iter().map(move |p| (ret, p))) {
                    let fit = format!("{ret} (*)({})", params.join(", "));
                    if !fits.contains(&fit) {
                        fits.push(fit);
                    }
                }
            }
        }
        fits
    }

    /// A macro that gives the first of two types if the header has the other type with 64 bits behind the pointers of a function, and else the
    /// second one. C can't name the type of a parameter, but it can compare the type of the whole function with one that is written down. If
    /// neither fits, the call is what doesn't compile.
    fn which_64_bits(&self, foreign: &Foreign) -> String {
        let fits = self.types_in_header(foreign, &|wire, ty| match wire {
            Wire::Text { .. } | Wire::Copied { .. } => {
                behind(wire).iter().map(|ty| format!("{ty}*")).collect()
            }
            _ => vec![format!("{} *", ty(wire, true))],
        });
        let (name, link) = (foreign.name, &foreign.link_name);
        let fits: String = fits
            .iter()
            .map(|all| format!("  {all}: (other)0, \\\n"))
            .collect();
        format!(
            "#if LONG_MAX > 0x7fffffff\n#define {link}_64(other, own) _Generic(&{name}, \\\n{fits}  default: (own)0)\n#else\n#define {link}_64(other, own) (own)0\n#endif\n"
        )
    }

    /// Finds functions that fill memory of the caller, where the program expects an address of memory from them. The address of a pointer goes to
    /// C as `void *`, because it can point to `char *` or `const char *`, so the compiler says nothing about it.
    fn no_buffers(&self, foreign: &Foreign) -> String {
        let wrong = self.types_in_header(foreign, &|wire, ty| match wire {
            Wire::Text { .. } | Wire::Copied { .. } => {
                let ty = |ty: &&String| !ty.starts_with("const");
                behind(wire).iter().filter(ty).cloned().collect()
            }
            _ => vec![
                format!("{} *", ty(wire, true)),
                format!("{} *", ty(wire, false)),
            ],
        });
        let wrong: String = wrong.iter().map(|all| format!("{all}: 0, ")).collect();
        format!(
            "_Static_assert(_Generic(&{0}, {wrong}default: 1), \"`{0}` fills memory that it gets, but `out` is for one that gives the address of its own\");\n",
            foreign.name
        )
    }

    /// A count as an expression of C, in the function that has called the foreign one.
    fn count_text(&self, foreign: &Foreign, count: &Count) -> String {
        match count {
            Count::Binary(op, a, b) => {
                let op = match op {
                    BinaryOp::Add => '+',
                    BinaryOp::Sub => '-',
                    BinaryOp::Mul => '*',
                    _ => '/',
                };
                let (a, b) = (self.count_text(foreign, a), self.count_text(foreign, b));
                format!("mos_count('{op}', {a}, {b})")
            }
            Count::Call(name, args) => {
                let args: Vec<_> = args
                    .iter()
                    .map(|arg| self.count_part(foreign, arg))
                    .collect();
                format!("(int64_t){name}({})", args.join(", "))
            }
            _ => format!("(int64_t){}", self.count_part(foreign, count)),
        }
    }

    /// A part of a count, with the type that it has in C.
    fn count_part(&self, foreign: &Foreign, count: &Count) -> String {
        match count {
            Count::Param(at) => {
                let (name, _, wire, is_out) = &foreign.params[*at as usize];
                match wire {
                    _ if *is_out => format!("*{name}"),
                    Wire::Handle { of, .. } => format!("({}){name}", self.foreign_ty(*of)),
                    _ => name.clone(),
                }
            }
            Count::Items(at) => format!("({}_count & 0x7fffffff)", foreign.params[*at as usize].0),
            Count::Number(n) if i32::try_from(*n).is_ok() => n.to_string(),
            Count::Number(n) => format!("INT64_C({n})"),
            Count::Const(name) => name.clone(),
            Count::Binary(..) | Count::Call(..) => self.count_text(foreign, count),
        }
    }

    /// The function that calls a foreign one with its own types.
    fn link_text(&self, foreign: &Foreign) -> String {
        let head = self.link_head(foreign);
        let mut text = format!("{head};\n{head} {{\n");
        let foreign_ty = |of: OpaqueId| self.foreign_ty(of);
        let own_64_bits = |own: &str| {
            let other = other_64_bits(own)?;
            Some(format!(
                "__typeof__({}_64({other}, {own}))",
                foreign.link_name
            ))
        };
        let (mut args, mut after) = (Vec::new(), String::new());
        for (name, _, wire, is_out) in &foreign.params {
            match wire {
                Wire::Handle { of, .. } if *is_out => {
                    _ = writeln!(text, "  {} {name}_c = 0;", foreign_ty(*of));
                    args.push(format!("&{name}_c"));
                    _ = writeln!(after, "  *{name} = (void *){name}_c;");
                }
                Wire::Handle { of, .. } => args.push(format!("({}){name}", foreign_ty(*of))),
                Wire::Struct(id) => {
                    let c_name = self.program.structs[*id].name.as_str();
                    if *is_out {
                        _ = writeln!(
                            text,
                            "  {c_name} {name}_c;\n  memset(&{name}_c, 0, sizeof {name}_c);"
                        );
                        args.push(format!("&{name}_c"));
                        self.copy_fields(
                            *id,
                            &format!("{name}->"),
                            &format!("{name}_c."),
                            &mut after,
                            false,
                        );
                    } else {
                        _ = writeln!(text, "  {c_name} {name}_c;");
                        self.copy_fields(
                            *id,
                            &format!("{name}_c."),
                            &format!("{name}->"),
                            &mut text,
                            true,
                        );
                        args.push(format!("{name}_c"));
                    }
                }
                Wire::Case { of, .. } if *is_out => {
                    let ty = self.case_ty(*of);
                    _ = writeln!(text, "  {ty} {name}_c = ({ty})0;");
                    args.push(format!("&{name}_c"));
                    _ = writeln!(after, "  *{name} = mos_case{}_from({name}_c);", of.0);
                }
                Wire::Case { of, .. } => args.push(format!("mos_case{}_to({name})", of.0)),
                Wire::Plain(ty) if *is_out && other_64_bits(ty).is_some() => {
                    let ty = own_64_bits(ty).unwrap_or_default();
                    _ = writeln!(text, "  {ty} {name}_c = 0;");
                    args.push(format!("&{name}_c"));
                    _ = writeln!(after, "  *{name} = {name}_c;");
                }
                Wire::Text { .. } if *is_out => {
                    _ = writeln!(text, "  char *{name}_c = 0;");
                    args.push(format!("(void *)&{name}_c"));
                    _ = writeln!(after, "  *{name} = {name}_c;");
                }
                Wire::Copied { item, .. } => {
                    let item = own_64_bits(item).unwrap_or_else(|| (*item).to_owned());
                    _ = writeln!(text, "  {item} *{name}_c = 0;");
                    args.push(format!("(void *)&{name}_c"));
                    _ = writeln!(after, "  *{name} = (const void *){name}_c;");
                }
                Wire::Items(ty) => {
                    let items = own_64_bits(ty)
                        .map_or_else(|| name.clone(), |ty| format!("(const {ty} *){name}"));
                    // The mask says that it can't be negative, for counts with any type of at least 32 bits.
                    args.extend([items, format!("{name}_count & 0x7fffffff")]);
                }
                Wire::Called(_) => {
                    args.extend([format!("{}_{name}_called", foreign.link_name), name.clone()])
                }
                _ => args.push(name.clone()),
            }
        }
        let wires = foreign.params.iter().map(|p| (p.0.as_str(), &p.2));
        for (value, wire) in wires.chain(foreign.ret.iter().map(|ret| ("given", &ret.1))) {
            let Some(count) = foreign.count(value) else {
                continue;
            };
            let count = self.count_text(foreign, count);
            let is_there = if value == "given" {
                "given"
            } else {
                &format!("*{value}")
            };
            _ = match wire {
                // What there is of nothing may be any number.
                Wire::Text { optional: true } | Wire::Copied { optional: true, .. } => {
                    writeln!(after, "  *{value}_count = {is_there} ? {count} : 0;")
                }
                _ => writeln!(after, "  *{value}_count = {count};"),
            };
        }
        let call = match foreign.is_const {
            true => foreign.name.to_owned(),
            false => format!("{}({})", foreign.name, args.join(", ")),
        };
        match &foreign.ret {
            None => _ = writeln!(text, "  {call};\n{}", after.trim_end()),
            Some((_, Wire::Struct(id))) => {
                _ = writeln!(
                    text,
                    "  {} given = {call};\n{}",
                    self.program.structs[*id].name.as_str(),
                    after.trim_end()
                );
                self.copy_fields(*id, "result->", "given.", &mut text, false);
            }
            Some((_, wire @ Wire::Handle { of, .. })) => {
                _ = writeln!(
                    text,
                    "  {} given = {call};\n{}  return ({})given;",
                    foreign_ty(*of),
                    after,
                    self.wire_ty(wire)
                );
            }
            Some((_, wire)) => {
                let call = match wire {
                    Wire::Copied { item, .. } if other_64_bits(item).is_some() => {
                        let other = other_64_bits(item).unwrap_or_default();
                        format!(
                            "_Generic(({call}), {other} *: (const void *)({call}), const {other} *: (const void *)({call}), default: ({call}))"
                        )
                    }
                    Wire::Case { of, .. } => format!("mos_case{}_from({call})", of.0),
                    _ => call,
                };
                _ = writeln!(
                    text,
                    "  {}given = {call};\n{after}  return given;",
                    self.wire_ty(wire)
                )
            }
        }
        text.push_str("}\n");
        text.replace("\n\n}", "\n}")
    }

    fn copy_fields(&self, id: StructId, to: &str, from: &str, out: &mut String, is_given: bool) {
        for (i, field) in self.program.structs[id].fields.iter().enumerate() {
            let (name, ours) = (field.name.as_str(), self.layouts.field_name(id, i as u32));
            let (to_name, from_name) = if is_given { (name, ours) } else { (ours, name) };
            match self.wire(field.ty) {
                Some(Wire::Struct(inner)) => self.copy_fields(
                    inner,
                    &format!("{to}{to_name}."),
                    &format!("{from}{from_name}."),
                    out,
                    is_given,
                ),
                Some(Wire::Handle { of, .. }) => {
                    let ty = if is_given {
                        self.program.opaques[of]
                            .foreign
                            .clone()
                            .unwrap_or_else(|| "void *".into())
                    } else {
                        "void *".into()
                    };
                    _ = writeln!(out, "  {to}{to_name} = ({ty}){from}{from_name};");
                }
                Some(Wire::Case { of, .. }) => {
                    let way = if is_given { "to" } else { "from" };
                    _ = writeln!(
                        out,
                        "  {to}{to_name} = mos_case{}_{way}({from}{from_name});",
                        of.0
                    );
                }
                _ => _ = writeln!(out, "  {to}{to_name} = {from}{from_name};"),
            }
        }
    }
}

/// The name of the other type with 64 bits, for one that has as many.
pub(super) fn other_64_bits(ty: &str) -> Option<&'static str> {
    match ty {
        "int64_t" => Some("mos_other_int64"),
        "uint64_t" => Some("mos_other_uint64"),
        _ => None,
    }
}

/// The types that memory from C can have in a header: a text or items, which can also be `void *`.
pub(super) fn behind(wire: &Wire) -> [String; 4] {
    let (first, second) = match wire {
        Wire::Copied { item, .. } => (other_64_bits(item).unwrap_or(*item), "void"),
        _ => ("char", "unsigned char"),
    };
    [
        format!("{first} *"),
        format!("const {first} *"),
        format!("{second} *"),
        format!("const {second} *"),
    ]
}

/// A count has any type of at least 32 bits.
pub(super) const COUNTS: [&str; 6] = [
    "int",
    "unsigned",
    "long",
    "unsigned long",
    "long long",
    "unsigned long long",
];

/// Works out counts. One that doesn't fit is the least number, and stays that, so whoever looks at it finds a negative count.
const COUNTED: &str = "static inline int64_t mos_count(char op, int64_t a, int64_t b) {
  int64_t all = 0;
  if (a == INT64_MIN || b == INT64_MIN) return INT64_MIN;
  if (op == '/') return b ? a / b : INT64_MIN;
  bool is_wrong = op == '+' ? __builtin_add_overflow(a, b, &all) : op == '-' ? __builtin_sub_overflow(a, b, &all) : __builtin_mul_overflow(a, b, &all);
  return is_wrong ? INT64_MIN : all;
}";

/// `int64_t` is `long` in some systems and `long long` in others. Here is the one that it isn't. Where `long` has 32 bits, there is only one,
/// and nothing has the other.
const OTHER_64_BITS: &str = "#if LONG_MAX > 0x7fffffff
typedef __typeof__(_Generic((int64_t)0, long: 0LL, default: 0L)) mos_other_int64;
typedef __typeof__(_Generic((uint64_t)0, unsigned long: 0ULL, default: 0UL)) mos_other_uint64;
#else
typedef struct { int64_t is_missing; } mos_other_int64;
typedef struct { uint64_t is_missing; } mos_other_uint64;
#endif";

/// A signature that doesn't agree with the header is an error, except for `const`, and for `char` in the place of `uint8_t`.
const WARNINGS: &str = "#if defined(__clang__)
#pragma clang diagnostic error \"-Wconversion\"
#pragma clang diagnostic error \"-Wincompatible-pointer-types\"
#pragma clang diagnostic error \"-Wint-conversion\"
#pragma clang diagnostic error \"-Wimplicit-function-declaration\"
#pragma clang diagnostic ignored \"-Wincompatible-pointer-types-discards-qualifiers\"
#pragma clang diagnostic ignored \"-Wpointer-sign\"
#elif defined(__GNUC__)
#pragma GCC diagnostic error \"-Wconversion\"
#pragma GCC diagnostic error \"-Wincompatible-pointer-types\"
#pragma GCC diagnostic error \"-Wint-conversion\"
#pragma GCC diagnostic error \"-Wimplicit-function-declaration\"
#pragma GCC diagnostic ignored \"-Wdiscarded-qualifiers\"
#pragma GCC diagnostic ignored \"-Wpointer-sign\"
#endif
";
