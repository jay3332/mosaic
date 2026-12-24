//! `Lanes<T>`: many values at once, in registers of the processor. `lanes.h` has the operations, for 16 lanes and for 32.

use mosaic_ir::{Expr, TyId};

use super::Fun;
use super::args::Want;
use super::intrinsic::STOPS;
use super::value::{Fx, Own, Val};
use crate::types::layout::{Repr, lane_suffix};

impl<'p> Fun<'_, 'p> {
    fn lane(&self, ty: TyId) -> &'static str {
        match self.cx.layouts.get(ty).repr {
            Repr::Lanes(of) => lane_suffix(&self.cx.layouts.get(of).repr),
            _ => "i32",
        }
    }

    /// A function of `std/core/simd.mos`.
    pub(crate) fn lanes(&mut self, name: &str, args: &'p [Expr], e: &'p Expr) -> Val {
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Lent)).collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return Val::constant("0", Own::Plain);
        }
        let of = if matches!(name, "all" | "select") {
            self.lane(e.ty)
        } else {
            self.lane(args[0].ty)
        };
        let mut fx = vals.iter().fold(Fx::NONE, |fx, v| fx.and(v.fx));
        let mut texts: Vec<String> = vals.iter().map(|v| v.text.clone()).collect();
        if name.starts_with("shift_") {
            let bits = if of == "i16" { 16 } else { 32 };
            if self.cx.proofs.is_safe(e) {
                fx = fx.and(Fx::RELIES);
            } else {
                fx = fx.and(STOPS);
                texts[1] = format!(
                    "mos_lanes_shift({}, {bits}, {})",
                    texts[1],
                    self.cx.at(e.span)
                );
            }
        }
        let name = match name {
            "to_int_clamped" => "to_i32",
            "to_int" => "to_i32",
            "to_int16" => "to_i16",
            "to_int16_clamped" => "to_i16",
            "to_uint8_clamped" => "to_u8",
            "to_float32" => "to_f32",
            name => name,
        };
        self.cx.ty(&mut self.needs, e.ty);
        Val::one(format!("mos_lanes16_{name}_{of}({})", texts.join(", ")), fx)
    }
}
