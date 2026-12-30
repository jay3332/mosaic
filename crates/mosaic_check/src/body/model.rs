//! `asset("chair.glb")`: what is in a model, as a constant, with the file itself.

use mosaic_base::{Span, Symbol};
use mosaic_ir::{Const, Expr, ExprKind, Ty, TyId, TypeTable};

use super::Body;
use super::asset::constant;
use crate::assets::Written;

impl Body<'_, '_> {
    /// The type of a model, if the library has it.
    pub(super) fn model_type(&mut self) -> Option<TyId> {
        let id = self.c.lang.model?;
        Some(self.c.program.types.intern(Ty::Struct(id, Vec::new())))
    }

    /// The `ModelData` of a file. Its fields have the order that they have in the library.
    pub(super) fn model_of_file(
        &mut self,
        file: Written<'_>,
        ty: TyId,
        call: Span,
    ) -> Option<Expr> {
        let read = match file.read_model() {
            Ok(read) => read,
            Err(problem) => {
                self.report(*problem);
                return None;
            }
        };
        let about = read.as_ref().as_ref().ok()?;
        let parts = self.c.parts_of(ty);
        let [clips, materials, names, triangles, low, high, source] = parts[..] else {
            return None;
        };
        let new = |kind, ty| Expr::new(kind, ty, call);
        let float = |value: f64, ty| new(ExprKind::Const(Const::Float(value)), ty);
        let text = |name: &str| constant(Symbol::new(name), call);
        let list = |names: &[String]| ExprKind::List(names.iter().map(|name| text(name)).collect());
        let corner = |place: [f32; 3]| {
            // The shortest number that means the same, and not what is left over of it with more digits.
            let exact = |v: f32| v.to_string().parse().unwrap_or(f64::from(v));
            let parts = place.map(|v| float(exact(v), TypeTable::FLOAT));
            ExprKind::Struct(parts.into())
        };
        // Two movements can have the same name. The first one is what it means.
        let mut lengths: Vec<(&str, f32)> = Vec::new();
        for (name, length) in &about.clips {
            if !name.is_empty() && lengths.iter().all(|(known, _)| known != name) {
                lengths.push((name, *length));
            }
        }
        let lengths = lengths.into_iter().map(|(name, seconds)| {
            let ms = (f64::from(seconds) * 1e6).round() / 1e3;
            (text(name), float(ms, TypeTable::DURATION))
        });
        // An empty model has no box.
        let (low_at, high_at) = match about.bounds.min.is_finite() && about.bounds.max.is_finite() {
            true => (about.bounds.min.array(), about.bounds.max.array()),
            false => ([0.0; 3], [0.0; 3]),
        };
        let name = file.ship(&mut self.c.assets);
        let func = self.c.lang.asset?;
        // It has another place than the call that gives the model, which would be taken for this one otherwise.
        let handle = ExprKind::Call(func, Vec::new(), vec![constant(name, file.literal)]);
        let count = ExprKind::Const(Const::Int(about.triangles as i128));
        let fields = vec![
            new(ExprKind::Map(lengths.collect()), clips),
            new(list(&about.materials), materials),
            new(list(&about.parts), names),
            new(count, triangles),
            new(corner(low_at), low),
            new(corner(high_at), high),
            Expr::new(handle, source, file.literal),
        ];
        Some(new(ExprKind::Struct(fields), ty))
    }
}
