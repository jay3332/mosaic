//! Constants: values that are written as they are, and static data.

use std::fmt::Write;

use mosaic_base::Symbol;
use mosaic_ir::{Const, Expr, ExprKind, FuncBody, IntTy, Ty, TyId};

use super::held::plain;
use super::value::{Own, Val};
use super::{Aside, Fun};
use crate::context::Cx;
use crate::items::{Item, Needs};
use crate::types::layout::{self, Repr, payload_names};

/// A `double`.
pub(crate) fn float(value: f64) -> String {
    if value.is_nan() {
        "MOS_NAN".into()
    } else if value.is_infinite() {
        (if value > 0.0 {
            "MOS_INFINITY"
        } else {
            "-MOS_INFINITY"
        })
        .into()
    } else {
        format!("{value:?}")
    }
}

/// A `float`.
pub(crate) fn float32(value: f64) -> String {
    let value = value as f32;
    if value.is_finite() {
        format!("{value:?}f")
    } else {
        format!("(float){}", float(value.into()))
    }
}

/// An integer of a type.
pub(crate) fn int(value: i128, ty: IntTy) -> String {
    match ty {
        IntTy::I32 if value == i128::from(i32::MIN) => "INT32_MIN".into(),
        IntTy::I64 if value == i128::from(i64::MIN) => "INT64_MIN".into(),
        IntTy::I64 if value < 0 => format!("-INT64_C({})", -value),
        IntTy::I64 => format!("INT64_C({value})"),
        IntTy::U32 => format!("{value}u"),
        IntTy::U64 => format!("UINT64_C({value})"),
        _ => value.to_string(),
    }
}

/// `'a'`, or the number of a character that isn't ASCII.
pub(crate) fn char(value: char) -> String {
    match value {
        '\'' | '\\' => format!("'\\{value}'"),
        '\n' => "'\\n'".into(),
        '\t' => "'\\t'".into(),
        ' '..='~' => format!("'{value}'"),
        _ => format!("0x{:X}u", u32::from(value)),
    }
}

/// The text between quotes. Bytes that aren't ASCII are written as numbers, so that the encoding of the file doesn't matter.
pub(crate) fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    let mut column = 0;
    for byte in text.bytes() {
        match byte {
            b'"' | b'\\' => _ = write!(out, "\\{}", byte as char),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'?' if out.ends_with('?') => out.push_str("\\?"), // `??=` and others mean something else in C
            b' '..=b'~' => out.push(byte as char),
            _ => _ = write!(out, "\\{byte:03o}"),
        }
        column += 1;
        if column % 4000 == 0 {
            out.push_str("\"\n  \"");
        }
    }
    out.push('"');
    out
}

/// The most bytes of a string that every compiler takes between quotes.
const LONGEST_QUOTED: usize = 60_000;

/// Declares a string as a constant with this name.
pub(crate) fn named_text(name: &str, text: &str) -> String {
    let (bytes, chars) = (text.len(), text.chars().count());
    if bytes <= LONGEST_QUOTED {
        return format!(
            "static MOS_LITERAL({name}, {bytes}, {chars}, {});\n",
            quoted(text)
        );
    }
    let numbers = numbers(text.as_bytes());
    format!(
        "static const struct {{\n  uint32_t owners, bytes, chars;\n  uint8_t text[{bytes} + 1];\n}} {name} = {{MOS_STATIC, {bytes}, {chars}, {{{numbers}0}}}};\n"
    )
}

/// Each byte with a comma after it.
fn numbers(bytes: &[u8]) -> String {
    let mut numbers = String::with_capacity(bytes.len() * 4);
    for (i, byte) in bytes.iter().enumerate() {
        _ = write!(numbers, "{}{byte},", if i % 32 == 0 { "\n  " } else { "" });
    }
    numbers
}

/// Declares a list of bytes with this name, of at least one. `MOS_ITEMS` would get an argument for each of them.
fn static_bytes(name: &str, bytes: &[u8]) -> String {
    let (count, numbers) = (bytes.len(), numbers(bytes));
    format!(
        "static MOS_LIST_LITERAL({name}, uint8_t, {count}) = {{{{MOS_STATIC, {count}, {count}, 0}}, {{{numbers}}}}};\n"
    )
}

impl Cx<'_> {
    /// Declares a string that is written in the program.
    pub(crate) fn define_text(&self, text: Symbol) -> String {
        named_text(&Self::text_name(text), text.as_str())
    }

    /// A constant of a primitive type.
    pub(crate) fn literal(&self, needs: &mut Needs, ty: TyId, value: &Const) -> (String, Own) {
        let text = match (value, &self.layouts.get(ty).repr) {
            (Const::Bool(v), _) => v.to_string(),
            (Const::Int(v), Repr::Int(of)) => int(*v, *of),
            (Const::Int(v), Repr::F64) => float(*v as f64),
            (Const::Int(v), Repr::F32) => float32(*v as f64),
            (Const::Int(v), _) => v.to_string(),
            (Const::Float(v), Repr::F32) => float32(*v),
            (Const::Float(v), _) => float(*v),
            (Const::Char(v), _) => char(*v),
            (Const::Color(v), _) => format!("0x{v:08X}u"),
            // A long one is declared by itself, see `static_bytes`.
            (Const::Void | Const::Bytes(_), _) => "0".into(),
            (Const::Str(text), _) => {
                let text = if text.as_str().is_empty() {
                    "MOS_EMPTY".into()
                } else {
                    needs.add(Item::Text(*text));
                    format!("MOS_STR({})", Self::text_name(*text))
                };
                return (text, Own::Static);
            }
        };
        (text, Own::Plain)
    }

    /// Whether [`Self::initial`] can write this value as static data.
    pub(crate) fn is_static(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Const(_) | ExprKind::None => true,
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => (parts.iter().enumerate())
                .all(|(i, part)| self.is_static_in(part, self.field_in(e, i))),
            ExprKind::Variant(case, parts) => {
                let boxes = match self.program.types.get(self.layouts.base(e.ty)) {
                    Ty::Enum(id, _) => {
                        (0..parts.len()).any(|p| self.layouts.is_boxed(*id, *case, p as u32))
                    }
                    _ => true,
                };
                !boxes && parts.iter().all(|p| self.is_static(p))
            }
            ExprKind::Some(of) | ExprKind::Convert(mosaic_ir::Conversion::Wrap, of) => {
                !matches!(self.layouts.get(e.ty).repr, Repr::OptBox(_)) && self.is_static(of)
            }
            ExprKind::Convert(mosaic_ir::Conversion::Retag | mosaic_ir::Conversion::Refine, of) => {
                self.is_static(of)
            }
            ExprKind::List(items) => {
                matches!(self.layouts.get(e.ty).repr, Repr::List(_))
                    && items.iter().all(|p| self.is_static(p))
                    || items.is_empty()
            }
            ExprKind::Map(entries) => entries.is_empty(),
            ExprKind::Closure(func, captures) => {
                captures.is_empty()
                    && !self.has_instance(*func)
                    && !matches!(self.program.funcs[*func].body, FuncBody::None)
            }
            _ => false,
        }
    }

    /// The type that a part of a struct or a tuple has where it lies.
    fn field_in(&self, whole: &Expr, i: usize) -> TyId {
        match &self.layouts.get(whole.ty).repr {
            Repr::Struct(id) => self.layouts.field_ty(*id, i as u32),
            Repr::Tuple(parts) => parts[i],
            _ => whole.ty,
        }
    }

    /// The same for what goes into a place of this type, where a list can lie in it.
    fn is_static_in(&self, e: &Expr, ty: TyId) -> bool {
        let Repr::Fixed { item, count, .. } = self.layouts.get(ty).repr else {
            return self.is_static(e);
        };
        match &plain(e).kind {
            ExprKind::List(items) => {
                items.len() == count as usize && items.iter().all(|e| self.is_static_in(e, item))
            }
            ExprKind::Const(Const::Bytes(bytes)) => bytes.len() == count as usize,
            _ => false,
        }
    }

    /// The initializer of static data in a place of this type.
    fn initial_in(
        &self,
        needs: &mut Needs,
        before: &mut Vec<String>,
        name: &str,
        e: &Expr,
        ty: TyId,
    ) -> String {
        let Repr::Fixed { item, .. } = self.layouts.get(ty).repr else {
            return self.initial(needs, before, name, e);
        };
        let items: Vec<String> = match &plain(e).kind {
            ExprKind::List(items) => (items.iter())
                .map(|e| self.initial_in(needs, before, name, e, item))
                .collect(),
            ExprKind::Const(Const::Bytes(bytes)) => bytes.iter().map(u8::to_string).collect(),
            _ => vec!["0".into()],
        };
        format!("{{{{{}}}}}", items.join(", "))
    }

    /// The initializer of static data. Lists in it are declared first, in `before`, with names that start with `name`.
    pub(crate) fn initial(
        &self,
        needs: &mut Needs,
        before: &mut Vec<String>,
        name: &str,
        e: &Expr,
    ) -> String {
        let layout = self.layouts.get(e.ty);
        match &e.kind {
            ExprKind::Const(Const::Bytes(bytes)) if bytes.is_empty() => self.empty(needs, e.ty),
            ExprKind::Const(Const::Bytes(bytes)) => {
                let list = format!("{name}_{}", before.len() + 1);
                before.push(static_bytes(&list, bytes));
                format!("MOS_LIST_OF({}, {list})", self.ty(needs, e.ty))
            }
            ExprKind::Const(value) => self.literal(needs, e.ty, value).0,
            ExprKind::None => match layout.repr {
                Repr::Opt(_) => "{.has = false}".into(),
                Repr::OptView => "{0}".into(),
                _ => self.none(e.ty),
            },
            ExprKind::Struct(parts) if parts.is_empty() => "{0}".into(),
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                let mut parts: Vec<String> = (parts.iter().enumerate())
                    .map(|(i, p)| self.initial_in(needs, before, name, p, self.field_in(e, i)))
                    .collect();
                // They have no names here, so they stand as in memory.
                if let Repr::Struct(id) = layout.repr {
                    let order = self.layouts.order(id).iter();
                    parts = order.map(|&i| std::mem::take(&mut parts[i])).collect();
                }
                format!("{{{}}}", parts.join(", "))
            }
            ExprKind::Variant(case, parts) => {
                let Ty::Enum(id, _) = self.program.types.get(self.layouts.base(e.ty)) else {
                    return "0".into();
                };
                let tag = self.layouts.case_name(*id, *case);
                if !layout.is_aggregate() {
                    needs.add(Item::Cases(*id));
                    return tag.into();
                }
                if parts.is_empty() {
                    return format!("{{.tag = {tag}}}");
                }
                let all = &self.program.enums[*id].cases;
                let member = layout::members(all.iter().map(|c| c.name.as_str()))
                    .swap_remove(*case as usize);
                let values: Vec<String> = parts
                    .iter()
                    .map(|p| self.initial(needs, before, name, p))
                    .collect();
                if let [value] = values.as_slice() {
                    return format!("{{.tag = {tag}, .as.{member} = {value}}}");
                }
                let fields = payload_names(&all[*case as usize]);
                let values: Vec<String> = fields
                    .iter()
                    .zip(values)
                    .map(|(f, v)| format!(".{f} = {v}"))
                    .collect();
                format!("{{.tag = {tag}, .as.{member} = {{{}}}}}", values.join(", "))
            }
            ExprKind::Some(of) | ExprKind::Convert(mosaic_ir::Conversion::Wrap, of) => {
                let value = self.initial(needs, before, name, of);
                if matches!(layout.repr, Repr::Opt(_)) {
                    format!("{{{value}, true}}")
                } else {
                    value
                }
            }
            ExprKind::Convert(_, of) => self.initial(needs, before, name, of),
            ExprKind::List(items) if !items.is_empty() => {
                let Repr::List(of) = layout.repr else {
                    return "0".into();
                };
                let list = format!("{name}_{}", before.len() + 1);
                let text = self.static_list(needs, before, &list, of, items);
                before.push(text);
                format!("MOS_LIST_OF({}, {list})", self.ty(needs, e.ty))
            }
            ExprKind::List(_) | ExprKind::Map(_) => self.empty(needs, e.ty),
            ExprKind::Closure(func, _) => self.func_value(needs, e.ty, *func),
            _ => "0".into(),
        }
    }

    /// An empty collection.
    pub(crate) fn empty(&self, needs: &mut Needs, ty: TyId) -> String {
        let name = self.ty(needs, ty);
        match self.layouts.get(ty).repr {
            Repr::List(_) => format!("(({name})&mos_no_items)"),
            _ => format!("(({name})&mos_no_entries)"),
        }
    }

    /// A function without captures as a value.
    pub(crate) fn func_value(
        &self,
        needs: &mut Needs,
        ty: TyId,
        func: mosaic_ir::FuncId,
    ) -> String {
        needs.add(Item::FuncValue(func));
        format!("(({})&{}_value)", self.ty(needs, ty), self.funcs[func])
    }

    /// `static MOS_LIST_LITERAL(primes, int32_t, 3) = MOS_ITEMS(3, 2, 3, 5);`
    pub(crate) fn static_list(
        &self,
        needs: &mut Needs,
        before: &mut Vec<String>,
        name: &str,
        of: TyId,
        items: &[Expr],
    ) -> String {
        let mut text = format!(
            "static MOS_LIST_LITERAL({name}, {}, {}) = MOS_ITEMS({},",
            self.ty(needs, of),
            items.len(),
            items.len()
        );
        let mut column = text.len();
        for (i, item) in items.iter().enumerate() {
            let value = self.initial(needs, before, name, item);
            if column + value.len() > 130 {
                text.push_str("\n  ");
                column = 0;
            }
            column += value.len() + 2;
            _ = write!(
                text,
                " {value}{}",
                if i + 1 < items.len() { "," } else { "" }
            );
        }
        text.push_str(");\n");
        text
    }

    /// The definition of a constant of the program.
    /// Whether a constant is computed when it is used first.
    pub(crate) fn is_made_later(&self, id: mosaic_ir::GlobalId) -> bool {
        let value = &self.program.globals[id].value.expr;
        !matches!(value.kind, ExprKind::Const(_)) && !self.is_static(value)
    }

    pub(crate) fn define_global(&self, out: &mut crate::file::Pieces, id: mosaic_ir::GlobalId) {
        let global = &self.program.globals[id];
        let name = &self.globals[id];
        let mut needs = Needs::default();
        let (value, layout) = (&global.value.expr, self.layouts.get(global.ty));
        if self.is_static(value) && !layout.is_pointer() {
            let mut before = Vec::new();
            let initial = self.initial(&mut needs, &mut before, name, value);
            let ty = self.ty(&mut needs, global.ty);
            let space = if ty.ends_with('*') { "" } else { " " };
            out.need_all(self, &needs);
            before.iter().for_each(|text| out.push(text));
            out.push(&format!("static const {ty}{space}{name} = {initial};\n"));
            return;
        }
        if let (ExprKind::List(items), Repr::List(of)) = (&value.kind, &layout.repr)
            && self.is_static(value)
            && !items.is_empty()
        {
            let mut before = Vec::new();
            let text = self.static_list(&mut needs, &mut before, name, *of, items);
            out.need_all(self, &needs);
            before.iter().for_each(|text| out.push(text));
            out.push(&text);
            return;
        }
        if let ExprKind::Const(Const::Bytes(bytes)) = &value.kind
            && !bytes.is_empty()
        {
            out.push(&static_bytes(name, bytes));
            return;
        }
        // It is made when it is used first.
        let made = super::function::lazy(self, out.host, id);
        out.need_all(self, &made.needs);
        out.problems.extend(made.problems);
        out.push(&made.text);
    }
}

impl<'p> Fun<'_, 'p> {
    pub(crate) fn constant(&mut self, ty: TyId, value: &Const) -> Val {
        let (text, own) = self.cx.literal(&mut self.needs, ty, value);
        Val::constant(text, own)
    }

    /// The value of a constant of the program.
    pub(crate) fn global(&mut self, id: mosaic_ir::GlobalId) -> Val {
        let global = &self.cx.program.globals[id];
        let (value, layout) = (&global.value.expr, self.cx.layouts.get(global.ty));
        let own = if layout.counted {
            Own::Static
        } else {
            Own::Plain
        };
        let name = &self.cx.globals[id];
        match &value.kind {
            ExprKind::Const(Const::Bytes(bytes)) if bytes.is_empty() => {
                Val::constant(self.cx.empty(&mut self.needs, global.ty), Own::Static)
            }
            ExprKind::Const(Const::Bytes(_)) => {
                self.needs.add(Item::Global(id));
                let ty = self.cx.ty(&mut self.needs, global.ty);
                Val::constant(format!("MOS_LIST_OF({ty}, {name})"), Own::Static)
            }
            ExprKind::Const(value) => self.constant(global.ty, value),
            ExprKind::List(items)
                if self.cx.is_static(value) && matches!(layout.repr, Repr::List(_)) =>
            {
                if items.is_empty() {
                    return Val::constant(self.cx.empty(&mut self.needs, global.ty), Own::Static);
                }
                self.needs.add(Item::Global(id));
                let ty = self.cx.ty(&mut self.needs, global.ty);
                Val::constant(format!("MOS_LIST_OF({ty}, {name})"), Own::Static)
            }
            _ if self.cx.is_static(value) && !layout.is_pointer() => {
                self.needs.add(Item::Global(id));
                Val::place(name.clone(), own, super::value::Fx::NONE)
            }
            _ if self.cx.is_static(value) => {
                let text = self
                    .cx
                    .initial(&mut self.needs, &mut Vec::new(), name, value);
                Val::constant(text, Own::Static)
            }
            _ => {
                self.needs.add(Item::Global(id));
                let fx = super::value::Fx {
                    stops: super::value::Stops::Any,
                    ..super::value::Fx::NONE
                };
                // It is made when it is needed first, so what is in it is counted like anything else.
                let own = if layout.counted {
                    Own::Lent
                } else {
                    Own::Plain
                };
                Val::place(format!("*{name}()"), own, fx)
            }
        }
    }

    /// A value of constants as static data, if it is one and worth it.
    pub(crate) fn static_value(&mut self, e: &'p Expr) -> Option<Val> {
        let layout = self.cx.layouts.get(e.ty);
        let is_big = match &e.kind {
            ExprKind::List(items) => !items.is_empty(),
            ExprKind::Const(Const::Bytes(bytes)) => !bytes.is_empty(),
            _ => layout.is_aggregate() && layout.size > 16,
        };
        if !is_big || !self.cx.is_static(e) {
            return None;
        }
        let (name, _) = self.temp();
        let mut before = Vec::new();
        let own = if layout.counted {
            Own::Static
        } else {
            Own::Plain
        };
        let (text, val) = match (&e.kind, &layout.repr) {
            (ExprKind::List(items), Repr::List(of)) => {
                let text = self
                    .cx
                    .static_list(&mut self.needs, &mut before, &name, *of, items);
                let ty = self.cx.ty(&mut self.needs, e.ty);
                (
                    text,
                    Val::constant(format!("MOS_LIST_OF({ty}, {name})"), Own::Static),
                )
            }
            (ExprKind::Const(Const::Bytes(bytes)), _) => {
                let ty = self.cx.ty(&mut self.needs, e.ty);
                (
                    static_bytes(&name, bytes),
                    Val::constant(format!("MOS_LIST_OF({ty}, {name})"), Own::Static),
                )
            }
            _ => {
                let initial = self.cx.initial(&mut self.needs, &mut before, &name, e);
                let ty = self.cx.ty(&mut self.needs, e.ty);
                (
                    format!("static const {ty} {name} = {initial};\n"),
                    Val::place(name, own, super::value::Fx::NONE),
                )
            }
        };
        let text: String = before
            .iter()
            .map(String::as_str)
            .chain([text.as_str()])
            .map(|t| format!("{}{t}", "  ".repeat(self.indent)))
            .collect();
        self.put(&Aside {
            text,
            declares: true,
            ..Aside::default()
        });
        Some(val)
    }
}
