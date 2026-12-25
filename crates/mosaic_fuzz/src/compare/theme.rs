//! A theme for programs that the checker gives none, so that their components can be shown: each
//! token has some value of its type.

use mosaic_base::Span;
use mosaic_ir::{Const, Dim, Expr, ExprKind, Program, Theme, Ty, TyId};

/// Adds a theme if there is none.
pub(super) fn complete(program: &mut Program) {
    if !program.themes.is_empty() {
        return;
    }
    let types: Vec<TyId> = program.tokens.iter().map(|t| t.ty).collect();
    let values = types.iter().map(|ty| value(program, *ty)).collect();
    let theme = Theme {
        name: "Default".into(),
        values,
        spans: types.iter().map(|_| Span::default()).collect(),
        span: Span::default(),
    };
    program.themes.push(theme);
}

fn value(program: &Program, ty: TyId) -> Expr {
    let kind = match program.types.get(ty) {
        Ty::Bool => ExprKind::Const(Const::Bool(false)),
        Ty::Int(_) => ExprKind::Const(Const::Int(1)),
        Ty::Dim(Dim::Bytes) => ExprKind::Const(Const::Int(1)),
        Ty::Float | Ty::Float32 => ExprKind::Const(Const::Float(1.0)),
        Ty::Dim(_) => ExprKind::Const(Const::Float(8.0)),
        Ty::Str => ExprKind::Const(Const::Str("system".into())),
        Ty::Color => ExprKind::Const(Const::Color(0xff)),
        Ty::Optional(_) => ExprKind::None,
        Ty::List(_) => ExprKind::List(Vec::new()),
        Ty::Struct(id, _) => {
            let fields = &program.structs[*id].fields;
            ExprKind::Struct(fields.iter().map(|f| value(program, f.ty)).collect())
        }
        Ty::Enum(id, _) => {
            let case = &program.enums[*id].cases[0];
            ExprKind::Variant(
                0,
                case.payload
                    .iter()
                    .map(|(_, ty)| value(program, *ty))
                    .collect(),
            )
        }
        Ty::Refined(id) => {
            return Expr {
                ty,
                ..value(program, program.refined[*id].base)
            };
        }
        other => panic!("a token of the type {other:?}"),
    };
    Expr::new(kind, ty, Span::default())
}
