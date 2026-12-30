//! Types in C, and the functions that are made for them.

pub mod circles;
mod define;
mod fixed;
pub mod json;
pub mod layout;
mod mark;
mod numbers;
mod ops;
pub mod owners;
mod pack;
mod see;
mod show;
mod tell;

use mosaic_ir::TyId;

use crate::context::Cx;
pub(crate) use define::Places;
use layout::Repr;

impl Cx<'_> {
    /// `none` of an optional type.
    pub fn none(&self, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        match &layout.repr {
            Repr::OptPointer(_) | Repr::OptBox(_) => "NULL".into(),
            Repr::OptBool => "MOS_NO_BOOL".into(),
            Repr::OptCase { wide } => (if *wide { "UINT16_MAX" } else { "MOS_NO_CASE" }).into(),
            // In a struct in a struct, gcc would like more braces around the 0.
            Repr::Opt(inner)
                if !matches!(
                    self.layouts.get(*inner).repr,
                    Repr::Bool
                        | Repr::Int(_)
                        | Repr::F32
                        | Repr::F64
                        | Repr::Char
                        | Repr::Color
                        | Repr::Case { .. }
                ) =>
            {
                format!("({}){{.has = false}}", layout.name)
            }
            _ => format!("({}){{0}}", layout.name),
        }
    }

    /// Asks whether the optional in a place has a value. `None` for types that aren't optional.
    pub fn is_some(&self, ty: TyId, place: &str) -> Option<String> {
        Some(match &self.layouts.get(ty).repr {
            Repr::OptPointer(_) | Repr::OptBox(_) => format!("{place} != NULL"),
            Repr::OptBool => format!("{place} != MOS_NO_BOOL"),
            Repr::OptCase { wide } => format!(
                "{place} != {}",
                if *wide { "UINT16_MAX" } else { "MOS_NO_CASE" }
            ),
            Repr::OptView => format!("{place}.kind != NULL"),
            Repr::Opt(_) => {
                if let Some(pointer) = place.strip_prefix('*') {
                    format!("{pointer}->has")
                } else {
                    format!("{place}.has")
                }
            }
            _ => return None,
        })
    }
}
