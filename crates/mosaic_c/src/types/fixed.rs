//! Lists `T[4]` that lie in a struct. Only the field has this form. Wherever its value goes, it is a list like any other:
//!
//! ```c
//! typedef struct Fixed_float32_4 { float at[4]; } Fixed_float32_4;
//! ```
//!
//! with `_list` for a list of it, and `_of` and `_take` for the way back. `_take` ends an owner of the list.

use std::fmt::Write;

use mosaic_ir::TyId;

use super::layout::Repr;
use crate::context::Cx;
use crate::file::Pieces;
use crate::items::{Item, Needs, Op};

impl Cx<'_> {
    /// Declares the type, and the functions between it and the list `of`.
    pub(super) fn define_fixed(&self, out: &mut Pieces, ty: TyId, of: TyId, item: TyId) {
        out.need(self, Item::Type(self.layouts.base(item)));
        out.need(self, Item::Type(self.layouts.base(of)));
        let mut needs = Needs::default();
        let Repr::Fixed { count, .. } = self.layouts.get(ty).repr else {
            return;
        };
        let (name, list, item_name) = (
            self.layouts.name(ty),
            self.layouts.name(of),
            self.layouts.name(item),
        );
        let drop = self.drop(&mut needs, of, "list").unwrap_or_default();
        out.need_all(self, &needs);
        let each = format!("for (uint32_t i = 0; i < {count}; i++)");
        let (into, from) = if self.layouts.is_held(item) {
            (
                format!("{each} list->at[i] = {item_name}_list(&x->at[i])"),
                format!("{each} x.at[i] = {item_name}_of(list->at[i])"),
            )
        } else {
            (
                "memcpy(list->at, x->at, sizeof(x->at))".to_owned(),
                "memcpy(x.at, list->at, sizeof(x.at))".to_owned(),
            )
        };
        out.push(&format!(
            "typedef struct {name} {{\n  {item_name} at[{count}];\n}} {name};\n\
             MOS_INLINE {list} {name}_list(const {name} *x) {{\n  {list} list = {list}_new({count});\n  {into};\n  \
             list->head.count = {count};\n  return list;\n}}\n\
             MOS_INLINE {name} {name}_of({list} list) {{\n  {name} x;\n  {from};\n  return x;\n}}\n\
             MOS_INLINE {name} {name}_take({list} list) {{\n  {name} x = {name}_of(list);\n  {drop};\n  return x;\n}}\n\
             MOS_INLINE {name} {name}_filled({item_name} item) {{\n  {name} x;\n  {each} x.at[i] = item;\n  return x;\n}}\n"
        ));
    }

    /// `T_eq` and the like. What isn't about one item after the other is left to the functions of the list.
    pub(super) fn fixed_op(&self, needs: &mut Needs, ty: TyId, op: Op) -> String {
        let Repr::Fixed { of, item, count } = self.layouts.get(ty).repr else {
            return String::new();
        };
        let (name, list) = (self.layouts.name(ty), self.ty(needs, of).to_owned());
        let mut text = format!("{} {{\n", self.op_head(ty, op));
        let each = format!("  for (uint32_t i = 0; i < {count}; i++)");
        let has_same_bytes = matches!(
            self.layouts.get(item).repr,
            Repr::Bool | Repr::Int(_) | Repr::Char | Repr::Color | Repr::Case { .. }
        );
        match op {
            Op::Eq | Op::SameKey | Op::Same | Op::Unchanged if has_same_bytes => {
                text.push_str("  return memcmp(x->at, y->at, sizeof(x->at)) == 0;\n");
            }
            Op::Eq | Op::SameKey | Op::Same | Op::Unchanged => {
                let same = self.op(needs, op, item, "x->at[i]", "y->at[i]");
                _ = write!(
                    text,
                    "{each}\n    if (!({same})) return false;\n  return true;\n"
                );
            }
            Op::Hash => {
                let hash = self.op(needs, op, item, "x->at[i]", "");
                _ = write!(
                    text,
                    "  uint32_t h = mos_hash_u32({count});\n{each} h = mos_hash_and(h, {hash});\n  return h;\n"
                );
            }
            Op::Order => {
                let order = self.op(needs, op, item, "x->at[i]", "y->at[i]");
                _ = write!(
                    text,
                    "{each} {{\n    int order = {order};\n    if (order != 0) return order;\n  }}\n  return 0;\n"
                );
            }
            Op::Read | Op::ReadKey => {
                let get = self.json_read_into(needs, of, "list");
                text.push_str(&read_list(name, &list, &get));
            }
            Op::Unpack => {
                let get = self.unpack_place(needs, of, "list");
                text.push_str(&read_list(name, &list, &get));
            }
            _ => {
                let put = match op {
                    Op::Write | Op::WriteKey => self.json_put(needs, of, "list"),
                    Op::Show => self.show_place(needs, of, "list"),
                    Op::Tell => self.tell_place(needs, of, "list"),
                    Op::Pack => self.pack_place(needs, of, "list"),
                    _ => return String::new(),
                };
                let drop = self.drop(needs, of, "list").unwrap_or_default();
                _ = write!(
                    text,
                    "  {list} list = {name}_list(x);\n  {put};\n  {drop};\n"
                );
            }
        }
        text + "}\n"
    }
}

/// Reads a list with the function of its type, which also asks for the number of items.
fn read_list(name: &str, list: &str, get: &str) -> String {
    format!(
        "  {list} list;\n  if (!{get}) return false;\n  return *out = {name}_take(list), true;\n"
    )
}
