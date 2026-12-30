//! Templates that a theme uses for a component wherever it is shown: `use Rounded for Button`.
//!
//! Which theme is in force where a component is called is only known to the running program. So each `use` gets tokens of its
//! own: one that is `true` in the themes where it holds, and one for each argument of the template. Every call of the
//! component then says what the template says, on the condition that the first one is `true`. Where that is decided while
//! compiling, because all themes agree, the optimizer leaves nothing of it.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{Const, Expr, ExprKind, ThemeId, Token, TokenId, TyId, TypeTable};
use mosaic_syntax::ast;

use crate::checker::Checker;
use crate::decl::OtherId;
use crate::templates::{TemplateId, Used};
use crate::tokens::TokenInfo;

/// A `use` of a theme.
#[derive(Clone)]
pub(crate) struct ThemeUse<'a> {
    pub theme: ThemeId,
    pub ast: &'a ast::Use,
    /// The component.
    pub on: OtherId,
    pub template: TemplateId,
    /// Whether it holds.
    pub holds: TokenId,
    /// The arguments that are given, for each parameter.
    pub args: Vec<Option<TokenId>>,
}

/// What a token of a [`ThemeUse`] is for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hidden {
    /// By its place in [`super::Themes::uses`].
    of: usize,
    is_arg: bool,
}

impl<'a> Checker<'a> {
    /// Finds the templates that themes use. Their arguments are checked with the values of the themes.
    pub fn declare_theme_uses(&mut self) {
        for theme in self.themes.infos.indices() {
            let module = self.themes.infos[theme].module;
            for (of, target) in self.themes.infos[theme].uses.clone() {
                let Some(on) = self.template_target(target, module) else {
                    continue;
                };
                if self.lang.every.contains(&Some(on)) {
                    self.report(
                        Diagnostic::error(
                            "template.unknown",
                            target.span,
                            "a theme uses templates for one component, and `View` is every view",
                        )
                        .note("name the component; a component of its own can have what many views share"),
                    );
                    continue;
                }
                let template = match self.used(&of.name, module, on) {
                    Some(Used::Template(template)) => template,
                    Some(Used::Gesture) => {
                        self.report(Diagnostic::error(
                            "template.unknown",
                            target.span,
                            "this is a gesture, and a theme only uses templates",
                        ));
                        continue;
                    }
                    None => continue,
                };
                self.declare_theme_use(theme, of, on, template);
            }
        }
        self.theme_use_values();
    }

    fn declare_theme_use(
        &mut self,
        theme: ThemeId,
        of: &'a ast::Use,
        on: OtherId,
        template: TemplateId,
    ) {
        let at = self.themes.uses.len();
        let holds = self.hidden_token(theme, at, false, TypeTable::BOOL);
        self.themes.uses.push(ThemeUse {
            theme,
            ast: of,
            on,
            template,
            holds,
            args: Vec::new(),
        });
    }

    fn hidden_token(&mut self, theme: ThemeId, of: usize, is_arg: bool, ty: TyId) -> TokenId {
        let id = self.program.tokens.push(Token {
            // No group can have the name of a keyword.
            name: Symbol::new(&format!("use.{}", self.program.tokens.len())),
            ty,
            derived: None,
        });
        let info = &self.themes.infos[theme];
        let def = info.item.map_or_else(
            || unreachable!("only written themes use templates"),
            |item| self.others[item].def,
        );
        self.tokens.infos.push(TokenInfo {
            ast: None,
            module: info.module,
            theme,
            declared_by: vec![theme],
            def,
            is_open: false,
        });
        self.themes.hidden.insert(id, Hidden { of, is_arg });
        id
    }

    /// Checks the arguments of the templates that themes use.
    fn theme_use_values(&mut self) {
        for at in 0..self.themes.uses.len() {
            let (theme, of) = (self.themes.uses[at].theme, self.themes.uses[at].ast);
            let template = self.themes.uses[at].template;
            let sig = self.templates.infos[template].sig.clone();
            let code = self.theme_use_code(theme, of, &sig);
            self.themes.effects.push(code.effects);
            let mut args = Vec::new();
            for (value, param) in code.values.into_iter().zip(&sig.params) {
                args.push(value.map(|value| {
                    let token = self.hidden_token(theme, at, true, param.ty);
                    let closures = code.closures.clone();
                    let value = self.plain_value(theme, token, value, closures);
                    self.themes.infos[theme].values.insert(token, value);
                    token
                }));
            }
            self.themes.uses[at].args = args;
        }
    }

    /// Whether a token is only there for a `use` of a theme.
    pub(super) fn is_hidden(&self, token: TokenId) -> bool {
        self.themes.hidden.contains_key(&token)
    }

    /// The value of a hidden token under a theme. `None` for others.
    pub(super) fn hidden_value(&self, theme: ThemeId, token: TokenId) -> Option<Expr> {
        let hidden = self.themes.hidden.get(&token)?;
        let of = &self.themes.uses[hidden.of];
        let span = self.hidden_place(token)?;
        if hidden.is_arg {
            let value = self.themes.infos[of.theme].values.get(&token);
            let ty = self.program.tokens[token].ty;
            return Some(
                value
                    .cloned()
                    .unwrap_or_else(|| Expr::new(ExprKind::Error, ty, span)),
            );
        }
        let kind = ExprKind::Const(Const::Bool(self.holds(theme, hidden.of)));
        Some(Expr::new(kind, TypeTable::BOOL, span))
    }

    pub(super) fn hidden_place(&self, token: TokenId) -> Option<Span> {
        let hidden = self.themes.hidden.get(&token)?;
        let parts = &self.themes.uses[hidden.of].ast.name.parts;
        Some(parts.first()?.span.to(parts.last()?.span))
    }

    /// Whether the code of a token matters under a theme: arguments only do where their template is used.
    pub(super) fn is_asked(&self, theme: ThemeId, token: TokenId) -> bool {
        let hidden = self.themes.hidden.get(&token);
        hidden.is_none_or(|hidden| self.holds(theme, hidden.of))
    }

    /// Whether a `use` holds under a theme. Of a theme and those that it extends, the nearest one counts that uses something
    /// for the component.
    fn holds(&self, theme: ThemeId, at: usize) -> bool {
        let (from, on) = (self.themes.uses[at].theme, self.themes.uses[at].on);
        let uses = |id: ThemeId| {
            let mut uses = self.themes.uses.iter();
            uses.any(|one| one.theme == id && one.on == on)
        };
        let mut chain = self.theme_chain(theme);
        chain.find(|id| uses(*id)) == Some(from)
    }
}
