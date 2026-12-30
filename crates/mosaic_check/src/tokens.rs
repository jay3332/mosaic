//! Tokens: which groups there are, and the type of every token.
//!
//! This is all that components need to know of themes. The first theme that has a token, starting from `Plain`, declares it
//! and gives it its type. What themes say about the values is in [`crate::themes`].
//!
//! Every file knows the tokens of `Plain`, of the themes of its package with all that they extend, and those that themes of its
//! dependencies declare. Those of `Base` come along with an import from `std.ui`.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol};
use mosaic_ir::{ThemeId, Token, TokenId, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, ItemKind, ThemeEntry};

use crate::checker::Checker;
use crate::decl::{Def, Inside, ModuleId, OtherId};
use crate::hash::{Map, Set};
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::project::PackageId;
use crate::shared::added;
use crate::types::TypeScope;

/// The theme that every other one without a parent extends, once files know only the small prelude.
const PLAIN: &str = "Plain";
/// The theme with the design of the library.
pub(crate) const BASE: &str = "Base";

/// All tokens of the program.
#[derive(Clone, Default)]
pub(crate) struct Tokens<'a> {
    /// The tokens of each group.
    pub groups: Map<Symbol, Map<Symbol, TokenId>>,
    /// Those that a package has apart from the ones of `Base` with the same group and name, because its themes don't extend `Base`.
    pub own: Map<(Symbol, Symbol), Vec<TokenId>>,
    /// The themes with a group, and where it stands.
    origins: Map<Symbol, Vec<(ThemeId, Span)>>,
    /// The themes of each package, and all that they extend.
    extended: Set<(PackageId, ThemeId)>,
    /// Modules that use a token which they only know through an import from `std.ui`.
    pub through_import: Set<ModuleId>,
    /// The first place in each file with a token that needs `Base`, which the file doesn't import.
    pub without_base: Vec<(ModuleId, Span)>,
    /// Themes of which it was said already that they have to extend `Base`.
    not_of_base: Set<ThemeId>,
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
    /// All themes that write its type, and so declare it for their packages.
    pub declared_by: Vec<ThemeId>,
    pub def: DefinitionId,
    /// Its type isn't written, and was looked for in its value already.
    pub is_open: bool,
}

impl<'a> Checker<'a> {
    /// Declares all themes, with their tokens and functions.
    pub fn declare_tokens(&mut self) {
        let themes = added!(self.others)
            .filter(|id| matches!(self.others[*id].item.kind, ItemKind::Theme(_)));
        let themes = themes.filter(|id| !self.is_left_out(*id));
        let mut themes: Vec<(usize, OtherId)> =
            themes.map(|id| (self.theme_depth(id), id)).collect();
        themes.sort_unstable();
        for (_, id) in &themes {
            if let ItemKind::Theme(theme) = &self.others[*id].item.kind {
                let number = self.declare_theme(*id, theme);
                let package = self.modules[self.others[*id].module].package;
                let chain: Vec<_> = self.theme_chain(number).map(|of| (package, of)).collect();
                self.tokens.extended.extend(chain);
            }
        }
        for (_, id) in themes {
            let ItemKind::Theme(theme) = &self.others[id].item.kind else {
                continue;
            };
            let (module, parent) = (self.others[id].module, self.others[id].def);
            let number = self.themes.by_item[&id];
            for entry in &theme.entries {
                let ThemeEntry::Group(group, tokens) = entry else {
                    continue;
                };
                self.tokens.groups.entry(group.name).or_default();
                let origins = self.tokens.origins.entry(group.name).or_default();
                origins.push((number, group.span));
                for token in tokens {
                    if let ThemeEntry::Token(token) = token {
                        self.may_give(number, *group, token);
                        let id = self.declare_token(*group, token, (module, number), parent);
                        self.give_token(number, id, token);
                    }
                }
            }
        }
        self.theme_functions();
    }

    /// The token `group.name`, if a module knows it.
    pub fn known_token(&self, module: ModuleId, group: Symbol, name: Symbol) -> Option<TokenId> {
        if let Some(own) = self.own_token(module, group, name) {
            return Some(own);
        }
        let id = *self.tokens.groups.get(&group)?.get(&name)?;
        self.knows_token(module, id).then_some(id)
    }

    /// The token that the package of a module, or one that it uses, has apart from the one of `Base` with this name.
    fn own_token(&self, module: ModuleId, group: Symbol, name: Symbol) -> Option<TokenId> {
        let all = self.tokens.own.get(&(group, name))?;
        let package = self.modules[module].package;
        let package_of = |id: TokenId| self.modules[self.tokens.infos[id].module].package;
        let own = all.iter().find(|id| package_of(**id) == package);
        let used = || {
            let mut all = all.iter();
            all.find(|id| self.project.depends_on(package, package_of(**id)))
        };
        own.or_else(used).copied()
    }

    /// The token that a theme gives a value with a name. `None` for a new one.
    fn token_given(&self, theme: ThemeId, group: Symbol, ast: &ast::ThemeToken) -> Option<TokenId> {
        let name = ast.name.name;
        let known = self.tokens.groups.get(&group)?.get(&name).copied();
        let module = self.themes.infos[theme].module;
        let base = self.base_theme();
        let is_apart = self.is_strict()
            && !self.modules[module].is_std
            && self.is_of_base(group, Some(name))
            && !self.theme_chain(theme).any(|of| Some(of) == base);
        if !is_apart {
            return known;
        }
        let own = self.own_token(module, group, name);
        // Without its type, it is meant as the one of `Base`, which is reported.
        own.or(known.filter(|_| ast.ty.is_none()))
    }

    /// `kit/space.md`, what a token of a package is called in the program beside `space.md` of the library.
    fn name_apart(&self, module: ModuleId, group: Symbol, name: Symbol) -> Symbol {
        let package = &self.project.packages[self.modules[module].package].name;
        let mut whole = Symbol::new(&format!("{package}/{group}.{name}"));
        let mut number = 2;
        // Two versions of a package have the same name.
        while self.program.tokens.iter().any(|token| token.name == whole) {
            whole = Symbol::new(&format!("{package}_{number}/{group}.{name}"));
            number += 1;
        }
        whole
    }

    /// The tokens of a group that a module knows, in the order in which they are declared: scales go from small to large.
    pub fn known_tokens(&self, module: ModuleId, group: Symbol) -> Vec<(Symbol, TokenId)> {
        let names = self.tokens.groups.get(&group).into_iter().flatten();
        let known = names.filter_map(|(name, _)| {
            let id = self.known_token(module, group, *name)?;
            Some((*name, id))
        });
        let mut known: Vec<_> = known.collect();
        known.sort_unstable_by_key(|(_, id)| *id);
        known
    }

    /// Those that a module is told of in place of values that are written out. A package with a look of its own isn't told of `Base`.
    pub fn tokens_of_look(&self, module: ModuleId, group: Symbol) -> Vec<(Symbol, TokenId)> {
        let mut known = self.known_tokens(module, group);
        if !self.is_strict() {
            return known;
        }
        let package = self.modules[module].package;
        let extended = &self.tokens.extended;
        let has_look = extended.iter().any(|(of, _)| *of == package);
        let has_base = (self.base_theme()).is_some_and(|base| extended.contains(&(package, base)));
        if has_look && !has_base {
            known.retain(|(_, id)| self.has_token(module, *id, false));
        }
        known
    }

    /// Whether every program has a token.
    pub fn is_plain_token(&self, id: TokenId) -> bool {
        let declared_by = &self.tokens.infos[id].declared_by;
        (self.library_theme(PLAIN)).is_some_and(|plain| declared_by.contains(&plain))
    }

    fn knows_token(&self, module: ModuleId, id: TokenId) -> bool {
        // Everything of a group used to be known with it.
        !self.is_strict() || self.has_token(module, id, true)
    }

    /// Whether a module knows a token, with its import from `std.ui` or as if it had none.
    fn has_token(&self, module: ModuleId, id: TokenId, with_import: bool) -> bool {
        let mut declared_by = self.tokens.infos[id].declared_by.iter();
        declared_by.any(|theme| self.knows_theme(module, *theme, with_import))
    }

    /// Whether a module knows the tokens that a theme declares. Packages don't know those of packages that use them, whose
    /// names could be the ones of their own members.
    fn knows_theme(&self, module: ModuleId, theme: ThemeId, with_import: bool) -> bool {
        let info = &self.themes.infos[theme];
        let package = self.modules[module].package;
        let of = &self.modules[info.module];
        if !of.is_std {
            return of.package == package || self.project.depends_on(package, of.package);
        }
        self.modules[module].is_std
            || self.library_theme(PLAIN) == Some(theme)
            // Without the small prelude, themes extend `Base` without saying so. An import of it isn't in vain then.
            || self.is_strict() && self.tokens.extended.contains(&(package, theme))
            || with_import && self.imports_ui(module)
    }

    /// Whether a module imports anything from `std.ui`.
    fn imports_ui(&self, module: ModuleId) -> bool {
        let mut imports = self.modules[module].imports.iter();
        imports.any(|import| matches!(import.from, Some(Inside::Public(of)) if of.is_ui()))
    }

    /// Notes that a module uses a token, for its import of `Base`.
    pub fn uses_token(&mut self, module: ModuleId, id: TokenId) {
        if !self.has_token(module, id, false) && self.imports_ui(module) {
            self.tokens.through_import.insert(module);
        }
    }

    /// Whether a name means a group of tokens in a module.
    pub fn knows_group(&self, module: ModuleId, name: Symbol) -> bool {
        self.origin_of_group(module, name).is_some()
    }

    /// Where the group of tokens is declared that a name means in a module.
    pub fn origin_of_group(&self, module: ModuleId, name: Symbol) -> Option<Span> {
        let is_strict = self.is_strict();
        let mut origins = self.tokens.origins.get(&name)?.iter();
        let found = origins.find(|(theme, _)| {
            let of = self.themes.infos[*theme].module;
            self.knows_theme(module, *theme, true) || !is_strict && self.modules[of].is_std
        });
        found.map(|(_, span)| *span)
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
        if let Some(id) = self.token_given(theme, group.name, ast) {
            if ast.ty.is_some() {
                self.tokens.infos[id].declared_by.push(theme);
            }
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
        let is_apart = self.tokens.groups[&group.name].contains_key(&name.name);
        let whole = match is_apart {
            true => self.name_apart(module, group.name, name.name),
            false => Symbol::new(&format!("{}.{}", group.name, name.name)),
        };
        let id = self.program.tokens.push(Token {
            name: whole,
            ty,
            derived: None,
        });
        self.tokens.infos.push(TokenInfo {
            ast: Some(ast),
            module,
            theme,
            declared_by: vec![theme],
            def,
            is_open: false,
        });
        if is_apart {
            let own = self.tokens.own.entry((group.name, name.name));
            own.or_default().push(id);
        } else if let Some(group) = self.tokens.groups.get_mut(&group.name) {
            group.insert(name.name, id);
        }
        id
    }

    /// How many themes a theme is based on. `Plain` comes first, and themes after those that they extend.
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

    /// Whether something is `Plain` of the library and files know the whole library. No theme extends it then, and no program can name it, so it
    /// isn't in programs.
    pub fn is_left_out(&self, id: OtherId) -> bool {
        let other = &self.others[id];
        !self.is_strict()
            && self.modules[other.module].is_std
            && matches!(&other.item.kind, ItemKind::Theme(theme) if theme.name.name == PLAIN)
    }

    /// The theme that one without a parent extends: `Plain`, or `Base` as long as files know the whole library. It has none itself.
    pub fn usual_parent(&self, id: OtherId) -> Option<OtherId> {
        let first = if self.is_strict() { PLAIN } else { BASE };
        match self.library_item(first)?.def {
            Def::Other(first) if first != id => Some(first),
            _ => None,
        }
    }

    /// The theme that a theme extends, before themes have numbers. Mistakes in its name are reported with the theme.
    pub fn theme_base(&self, id: OtherId) -> Option<OtherId> {
        let ItemKind::Theme(theme) = &self.others[id].item.kind else {
            return None;
        };
        let Some(path) = &theme.base else {
            return self.usual_parent(id);
        };
        let module = self.others[id].module;
        let (first, rest) = path.parts.split_first()?;
        let own = self.modules[module].names.get(&first.name);
        let mut entry = *own.or_else(|| self.library.get(&first.name))?;
        for part in rest {
            entry = self.item_in(entry.def.inside()?, part.name)?;
        }
        match entry.def {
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

    /// The names in a group that a module knows. The ones that are used most are declared first.
    fn token_names(&self, module: ModuleId, group: Symbol) -> Vec<&'static str> {
        let tokens = self.known_tokens(module, group).into_iter();
        let tokens = tokens.filter(|(_, id)| Some(*id) != self.tokens.made);
        tokens.map(|(name, _)| name.as_str()).collect()
    }

    /// The token that is meant by a name that no token of the group has.
    pub fn token_like(&self, module: ModuleId, group: Symbol, word: &str) -> Option<String> {
        let names = self.token_names(module, group);
        crate::suggest::look_token(word, |meant| names.contains(&meant))
            .or_else(|| crate::text::similar(word, names.iter().copied()))
            .map(|name| name.to_string())
    }

    /// Whether `Base` has a token, or any in a group.
    pub fn is_of_base(&self, group: Symbol, name: Option<Symbol>) -> bool {
        let Some(base) = self.base_theme() else {
            return false;
        };
        let mut tokens = self.tokens.groups.get(&group).into_iter().flatten();
        tokens.any(|(of, id)| {
            name.is_none_or(|name| *of == name) && self.tokens.infos[*id].theme == base
        })
    }

    /// `Base`
    pub fn base_theme(&self) -> Option<ThemeId> {
        self.library_theme(BASE)
    }

    /// A theme of the library by its name, whatever the program calls so.
    fn library_theme(&self, name: &str) -> Option<ThemeId> {
        match self.library_item(name)?.def {
            Def::Other(id) => self.themes.by_item.get(&id).copied(),
            _ => None,
        }
    }

    /// A name after a group that has no such token in a module. `theme` is the theme whose code it is in.
    pub fn unknown_token(
        &mut self,
        module: ModuleId,
        group: Ident,
        name: Ident,
        theme: Option<ThemeId>,
    ) {
        let (of, word) = (group.name, name.name);
        if self.is_strict() && self.is_of_base(of, Some(word)) {
            let message = format!("there is no token `{of}.{word}` here");
            let diagnostic = Diagnostic::error("token.unknown", name.span, message);
            match theme {
                Some(theme) => self.needs_base(theme, diagnostic.note(OF_BASE)),
                None => self.needs_import_of_base(module, diagnostic),
            }
            return;
        }
        let names = self.token_names(module, of);
        let mut diagnostic = Diagnostic::error(
            "token.unknown",
            name.span,
            format!("there is no token `{word}` in the group `{of}`"),
        );
        if let Some(better) = self.token_like(module, of, word.as_str()) {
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
            diagnostic = diagnostic.note(format!("`{of}` has {list}"));
        }
        self.report(diagnostic);
    }

    /// Reports that a module needs `Base` for a token. One import cures all places in it.
    fn needs_import_of_base(&mut self, module: ModuleId, diagnostic: Diagnostic) {
        let base = Ident {
            name: Symbol::new(BASE),
            span: diagnostic.span,
        };
        if !self.reports_import(module, base) {
            return;
        }
        self.tokens.without_base.push((module, diagnostic.span));
        let edit = self.add_import(module, "std.ui", BASE);
        self.report(diagnostic.note(OF_BASE).fix_edits(
            FixStatus::Certain,
            format!("import `{BASE}` from `std.ui`"),
            vec![edit],
        ));
    }

    /// Takes back what was said about tokens of `Base` where something else brings them: an import from `std.ui` that the same file needs
    /// anyway, or `Base` as the parent of a theme.
    pub fn needs_no_base(&mut self) {
        let base = self.base_theme();
        for (module, place) in std::mem::take(&mut self.tokens.without_base) {
            let package = self.modules[module].package;
            let is_extended =
                base.is_some_and(|base| self.tokens.extended.contains(&(package, base)));
            let brings_it = |one: &Diagnostic| {
                one.span != place
                    && one.span.file == place.file
                    && one.fixes.iter().any(|fix| {
                        fix.status == FixStatus::Certain
                            && fix
                                .edits
                                .iter()
                                .any(|edit| edit.text.contains("import std.ui"))
                    })
            };
            if is_extended || self.diagnostics.iter().any(brings_it) {
                self.diagnostics
                    .retain(|one| one.span != place || one.code != "token.unknown");
            }
        }
    }

    /// `theme A { look { hue = 140.0 } }`: whether a theme can give a token a value. It has to write the type of one that neither it nor the
    /// file knows.
    fn may_give(&mut self, theme: ThemeId, group: Ident, ast: &'a ast::ThemeToken) {
        let module = self.themes.infos[theme].module;
        let name = ast.name;
        if ast.ty.is_some() || !self.is_of_base(group.name, Some(name.name)) {
            return;
        }
        let known = self.known_token(module, group.name, name.name);
        if let Some(id) = known {
            self.uses_token(module, id);
        }
        if !self.is_strict() {
            return;
        }
        let shown = format!("{}.{}", group.name, name.name);
        let (of, base) = (self.program.themes[theme].name, self.base_theme());
        // What is made from `look` is only made by themes that extend `Base`.
        if group.name == "look" && !self.theme_chain(theme).any(|of| Some(of) == base) {
            let message = format!("`{shown}` is a token of `{BASE}`, and `{of}` doesn't extend it");
            self.needs_base(
                theme,
                Diagnostic::error("token.unknown", name.span, message),
            );
        } else if known.is_none() {
            let message = format!("`{PLAIN}` has no token `{shown}`");
            let note = format!(
                "it is one of `{BASE}`; with its type, as in `{}: … = …`, it would be one of your own",
                name.name
            );
            self.needs_base(
                theme,
                Diagnostic::error("token.unknown", name.span, message).note(note),
            );
        }
    }

    /// Reports once that a theme has to extend `Base`. That cures its whole package, which knows all tokens from then on.
    pub fn needs_base(&mut self, theme: ThemeId, mut diagnostic: Diagnostic) {
        let own = self.modules[self.themes.infos[theme].module].package;
        let Some(base) = self.base_theme() else {
            return self.report(diagnostic);
        };
        self.tokens.extended.insert((own, base));
        // The one that this one goes back to, which extends nothing by itself.
        let is_own = |id: &ThemeId| {
            let info = &self.themes.infos[*id];
            info.item.is_some() && self.modules[info.module].package == own
        };
        let root = self.theme_chain(theme).take_while(is_own).last();
        if !self.tokens.not_of_base.insert(root.unwrap_or(theme)) {
            return;
        }
        let root = root.and_then(|id| Some((self.themes.infos[id].item?, id)));
        if let Some((item, id)) = root
            && let ItemKind::Theme(ast) = &self.others[item].item.kind
            && ast.base.is_none()
            && let Some(mut edits) = self.reach_library(self.themes.infos[id].module, BASE)
        {
            edits.push(Edit {
                span: ast.name.span.at_end(),
                text: format!(": {BASE}"),
            });
            let title = format!("write `theme {}: {BASE}`", ast.name.name);
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, title, edits);
        }
        self.report(diagnostic);
    }
}

/// Where a token is that a file doesn't know.
const OF_BASE: &str = "it is a token of `Base`, and the module `std.ui` exports it";
