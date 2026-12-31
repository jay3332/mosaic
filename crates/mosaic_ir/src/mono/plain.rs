//! Leaves themes out of a program that doesn't use them: `Plain`, and those that the library has for itself.

use std::collections::BTreeSet;

use mosaic_base::Idx;

use crate::{
    App, Const, Expr, ExprKind, Laid, OpaqueId, Program, ThemeId, Ty, TypeTable,
    stacks::{self, PileId, Places, Stacks, Window},
    visit::{VisitorMut, write},
};

/// Takes [`Program::plain_theme`] out of the themes if neither the app nor any code names it, and gives those behind it their new numbers.
pub(super) fn leave_out(program: &mut Program) {
    if let Some(plain) = unused_plain(program) {
        remove(program, plain);
    }
}

/// The same for the [`Program::hidden_themes`], when the program has nothing any more that it doesn't need: only parts of the library name them.
pub(super) fn leave_out_hidden(program: &mut Program) {
    // With a theme for each size of text or for more contrast, the numbers say which one belongs to which.
    let has_sizes = |app: &App| app.size_themes > 0;
    if program.app.as_ref().is_some_and(has_sizes) || program.contrast_themes().is_some() {
        return;
    }
    keep_laid(program);
    let named = named(program);
    let (kept, out) = (program.hidden_themes.iter()).partition(|id| named.contains(id));
    program.hidden_themes = kept;
    let mut out: Vec<ThemeId> = out;
    // The last one first, so that the others keep their numbers until it is their turn.
    out.sort_unstable();
    for theme in out.into_iter().rev() {
        remove(program, theme);
    }
}

/// The themes that code names, and what they make of each other.
fn named(program: &Program) -> BTreeSet<ThemeId> {
    let named = stacks::named(program).into_iter();
    let named = named.map(|(theme, _)| theme);
    let laid = program.laid.iter();
    let laid = laid.flat_map(|laid| [laid.around.0, laid.theme.0, laid.gives]);
    named.chain(laid).collect()
}

/// Leaves out of [`Program::laid`] what can't be on this target any more, such as what lies on the themes for terminals. The themes that only these
/// make are hidden ones, so they go too.
fn keep_laid(program: &mut Program) {
    if program.laid.is_empty() {
        return;
    }
    let stacks = Stacks::of(program);
    let windows = Window::ALL.map(|window| stacks.window(window));
    let places = Places::find(program, &mut &stacks, &windows, true);
    let around: BTreeSet<PileId> = places.pairs().iter().map(|(around, _)| *around).collect();
    let is_there = |laid: &Laid| around.contains(&stacks.alone(laid.around.0, laid.around.1));
    program.laid.retain(is_there);
}

/// [`Program::plain_theme`], if nothing is shown in it. A program without an app is, and so are the views of tests.
fn unused_plain(program: &mut Program) -> Option<ThemeId> {
    let plain = program.plain_theme.take()?;
    let app = program.app.as_ref()?;
    let of_app = [
        app.theme,
        app.dark_theme,
        app.terminal_theme,
        app.terminal_dark_theme,
    ];
    if !program.tests.is_empty() || of_app.contains(&plain) || named(program).contains(&plain) {
        return None;
    }
    // What asks for the usual themes in spite of an app gets those of the app.
    for (id, of_app) in usual(program).into_iter().zip(of_app) {
        if *id == plain {
            *id = of_app;
        }
    }
    Some(plain)
}

fn usual(program: &mut Program) -> [&mut ThemeId; 4] {
    let usual = &mut program.usual;
    [
        &mut usual.light,
        &mut usual.dark,
        &mut usual.terminal,
        &mut usual.terminal_dark,
    ]
}

/// Takes out a theme that nothing names.
fn remove(program: &mut Program, left_out: ThemeId) {
    for id in usual(program) {
        id.0 -= u32::from(id.0 > left_out.0);
    }
    for id in &mut program.hidden_themes {
        id.0 -= u32::from(id.0 > left_out.0);
    }
    for laid in &mut program.laid {
        for id in [&mut laid.around.0, &mut laid.theme.0, &mut laid.gives] {
            id.0 -= u32::from(id.0 > left_out.0);
        }
    }
    let theme = (program.opaques.iter_enumerated())
        .find(|(_, ty)| ty.name == "Theme")
        .map(|(id, _)| id);
    program.themes.raw.remove(left_out.index());
    let types = std::mem::take(&mut program.types);
    let mut without = Without {
        types: &types,
        theme,
        left_out,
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
