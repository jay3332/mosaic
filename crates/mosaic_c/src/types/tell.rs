//! Writes any value the way a program would, for what `expect` in a test says when it isn't true. The text is that of the interpreter.

use std::fmt::Write;

use mosaic_ir::{Dim, IntTy, Ty, TyId};

use super::define::Places;
use super::layout::Repr;
use super::owners::address;
use crate::code::quoted;
use crate::context::Cx;
use crate::items::{Item, Needs, Op};

fn put(text: &str) -> String {
    format!("mos_tell(to, {})", quoted(text))
}

impl Cx<'_> {
    /// Adds the text of what is in `place` to the string `to`.
    pub(crate) fn tell_place(&self, needs: &mut Needs, ty: TyId, place: &str) -> String {
        let ty = self.layouts.base(ty);
        if let Ty::Dim(dim) = self.program.types.get(self.layouts.listed(ty)) {
            let number = match dim {
                Dim::Px => 0,
                Dim::Fr => 1,
                Dim::Deg => 2,
                Dim::Duration => 3,
                Dim::Bytes => 4,
                Dim::Ratio => 5,
            };
            return format!("mos_tell_dimension(to, {number}, (double){place})");
        }
        match &self.layouts.get(ty).repr {
            Repr::Unit | Repr::Nothing => put("()"),
            Repr::Bool => format!("mos_tell(to, {place} ? \"true\" : \"false\")"),
            Repr::Int(IntTy::U64) => format!("mos_tell_uint(to, {place})"),
            Repr::Int(_) => format!("mos_tell_int(to, {place})"),
            Repr::F32 | Repr::F64 => format!("mos_tell_float(to, {place})"),
            Repr::Char => format!("mos_tell_char(to, {place})"),
            Repr::Color => format!("mos_tell_color(to, {place})"),
            Repr::Str => format!("mos_tell_str(to, {place})"),
            _ => {
                needs.add(Item::Op(ty, Op::Tell));
                format!("{}(to, {})", self.op_name(ty, Op::Tell), address(place))
            }
        }
    }

    /// Parts with commas between them.
    fn tell_parts(
        &self,
        needs: &mut Needs,
        text: &mut String,
        indent: &str,
        parts: impl Iterator<Item = (String, TyId, String)>,
    ) {
        for (i, (name, ty, place)) in parts.enumerate() {
            let before = if i == 0 { name } else { format!(", {name}") };
            if !before.is_empty() {
                _ = writeln!(text, "{indent}{};", put(&before));
            }
            _ = writeln!(text, "{indent}{};", self.tell_place(needs, ty, &place));
        }
    }

    pub(super) fn tell(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let mut text = format!("{} {{\n", self.op_head(ty, Op::Tell));
        let line = |text: &mut String, what: &str| _ = writeln!(text, "  {};", put(what));
        let next = "    if (!mos_tell_next(to, &count)) break;\n";
        match &layout.repr {
            Repr::List(of) => {
                line(&mut text, "[");
                let item = self.tell_place(needs, *of, "*e");
                _ = write!(
                    text,
                    "  uint32_t count = 0;\n  MOS_EACH({}, e, *x) {{\n{next}    {item};\n  }}\n",
                    self.layouts.name(*of)
                );
                line(&mut text, "]");
            }
            Repr::Set(of) => {
                line(&mut text, "Set([");
                let item = self.tell_place(needs, *of, "e->key");
                _ = write!(
                    text,
                    "  uint32_t count = 0;\n  MOS_ENTRIES({}, e, *x) {{\n{next}    {item};\n  }}\n",
                    layout.name
                );
                line(&mut text, "])");
            }
            Repr::Map(k, v) => {
                line(&mut text, "[");
                let key = self.tell_place(needs, *k, "e->key");
                let value = self.tell_place(needs, *v, "e->value");
                _ = write!(
                    text,
                    "  uint32_t count = 0;\n  MOS_ENTRIES({}, e, *x) {{\n{next}    {key};\n    {};\n    {value};\n  }}\n  if (!count) {};\n",
                    layout.name,
                    put(": "),
                    put(":")
                );
                line(&mut text, "]");
            }
            Repr::OptBool
            | Repr::OptCase { .. }
            | Repr::OptPointer(_)
            | Repr::OptBox(_)
            | Repr::Opt(_)
            | Repr::OptView => {
                let (of, place) = match (&layout.repr, self.program.types.get(ty)) {
                    (Repr::OptBox(of), _) => (*of, "(*x)->value"),
                    (Repr::Opt(of), _) => (*of, "x->value"),
                    (_, Ty::Optional(of)) => (*of, "*x"),
                    _ => return text + "  MOS_UNUSED(to), MOS_UNUSED(x);\n}\n",
                };
                let is_there = self.is_some(ty, "*x").unwrap_or_default();
                let value = self.tell_place(needs, of, place);
                let none = put("none");
                let is_none = matches!(
                    self.program.types.get(self.layouts.base(of)),
                    Ty::Optional(_)
                )
                .then(|| self.is_some(of, place))
                .flatten();
                let value = match is_none {
                    // `some(none)`
                    Some(inner) => format!("if (!({inner})) {}; else {value}", put("some(none)")),
                    None => value,
                };
                _ = writeln!(
                    text,
                    "  if (!({is_there})) {none};\n  else {{\n    {value};\n  }}"
                );
            }
            Repr::Case { .. } if !matches!(self.program.types.get(ty), Ty::Enum(..)) => {
                text.push_str("  MOS_UNUSED(x);\n");
                line(&mut text, &self.type_name(ty));
            }
            Repr::Case { .. } => {
                let Ty::Enum(id, _) = self.program.types.get(ty) else {
                    return text;
                };
                let names = self.program.enums[*id].cases.iter();
                let names: Vec<String> = names.map(|c| quoted(&format!(".{}", c.name))).collect();
                _ = writeln!(
                    text,
                    "  static const char *const names[] = {{{}}};\n  mos_tell(to, names[*x]);",
                    names.join(", ")
                );
            }
            Repr::Fn { .. }
            | Repr::Handle(_)
            | Repr::Image
            | Repr::Foreign(_)
            | Repr::View
            | Repr::Lanes(_) => {
                text.push_str("  MOS_UNUSED(x);\n");
                line(&mut text, &self.type_name(ty));
            }
            _ => match (self.places(ty), self.program.types.get(ty)) {
                (Places::Cases(all), Ty::Enum(id, _)) => {
                    text.push_str("  switch (x->tag) {\n");
                    for ((case, parts), of) in all.into_iter().zip(&self.program.enums[*id].cases) {
                        _ = writeln!(text, "    case {case}:");
                        let has_parts = !parts.is_empty();
                        let open = if has_parts { "(" } else { "" };
                        _ = writeln!(text, "      {};", put(&format!(".{}{open}", of.name)));
                        let parts = parts.into_iter().map(|part| {
                            let boxed = part.boxed.is_some();
                            let place = part.place;
                            let place = if boxed {
                                format!("{place}->value")
                            } else {
                                place
                            };
                            (String::new(), part.ty, place)
                        });
                        self.tell_parts(needs, &mut text, "      ", parts);
                        if has_parts {
                            _ = writeln!(text, "      {};", put(")"));
                        }
                        text.push_str("      break;\n");
                    }
                    text.push_str("  }\n");
                }
                (Places::All(places), of) => {
                    let fields = match of {
                        Ty::Struct(id, _) => {
                            line(&mut text, &format!("{}(", self.program.structs[*id].name));
                            Some(&self.program.structs[*id].fields)
                        }
                        _ => {
                            line(&mut text, "(");
                            None
                        }
                    };
                    let parts = places.into_iter().enumerate().map(|(i, (ty, place))| {
                        let name = fields.map_or(String::new(), |all| format!("{}: ", all[i].name));
                        (name, ty, place)
                    });
                    self.tell_parts(needs, &mut text, "  ", parts);
                    text.push_str("  MOS_UNUSED(x);\n");
                    line(&mut text, ")");
                }
                _ => {}
            },
        }
        text + "}\n"
    }

    /// What to call a type whose values can't be shown.
    fn type_name(&self, ty: TyId) -> String {
        match self.program.types.get(ty) {
            Ty::Service(service, _) => self.program.services[*service].name.to_string(),
            Ty::Opaque(id) => self.program.opaques[*id].name.to_string(),
            Ty::Func { .. } => "a function".into(),
            Ty::View => "a view".into(),
            _ => "a value".into(),
        }
    }
}
