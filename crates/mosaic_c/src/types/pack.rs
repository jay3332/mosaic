//! Values that go to functions in Rust, Swift and JavaScript, and come back. How they are packed is written in the runtime's `foreign.h`.

use std::fmt::Write;

use mosaic_ir::{OpaqueId, RefinedId, Ty, TyId};

use super::Places;
use super::layout::Repr;
use super::owners::address;
use crate::context::Cx;
use crate::items::{Item, Needs, Op};

impl Cx<'_> {
    /// Whether values of a type are packed as they are in memory.
    fn is_packed(&self, ty: TyId) -> bool {
        matches!(
            self.layouts.get(ty).repr,
            Repr::Bool | Repr::Int(_) | Repr::F32 | Repr::F64 | Repr::Char | Repr::Color
        )
    }

    /// Adds what is in `place` to `p`.
    pub(crate) fn pack_place(&self, needs: &mut Needs, ty: TyId, place: &str) -> String {
        let ty = self.layouts.base(ty);
        match self.layouts.get(ty).repr {
            Repr::Str => format!("mos_pack_str(p, {place})"),
            Repr::Foreign(_) => format!("mos_pack_foreign(p, {place}, at)"),
            Repr::Case { .. } => format!("mos_pack_count(p, {place})"),
            _ if self.is_packed(ty) => format!("MOS_PACK(p, {place})"),
            _ => {
                needs.add(Item::Op(ty, Op::Pack));
                format!("{}(p, {}, at)", self.op_name(ty, Op::Pack), address(place))
            }
        }
    }

    /// Takes a value from `u` into a place: an expression that says whether there was one.
    pub(crate) fn unpack_place(&self, needs: &mut Needs, ty: TyId, place: &str) -> String {
        if !self.layouts.is_held(ty) && !matches!(self.program.types.get(ty), Ty::Refined(_)) {
            match self.layouts.get(ty).repr {
                Repr::Str => return format!("mos_unpack_str(u, {})", address(place)),
                Repr::Char => return format!("mos_unpack_char(u, {})", address(place)),
                Repr::Foreign(of) => {
                    let close = self.closes(needs, of);
                    let get = format!("mos_unpack_handle(u, {}, {close})", address(place));
                    return match self.cancel_name(of) {
                        Some((_, _, cancel)) => {
                            format!("({get} && mos_foreign_with({place}, {cancel}))")
                        }
                        None => get,
                    };
                }
                _ if self.is_packed(ty) => return format!("MOS_UNPACK(u, {place})"),
                _ => {}
            }
        }
        needs.add(Item::Op(ty, Op::Unpack));
        format!("{}(u, {})", self.op_name(ty, Op::Unpack), address(place))
    }

    /// The function that closes a handle.
    fn closes(&self, needs: &mut Needs, of: OpaqueId) -> String {
        needs.add(Item::Close(of));
        if self.is_of_c(of) {
            return self
                .close_name(of)
                .map_or("NULL".to_owned(), |(_, _, name)| name);
        }
        self.close_function(of)
    }

    /// `static void T_pack(mos_pack *p, const T *x, mos_at at)`
    pub(super) fn pack(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        let mut text = format!("{} {{\n  MOS_UNUSED(at);\n", self.op_head(ty, Op::Pack));
        match &layout.repr {
            Repr::List(of) => {
                text.push_str("  mos_pack_count(p, (*x)->head.count);\n");
                let item = self.layouts.name(*of);
                if self.is_packed(*of) {
                    _ = writeln!(
                        text,
                        "  mos_pack_bytes(p, (*x)->at, (size_t)(*x)->head.count * sizeof({item}));"
                    );
                } else {
                    _ = writeln!(
                        text,
                        "  MOS_EACH({item}, e, *x) {};",
                        self.pack_place(needs, *of, "*e")
                    );
                }
            }
            Repr::Set(of) => {
                _ = writeln!(
                    text,
                    "  mos_pack_count(p, (*x)->head.count);\n  MOS_ENTRIES({name}, e, *x) {};",
                    self.pack_place(needs, *of, "e->key")
                );
            }
            Repr::Map(k, v) => {
                let (k, v) = (
                    self.pack_place(needs, *k, "e->key"),
                    self.pack_place(needs, *v, "e->value"),
                );
                _ = writeln!(
                    text,
                    "  mos_pack_count(p, (*x)->head.count);\n  MOS_ENTRIES({name}, e, *x) {{\n    {k};\n    {v};\n  }}"
                );
            }
            Repr::Struct(_) | Repr::Tuple(_) => {
                if let Places::All(places) = self.places(ty) {
                    for (ty, place) in places {
                        _ = writeln!(text, "  {};", self.pack_place(needs, ty, &place));
                    }
                }
                text.push_str("  MOS_UNUSED(p);\n  MOS_UNUSED(x);\n");
            }
            _ => {
                if let Some((of, place)) = self.some_place(ty)
                    && let Some(is_there) = self.is_some(ty, "*x")
                {
                    _ = writeln!(
                        text,
                        "  bool has = {is_there};\n  mos_pack_bool(p, has);\n  if (has) {};",
                        self.pack_place(needs, of, place)
                    );
                }
            }
        }
        text + "}\n"
    }

    /// Of an optional type, and where the value is in `x`.
    fn some_place(&self, ty: TyId) -> Option<(TyId, &'static str)> {
        let Ty::Optional(of) = self.program.types.get(self.layouts.base(ty)) else {
            return None;
        };
        Some(match self.layouts.get(ty).repr {
            Repr::OptBox(_) => (*of, "(*x)->value"),
            Repr::Opt(_) => (*of, "x->value"),
            _ => (*of, "*x"),
        })
    }

    /// `static bool T_unpack(mos_unpack *u, T *out)`. What it has taken is lost when it doesn't work, because the program stops then.
    pub(super) fn unpack(&self, needs: &mut Needs, ty: TyId) -> String {
        if let Ty::Refined(id) = *self.program.types.get(ty) {
            return self.unpack_refined(needs, ty, id);
        }
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        let mut text = format!("{} {{\n", self.op_head(ty, Op::Unpack));
        let count = "  uint32_t count;\n  if (!MOS_UNPACK(u, count)) return false;\n";
        match &layout.repr {
            Repr::Case { .. } => _ = writeln!(text, "{count}  return *out = ({name})count, true;"),
            Repr::List(of) => {
                _ = writeln!(
                    text,
                    "{count}  *out = {name}_new(count);\n  if (count == 0) return true;"
                );
                if self.is_packed(*of)
                    && !matches!(self.layouts.get(*of).repr, Repr::Char)
                    && self.layouts.base(*of) == *of
                {
                    _ = writeln!(
                        text,
                        "  (*out)->head.count = count;\n  return mos_unpack_bytes(u, (*out)->at, (size_t)count * sizeof({}));",
                        self.layouts.name(*of)
                    );
                } else {
                    let item = self.unpack_place(needs, *of, "(*out)->at[i]");
                    _ = writeln!(
                        text,
                        "  for (uint32_t i = 0; i < count; i++) {{\n    if (!{item}) return false;\n    (*out)->head.count++;\n  }}\n  return true;"
                    );
                }
            }
            Repr::Set(of) => {
                let (get, item) = (self.unpack_place(needs, *of, "key"), self.ty(needs, *of));
                let drop = self
                    .drop(needs, *of, "key")
                    .map_or(String::new(), |drop| format!("    {drop};\n"));
                _ = writeln!(
                    text,
                    "{count}  *out = {name}_new(count);\n  while (count-- > 0) {{\n    {item} key;\n    if (!{get}) return false;\n    {name}_insert(out, key);\n{drop}  }}\n  return true;"
                );
            }
            Repr::Map(k, v) => {
                let (get_k, get_v) = (
                    self.unpack_place(needs, *k, "key"),
                    self.unpack_place(needs, *v, "value"),
                );
                let drop = self
                    .drop(needs, *k, "key")
                    .map_or(String::new(), |drop| format!("    {drop};\n"));
                let (k, v) = (self.ty(needs, *k).to_owned(), self.ty(needs, *v).to_owned());
                _ = writeln!(
                    text,
                    "{count}  *out = {name}_new(count);\n  while (count-- > 0) {{\n    {k} key;\n    {v} value;\n    if (!{get_k} || !{get_v}) return false;\n    {name}_put(out, key, value);\n{drop}  }}\n  return true;"
                );
            }
            Repr::Struct(_) | Repr::Tuple(_) => {
                let Places::All(places) = self.places(ty) else {
                    return text + "  return false;\n}\n";
                };
                let gets: Vec<String> = places
                    .iter()
                    .map(|(ty, place)| {
                        self.unpack_place(needs, *ty, &place.replace("x->", "out->"))
                    })
                    .collect();
                if gets.is_empty() {
                    text.push_str("  MOS_UNUSED(u);\n  MOS_UNUSED(out);\n");
                }
                _ = writeln!(
                    text,
                    "  return {};",
                    if gets.is_empty() {
                        "true".to_owned()
                    } else {
                        gets.join(" &&\n         ")
                    }
                );
            }
            _ => {
                let Some((of, _)) = self.some_place(ty) else {
                    return text + "  return false;\n}\n";
                };
                text.push_str("  bool has;\n  if (!MOS_UNPACK(u, has)) return false;\n");
                let none = self.none(ty);
                match layout.repr {
                    Repr::Opt(_) => {
                        let get = self.unpack_place(needs, of, "out->value");
                        _ = writeln!(
                            text,
                            "  if (!has) return *out = {none}, true;\n  out->has = true;\n  return {get};"
                        );
                    }
                    Repr::OptBox(_) => {
                        let (get, item) =
                            (self.unpack_place(needs, of, "value"), self.ty(needs, of));
                        _ = writeln!(
                            text,
                            "  {item} value;\n  if (!has) return *out = {none}, true;\n  if (!{get}) return false;\n  return *out = {}_new(&value), true;",
                            self.layouts.box_name(of)
                        );
                    }
                    Repr::OptBool => {
                        text.push_str("  bool value;\n  if (!has) return *out = MOS_NO_BOOL, true;\n  if (!MOS_UNPACK(u, value)) return false;\n  return *out = value, true;\n");
                    }
                    _ => {
                        let get = self.unpack_place(needs, of, "*out");
                        _ = writeln!(
                            text,
                            "  if (!has) return *out = {none}, true;\n  return {get};"
                        );
                    }
                }
            }
        }
        text + "}\n"
    }

    fn unpack_refined(&self, needs: &mut Needs, ty: TyId, id: RefinedId) -> String {
        let get = self.unpack_place(needs, self.program.refined[id].base, "*out");
        let accepts = self.accepts(needs, id, "*out");
        format!(
            "{} {{\n  return {get} && {accepts};\n}}\n",
            self.op_head(ty, Op::Unpack)
        )
    }
}
