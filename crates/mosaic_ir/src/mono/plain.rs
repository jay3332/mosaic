//! Leaves the theme `Plain` out of a program that doesn't use it.

use mosaic_base::Idx;

use crate::{
    Const, Expr, ExprKind, OpaqueId, Program, ThemeId, Ty, TypeTable, stacks,
    visit::{VisitorMut, write},
};

/// Takes [`Program::plain_theme`] out of the themes if neither the app nor any code names it, and gives those behind it their new numbers. A
/// program without an app is shown in it, and so are the views of tests.
pub(super) fn leave_out(program: &mut Program) {
    let Some(plain) = program.plain_theme.take() else {
        return;
    };
    let Some(app) = &program.app else { return };
    if !program.tests.is_empty() {
        return;
    }
    let of_app = [
        app.theme,
        app.dark_theme,
        app.terminal_theme,
        app.terminal_dark_theme,
    ];
    let mut named = stacks::named(program).into_iter();
    if of_app.contains(&plain) || named.any(|(theme, _)| theme == plain) {
        return;
    }
    // What asks for the usual themes in spite of an app gets those of the app.
    let usual = &mut program.usual;
    let all = [
        &mut usual.light,
        &mut usual.dark,
        &mut usual.terminal,
        &mut usual.terminal_dark,
    ];
    for (id, of_app) in all.into_iter().zip(of_app) {
        if *id == plain {
            *id = of_app;
        }
        if id.0 > plain.0 {
            id.0 -= 1;
        }
    }
    let mut opaques = program.opaques.iter_enumerated();
    let theme = opaques.find(|(_, ty)| ty.name == "Theme").map(|(id, _)| id);
    program.themes.raw.remove(plain.index());
    let types = std::mem::take(&mut program.types);
    let mut without = Without {
        types: &types,
        theme,
        left_out: plain,
    };
    write::walk_program(&mut without, program);
    program.types = types;
}

/// Changes the numbers of themes to those that they have without one of them.
struct Without<'t> {
    types: &'t TypeTable,
    /// The type `Theme`.
    theme: Option<OpaqueId>,
    left_out: ThemeId,
}

impl VisitorMut for Without<'_> {
    fn theme_id(&mut self, id: &mut ThemeId) {
        if id.0 > self.left_out.0 {
            id.0 -= 1;
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        if let Ty::Opaque(ty) = self.types.get(e.ty)
            && Some(*ty) == self.theme
            && let ExprKind::Const(Const::Int(number)) = &mut e.kind
            && *number > i128::from(self.left_out.0)
        {
            *number -= 1;
        }
        write::walk_expr(self, e);
    }
}
