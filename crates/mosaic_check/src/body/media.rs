//! `asset("song.mp3")`: where a recording is and how long it lasts, as a constant.

use mosaic_base::Span;
use mosaic_ir::{Const, Expr, ExprKind, Ty, TyId, TypeTable};

use super::Body;
use super::asset::constant;
use crate::assets::Written;

impl Body<'_, '_> {
    /// The type of a recording, if the library has it.
    pub(super) fn media_type(&mut self) -> Option<TyId> {
        let id = self.c.lang.media?;
        Some(self.c.program.types.intern(Ty::Struct(id, Vec::new())))
    }

    /// The `Media` of a file. Its fields have the order that they have in the library.
    pub(super) fn media_of_file(
        &mut self,
        file: Written<'_>,
        ty: TyId,
        call: Span,
    ) -> Option<Expr> {
        let about = match file.read_media() {
            Ok(about) => about,
            Err(problem) => {
                self.report(*problem);
                return None;
            }
        };
        let parts = self.c.parts_of(ty);
        let [address, title, by, album, cover, length, size, data] = parts[..] else {
            return None;
        };
        let new = |kind, ty| Expr::new(kind, ty, call);
        let float = |value: f64, ty| new(ExprKind::Const(Const::Float(value)), ty);
        let nothing = |ty| new(ExprKind::None, ty);
        let name = file.ship(&mut self.c.assets);
        let func = self.c.lang.asset_address?;
        let place = ExprKind::Call(func, Vec::new(), vec![constant(name, file.literal)]);
        let text = |ty| {
            new(
                ExprKind::Const(Const::Str(mosaic_base::Symbol::new(""))),
                ty,
            )
        };
        let lasts = match about.length {
            None => nothing(length),
            Some(time) => {
                let ms = (time.as_secs_f64() * 1e3).round();
                new(
                    ExprKind::Some(Box::new(float(ms, TypeTable::DURATION))),
                    length,
                )
            }
        };
        let shown = match (about.picture, self.c.kind(size)) {
            (Some((width, height)), &Ty::Optional(inner)) => {
                let points = [width, height].map(|n| float(n.into(), TypeTable::PX));
                let size_of = new(ExprKind::Struct(points.into()), inner);
                new(ExprKind::Some(Box::new(size_of)), size)
            }
            _ => nothing(size),
        };
        let fields = vec![
            // It has another place than the call that gives all of it, which would be taken for this one otherwise.
            Expr::new(place, address, file.literal),
            text(title),
            text(by),
            text(album),
            nothing(cover),
            lasts,
            shown,
            nothing(data),
        ];
        Some(new(ExprKind::Struct(fields), ty))
    }
}
