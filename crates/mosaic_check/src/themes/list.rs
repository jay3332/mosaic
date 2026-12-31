//! All tokens with their values, for documentation and editors.

use mosaic_base::{Span, Symbol};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::stacks::{Stacks, Window};
use mosaic_ir::{Expr, Program, ThemeId, TokenId, TyId};

use crate::consts::STEPS;

/// A token with its value in each theme.
#[derive(Clone, Debug)]
pub struct TokenEntry {
    /// The token.
    pub id: TokenId,
    /// `color.accent`
    pub name: Symbol,
    /// Its type.
    pub ty: TyId,
    /// One for each of the themes that were asked for, in their order.
    pub values: Vec<TokenValue>,
}

/// What a token is in a theme.
#[derive(Clone, Debug)]
pub struct TokenValue {
    /// The value without tokens, constants or calls, such as a [`mosaic_ir::Const::Color`]. `None` if it can't be computed.
    pub value: Option<Expr>,
    /// Where the value is written: in the theme itself, or in one that it extends.
    pub span: Span,
}

/// Every token of a checked program with its value in each of `themes`, in the order in which they are declared.
///
/// ```
/// use mosaic_ir::{Const, ExprKind};
///
/// let mut project = mosaic_check::Project::new();
/// let app = project.add_package("app", "src/");
/// project.add_file(app, "main.mos", "import std.ui.{Base}\n\nexport theme Sea: Base { color { accent = #0a5f7a } }\n");
/// let program = mosaic_check::check(&project).program;
/// let sea = program.themes.iter_enumerated().find(|(_, t)| t.name == "Sea").unwrap().0;
/// let tokens = mosaic_check::token_values(&program, &[sea]);
/// let accent = tokens.iter().find(|t| t.name == "color.accent").unwrap();
/// let value = accent.values[0].value.as_ref().unwrap();
/// assert!(matches!(value.kind, ExprKind::Const(Const::Color(0x0a5f7aff))));
/// ```
pub fn token_values(program: &Program, themes: &[ThemeId]) -> Vec<TokenEntry> {
    let stacks = Stacks::of(program);
    let window = stacks.window(Window::default());
    let mut evaluator = Evaluator::new(program, STEPS);
    let mut entries: Vec<TokenEntry> = program
        .tokens
        .iter_enumerated()
        // Tokens that aren't written have the name of a keyword as their group.
        .filter(|(_, token)| token.derived.is_none() && !token.name.as_str().starts_with("use."))
        .map(|(id, token)| TokenEntry {
            id,
            name: token.name,
            ty: token.ty,
            values: Vec::with_capacity(themes.len()),
        })
        .collect();
    for theme in themes {
        let of = &program.themes[*theme];
        let pile = stacks.on(window, *theme, None);
        let values = stacks.table(program, &mut evaluator, pile);
        for entry in &mut entries {
            let span = of.spans.get(entry.id).copied().unwrap_or(of.span);
            entry.values.push(TokenValue {
                value: evaluator.written(&values, entry.id, span),
                span,
            });
        }
    }
    entries
}
