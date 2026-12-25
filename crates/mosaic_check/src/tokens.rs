//! Tokens: which groups there are, and the type of every token.
//!
//! This is all that components need to know of themes. The first theme that has a token, starting from `Base`, declares it
//! and gives it its type. What themes say about the values is in [`crate::themes`].

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Symbol};
use mosaic_ir::{ThemeId, Token, TokenId, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, ItemKind, ThemeEntry};

use crate::checker::Checker;
use crate::decl::{Def, ModuleId, OtherId};
use crate::hash::Map;
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::shared::added;
use crate::types::TypeScope;

/// All tokens of the program.
#[derive(Clone, Default)]
pub(crate) struct Tokens<'a> {
    /// The tokens of each group.
    pub groups: Map<Symbol, Map<Symbol, TokenId>>,
    /// A module of each package that has a theme with the group.
    origins: Map<Symbol, Vec<ModuleId>>,
    pub infos: IndexVec<TokenId, TokenInfo<'a>>,
    /// The one whose value is being checked. It can't be made from itself, so nothing suggests it there.
    pub made: Option<TokenId>,
}

/// The first declaration of a token, next to [`mosaic_ir::Token`].
#[derive(Clone)]
pub(crate) struct TokenInfo<'a> {
    /// `None` for one that isn't written, but made for a template that a theme uses.
    pub ast: Option<&'a ast::ThemeToken>,
    pub module: ModuleId,
    /// The theme that declares it.
    pub theme: ThemeId,
    pub def: DefinitionId,
    /// Its type isn't written, and was looked for in its value already.
    pub is_open: bool,
}

impl<'a> Checker<'a> {
    /// Declares all themes, with their tokens and functions.
    pub fn declare_tokens(&mut self) {
        let themes = added!(self.others)
            .filter(|id| matches!(self.others[*id].item.kind, ItemKind::Theme(_)));
        let mut themes: Vec<(usize, OtherId)> =
            themes.map(|id| (self.theme_depth(id), id)).collect();
        themes.sort_unstable();
        for (_, id) in themes {
            let ItemKind::Theme(theme) = &self.others[id].item.kind else {
                continue;
            };
            let (module, parent) = (self.others[id].module, self.others[id].def);
            let number = self.declare_theme(id, theme);
            for entry in &theme.entries {
                let ThemeEntry::Group(group, tokens) = entry else {
                    continue;
                };
                self.tokens.groups.entry(group.name).or_default();
                let package = self.modules[module].package;
                let origins = self.tokens.origins.entry(group.name).or_default();
                if origins.iter().all(|m| self.modules[*m].package != package) {
                    origins.push(module);
                }
                for token in tokens {
                    if let ThemeEntry::Token(token) = token {
                        let id = self.declare_token(*group, token, (module, number), parent);
                        self.give_token(number, id, token);
                    }
                }
            }
        }
        self.theme_functions();
    }

    /// Whether a name means a group of tokens in a module. Packages don't know those of packages that use them, whose
    /// names could be the ones of their own members.
    pub fn knows_group(&self, module: ModuleId, name: Symbol) -> bool {
        let Some(origins) = self.tokens.origins.get(&name) else {
            return false;
        };
        let package = self.modules[module].package;
        origins.iter().map(|m| &self.modules[*m]).any(|of| {
            of.is_std || of.package == package || self.project.depends_on(package, of.package)
        })
    }

    /// The groups that a module knows, in no order.
    pub fn known_groups(&self, module: ModuleId) -> impl Iterator<Item = Symbol> {
        let names = self.tokens.groups.keys().copied();
        names.filter(move |name| self.knows_group(module, *name))
    }

    fn declare_token(
        &mut self,
        group: Ident,
        ast: &'a ast::ThemeToken,
        (module, theme): (ModuleId, ThemeId),
        parent: DefinitionId,
    ) -> TokenId {
        let name = ast.name;
        if let Some(id) = self.tokens.groups[&group.name].get(&name.name).copied() {
            let def = self.tokens.infos[id].def;
            self.index.refer(name.span, def);
            return id;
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
            ast: Some(ast),
            module,
            theme,
            def,
            is_open: false,
        });
        if let Some(group) = self.tokens.groups.get_mut(&group.name) {
            group.insert(name.name, id);
        }
        id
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

    /// The theme that a theme extends, before themes have numbers. Mistakes in its name are reported with the theme.
    fn theme_base(&self, id: OtherId) -> Option<OtherId> {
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
        let Some(ast) = info.ast else {
            return ty;
        };
        if ty != TypeTable::ERROR || ast.ty.is_some() || info.is_open {
            return ty;
        }
        info.is_open = true;
        let (theme, def) = (info.theme, info.def);
        // What is wrong with the value is reported with the theme.
        let before = self.before();
        let ty = self.token_code(theme, id, &ast.value, None).0.expr.ty;
        self.take_back(before, ast.value.span);
        self.program.tokens[id].ty = ty;
        self.index.definitions[def].meaning = Meaning::Type(ty);
        ty
    }

    /// The names in a group. The ones that are used most are declared first.
    fn names_in(&self, group: Symbol) -> Vec<&'static str> {
        let tokens = self.tokens.groups[&group].iter();
        let mut tokens: Vec<_> = (tokens.map(|(name, id)| (*id, name.as_str())))
            .filter(|(id, _)| Some(*id) != self.tokens.made)
            .collect();
        // The ones that are used most are declared first.
        tokens.sort_unstable();
        tokens.into_iter().map(|(_, name)| name).collect()
    }

    /// The token that is meant by a name that no token of the group has.
    pub fn token_like(&self, group: Symbol, word: &str) -> Option<String> {
        let names = self.names_in(group);
        crate::suggest::look_token(word, |meant| names.contains(&meant))
            .or_else(|| crate::text::similar(word, names.iter().copied()))
            .map(|name| name.to_string())
    }

    /// A name after a group that has no such token.
    pub fn unknown_token(&mut self, group: Symbol, name: Ident) {
        let names = self.names_in(group);
        let mut diagnostic = Diagnostic::error(
            "token.unknown",
            name.span,
            format!("there is no token `{}` in the group `{group}`", name.name),
        );
        if let Some(better) = self.token_like(group, name.name.as_str()) {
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
