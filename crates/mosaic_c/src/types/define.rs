//! Declarations of types, in an order that C accepts.
//!
//! Most types come after their parts, each with the functions for its owners. Types that need each other are written together: first their
//! names, then what is in them, then everything that works with them.

use std::fmt::Write;

use mosaic_ir::{Ty, TyId};

use super::layout::{Layout, Repr, payload_names};
use crate::context::Cx;
use crate::file::Pieces;
use crate::items::{Item, MapPart, Needs, Op};

/// Types that the headers of the core have.
fn is_known(layout: &Layout) -> bool {
    layout.name.starts_with("mos_")
        || !(layout.is_pointer()
            || layout.is_aggregate()
            || matches!(layout.repr, Repr::OptPointer(_) | Repr::OptBox(_)))
}

impl Cx<'_> {
    /// Declares a type and those that it needs.
    pub(crate) fn define_type(&self, out: &mut Pieces, ty: TyId) {
        let ty = self.layouts.base(ty);
        let layout = self.layouts.get(ty);
        match layout.repr {
            Repr::OptPointer(of) => return out.need(self, Item::Type(self.layouts.base(of))),
            Repr::OptBox(of) => return out.need(self, Item::Box(self.layouts.base(of))),
            _ if is_known(layout) => return,
            _ => {}
        }
        if let Repr::Fixed { of, item, .. } = layout.repr {
            return self.define_fixed(out, ty, of, item);
        }
        if let Some(circle) = self.layouts.circle(ty) {
            if out.start_circle(circle) {
                self.define_circle(out, circle);
            }
            return;
        }
        for part in self.parts(ty) {
            out.need(self, Item::Type(self.layouts.base(part)));
        }
        if layout.is_aggregate() {
            let mut text = String::new();
            let mut needs = Needs::default();
            self.write_struct(&mut text, ty);
            self.write_owners(&mut needs, &mut text, ty);
            out.need_all(self, &needs);
            out.push(&text);
        } else {
            let mut needs = Needs::default();
            let text = self.pointer_type(&mut needs, ty);
            out.need_all(self, &needs);
            out.push(&text);
        }
    }

    /// The types that have to be declared before a type.
    fn parts(&self, ty: TyId) -> Vec<TyId> {
        match self.program.types.get(self.layouts.listed(ty)) {
            Ty::Optional(of) | Ty::List(of) | Ty::Set(of) => vec![*of],
            Ty::Map(k, v) => vec![*k, *v],
            Ty::Tuple(parts) => parts.clone(),
            Ty::Struct(id, _) => (0..self.program.structs[*id].fields.len())
                .map(|i| self.layouts.field_ty(*id, i as u32))
                .collect(),
            Ty::Enum(id, _) => self.program.enums[*id]
                .cases
                .iter()
                .flat_map(|c| &c.payload)
                .map(|(_, ty)| *ty)
                .collect(),
            Ty::Func { params, ret, .. } => params.iter().chain([ret]).copied().collect(),
            _ => Vec::new(),
        }
    }

    fn define_circle(&self, out: &mut Pieces, circle: u32) {
        let is_inside = |ty: TyId| self.layouts.circle(ty) == Some(circle);
        let members: Vec<TyId> = self
            .layouts
            .in_circle(circle)
            .filter(|ty| self.layouts.base(*ty) == *ty)
            .collect();
        for part in members.iter().flat_map(|ty| self.parts(*ty)) {
            if !is_inside(part) {
                out.need(self, Item::Type(self.layouts.base(part)));
            }
        }
        // Names.
        let mut text = String::new();
        let mut boxes = Vec::new();
        for ty in &members {
            let layout = self.layouts.get(*ty);
            if is_known(layout) || matches!(layout.repr, Repr::OptPointer(_)) {
                continue;
            }
            let name = &layout.name;
            if layout.is_aggregate() {
                _ = writeln!(text, "typedef struct {name} {name};");
            } else if !matches!(layout.repr, Repr::OptBox(_)) {
                _ = writeln!(text, "typedef struct {name}_data *{name};");
            }
        }
        for ty in &members {
            for boxed in self.boxed_in(*ty) {
                if !boxes.contains(&boxed) {
                    boxes.push(boxed);
                    let name = self.layouts.box_name(boxed);
                    _ = writeln!(text, "typedef struct {name}_data *{name};");
                }
            }
        }
        // What is in them, those first that are inside of others.
        let mut written = Vec::new();
        for ty in &members {
            self.write_structs(&mut text, *ty, circle, &mut written);
        }
        // What works with them. Each may use all the others.
        let mut needs = Needs::default();
        let mut later = String::new();
        for ty in &written {
            let (name, counted) = (self.layouts.name(*ty), self.layouts.get(*ty).counted);
            if counted {
                _ = writeln!(
                    text,
                    "MOS_INLINE void {name}_keep(const {name} *x);\nMOS_INLINE void {name}_drop({name} *x);"
                );
            }
            self.write_owners(&mut needs, &mut later, *ty);
        }
        for ty in &members {
            let layout = self.layouts.get(*ty);
            if !is_known(layout)
                && layout.is_pointer()
                && !matches!(layout.repr, Repr::OptPointer(_) | Repr::OptBox(_))
            {
                let name = &layout.name;
                _ = writeln!(
                    text,
                    "MOS_INLINE void {name}_drop({name} x);\nMOS_INLINE void {name}_drop_some({name} x);"
                );
                _ = writeln!(later, "{}", self.pointer_type(&mut needs, *ty).trim_end());
                needs.add(Item::Some(*ty));
            }
        }
        for boxed in &boxes {
            let (name, of) = (self.layouts.box_name(*boxed), self.layouts.name(*boxed));
            _ = writeln!(
                text,
                "MOS_INLINE void {name}_drop({name} x);\nMOS_INLINE void {name}_drop_some({name} x);"
            );
            _ = writeln!(later, "MOS_BOX({name}, {of})\nMOS_SOME({name})");
            out.done(Item::Box(*boxed));
        }
        // Functions that the macros above are given have to be declared, and are written behind.
        let (mut early, mut behind) = (Vec::new(), Vec::new());
        for item in needs.iter() {
            match item {
                Item::Kind(ty) if is_inside(ty) => {
                    text.push_str(&self.kind_ahead(ty));
                    behind.push(item);
                }
                Item::At(ty, op) | Item::Op(ty, op) if is_inside(ty) => {
                    text.push_str(&self.op_ahead(item, ty, op));
                    behind.push(item);
                }
                Item::Type(ty) | Item::Box(ty) if is_inside(ty) => {}
                Item::Some(ty) if is_inside(ty) => behind.push(item),
                _ => early.push(item),
            }
        }
        for item in early {
            out.need(self, item);
        }
        text.push_str(&later);
        out.push(&text);
        for item in behind {
            out.need(self, item);
        }
    }

    /// The types that have boxes in a type.
    fn boxed_in(&self, ty: TyId) -> Vec<TyId> {
        match (self.program.types.get(ty), &self.layouts.get(ty).repr) {
            (_, Repr::OptBox(of)) => vec![self.layouts.base(*of)],
            (Ty::Enum(id, _), _) => {
                let cases = self.program.enums[*id].cases.iter().enumerate();
                let parts = cases.flat_map(|(c, case)| {
                    case.payload
                        .iter()
                        .enumerate()
                        .map(move |(p, (_, ty))| (c, p, *ty))
                });
                parts
                    .filter(|(c, p, _)| self.layouts.is_boxed(*id, *c as u32, *p as u32))
                    .map(|(_, _, ty)| self.layouts.base(ty))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn write_structs(&self, out: &mut String, ty: TyId, circle: u32, written: &mut Vec<TyId>) {
        let ty = self.layouts.base(ty);
        let layout = self.layouts.get(ty);
        if self.layouts.circle(ty) != Some(circle)
            || !layout.is_aggregate()
            || is_known(layout)
            || written.contains(&ty)
        {
            return;
        }
        let boxed = self.boxed_in(ty);
        for part in self.parts(ty) {
            if !boxed.contains(&self.layouts.base(part)) {
                self.write_structs(out, part, circle, written);
            }
        }
        written.push(ty);
        self.write_struct(out, ty);
    }

    /// `typedef struct Point { … } Point;`
    fn write_struct(&self, out: &mut String, ty: TyId) {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        let field = |out: &mut String, ty: TyId, field: &str| {
            _ = writeln!(out, "  {} {field};", self.layouts.name(ty));
        };
        match &layout.repr {
            Repr::Struct(id) => {
                _ = writeln!(out, "typedef struct {name} {{");
                for &i in self.layouts.order(*id) {
                    let ty = self.layouts.field_ty(*id, i as u32);
                    field(out, ty, self.layouts.field_name(*id, i as u32));
                }
                if self.program.structs[*id].fields.is_empty() {
                    out.push_str("  uint8_t empty;\n");
                }
                _ = writeln!(out, "}} {name};");
            }
            Repr::Tuple(parts) => {
                _ = writeln!(out, "typedef struct {name} {{");
                for (i, part) in parts.iter().enumerate() {
                    field(out, *part, &format!("_{i}"));
                }
                _ = writeln!(out, "}} {name};");
            }
            Repr::Opt(of) => _ = writeln!(out, "MOS_OPTIONAL({name}, {});", self.layouts.name(*of)),
            Repr::Enum(id) => self.write_enum(out, name, *id),
            _ => {}
        }
    }

    fn write_enum(&self, out: &mut String, name: &str, id: mosaic_ir::EnumId) {
        let cases = &self.program.enums[id].cases;
        let tag = if cases.len() > 255 {
            "uint16_t"
        } else {
            "uint8_t"
        };
        _ = writeln!(out, "typedef struct {name} {{\n  {tag} tag;\n  union {{");
        let names = super::layout::members(cases.iter().map(|c| c.name.as_str()));
        for (c, (case, case_name)) in cases.iter().zip(&names).enumerate() {
            let part = |p: usize, ty: TyId| {
                let ty = if self.layouts.is_boxed(id, c as u32, p as u32) {
                    self.layouts.box_name(ty)
                } else {
                    self.layouts.name(ty)
                };
                ty.to_owned()
            };
            match case.payload.as_slice() {
                [] => {}
                [(_, ty)] => _ = writeln!(out, "    {} {case_name};", part(0, *ty)),
                parts => {
                    out.push_str("    struct {\n");
                    for (p, ((_, ty), field)) in parts.iter().zip(payload_names(case)).enumerate() {
                        _ = writeln!(out, "      {} {field};", part(p, *ty));
                    }
                    _ = writeln!(out, "    }} {case_name};");
                }
            }
        }
        _ = writeln!(out, "  }} as;\n}} {name};");
        self.write_cases(out, id);
    }

    /// `enum { SHAPE_DOT, SHAPE_CIRCLE };`
    pub(crate) fn write_cases(&self, out: &mut String, id: mosaic_ir::EnumId) {
        let cases = &self.program.enums[id].cases;
        out.push_str("enum {");
        for c in 0..cases.len() {
            if c > 0 && c % 12 == 0 {
                out.push_str("\n ");
            }
            _ = write!(
                out,
                " {}{}",
                self.layouts.case_name(id, c as u32),
                if c + 1 < cases.len() { "," } else { "" }
            );
        }
        out.push_str(" };\n");
    }

    /// `T_keep`, `T_drop`, `T_copy` and `T_set` of a struct with counted parts.
    fn write_owners(&self, needs: &mut Needs, out: &mut String, ty: TyId) {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        if !layout.counted {
            return;
        }
        for (op, param) in [
            (Op::Keep, format!("const {name} *x")),
            (Op::Drop, format!("{name} *x")),
        ] {
            let each = |needs: &mut Needs, ty: TyId, place: &str| match op {
                Op::Keep => self.keep(needs, ty, place),
                _ => self.drop(needs, ty, place),
            };
            _ = write!(out, "MOS_INLINE void {name}_{}({param}) {{", op.name());
            match self.places(ty) {
                Places::All(mut places) => {
                    if op == Op::Drop {
                        places.reverse();
                    }
                    let calls: Vec<String> = places
                        .iter()
                        .filter_map(|(ty, place)| each(needs, *ty, place))
                        .collect();
                    _ = writeln!(out, " {}; }}", calls.join(", "));
                }
                Places::If(ty, place) => {
                    _ = writeln!(
                        out,
                        "\n  if (x->has) {};\n}}",
                        each(needs, ty, &place).unwrap_or_default()
                    )
                }
                Places::Cases(cases) => {
                    out.push_str("\n  switch (x->tag) {\n");
                    for (case, mut places) in cases {
                        if op == Op::Drop {
                            places.reverse();
                        }
                        let calls: Vec<String> = places
                            .iter()
                            .filter_map(|p| self.each_part(needs, op, p))
                            .collect();
                        if !calls.is_empty() {
                            _ = writeln!(out, "    case {case}: {}; break;", calls.join(", "));
                        }
                    }
                    out.push_str("    default: break;\n  }\n}\n");
                }
            }
        }
        _ = writeln!(out, "MOS_COPIES({name})");
    }

    /// Keeps or drops a part of a payload, which can be in a box.
    fn each_part(&self, needs: &mut Needs, op: Op, part: &Part) -> Option<String> {
        match (&part.boxed, op) {
            (Some(_), Op::Keep) => Some(format!("mos_keep({})", part.place)),
            (Some(name), _) => Some(format!("{name}_drop({})", part.place)),
            (None, Op::Keep) => self.keep(needs, part.ty, &part.place),
            (None, _) => self.drop(needs, part.ty, &part.place),
        }
    }

    /// The parts of a struct that `x` points to.
    pub(crate) fn places(&self, ty: TyId) -> Places {
        match &self.layouts.get(ty).repr {
            Repr::Struct(id) => {
                let fields = 0..self.program.structs[*id].fields.len() as u32;
                Places::All(
                    fields
                        .map(|i| {
                            (
                                self.layouts.field_ty(*id, i),
                                format!("x->{}", self.layouts.field_name(*id, i)),
                            )
                        })
                        .collect(),
                )
            }
            Repr::Tuple(parts) => Places::All(
                parts
                    .iter()
                    .enumerate()
                    .map(|(i, ty)| (*ty, format!("x->_{i}")))
                    .collect(),
            ),
            Repr::Opt(of) => Places::If(*of, "x->value".into()),
            Repr::Enum(id) => {
                let cases = &self.program.enums[*id].cases;
                let names = super::layout::members(cases.iter().map(|c| c.name.as_str()));
                let parts = |c: usize| {
                    let case = &cases[c];
                    let fields = payload_names(case);
                    let part = |p: usize| Part {
                        ty: case.payload[p].1,
                        place: match fields.len() {
                            1 => format!("x->as.{}", names[c]),
                            _ => format!("x->as.{}.{}", names[c], fields[p]),
                        },
                        boxed: self
                            .layouts
                            .is_boxed(*id, c as u32, p as u32)
                            .then(|| self.layouts.box_name(case.payload[p].1).to_owned()),
                    };
                    (0..case.payload.len()).map(part).collect()
                };
                Places::Cases(
                    (0..cases.len())
                        .map(|c| (self.layouts.case_name(*id, c as u32).to_owned(), parts(c)))
                        .collect(),
                )
            }
            _ => Places::All(Vec::new()),
        }
    }

    /// `MOS_LIST(…)` and the like for a type that is a pointer.
    fn pointer_type(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        match &layout.repr {
            Repr::List(of) => format!(
                "MOS_LIST({name}, {}, {})\n",
                self.layouts.name(*of),
                self.kind(needs, *of)
            ),
            Repr::Set(of) => {
                let (hash, same) = (
                    self.op_at(needs, Op::Hash, *of),
                    self.op_at(needs, Op::SameKey, *of),
                );
                let (keep, drop) = (
                    self.owner_at(needs, *of, Op::Keep),
                    self.owner_at(needs, *of, Op::Drop),
                );
                format!(
                    "MOS_SET({name}, {}, {hash}, {same}, {keep}, {drop})\n",
                    self.layouts.name(*of)
                )
            }
            Repr::Map(k, v) => {
                let (hash, same) = (
                    self.op_at(needs, Op::Hash, *k),
                    self.op_at(needs, Op::SameKey, *k),
                );
                let (keep, drop) = (
                    self.owner_at(needs, *k, Op::Keep),
                    self.owner_at(needs, *k, Op::Drop),
                );
                let (keep_v, drop_v) = (
                    self.owner_at(needs, *v, Op::Keep),
                    self.owner_at(needs, *v, Op::Drop),
                );
                let (k, v) = (self.layouts.name(*k), self.layouts.name(*v));
                format!(
                    "MOS_MAP({name}, {k}, {v}, {hash}, {same}, {keep}, {drop}, {keep_v}, {drop_v})\n"
                )
            }
            Repr::Fn {
                is_async,
                params,
                ret,
            } => {
                let mut args: Vec<String> = params
                    .iter()
                    .map(|p| self.param_ty(needs, *p).trim_end().to_owned())
                    .collect();
                let result = if *is_async {
                    args.push(format!("{} *", self.ty(needs, *ret)));
                    "mos_task *".into()
                } else {
                    self.result_ty(needs, *ret).trim_end().to_owned()
                };
                if args.is_empty() {
                    format!("MOS_FN0({name}, {result})\n")
                } else {
                    format!("MOS_FN({name}, {result}, {})\n", args.join(", "))
                }
            }
            _ => String::new(),
        }
    }

    /// The box of a type that isn't in a circle: only asked for when it is.
    pub(crate) fn define_box(&self, out: &mut Pieces, ty: TyId) {
        out.need(self, Item::Type(ty));
    }

    /// `Point_type`
    pub(crate) fn define_kind(&self, out: &mut Pieces, ty: TyId) {
        out.need(self, Item::Type(ty));
        let layout = self.layouts.get(ty);
        let (name, kind) = (&layout.name, self.kind_name(ty));
        let text = match &layout.repr {
            _ if !layout.counted => {
                format!("static const mos_type {kind} = {{sizeof({name}), NULL, NULL}};\n")
            }
            _ if layout.is_aggregate() && !matches!(layout.repr, Repr::View | Repr::OptView) => {
                format!("MOS_TYPE({name})\n")
            }
            _ => {
                let mut needs = Needs::default();
                let keep = self.keep(&mut needs, ty, "*x").unwrap_or_default();
                let drop = self.drop(&mut needs, ty, "*x").unwrap_or_default();
                out.need_all(self, &needs);
                let start = kind.trim_end_matches("_type");
                format!(
                    "MOS_LOCAL void {start}_keep_all(const void *items, uint32_t count) {{\n  \
                     for (const {name} *x = (const {name} *)items; count > 0; count--, x++) {keep};\n}}\n\
                     MOS_LOCAL void {start}_drop_all(void *items, uint32_t count) {{\n  \
                     for ({name} *x = ({name} *)items; count > 0; count--, x++) {drop};\n}}\n\
                     static const mos_type {kind} = {{sizeof({name}), {start}_keep_all, {start}_drop_all}};\n"
                )
            }
        };
        out.push(&text);
    }

    /// Declares a `mos_type` that is defined later.
    fn kind_ahead(&self, ty: TyId) -> String {
        format!("static const mos_type {};\n", self.kind_name(ty))
    }

    /// `T_keep_some` and the others.
    pub(crate) fn define_some(&self, out: &mut Pieces, ty: TyId) {
        out.need(self, Item::Type(ty));
        let layout = self.layouts.get(ty);
        if !matches!(
            layout.repr,
            Repr::Str | Repr::Foreign(_) | Repr::Image | Repr::Handle(_)
        ) {
            out.push(&format!("MOS_SOME({})\n", layout.name));
        }
    }

    /// `T_keys`, `T_values`, `T_list`
    pub(crate) fn define_map_list(&self, out: &mut Pieces, map: TyId, part: MapPart, list: TyId) {
        out.need(self, Item::Type(map));
        out.need(self, Item::Type(self.layouts.base(list)));
        let mut needs = Needs::default();
        let (name, list_name) = (self.layouts.name(map), self.layouts.name(list));
        let (function, field, ty) = match (&self.layouts.get(map).repr, part) {
            (Repr::Set(of), _) => ("list", "key", *of),
            (Repr::Map(k, _), MapPart::Keys) => ("keys", "key", *k),
            (Repr::Map(_, v), MapPart::Values) => ("values", "value", *v),
            _ => return,
        };
        let keep = self.owner_at(&mut needs, ty, Op::Keep);
        out.need_all(self, &needs);
        out.push(&format!(
            "MOS_MAP_LIST({name}, {list_name}, {function}, {field}, {keep})\n"
        ));
    }
}

/// The parts of a value.
pub(crate) enum Places {
    /// All of them are there.
    All(Vec<(TyId, String)>),
    /// This one, if `x->has`.
    If(TyId, String),
    /// Those of the case that `x->tag` says.
    Cases(Vec<(String, Vec<Part>)>),
}

/// A part of a payload.
pub(crate) struct Part {
    pub ty: TyId,
    pub place: String,
    /// The type of the box that it is in.
    pub boxed: Option<String>,
}
