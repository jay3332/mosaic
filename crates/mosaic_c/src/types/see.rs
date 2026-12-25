//! Shows the core what a block owns, for finding circles. See [`crate::circles`].

use std::fmt::Write;

use mosaic_ir::TyId;

use super::define::Places;
use super::layout::Repr;
use super::owners::address;
use crate::context::Cx;
use crate::items::{Item, Needs, Op};

impl Cx<'_> {
    /// A statement that shows the visitor `v` what the value in a place owns. `None` when none of it can be in a circle.
    pub(crate) fn see(&self, needs: &mut Needs, ty: TyId, place: &str) -> Option<String> {
        if !self.circles.has_type(&self.layouts, ty) {
            return None;
        }
        let ty = self.layouts.first(ty);
        let layout = self.layouts.get(ty);
        let name = self.op_name(ty, Op::See);
        Some(match &layout.repr {
            Repr::Fn { .. } => format!("mos_see_fn(v, (const mos_fn *){place})"),
            Repr::View | Repr::OptView => format!("mos_see_view(v, {place})"),
            // Null is seen as nothing.
            Repr::OptPointer(of) => return self.see(needs, *of, place),
            Repr::OptBox(of) => self.see_box(needs, *of, place),
            _ => {
                needs.add(Item::Op(ty, Op::See));
                if layout.is_aggregate() {
                    format!("{name}({}, v)", address(place))
                } else {
                    format!("mos_see(v, {place}, {name})")
                }
            }
        })
    }

    fn see_box(&self, needs: &mut Needs, of: TyId, place: &str) -> String {
        let of = self.layouts.first(of);
        needs.add(Item::At(of, Op::See));
        format!("mos_see(v, {place}, {})", self.op_at_name(of, Op::See))
    }

    /// `T_see`: for a struct what is in it, and for a list and the like what is in the block.
    pub(super) fn see_head(&self, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let what = if layout.is_aggregate() {
            format!("const {} *x", layout.name)
        } else {
            "const void *block".to_owned()
        };
        let name = self.op_name(ty, Op::See);
        format!("MOS_LOCAL void {name}({what}, mos_visitor *v)")
    }

    /// The same for the block of a value that is a part of its own type.
    pub(super) fn see_box_head(&self, ty: TyId) -> String {
        let name = self.op_at_name(ty, Op::See);
        format!("MOS_LOCAL void {name}(const void *block, mos_visitor *v)")
    }

    pub(super) fn define_see_box(&self, needs: &mut Needs, ty: TyId) -> String {
        needs.add(Item::Box(ty));
        let see = self.see(needs, ty, "x->value").unwrap_or_default();
        format!(
            "{} {{\n  {} x = ({1})block;\n  {see};\n}}\n",
            self.see_box_head(ty),
            self.layouts.box_name(ty),
        )
    }

    pub(super) fn define_see(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        let mut text = format!("{} {{\n", self.see_head(ty));
        if !layout.is_aggregate() {
            _ = writeln!(text, "  {name} x = ({name})block;");
        }
        match &layout.repr {
            Repr::List(of) => {
                let see = self.see(needs, *of, "x->at[i]").unwrap_or_default();
                _ = writeln!(
                    text,
                    "  for (uint32_t i = 0; i < x->head.count; i++) {see};"
                );
            }
            Repr::Set(of) => {
                let see = self.see(needs, *of, "e->key").unwrap_or_default();
                _ = writeln!(text, "  MOS_ENTRIES({name}, e, x) {see};");
            }
            Repr::Map(k, v) => {
                let parts = [
                    self.see(needs, *k, "e->key"),
                    self.see(needs, *v, "e->value"),
                ];
                let parts: Vec<String> = parts.into_iter().flatten().collect();
                _ = writeln!(text, "  MOS_ENTRIES({name}, e, x) {};", parts.join(", "));
            }
            _ => match self.places(ty) {
                Places::All(parts) => {
                    for (ty, place) in parts {
                        if let Some(see) = self.see(needs, ty, &place) {
                            _ = writeln!(text, "  {see};");
                        }
                    }
                }
                Places::If(ty, place) => {
                    let see = self.see(needs, ty, &place).unwrap_or_default();
                    _ = writeln!(text, "  if (x->has) {see};");
                }
                Places::Cases(cases) => {
                    text.push_str("  switch (x->tag) {\n");
                    for (case, parts) in cases {
                        let parts: Vec<String> = (parts.into_iter())
                            .filter_map(|part| {
                                if !self.circles.has_type(&self.layouts, part.ty) {
                                    return None;
                                }
                                if part.boxed.is_some() {
                                    return Some(self.see_box(needs, part.ty, &part.place));
                                }
                                self.see(needs, part.ty, &part.place)
                            })
                            .collect();
                        if !parts.is_empty() {
                            _ = writeln!(text, "    case {case}: {}; break;", parts.join(", "));
                        }
                    }
                    text.push_str("    default: break;\n  }\n");
                }
            },
        }
        text.push_str("}\n");
        text
    }
}
