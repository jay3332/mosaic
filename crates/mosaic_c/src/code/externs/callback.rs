//! Function values that go to libraries: Rust and JavaScript get a `mos_callback`, and what they call it with is packed like results. For C, see
//! [`super::called`].

use std::fmt::Write;

use mosaic_ir::{ExternId, FuncId, TyId};

use super::c::Wire;
use crate::code::quoted;
use crate::context::Cx;
use crate::file::Pieces;
use crate::items::{Item, Needs};
use crate::types::layout::Repr;

impl Cx<'_> {
    /// The parameters and the result of a type of functions that can cross.
    pub(super) fn function_parts(&self, ty: TyId) -> Option<(&[TyId], TyId)> {
        match &self.layouts.get(self.layouts.base(ty)).repr {
            Repr::Fn {
                is_async: false,
                params,
                ret,
            } => Some((params, *ret)),
            _ => None,
        }
    }

    /// Whether everything can cross that such a function takes and gives. A handle that it gives would have no owner while the library uses it.
    pub(super) fn fits_callback(&self, library: ExternId, parts: (&[TyId], TyId)) -> bool {
        let (params, ret) = parts;
        params
            .iter()
            .all(|ty| self.fits(library, *ty, &mut Vec::new()))
            && (self.result_name(ret).is_none()
                || self.fits(library, ret, &mut Vec::new()) && self.handles(ret).is_empty())
    }

    /// Statements that make `callback_{p}` and pack it.
    pub(super) fn pack_callback(
        &self,
        needs: &mut Needs,
        func: FuncId,
        ty: TyId,
        value: &str,
        p: u32,
    ) -> String {
        let has_result = self
            .function_parts(ty)
            .is_some_and(|(_, ret)| self.result_name(ret).is_some());
        needs.add(Item::Callback(self.layouts.base(ty)));
        format!(
            "  mos_callback *callback_{p} = mos_callback_new(&{value}->head, {}_called, {has_result}, {}, at);\n  MOS_PACK(p, callback_{p});\n",
            self.layouts.name(ty),
            quoted(self.program.funcs[func].name.as_str())
        )
    }

    /// `T_called`: takes the arguments out of their block, calls the function, and packs what it gives.
    pub(crate) fn define_callback(&self, out: &mut Pieces, ty: TyId) {
        let Some((params, ret)) = self.function_parts(ty) else {
            return;
        };
        let mut needs = Needs::default();
        let name = self.ty(&mut needs, ty).to_owned();
        let (mut takes, mut drops, mut args) = (String::new(), String::new(), String::from("fn"));
        for (i, param) in params.iter().enumerate() {
            let value = format!("x{i}");
            let shown = quoted(&mosaic_ir::print::ty(self.program, *param).to_string());
            let get = self.unpack_place(&mut needs, *param, &value);
            _ = write!(
                takes,
                "  {} {value};\n  if (!{get}) mos_stop_result(callback->name, \"a value\", {shown}, at);\n",
                self.ty(&mut needs, *param)
            );
            if let Some(drop) = self.drop(&mut needs, *param, &value) {
                drops.insert_str(0, &format!("  {drop};\n"));
            }
            let by_pointer = self.layouts.get(*param).by_pointer();
            _ = write!(args, ", {}{value}", if by_pointer { "&" } else { "" });
        }
        let call = format!("fn->call({args});\n");
        let body = if self.result_name(ret).is_some() {
            let c_type = self.ty(&mut needs, ret).to_owned();
            let pack = self.pack_place(&mut needs, ret, "given");
            let drop = self
                .drop(&mut needs, ret, "given")
                .map_or(String::new(), |drop| format!("  {drop};\n"));
            // C uses the handle after this, until its call is over.
            let lend = match self.wire(ret) {
                Some(Wire::Handle { .. }) => "  mos_callback_lend(callback, given);\n",
                _ => "",
            };
            format!(
                "  {c_type} given = {call}  mos_pack *p = result;\n  if (p) {pack};\n{lend}{drop}"
            )
        } else {
            format!("  MOS_UNUSED(result);\n  {call}")
        };
        out.need_all(self, &needs);
        out.push_function(&format!(
            "static void {name}_called(mos_callback *callback, const uint8_t *args, size_t count, mos_pack *result) {{\n  {name} fn = ({name})callback->fn;\n  mos_at at = callback->at;\n  mos_unpack all = {{args, args + count, NULL, callback->number != 0}}, *u = &all;\n  MOS_UNUSED(at), MOS_UNUSED(u);\n{takes}{body}{drops}}}\n"
        ));
    }
}
