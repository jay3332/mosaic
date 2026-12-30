//! Writing and reading JSON, with a function for each type. How it looks is described in chapter 4 of the specification.

use std::fmt::Write;

use mosaic_ir::json::JsonForm;
use mosaic_ir::{EnumId, IntTy, StructId, Ty, TyId};

use super::layout::{Repr, int_suffix, payload_names};
use super::owners::address;
use crate::context::Cx;
use crate::items::{Item, Needs, Op};

/// A field of an object.
struct Entry {
    /// Its key.
    name: String,
    ty: TyId,
    /// Where the value is.
    place: String,
    boxed: Option<String>,
    /// What it gets when it isn't there. Without one, that is an error.
    missing: Option<Missing>,
}

enum Missing {
    /// `none`
    None,
    /// An expression.
    Value(String),
}

/// Where a struct keeps the entries that no other field has: the map of its `Rest`, with its type.
struct Others {
    ty: TyId,
    place: String,
}

impl Cx<'_> {
    /// Writes what is in `place` to the writer `w`.
    pub(crate) fn json_put(&self, needs: &mut Needs, ty: TyId, place: &str) -> String {
        let ty = self.layouts.base(ty);
        let function = match &self.layouts.get(ty).repr {
            Repr::Bool => "mos_json_bool",
            Repr::Int(IntTy::U64) => "mos_json_u64",
            Repr::Int(_) => "mos_json_i64",
            Repr::F32 => "mos_json_f32",
            Repr::F64 => "mos_json_f64",
            Repr::Str => "mos_json_str",
            Repr::Char => "mos_json_char",
            Repr::Color => "mos_json_color",
            _ => {
                needs.add(Item::Op(ty, Op::Write));
                return format!("{}(w, {})", self.op_name(ty, Op::Write), address(place));
            }
        };
        format!("{function}(w, {place})")
    }

    /// The function or macro that writes a value for a pointer to it.
    fn json_put_at(&self, needs: &mut Needs, ty: TyId, op: Op) -> String {
        let ty = self.layouts.base(ty);
        let what = match &self.layouts.get(ty).repr {
            Repr::Bool => "BOOL",
            Repr::Int(IntTy::U64) => "U64",
            Repr::Int(_) => "INT",
            Repr::F32 => "F32",
            Repr::F64 => "F64",
            Repr::Str => "STR",
            Repr::Char => "CHAR",
            Repr::Color => "COLOR",
            _ => {
                needs.add(Item::Op(ty, op));
                return self.op_name(ty, op);
            }
        };
        format!(
            "MOS_WRITE_{what}{}",
            if op == Op::WriteKey { "_KEY" } else { "" }
        )
    }

    /// The function that reads a value from the reader `r`.
    fn json_get(&self, needs: &mut Needs, ty: TyId, op: Op) -> String {
        let key = if op == Op::ReadKey { "key_" } else { "" };
        if self.layouts.is_held(ty) {
            needs.add(Item::Op(ty, op));
            return self.op_name(ty, op);
        }
        if !matches!(self.program.types.get(ty), Ty::Refined(_)) {
            match &self.layouts.get(ty).repr {
                Repr::Bool => return "mos_json_read_bool".into(),
                Repr::Int(int) => return format!("mos_json_read_{key}{}", int_suffix(*int)),
                Repr::F32 => return "mos_json_read_f32".into(),
                Repr::F64 => return "mos_json_read_f64".into(),
                Repr::Str => return "mos_json_read_str".into(),
                Repr::Char => return "mos_json_read_char".into(),
                Repr::Color => return "mos_json_read_color".into(),
                Repr::Case { .. } => {
                    needs.add(Item::Op(ty, Op::Read));
                    return self.op_name(ty, Op::Read);
                }
                _ => {}
            }
        }
        needs.add(Item::Op(ty, op));
        self.op_name(ty, op)
    }

    /// Reads into a place: an expression that says whether it worked.
    pub(crate) fn json_read_into(&self, needs: &mut Needs, ty: TyId, place: &str) -> String {
        match self.layouts.get(ty).repr {
            // A `Json` can be `null` itself.
            Repr::Opt(of) if self.form(of) == JsonForm::Any => {
                let value = self.json_read_into(needs, of, &format!("{place}.value"));
                format!("(({place}.has = true), {value})")
            }
            Repr::Opt(of) if self.layouts.base(ty) == ty => {
                let value = self.json_read_into(needs, of, &format!("{place}.value"));
                format!("(!({place}.has = !mos_json_null(r)) || {value})")
            }
            _ => format!(
                "{}(r, {})",
                self.json_get(needs, ty, Op::Read),
                address(place)
            ),
        }
    }

    /// How values of a type stand in JSON.
    fn form(&self, ty: TyId) -> JsonForm {
        let ty = self.layouts.base(ty);
        self.json_forms.form(self.program.types.get(ty))
    }

    /// A call of the runtime's function for an `Instant`, a `Date` or a `Time`, with its fields.
    fn moment(&self, form: JsonForm, id: StructId, start: [&str; 3]) -> String {
        let name = match form {
            JsonForm::Instant => "instant",
            JsonForm::Date => "date",
            _ => "time",
        };
        let [function, through, before] = start;
        let fields = 0..self.program.structs[id].fields.len();
        let fields = fields.map(|i| format!(", {before}{}", self.layouts.field_name(id, i as u32)));
        format!("{function}{name}({through}{})", fields.collect::<String>())
    }

    pub(super) fn json_write(&self, needs: &mut Needs, ty: TyId, op: Op) -> String {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        match &layout.repr {
            Repr::List(of) => return format!("{}\n", self.json_list(needs, name, *of)),
            Repr::Set(of) => return format!("{}\n", self.json_set(needs, name, *of)),
            Repr::Map(k, v) => return format!("{}\n", self.json_map(needs, name, *k, *v)),
            _ => {}
        }
        let mut text = format!("{} {{\n", self.op_head(ty, op));
        let none = "MOS_JSON_RAW(w, \"null\")";
        match &layout.repr {
            Repr::Case { .. } => {
                let Ty::Enum(id, _) = self.program.types.get(self.layouts.base(ty)) else {
                    return text + "}\n";
                };
                text.insert_str(0, &self.case_names(*id));
                let put = if op == Op::WriteKey {
                    "mos_json_key_case"
                } else {
                    "mos_json_name_value"
                };
                _ = writeln!(
                    text,
                    "  {put}(w, {}_names[*x]);",
                    self.layouts.enum_name(*id)
                );
            }
            Repr::OptCase { .. } => {
                let Ty::Optional(of) = self.program.types.get(ty) else {
                    return text + "}\n";
                };
                let nothing = self.none(ty);
                _ = writeln!(
                    text,
                    "  if (*x == {nothing}) {none};\n  else {};",
                    self.json_put(needs, *of, "*x")
                );
            }
            Repr::OptBool => {
                _ = writeln!(
                    text,
                    "  if (*x == MOS_NO_BOOL) {none};\n  else mos_json_bool(w, *x);"
                )
            }
            Repr::OptPointer(of) => {
                _ = writeln!(
                    text,
                    "  if (!*x) {none};\n  else {};",
                    self.json_put(needs, *of, "*x")
                )
            }
            Repr::OptBox(of) => {
                _ = writeln!(
                    text,
                    "  if (!*x) {none};\n  else {};",
                    self.json_put(needs, *of, "(*x)->value")
                )
            }
            Repr::Opt(of) => {
                _ = writeln!(
                    text,
                    "  if (!x->has) {none};\n  else {};",
                    self.json_put(needs, *of, "x->value")
                )
            }
            Repr::Struct(id) if self.form(ty) == JsonForm::Rest => {
                let place = format!("x->{}", self.layouts.field_name(*id, 0));
                let put = self.json_put(needs, self.layouts.field_ty(*id, 0), &place);
                _ = writeln!(text, "  {put};");
            }
            Repr::Struct(id) if self.form(ty) != JsonForm::Parts => {
                let put = self.moment(self.form(ty), *id, ["mos_json_", "w", "x->"]);
                _ = writeln!(text, "  {put};");
            }
            Repr::Enum(id) if self.form(ty) == JsonForm::Any => {
                self.write_any(needs, &mut text, *id);
            }
            Repr::Struct(id) => {
                let others = self.others(*id, "x");
                let rest = self.json_forms.rest_of(self.program, *id);
                let fields = self.program.structs[*id].fields.iter().enumerate();
                let fields = fields.filter(|(i, _)| Some(*i) != rest);
                let entry = |(i, f): (usize, &mosaic_ir::Field)| {
                    (
                        f.name.as_str().to_owned(),
                        self.layouts.field_ty(*id, i as u32),
                        format!("x->{}", self.layouts.field_name(*id, i as u32)),
                    )
                };
                let leaves_out = |f| self.json_forms.leaves_out_none(self.program, f);
                let left_out: Vec<bool> = (fields.clone()).map(|(_, f)| leaves_out(f)).collect();
                let fields: Vec<_> = fields.map(entry).collect();
                self.write_object(needs, &mut text, &fields, &left_out, others.as_ref(), "  ");
            }
            Repr::Tuple(parts) => {
                text.push_str("  mos_json_open(w, '[');\n");
                for (i, part) in parts.iter().enumerate() {
                    _ = writeln!(
                        text,
                        "  mos_json_item(w), {};",
                        self.json_put(needs, *part, &format!("x->_{i}"))
                    );
                }
                text.push_str("  mos_json_close(w, ']');\n");
            }
            Repr::Enum(id) => self.write_variant(needs, &mut text, *id),
            _ => {}
        }
        text + "}\n"
    }

    /// Where a struct in `of` has its `Rest`, if it has one.
    fn others(&self, id: StructId, of: &str) -> Option<Others> {
        let field = self.json_forms.rest_of(self.program, id)?;
        let rest = self.program.structs[id].fields[field].ty;
        let Ty::Struct(rest, _) = self.program.types.get(rest) else {
            return None;
        };
        let (field, values) = (
            self.layouts.field_name(id, field as u32),
            self.layouts.field_name(*rest, 0),
        );
        Some(Others {
            ty: self.layouts.base(self.layouts.field_ty(*rest, 0)),
            place: format!("{of}->{field}.{values}"),
        })
    }

    /// The functions that write and read the entries of a `Rest`, whose map this is.
    pub(super) fn json_rest(&self, needs: &mut Needs, ty: TyId, op: Op) -> String {
        let Repr::Map(_, of) = self.layouts.get(ty).repr else {
            return String::new();
        };
        if op == Op::ReadRest {
            // The macro makes both.
            needs.add(Item::Op(ty, Op::WriteRest));
            return String::new();
        }
        let (put, get) = (
            self.json_put_at(needs, of, Op::Write),
            self.json_get(needs, of, Op::Read),
        );
        let (name, of) = (self.layouts.name(ty), self.layouts.name(of));
        format!("MOS_JSON_REST({name}, {of}, {put}, {get})\n")
    }

    /// Entries have a name, a type and a place. `left_out` tells which of them are left out if there is `none`: nobody without it. `others` come
    /// after them.
    fn write_object(
        &self,
        needs: &mut Needs,
        text: &mut String,
        entries: &[(String, TyId, String)],
        left_out: &[bool],
        others: Option<&Others>,
        indent: &str,
    ) {
        _ = writeln!(text, "{indent}mos_json_open(w, '{{');");
        for (i, (name, ty, place)) in entries.iter().enumerate() {
            text.push_str(indent);
            if left_out.get(i) == Some(&true)
                && let Some(is_there) = self.is_some(*ty, place)
            {
                _ = write!(text, "if ({is_there}) ");
            }
            _ = writeln!(
                text,
                "MOS_JSON_NAME(w, \"{name}\"), {};",
                self.json_put(needs, *ty, place)
            );
        }
        if let Some(Others { ty, place }) = others {
            needs.add(Item::Op(*ty, Op::WriteRest));
            let names = if entries.is_empty() {
                "NULL"
            } else {
                let names = entries.iter().map(|(name, ..)| name);
                _ = writeln!(text, "{indent}{}", names_of(names));
                "names"
            };
            let (write, count) = (self.op_name(*ty, Op::WriteRest), entries.len());
            _ = writeln!(text, "{indent}{write}(w, &{place}, {names}, {count});");
        }
        _ = writeln!(text, "{indent}mos_json_close(w, '}}');");
    }

    /// A `Json`: what is in the case, and `null` for the one with nothing.
    fn write_any(&self, needs: &mut Needs, text: &mut String, id: EnumId) {
        let cases = &self.program.enums[id].cases;
        let members = super::layout::members(cases.iter().map(|c| c.name.as_str()));
        text.push_str("  switch (x->tag) {\n");
        for (c, case) in cases.iter().enumerate() {
            let put = match case.payload.as_slice() {
                [(_, ty)] => self.json_put(needs, *ty, &format!("x->as.{}", members[c])),
                _ => "MOS_JSON_RAW(w, \"null\")".into(),
            };
            let tag = self.layouts.case_name(id, c as u32);
            _ = writeln!(text, "    case {tag}: {put}; break;");
        }
        text.push_str("  }\n");
    }

    /// Reads a `Json`: the case is the one for the kind of value that is there.
    fn read_any(&self, needs: &mut Needs, text: &mut String, id: EnumId) {
        let cases = &self.program.enums[id].cases;
        let members = super::layout::members(cases.iter().map(|c| c.name.as_str()));
        text.push_str("  switch (mos_json_kind(r)) {\n");
        // In the order of `JsonCase`.
        for (c, kind) in ['n', 'b', '0', '"', '[', '{'].into_iter().enumerate() {
            let get = match cases[c].payload.as_slice() {
                [(_, ty)] => self.json_read_into(needs, *ty, &format!("out->as.{}", members[c])),
                _ => "true".into(),
            };
            let tag = self.layouts.case_name(id, c as u32);
            _ = writeln!(text, "    case '{kind}': out->tag = {tag}; return {get};");
        }
        text.push_str("  }\n  return false;\n");
    }

    fn write_variant(&self, needs: &mut Needs, text: &mut String, id: EnumId) {
        let cases = &self.program.enums[id].cases;
        let members = super::layout::members(cases.iter().map(|c| c.name.as_str()));
        text.push_str("  switch (x->tag) {\n");
        for (c, case) in cases.iter().enumerate() {
            _ = writeln!(text, "    case {}:", self.layouts.case_name(id, c as u32));
            let name = case.name.as_str();
            if case.payload.is_empty() {
                _ = writeln!(
                    text,
                    "      mos_json_name_value(w, \"{name}\");\n      break;"
                );
                continue;
            }
            _ = writeln!(
                text,
                "      mos_json_open(w, '{{');\n      MOS_JSON_NAME(w, \"{name}\");"
            );
            let place = |p: usize, field: &str| {
                let place = if case.payload.len() == 1 {
                    format!("x->as.{}", members[c])
                } else {
                    format!("x->as.{}.{field}", members[c])
                };
                if self.layouts.is_boxed(id, c as u32, p as u32) {
                    format!("{place}->value")
                } else {
                    place
                }
            };
            if let [(None, ty)] = case.payload.as_slice() {
                _ = writeln!(text, "      {};", self.json_put(needs, *ty, &place(0, "")));
            } else {
                let fields = payload_names(case);
                let entry = |(p, (name, ty)): (usize, &(Option<mosaic_base::Symbol>, TyId))| {
                    (
                        name.map_or_else(|| p.to_string(), |n| n.as_str().to_owned()),
                        *ty,
                        place(p, &fields[p]),
                    )
                };
                let entries: Vec<_> = case.payload.iter().enumerate().map(entry).collect();
                self.write_object(needs, text, &entries, &[], None, "      ");
            }
            text.push_str("      mos_json_close(w, '}');\n      break;\n");
        }
        text.push_str("  }\n");
    }

    /// `static const char *const Tone_names[] = {"info", "good"};`
    fn case_names(&self, id: EnumId) -> String {
        let names: Vec<String> = self.program.enums[id]
            .cases
            .iter()
            .map(|c| format!("\"{}\"", c.name))
            .collect();
        let name = self.layouts.enum_name(id);
        format!(
            "#if !defined({name}_NAMES)\n#define {name}_NAMES\nstatic const char *const {name}_names[] = {{{}}};\n#endif\n",
            names.join(", ")
        )
    }

    fn json_list(&self, needs: &mut Needs, name: &str, of: TyId) -> String {
        let (put, get) = (
            self.json_put_at(needs, of, Op::Write),
            self.json_get(needs, of, Op::Read),
        );
        format!(
            "MOS_JSON_LIST({name}, {}, {put}, {get})",
            self.layouts.name(of)
        )
    }

    fn json_set(&self, needs: &mut Needs, name: &str, of: TyId) -> String {
        let (put, get) = (
            self.json_put_at(needs, of, Op::Write),
            self.json_get(needs, of, Op::Read),
        );
        format!(
            "MOS_JSON_SET({name}, {}, {put}, {get}, {})",
            self.layouts.name(of),
            self.owner_at(needs, of, Op::Drop)
        )
    }

    fn json_map(&self, needs: &mut Needs, name: &str, k: TyId, v: TyId) -> String {
        let (put_k, get_k) = (
            self.json_put_at(needs, k, Op::WriteKey),
            self.json_get(needs, k, Op::ReadKey),
        );
        let (put_v, get_v) = (
            self.json_put_at(needs, v, Op::Write),
            self.json_get(needs, v, Op::Read),
        );
        let drop = self.owner_at(needs, k, Op::Drop);
        let (k, v) = (self.layouts.name(k), self.layouts.name(v));
        format!("MOS_JSON_MAP({name}, {k}, {v}, {put_k}, {put_v}, {get_k}, {get_v}, {drop})")
    }

    pub(super) fn json_read(&self, needs: &mut Needs, ty: TyId, op: Op) -> String {
        if let Ty::Refined(id) = self.program.types.get(ty) {
            return self.read_refined(needs, ty, *id, op);
        }
        let layout = self.layouts.get(ty);
        if matches!(layout.repr, Repr::List(_) | Repr::Set(_) | Repr::Map(..)) {
            // The macros make both.
            needs.add(Item::Op(ty, Op::Write));
            return String::new();
        }
        let mut before = String::new();
        let mut text = format!("{} {{\n", self.op_head(ty, op));
        match &layout.repr {
            Repr::Case { .. } => {
                let Ty::Enum(id, _) = self.program.types.get(ty) else {
                    return text + "  return false;\n}\n";
                };
                before = self.case_names(*id);
                let count = self.program.enums[*id].cases.len();
                _ = writeln!(
                    text,
                    "  return mos_json_read_case(r, {}_names, {count}, out);",
                    self.layouts.enum_name(*id)
                );
            }
            Repr::OptBool => text.push_str(
                "  bool value;\n  if (mos_json_null(r)) return *out = MOS_NO_BOOL, true;\n  \
                 if (!mos_json_read_bool(r, &value)) return false;\n  return *out = value, true;\n",
            ),
            Repr::OptCase { .. } | Repr::OptPointer(_) => {
                let Ty::Optional(of) = self.program.types.get(ty) else {
                    return text + "  return false;\n}\n";
                };
                let get = self.json_read_into(needs, *of, "*out");
                _ = writeln!(
                    text,
                    "  if (mos_json_null(r)) return *out = {}, true;\n  return {get};",
                    self.none(ty)
                );
            }
            Repr::OptBox(of) => {
                let get = self.json_read_into(needs, *of, "value");
                let (name, boxed) = (self.ty(needs, *of), self.layouts.box_name(*of));
                _ = writeln!(text, "  {name} value;");
                if self.form(*of) != JsonForm::Any {
                    text.push_str("  if (mos_json_null(r)) return *out = NULL, true;\n");
                }
                _ = writeln!(
                    text,
                    "  if (!{get}) return false;\n  return *out = {boxed}_new(&value), true;"
                );
            }
            Repr::Opt(_) => {
                let get = self
                    .json_read_into(needs, ty, "(*out)")
                    .replace("(*out).", "out->");
                _ = writeln!(text, "  return {get};");
            }
            Repr::Struct(id) if self.form(ty) == JsonForm::Rest => {
                let place = format!("out->{}", self.layouts.field_name(*id, 0));
                let get = self.json_read_into(needs, self.layouts.field_ty(*id, 0), &place);
                _ = writeln!(text, "  return {get};");
            }
            Repr::Struct(id) if self.form(ty) != JsonForm::Parts => {
                let get = self.moment(self.form(ty), *id, ["mos_json_read_", "r", "&out->"]);
                _ = writeln!(text, "  return {get};");
            }
            Repr::Enum(id) if self.form(ty) == JsonForm::Any => {
                self.read_any(needs, &mut text, *id);
            }
            Repr::Struct(id) => {
                let entry = |(i, f): (usize, &mosaic_ir::Field)| Entry {
                    name: f.name.as_str().to_owned(),
                    ty: self.layouts.field_ty(*id, i as u32),
                    place: format!("out->{}", self.layouts.field_name(*id, i as u32)),
                    boxed: None,
                    missing: match (&f.default, self.program.types.get(self.layouts.base(f.ty))) {
                        (Some(_), _) => Some(Missing::Value(self.default_of(*id, i as u32))),
                        (None, Ty::Optional(_)) => Some(Missing::None),
                        _ => None,
                    },
                };
                let rest = self.json_forms.rest_of(self.program, *id);
                let fields = self.program.structs[*id].fields.iter().enumerate();
                let fields = fields.filter(|(i, _)| Some(*i) != rest);
                for (i, f) in fields.clone() {
                    if f.default.is_some() {
                        needs.add(Item::Default(*id, i as u32));
                    }
                }
                let entries: Vec<Entry> = fields.map(entry).collect();
                let others = self.others(*id, "out");
                self.read_object(needs, &mut text, &entries, others.as_ref(), "false");
            }
            Repr::Tuple(parts) => self.read_tuple(needs, &mut text, parts),
            Repr::Enum(id) => self.read_variant(needs, &mut before, &mut text, ty, *id),
            _ => text.push_str("  return false;\n"),
        }
        format!("{before}{text}}}\n")
    }

    /// The default value of a field, as it lies in the struct. The function gives one of the type of the program.
    fn default_of(&self, id: StructId, field: u32) -> String {
        let (value, ty) = (
            format!("{}()", self.default_name(id, field)),
            self.layouts.field_ty(id, field),
        );
        if self.layouts.is_held(ty) {
            format!("{}_take({value})", self.layouts.name(ty))
        } else {
            value
        }
    }

    fn read_refined(
        &self,
        needs: &mut Needs,
        ty: TyId,
        id: mosaic_ir::RefinedId,
        op: Op,
    ) -> String {
        let refined = &self.program.refined[id];
        let base = refined.base;
        let get = format!("{}(r, out)", self.json_get(needs, base, op));
        let accepts = self.accepts(needs, id, "*out");
        let drop = self
            .drop(needs, base, "*out")
            .map_or_else(String::new, |d| format!("{d}, "));
        format!(
            "{} {{\n  if (!{get}) return false;\n  if ({accepts}) return true;\n  return {drop}mos_json_refused(r, \"{}\");\n}}\n",
            self.op_head(ty, op),
            refined.name
        )
    }

    /// Reads the entries of an object, those that aren't in `entries` into `others`. `refused` is what the function gives when one can't be read.
    fn read_object(
        &self,
        needs: &mut Needs,
        text: &mut String,
        entries: &[Entry],
        others: Option<&Others>,
        refused: &str,
    ) {
        let count = entries.len();
        if count == 0 && others.is_none() {
            _ = writeln!(
                text,
                "  mos_spot at[1];\n  MOS_UNUSED(out);\n  return mos_json_fields(r, NULL, 0, at) || {refused};"
            );
            return;
        }
        let names = if count == 0 { "NULL" } else { "names" };
        if count > 0 {
            _ = writeln!(text, "  {}", names_of(entries.iter().map(|e| &e.name)));
        }
        _ = writeln!(text, "  mos_spot at[{count} + 1];");
        if let Some(Others { ty, place }) = others {
            let map = self.ty(needs, *ty);
            _ = writeln!(
                text,
                "  mos_json_rest rest;\n  if (!mos_json_fields_and_rest(r, {names}, {count}, at, &rest)) return {refused};\n  {place} = {map}_new(0);"
            );
            _ = writeln!(
                text,
                "  for (uint32_t i; (i = mos_json_entry(r, {names}, at, {count}, &rest)) <= {count};) {{\n    bool ok = false;\n    switch (i) {{"
            );
        } else {
            _ = writeln!(
                text,
                "  if (!mos_json_fields(r, names, {count}, at)) return {refused};"
            );
            _ = writeln!(
                text,
                "  for (uint32_t i; (i = mos_json_field(r, at, {count})) < {count};) {{\n    bool ok = false;\n    switch (i) {{"
            );
        }
        for (i, e) in entries.iter().enumerate() {
            match &e.boxed {
                None => {
                    _ = writeln!(
                        text,
                        "      case {i}: ok = {}; break;",
                        self.json_read_into(needs, e.ty, &e.place)
                    )
                }
                Some(boxed) => {
                    let get = self.json_read_into(needs, e.ty, "part");
                    let name = self.ty(needs, e.ty);
                    _ = writeln!(
                        text,
                        "      case {i}: {{\n        {name} part;\n        if ((ok = {get})) {} = {boxed}_new(&part);\n        break;\n      }}",
                        e.place
                    );
                }
            }
        }
        if let Some(Others { ty, place }) = others {
            needs.add(Item::Op(*ty, Op::ReadRest));
            let read = self.op_name(*ty, Op::ReadRest);
            _ = writeln!(
                text,
                "      case {count}:\n        if (!{read}(r, &rest, &{place})) goto fail;\n        continue;"
            );
        }
        _ = writeln!(
            text,
            "    }}\n    if (!ok) {{\n      mos_json_in_field(r, {names}, at, i);\n      goto fail;\n    }}\n  }}"
        );
        for (i, e) in entries.iter().enumerate() {
            if e.missing.is_none() {
                _ = writeln!(
                    text,
                    "  if (!mos_json_has(at[{i}])) {{\n    mos_json_no_field(r, names[{i}]);\n    goto fail;\n  }}"
                );
            }
        }
        for (i, e) in entries.iter().enumerate() {
            let value = match &e.missing {
                None => continue,
                Some(Missing::Value(value)) => match &e.boxed {
                    Some(boxed) => {
                        let name = self.ty(needs, e.ty);
                        format!(
                            "{{\n    {name} part = {value};\n    {} = {boxed}_new(&part);\n  }}",
                            e.place
                        )
                    }
                    None => format!("{} = {value};", e.place),
                },
                Some(Missing::None) => match self.layouts.get(e.ty).repr {
                    Repr::Opt(_) => format!("{}.has = false;", e.place),
                    _ => format!("{} = {};", e.place, self.none(e.ty)),
                },
            };
            _ = writeln!(text, "  if (!mos_json_has(at[{i}])) {value}");
        }
        if others.is_some() {
            text.push_str("  mos_json_entries_drop(rest.entries);\n");
        }
        text.push_str("  return true;\n");
        text.push_str("fail:\n");
        if let Some(Others { ty, place }) = others {
            text.push_str("  mos_json_entries_drop(rest.entries);\n");
            if let Some(drop) = self.drop(needs, *ty, place) {
                _ = writeln!(text, "  {drop};");
            }
        }
        for (i, e) in entries.iter().enumerate().rev() {
            let drop = match &e.boxed {
                Some(boxed) => Some(format!("{boxed}_drop({})", e.place)),
                None => self.drop(needs, e.ty, &e.place),
            };
            if let Some(drop) = drop {
                _ = writeln!(text, "  if (mos_json_has(at[{i}])) {drop};");
            }
        }
        _ = writeln!(text, "  return {refused};");
    }

    fn read_tuple(&self, needs: &mut Needs, text: &mut String, parts: &[TyId]) {
        let count = parts.len();
        _ = writeln!(
            text,
            "  mos_spot at[{count}];\n  if (!mos_json_tuple(r, {count}, at)) return false;"
        );
        for (i, part) in parts.iter().enumerate() {
            let get = self.json_read_into(needs, *part, &format!("out->_{i}"));
            let drops: Vec<String> = (0..i)
                .rev()
                .filter_map(|j| self.drop(needs, parts[j], &format!("out->_{j}")))
                .collect();
            let before = if drops.is_empty() {
                String::new()
            } else {
                format!("{}, ", drops.join(", "))
            };
            _ = writeln!(
                text,
                "  if (at[{i}].at == MOS_MISSING) return {before}mos_json_no_item(r, {i});\n  r->now = at[{i}];"
            );
            _ = writeln!(
                text,
                "  if (!{get}) return {before}mos_json_in_item(r, {i});"
            );
        }
        text.push_str("  return true;\n");
    }

    fn read_variant(
        &self,
        needs: &mut Needs,
        before: &mut String,
        text: &mut String,
        ty: TyId,
        id: EnumId,
    ) {
        let cases = &self.program.enums[id].cases;
        let members = super::layout::members(cases.iter().map(|c| c.name.as_str()));
        let name = self.layouts.name(ty);
        let list: Vec<String> = cases
            .iter()
            .map(|c| format!("{{\"{}\", {}}}", c.name, !c.payload.is_empty()))
            .collect();
        let mut reads = String::new();
        for (c, case) in cases.iter().enumerate() {
            let place = |p: usize, field: &str| Entry {
                name: case.payload[p]
                    .0
                    .map_or_else(|| p.to_string(), |n| n.as_str().to_owned()),
                ty: case.payload[p].1,
                place: if case.payload.len() == 1 {
                    format!("out->as.{}", members[c])
                } else {
                    format!("out->as.{}.{field}", members[c])
                },
                boxed: self
                    .layouts
                    .is_boxed(id, c as u32, p as u32)
                    .then(|| self.layouts.box_name(case.payload[p].1).to_owned()),
                missing: match (
                    case.default_of(p),
                    self.program.types.get(self.layouts.base(case.payload[p].1)),
                ) {
                    (Some(_), _) => Some(Missing::Value(format!(
                        "{}()",
                        self.part_default_name(id, c as u32, p as u32)
                    ))),
                    (None, Ty::Optional(_)) => Some(Missing::None),
                    _ => None,
                },
            };
            let tag = self.layouts.case_name(id, c as u32);
            match case.payload.as_slice() {
                [] => {}
                [(None, part)] => {
                    let entry = place(0, "");
                    if let Some(boxed) = entry.boxed {
                        let get = self.json_read_into(needs, *part, "part");
                        let part = self.ty(needs, *part);
                        _ = writeln!(
                            reads,
                            "    case {tag}: {{\n      {part} part;\n      if ((ok = {get})) {} = {boxed}_new(&part);\n      break;\n    }}",
                            entry.place
                        );
                    } else {
                        _ = writeln!(
                            reads,
                            "    case {tag}: ok = {}; break;",
                            self.json_read_into(needs, *part, &entry.place)
                        );
                    }
                }
                _ => {
                    let fields = payload_names(case);
                    let entries: Vec<Entry> = (0..case.payload.len())
                        .map(|p| place(p, &fields[p]))
                        .collect();
                    for p in (0..case.payload.len()).filter(|p| case.default_of(*p).is_some()) {
                        needs.add(Item::PartDefault(id, c as u32, p as u32));
                    }
                    let function =
                        format!("{name}_{}_read", crate::names::plain(case.name.as_str()));
                    _ = writeln!(
                        before,
                        "MOS_LOCAL bool {function}(mos_reader *r, {name} *out) {{"
                    );
                    self.read_object(needs, before, &entries, None, "false");
                    before.push_str("}\n");
                    _ = writeln!(reads, "    case {tag}: ok = {function}(r, out); break;");
                }
            }
        }
        _ = writeln!(
            text,
            "  static const mos_json_case cases[] = {{{}}};\n  uint8_t tag;\n  bool ok = true;",
            list.join(", ")
        );
        _ = writeln!(
            text,
            "  if (!mos_json_read_variant(r, cases, {}, &tag)) return false;\n  out->tag = tag;\n  switch (tag) {{",
            cases.len()
        );
        text.push_str(&reads);
        _ = writeln!(
            text,
            "  }}\n  return ok || mos_json_in(r, cases[tag].name);"
        );
    }
}

/// `static const char *const names[] = {"id", "text"};`
fn names_of<'n>(names: impl Iterator<Item = &'n String>) -> String {
    let names: Vec<String> = names.map(|name| format!("\"{name}\"")).collect();
    format!(
        "static const char *const names[] = {{{}}};",
        names.join(", ")
    )
}
