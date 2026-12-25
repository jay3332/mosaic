//! Functions that get a `Canvas`. Painting on it isn't an effect, because nobody has one except while something is painted. So a
//! function value that gets one and gives nothing promises what the function that paints promises: it does nothing else.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{FuncId, Ty, TyId, TypeTable};

use crate::checker::{Checker, each_part};

impl Checker<'_> {
    /// Whether a type is one of functions that can have effects: `() -> void`, or anything `async`.
    pub fn is_action(&self, ty: TyId) -> bool {
        let Ty::Func {
            is_async,
            params,
            ret,
        } = self.kind(ty)
        else {
            return false;
        };
        *is_async || *ret == TypeTable::VOID && !params.iter().any(|param| self.is_canvas(*param))
    }

    fn is_canvas(&self, ty: TyId) -> bool {
        let canvas = self.lang.canvas;
        let canvas = canvas.and_then(|canvas| self.opaque_ids.get(&(canvas, Vec::new())));
        matches!(self.kind(ty), Ty::Opaque(id) if Some(id) == canvas)
    }

    /// Reports a call whose result was declared to hold functions with effects, and now holds painters: `() -> (T) -> void` with `Canvas` as
    /// `T`. `ret` is the declared type with unknowns for the type arguments.
    pub fn no_painter_from_action(&mut self, name: Span, ret: TyId, type_args: &[TyId]) {
        if !type_args.iter().any(|arg| self.is_canvas(*arg)) {
            return;
        }
        let known: Vec<_> = type_args.iter().map(|arg| Some(*arg)).collect();
        if let Some(painter) = self.painter_from_action(ret, &known, &mut Vec::new()) {
            let message = format!(
                "this gives a `{}`, and `{}` doesn't promise that it has no effects",
                self.show(painter),
                self.text(name),
            );
            self.report(Diagnostic::error("effect.hidden", name, message).note(WHY_PURE));
        }
    }

    /// The same for a computed value of a type with type parameters.
    pub fn no_painter_from_computed(&mut self, name: Span, ret: TyId, type_args: &[TyId]) {
        let numbers = 0..type_args.len() as u32;
        let unknowns: Vec<_> = numbers.map(|i| self.ty(Ty::Infer(i))).collect();
        let ret = self.subst(ret, &unknowns, None);
        self.no_painter_from_action(name, ret, type_args);
    }

    fn painter_from_action(
        &mut self,
        ty: TyId,
        known: &[Option<TyId>],
        seen: &mut Vec<TyId>,
    ) -> Option<TyId> {
        if seen.contains(&ty) {
            return None;
        }
        seen.push(ty);
        if self.is_action(ty) {
            let filled = self.fill(ty, known);
            if !self.is_action(filled) {
                return Some(filled);
            }
        }
        let parts = match self.kind(ty).clone() {
            Ty::Struct(id, args) => {
                let fields = self.program.structs[id].fields.iter();
                let parts: Vec<TyId> = fields.map(|f| f.ty).collect();
                self.subst_all(&parts, &args, None)
            }
            Ty::Enum(id, args) => {
                let cases = self.program.enums[id].cases.iter();
                let parts = cases.flat_map(|c| c.payload.iter().map(|(_, ty)| *ty));
                let parts: Vec<TyId> = parts.collect();
                self.subst_all(&parts, &args, None)
            }
            other => {
                let mut parts = Vec::new();
                each_part(&other, &mut |part| parts.push(part));
                parts
            }
        };
        let mut parts = parts.into_iter();
        parts.find_map(|part| self.painter_from_action(part, known, seen))
    }

    /// Whether a function gets a canvas.
    pub fn has_canvas(&self, func: FuncId) -> bool {
        let func = &self.program.funcs[func];
        let mut params = func.locals.raw.iter().take(func.params as usize);
        params.any(|param| self.is_canvas(param.ty))
    }
}

/// Why a function with a canvas can't have effects, as a note.
pub(crate) const WHY_PURE: &str = "a function with a `Canvas` only paints, and it is called again whenever something that it uses has changed";
