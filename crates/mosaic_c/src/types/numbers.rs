//! Gives the scene all numbers in a value, one after the other, as [`mosaic_abi::ValueKind::Numbers`] says.

use std::fmt::Write;

use mosaic_ir::TyId;

use super::define::Places;
use super::layout::Repr;
use super::owners::address;
use crate::context::Cx;
use crate::items::{Item, Needs, Op};

impl Cx<'_> {
    /// A call that gives the scene the numbers in `place`, for the `mos_set_numbers` that comes next.
    pub(crate) fn numbers_place(&self, needs: &mut Needs, ty: TyId, place: &str) -> String {
        let ty = self.layouts.base(ty);
        match &self.layouts.get(ty).repr {
            Repr::Bool | Repr::Int(_) | Repr::F32 | Repr::F64 | Repr::Case { .. } => {
                format!("mos_number((float){place})")
            }
            Repr::Color => format!("mos_number_color({place})"),
            _ => {
                needs.add(Item::Op(ty, Op::Numbers));
                format!("{}({})", self.op_name(ty, Op::Numbers), address(place))
            }
        }
    }

    pub(super) fn numbers(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let mut text = format!("{} {{\n", self.op_head(ty, Op::Numbers));
        if let Repr::Fixed { item, count, .. } = &layout.repr {
            let each = self.numbers_place(needs, *item, "x->at[i]");
            _ = write!(
                text,
                "  mos_number({count});\n  for (uint32_t i = 0; i < {count}; i++) {each};\n}}\n"
            );
            return text;
        }
        if let Repr::List(of) = &layout.repr {
            let item = self.numbers_place(needs, *of, "*e");
            _ = write!(
                text,
                "  mos_number((float)(*x)->head.count);\n  MOS_EACH({}, e, *x) {item};\n}}\n",
                self.layouts.name(*of)
            );
            return text;
        }
        match self.places(ty) {
            Places::All(parts) => {
                for (ty, place) in parts {
                    _ = writeln!(text, "  {};", self.numbers_place(needs, ty, &place));
                }
            }
            // Nothing that is optional has only numbers.
            Places::If(..) => {}
            Places::Cases(cases) => {
                text.push_str("  mos_number((float)x->tag);\n  switch (x->tag) {\n");
                for (case, parts) in cases {
                    if parts.is_empty() {
                        continue;
                    }
                    _ = write!(text, "    case {case}:");
                    for part in parts {
                        let place = match part.boxed {
                            Some(_) => format!("{}->value", part.place),
                            None => part.place,
                        };
                        _ = write!(text, " {};", self.numbers_place(needs, part.ty, &place));
                    }
                    text.push_str(" break;\n");
                }
                text.push_str("    default: break;\n  }\n");
            }
        }
        text.push_str("}\n");
        text
    }
}
