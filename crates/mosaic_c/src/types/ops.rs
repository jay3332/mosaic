//! Equality, order and hashes, made for every type that needs them.
//!
//! [`Cx::op`] gives an expression for two values in places. Structs, lists and so on get a function; the core's macros take the names of
//! functions with pointers as parameters, which [`Cx::op_at`] gives.

use std::fmt::Write;

use mosaic_ir::{Ty, TyId};

use super::define::Places;
use super::layout::Repr;
use super::owners::address;
use crate::context::Cx;
use crate::file::Pieces;
use crate::items::{Item, Needs, Op};

impl Cx<'_> {
    /// The operation that gives the same results for a type and is used by more types.
    fn simplest(&self, op: Op, ty: TyId) -> Op {
        match op {
            // Sets always compare their items as keys.
            Op::SameKey
                if !self.has_float(ty) || matches!(self.layouts.get(ty).repr, Repr::Set(_)) =>
            {
                Op::Eq
            }
            Op::Same if self.has_func(ty) => Op::Same,
            Op::Unchanged if self.has_func(ty) => Op::Unchanged,
            Op::Same | Op::Unchanged if !self.has_float(ty) && !self.has_map(ty) => Op::Eq,
            Op::Unchanged => Op::Same,
            _ => op,
        }
    }

    /// Whether `==` on a type compares numbers that can be NaN.
    fn has_float(&self, ty: TyId) -> bool {
        self.contains(ty, &|repr| matches!(repr, Repr::F32 | Repr::F64))
    }

    /// Whether a type has functions in it, which can't be compared.
    fn has_func(&self, ty: TyId) -> bool {
        self.contains(ty, &|repr| matches!(repr, Repr::Fn { .. }))
    }

    fn has_map(&self, ty: TyId) -> bool {
        self.contains(ty, &|repr| matches!(repr, Repr::Map(..) | Repr::Set(_)))
    }

    fn contains(&self, ty: TyId, wanted: &dyn Fn(&Repr) -> bool) -> bool {
        let mut seen = Vec::new();
        let mut waiting = vec![self.layouts.base(ty)];
        while let Some(ty) = waiting.pop() {
            if seen.contains(&ty) {
                continue;
            }
            seen.push(ty);
            if wanted(&self.layouts.get(ty).repr) {
                return true;
            }
            match self.program.types.get(self.layouts.listed(ty)) {
                Ty::Func { .. } => {}
                Ty::Optional(of) | Ty::List(of) | Ty::Set(of) => {
                    waiting.push(self.layouts.base(*of))
                }
                Ty::Map(k, v) => waiting.extend([*k, *v].map(|ty| self.layouts.base(ty))),
                Ty::Tuple(parts) => waiting.extend(parts.iter().map(|ty| self.layouts.base(*ty))),
                Ty::Struct(id, _) => waiting.extend(
                    self.program.structs[*id]
                        .fields
                        .iter()
                        .map(|f| self.layouts.base(f.ty)),
                ),
                Ty::Enum(id, _) => {
                    let parts = self.program.enums[*id]
                        .cases
                        .iter()
                        .flat_map(|c| &c.payload);
                    waiting.extend(parts.map(|(_, ty)| self.layouts.base(*ty)));
                }
                _ => {}
            }
        }
        false
    }

    /// Compares or hashes what is in one or two places. [`Op::Order`] gives a number; see there.
    pub fn op(&self, needs: &mut Needs, op: Op, ty: TyId, a: &str, b: &str) -> String {
        let op = self.simplest(op, ty);
        let ty = self.layouts.first(ty);
        let layout = self.layouts.get(ty);
        let call = |needs: &mut Needs, name: &str| {
            if op != Op::Hash {
                format!("{name}({a}, {b})")
            } else {
                _ = needs;
                format!("{name}({a})")
            }
        };
        match (&layout.repr, op) {
            (Repr::Unit | Repr::Nothing, Op::Eq) => "true".into(),
            (Repr::Unit | Repr::Nothing, Op::Hash) => "1".into(),
            (Repr::Unit | Repr::Nothing, _) => "0".into(),
            (Repr::Str, Op::Eq) => call(needs, "mos_str_eq"),
            (Repr::Str, Op::Hash) => call(needs, "mos_str_hash"),
            (Repr::Str, Op::Order) => call(needs, "mos_str_order"),
            (Repr::F32 | Repr::F64, Op::SameKey) => call(needs, "mos_same_key_f64"),
            (Repr::F32 | Repr::F64, Op::Same | Op::Unchanged) => call(needs, "mos_same_f64"),
            (Repr::F32 | Repr::F64, Op::Hash) => call(needs, "mos_hash_f64"),
            (Repr::F32 | Repr::F64, Op::Order) => call(needs, "mos_order_f64"),
            (Repr::Fn { .. }, Op::Same) => "false".into(),
            (Repr::Fn { .. }, Op::Unchanged) => "true".into(),
            (Repr::Image, Op::Eq | Op::Same) => call(needs, "mos_image_eq"),
            (Repr::Image, Op::Hash) => call(needs, "mos_image_hash"),
            (Repr::OptPointer(of), Op::Eq) if self.layouts.get(*of).repr == Repr::Str => {
                call(needs, "mos_str_eq_some")
            }
            (Repr::OptPointer(of), Op::Hash) if self.layouts.get(*of).repr == Repr::Str => {
                call(needs, "mos_str_hash_some")
            }
            _ if !layout.is_aggregate() && !layout.counted => match op {
                Op::Hash => format!("mos_hash_u64((uint64_t){a})"),
                Op::Order => format!("({a} > {b}) - ({a} < {b})"),
                _ => format!("{a} == {b}"),
            },
            _ => {
                needs.add(Item::Op(ty, op));
                let name = self.op_name(ty, op);
                match (layout.is_aggregate(), op) {
                    (true, Op::Hash) => format!("{name}({})", address(a)),
                    (true, _) => format!("{name}({}, {})", address(a), address(b)),
                    (false, _) => call(needs, &name),
                }
            }
        }
    }

    /// A function or macro for two pointers to values, as the macros of the core want it.
    pub fn op_at(&self, needs: &mut Needs, op: Op, ty: TyId) -> String {
        let op = self.simplest(op, ty);
        let ty = self.layouts.first(ty);
        let layout = self.layouts.get(ty);
        match (&layout.repr, op) {
            (Repr::Str, Op::Eq) => "MOS_STR_SAME".into(),
            (Repr::Str, Op::Hash) => "MOS_STR_HASH".into(),
            (Repr::F32 | Repr::F64, Op::SameKey) => "MOS_F64_SAME".into(),
            (Repr::F32 | Repr::F64, Op::Same | Op::Unchanged) => "MOS_SAME_F64".into(),
            (Repr::Fn { .. }, Op::Same) => "MOS_NEVER_SAME".into(),
            (Repr::Fn { .. }, Op::Unchanged) => "MOS_ALWAYS_SAME".into(),
            (Repr::F32 | Repr::F64, Op::Hash) => "MOS_F64_HASH".into(),
            _ if !layout.is_aggregate() && !layout.counted && op == Op::Hash => {
                "MOS_HASH_INT".into()
            }
            _ if !layout.is_aggregate() && !layout.counted && op != Op::Order => "MOS_SAME".into(),
            _ if layout.is_aggregate() => {
                needs.add(Item::Op(ty, op));
                self.op_name(ty, op)
            }
            _ => {
                needs.add(Item::At(ty, op));
                self.op_at_name(ty, op)
            }
        }
    }

    /// Declares what [`Self::define_op`] or [`Self::define_at`] writes.
    pub(super) fn op_ahead(&self, item: Item, ty: TyId, op: Op) -> String {
        match item {
            _ if op == Op::Mark => format!(
                "{};\n",
                match item {
                    Item::At(..) => self.mark_box_head(ty),
                    _ => self.mark_head(ty),
                }
            ),
            _ if op == Op::See => format!(
                "{};\n",
                match item {
                    Item::At(..) => self.see_box_head(ty),
                    _ => self.see_head(ty),
                }
            ),
            Item::At(..) => format!("{};\n", self.at_head(ty, op)),
            _ => format!("{};\n", self.op_head(ty, op)),
        }
    }

    fn at_head(&self, ty: TyId, op: Op) -> String {
        let (name, ty) = (self.op_at_name(ty, op), self.layouts.name(ty));
        match op {
            Op::Keep => format!("MOS_INLINE void {name}(const {ty} *x)"),
            Op::Drop => format!("MOS_INLINE void {name}({ty} *x)"),
            Op::Hash => format!("MOS_INLINE uint32_t {name}(const {ty} *x)"),
            Op::Order => format!("MOS_INLINE int {name}(const {ty} *x, const {ty} *y)"),
            _ => format!("MOS_INLINE bool {name}(const {ty} *x, const {ty} *y)"),
        }
    }

    /// The function that calls [`Self::op`] or an owner function for pointers to values.
    pub(crate) fn define_at(&self, out: &mut Pieces, ty: TyId, op: Op) {
        out.need(self, Item::Type(ty));
        let mut needs = Needs::default();
        if op == Op::Mark {
            let text = self.define_mark_box(&mut needs, ty);
            out.push(&format!("{};\n", self.mark_box_head(ty)));
            out.need_all(self, &needs);
            return out.push(&text);
        }
        if op == Op::See {
            let text = self.define_see_box(&mut needs, ty);
            out.push(&format!("{};\n", self.see_box_head(ty)));
            out.need_all(self, &needs);
            return out.push(&text);
        }
        let body = match op {
            Op::Keep => self.keep(&mut needs, ty, "*x").unwrap_or_default(),
            Op::Drop => self.drop(&mut needs, ty, "*x").unwrap_or_default(),
            _ => format!("return {}", self.op(&mut needs, op, ty, "*x", "*y")),
        };
        out.need_all(self, &needs);
        out.push(&format!("{} {{ {body}; }}\n", self.at_head(ty, op)));
    }

    pub(super) fn op_head(&self, ty: TyId, op: Op) -> String {
        let (layout, self_ty) = (self.layouts.get(ty), ty);
        let (name, ty) = (self.op_name(ty, op), &layout.name);
        let param = |x: &str| {
            if layout.is_aggregate() {
                format!("const {ty} *{x}")
            } else {
                format!("{ty} {x}")
            }
        };
        match op {
            Op::See => self.see_head(self_ty),
            Op::Mark => self.mark_head(self_ty),
            Op::Hash => format!("MOS_LOCAL uint32_t {name}({})", param("x")),
            Op::Numbers => format!("MOS_LOCAL void {name}(const {ty} *x)"),
            Op::Order => format!("MOS_LOCAL int {name}({}, {})", param("x"), param("y")),
            Op::Write | Op::WriteKey => {
                format!("MOS_LOCAL void {name}(mos_writer *w, const {ty} *x)")
            }
            Op::WriteRest => format!(
                "MOS_LOCAL void {name}(mos_writer *w, const {ty} *value, const char *const *names, uint32_t count)"
            ),
            Op::ReadRest => {
                format!("MOS_LOCAL bool {name}(mos_reader *r, mos_json_rest *rest, {ty} *out)")
            }
            Op::Show | Op::Tell => format!("MOS_LOCAL void {name}(mos_str *to, const {ty} *x)"),
            Op::Read | Op::ReadKey => format!("MOS_LOCAL bool {name}(mos_reader *r, {ty} *out)"),
            Op::Pack => format!("MOS_LOCAL void {name}(mos_pack *p, const {ty} *x, mos_at at)"),
            Op::Unpack => format!("MOS_LOCAL bool {name}(mos_unpack *u, {ty} *out)"),
            _ => format!("MOS_LOCAL bool {name}({}, {})", param("x"), param("y")),
        }
    }

    /// `T_eq` and the like.
    pub(crate) fn define_op(&self, out: &mut Pieces, ty: TyId, op: Op) {
        out.need(self, Item::Type(self.layouts.base(ty)));
        let mut needs = Needs::default();
        let text = match op {
            Op::Numbers => self.numbers(&mut needs, ty),
            _ if self.layouts.is_held(ty) => self.fixed_op(&mut needs, ty, op),
            Op::Write | Op::WriteKey => self.json_write(&mut needs, ty, op),
            Op::Read | Op::ReadKey => self.json_read(&mut needs, ty, op),
            Op::WriteRest | Op::ReadRest => self.json_rest(&mut needs, ty, op),
            Op::Pack => self.pack(&mut needs, ty),
            Op::Unpack => self.unpack(&mut needs, ty),
            Op::Show => self.show(&mut needs, ty),
            Op::Tell => self.tell(&mut needs, ty),
            Op::See => self.define_see(&mut needs, ty),
            Op::Mark => self.define_mark(&mut needs, ty),
            _ => self.compare(&mut needs, ty, op),
        };
        // A type that has itself as a part needs this function while it is made.
        let is_recursive = self.layouts.is_recursive(ty);
        if is_recursive {
            out.push(&format!("{};\n", self.op_head(ty, op)));
        }
        out.need_all(self, &needs);
        out.push(&text);
    }

    fn compare(&self, needs: &mut Needs, ty: TyId, op: Op) -> String {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        let function = self.op_name(ty, op);
        let is_unlike_itself = match op {
            Op::Eq => self.has_float(ty),
            Op::Same => self.has_func(ty),
            _ => false,
        };
        let known = if is_unlike_itself { "false" } else { "a == b" };
        match (&layout.repr, op) {
            (Repr::List(of), Op::Hash) => {
                format!("MOS_LIST_HASH({name}, {})\n", self.op_at(needs, op, *of))
            }
            (Repr::List(of), _) => {
                format!(
                    "MOS_LIST_COMPARE_WITH({function}, {name}, {}, {known})\n",
                    self.op_at(needs, op, *of)
                )
            }
            (Repr::Map(_, v), Op::Hash) => {
                format!("MOS_MAP_HASH({name}, {})\n", self.op_at(needs, op, *v))
            }
            (Repr::Map(k, v), Op::Same | Op::Unchanged) => {
                format!(
                    "MOS_MAP_SAME_WITH({function}, {name}, {}, {}, {known})\n",
                    self.op_at(needs, op, *k),
                    self.op_at(needs, op, *v)
                )
            }
            (Repr::Map(_, v), _) => format!(
                "MOS_MAP_COMPARE_WITH({function}, {name}, {}, {known})\n",
                self.op_at(needs, op, *v)
            ),
            (Repr::Set(_), Op::Hash) => format!("MOS_SET_HASH({name})\n"),
            (Repr::Set(of), Op::Same) => {
                format!("MOS_SET_SAME({name}, {})\n", self.op_at(needs, op, *of))
            }
            (Repr::Set(_), _) => format!("MOS_SET_EQ({name})\n"),
            _ => {
                let mut text = self.op_head(ty, op);
                text.push_str(" {\n");
                if self.layouts.is_recursive(ty) {
                    text.push_str("  MOS_CHECK_DEPTH(0);\n");
                }
                self.compare_parts(needs, &mut text, ty, op, known);
                text.push_str("}\n");
                text
            }
        }
    }

    fn compare_parts(&self, needs: &mut Needs, text: &mut String, ty: TyId, op: Op, known: &str) {
        match &self.layouts.get(ty).repr {
            Repr::OptPointer(of) => {
                let inner = self.op(needs, op, *of, "x", "y");
                if inner == "false" {
                    text.push_str("  return !x && !y;\n");
                } else {
                    self.compare_some(text, op, known, &inner);
                }
            }
            Repr::OptBox(of) => {
                let inner = self.op(needs, op, *of, "x->value", "y->value");
                self.compare_some(text, op, known, &inner);
            }
            Repr::OptView | Repr::View => {
                text.push_str(if op == Op::Hash {
                    "  return mos_hash_u64((uintptr_t)x->of);\n"
                } else {
                    "  return x->kind == y->kind && x->of == y->of;\n"
                });
            }
            _ => match self.places(ty) {
                Places::All(places) => {
                    let parts: Vec<_> = places
                        .into_iter()
                        .map(|(ty, place)| (ty, place, false))
                        .collect();
                    self.compare_all(needs, text, op, &parts, "  ", "1");
                }
                Places::If(of, place) => {
                    match op {
                        Op::Hash => {
                            _ = write!(
                                text,
                                "  if (!x->has) return 1;\n  return mos_hash_and(2, {});\n",
                                self.op(needs, op, of, &place, "")
                            )
                        }
                        Op::Order => text.push_str("  return MOS_UNUSED(x), MOS_UNUSED(y), 2;\n"),
                        _ => {
                            _ = write!(
                                text,
                                "  if (!x->has || !y->has) return x->has == y->has;\n  return {};\n",
                                self.op(needs, op, of, &place, "y->value")
                            )
                        }
                    };
                }
                Places::Cases(cases) => {
                    if op != Op::Hash {
                        text.push_str("  if (x->tag != y->tag) return false;\n");
                    }
                    text.push_str("  switch (x->tag) {\n");
                    for (case, parts) in cases {
                        if parts.is_empty() {
                            continue;
                        }
                        let parts: Vec<_> = parts
                            .into_iter()
                            .map(|p| (p.ty, p.place, p.boxed.is_some()))
                            .collect();
                        _ = writeln!(text, "    case {case}: {{");
                        self.compare_all(needs, text, op, &parts, "      ", "x->tag + 1u");
                        text.push_str("    }\n");
                    }
                    text.push_str(if op == Op::Hash {
                        "    default: return mos_hash_u32(x->tag + 1u);\n  }\n"
                    } else {
                        "    default: return true;\n  }\n"
                    });
                }
            },
        }
    }

    fn compare_some(&self, text: &mut String, op: Op, known: &str, inner: &str) {
        match op {
            Op::Hash => _ = writeln!(text, "  return x ? {inner} : 1;"),
            _ if known == "false" => {
                _ = write!(text, "  if (!x || !y) return x == y;\n  return {inner};\n")
            }
            _ => {
                _ = write!(
                    text,
                    "  if (!x || !y || x == y) return x == y;\n  return {inner};\n"
                )
            }
        }
    }

    /// Compares parts of `x` and `y` one after the other.
    fn compare_all(
        &self,
        needs: &mut Needs,
        text: &mut String,
        op: Op,
        parts: &[(TyId, String, bool)],
        indent: &str,
        start: &str,
    ) {
        let inside = |place: &str, boxed: bool| {
            if boxed {
                format!("{place}->value")
            } else {
                place.to_owned()
            }
        };
        let other = |place: &str| format!("y{}", &place[1..]);
        match op {
            Op::Hash => {
                _ = writeln!(text, "{indent}uint32_t h = {start};");
                for (ty, place, boxed) in parts {
                    let part = self.op(needs, op, *ty, &inside(place, *boxed), "");
                    _ = writeln!(text, "{indent}h = mos_hash_and(h, {part});");
                }
                _ = writeln!(text, "{indent}return MOS_UNUSED(x), h;");
            }
            Op::Order => {
                _ = writeln!(text, "{indent}int order = 0;");
                for (ty, place, boxed) in parts {
                    let part = self.op(
                        needs,
                        op,
                        *ty,
                        &inside(place, *boxed),
                        &inside(&other(place), *boxed),
                    );
                    _ = writeln!(text, "{indent}if (order == 0) order = {part};");
                }
                _ = writeln!(text, "{indent}return MOS_UNUSED(x), MOS_UNUSED(y), order;");
            }
            _ => {
                let mut all = Vec::new();
                for (ty, place, boxed) in parts {
                    let part = self.op(
                        needs,
                        op,
                        *ty,
                        &inside(place, *boxed),
                        &inside(&other(place), *boxed),
                    );
                    if part != "true" {
                        all.push(part);
                    }
                }
                let is_never = all.iter().any(|part| part == "false");
                if is_never || all.is_empty() {
                    let known = !is_never;
                    _ = writeln!(
                        text,
                        "{indent}return MOS_UNUSED(x), MOS_UNUSED(y), {known};"
                    );
                } else {
                    _ = writeln!(text, "{indent}return {};", all.join(" && "));
                }
            }
        }
    }
}
