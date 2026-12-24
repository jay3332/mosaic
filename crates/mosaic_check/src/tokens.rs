//! Tokens: which groups there are, and the type of every token.
//!
//! This is all that components need to know of themes. The first theme that has a token, starting from `Base`, declares it
//! and gives it its type. Values are left to the part that checks themes, which finds each [`TokenInfo`] with its
//! declaration here, and fills [`mosaic_ir::Token::derived`] and [`mosaic_ir::Program::themes`].

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Symbol};
use mosaic_ir::{Token, TokenId, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, ItemKind, ThemeEntry};

use crate::checker::Checker;
use crate::decl::{Def, ModuleId, OtherId};
use crate::hash::Map;
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::members::Env;
use crate::types::TypeScope;

/// All tokens of the program.
#[derive(Default)]
pub(crate) struct Tokens<'a> {
    /// The tokens of each group.
    pub groups: Map<Symbol, Map<Symbol, TokenId>>,
    pub infos: IndexVec<TokenId, TokenInfo<'a>>,
}

/// The first declaration of a token, next to [`mosaic_ir::Token`].
pub(crate) struct TokenInfo<'a> {
    pub ast: &'a ast::ThemeToken,
    pub module: ModuleId,
    pub def: DefinitionId,
    /// Its type isn't written, and was looked for in its value already.
    pub is_open: bool,
}

impl<'a> Checker<'a> {
    /// Declares the tokens of all themes.
    pub fn declare_tokens(&mut self) {
        let themes = (0..self.others.len()).map(|i| OtherId(i as u32));
        let themes = themes.filter(|id| matches!(self.others[*id].item.kind, ItemKind::Theme(_)));
        let mut themes: Vec<(usize, OtherId)> =
            themes.map(|id| (self.theme_depth(id), id)).collect();
        themes.sort_unstable();
        for (_, id) in themes {
            let ItemKind::Theme(theme) = &self.others[id].item.kind else {
                continue;
            };
            let (module, parent) = (self.others[id].module, self.others[id].def);
            for entry in &theme.entries {
                let ThemeEntry::Group(group, tokens) = entry else {
                    continue;
                };
                self.tokens.groups.entry(group.name).or_default();
                for token in tokens {
                    if let ThemeEntry::Token(token) = token {
                        self.declare_token(*group, token, module, parent);
                    }
                }
            }
        }
    }

    fn declare_token(
        &mut self,
        group: Ident,
        ast: &'a ast::ThemeToken,
        module: ModuleId,
        parent: DefinitionId,
    ) {
        let name = ast.name;
        if let Some(id) = self.tokens.groups[&group.name].get(&name.name) {
            let def = self.tokens.infos[*id].def;
            self.index.refer(name.span, def);
            return;
        }
        let ty = match &ast.ty {
            Some(ty) => self.written(ty, &TypeScope::module(module)),
            None => TypeTable::ERROR,
        };
        let def = self.index.define(
            name.name,
            DefinitionKind::Cell,
            name.span,
            ast.docs.as_deref(),
            Some(parent),
        );
        self.index.definitions[def].meaning = Meaning::Type(ty);
        let id = self.program.tokens.push(Token {
            name: Symbol::new(&format!("{}.{}", group.name, name.name)),
            ty,
            derived: None,
        });
        self.tokens.infos.push(TokenInfo {
            ast,
            module,
            def,
            is_open: false,
        });
        if let Some(group) = self.tokens.groups.get_mut(&group.name) {
            group.insert(name.name, id);
        }
    }

    /// How many themes a theme is based on. `Base` comes first, and themes after those that they extend.
    fn theme_depth(&self, mut id: OtherId) -> usize {
        let mut depth = 0;
        while let Some(base) = self.theme_base(id) {
            depth += 1;
            if depth > self.others.len() {
                break;
            }
            id = base;
        }
        depth
    }

    /// The theme that a theme extends. Mistakes in its name are reported with the theme.
    pub fn theme_base(&self, id: OtherId) -> Option<OtherId> {
        let ItemKind::Theme(theme) = &self.others[id].item.kind else {
            return None;
        };
        let entry = match &theme.base {
            None => self.prelude.get(&Symbol::new("Base")),
            Some(path) => {
                let (last, modules) = path.parts.split_last()?;
                let mut module = self.others[id].module;
                for part in modules {
                    let entry = self.modules[module].names.get(&part.name);
                    let Some(Def::Module(next)) = entry.map(|e| e.def) else {
                        return None;
                    };
                    module = next;
                }
                let names = &self.modules[module].names;
                names
                    .get(&last.name)
                    .or_else(|| self.prelude.get(&last.name))
            }
        };
        match entry?.def {
            Def::Other(base)
                if base != id && matches!(self.others[base].item.kind, ItemKind::Theme(_)) =>
            {
                Some(base)
            }
            _ => None,
        }
    }

    /// The type of a token. Where it isn't written, that of its first value counts.
    pub fn token_type(&mut self, id: TokenId) -> TyId {
        let ty = self.program.tokens[id].ty;
        let info = &mut self.tokens.infos[id];
        if ty != TypeTable::ERROR || info.ast.ty.is_some() || info.is_open {
            return ty;
        }
        info.is_open = true;
        let (ast, module, def) = (info.ast, info.module, info.def);
        // What is wrong with the value is reported with the theme.
        let reported = self.diagnostics.len();
        let ty = self.theme_value(&ast.value, Env::module(module)).ty;
        self.diagnostics.truncate(reported);
        self.program.tokens[id].ty = ty;
        self.index.definitions[def].meaning = Meaning::Type(ty);
        ty
    }

    /// A name after a group that has no such token.
    pub fn unknown_token(&mut self, group: Symbol, name: Ident) {
        let tokens = &self.tokens.groups[&group];
        let mut names: Vec<&str> = tokens.keys().map(|n| n.as_str()).collect();
        names.sort_unstable();
        let mut diagnostic = Diagnostic::error(
            "token.unknown",
            name.span,
            format!("there is no token `{}` in the group `{group}`", name.name),
        );
        let better = crate::text::similar(name.name.as_str(), names.iter().copied());
        if let Some(better) = better {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            );
        } else if names.is_empty() {
            diagnostic = diagnostic.note("the group is empty");
        } else {
            let shown = names.iter().take(12);
            let mut list = crate::text::list_of_names(shown);
            if names.len() > 12 {
                list.push_str(" and more");
            }
            diagnostic = diagnostic.note(format!("`{group}` has {list}"));
        }
        self.report(diagnostic);
    }
}
