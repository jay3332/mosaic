//! Themes: what each one says itself, what it takes from the one that it extends, and which of them the program uses.
//!
//! [`Checker::declare_tokens`] numbers all themes, `Plain` first and each one after the theme that it extends, so that names
//! of themes are values from then on. The rest happens in steps of their own:
//!
//! - `values`: the code of values and functions, and what every theme gives to every token in the end.
//! - `app`: the themes of the app, and which others the program uses.
//! - `shown`: which of them only tests show.
//! - `check`: circles, tokens without a value, and pairs of colors that can't be read.
//! - `piles`: themes that lie on each other, and one theme for everything that is in force there.
//! - `asked`: colors that components of the library use on the ground of a theme that doesn't give them.

mod app;
mod asked;
mod check;
pub(crate) mod contrast;
mod cycle;
pub(crate) mod list;
pub(crate) mod literals;
mod misspelled;
mod piles;
mod shades;
mod shown;
mod uses;
mod values;

use std::sync::Arc;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol};
use mosaic_ir::{
    Const, Expr, ExprKind, FuncId, GenericParam, Theme, ThemeId, TokenId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, Ident, ItemKind, ThemeEntry};

use crate::checker::Checker;
use crate::decl::{Def, FuncInfo, ModuleId, OtherId, Owner, TypeDef};
use crate::effects::Effect;
use crate::hash::Map;
use crate::index::{DefinitionKind, Meaning};
use crate::types::{TypeScope, Wanted};

pub(crate) use app::AppThemes;

/// All themes of the program.
#[derive(Clone, Default)]
pub(crate) struct Themes<'a> {
    /// Next to [`mosaic_ir::Program::themes`].
    pub infos: IndexVec<ThemeId, ThemeInfo<'a>>,
    pub by_item: Map<OtherId, ThemeId>,
    /// Themes whose names stand in expressions, with the first place of each.
    pub named: Map<ThemeId, Span>,
    /// Who can show those, when all code is there.
    shown: Option<shown::Shown>,
    /// Where `T.dark` or `T.light` stands for a theme that somebody has declared, with `T` and whether it is dark.
    formed: Map<Span, (ThemeId, bool)>,
    /// Every theme that is in force somewhere, if a view has one of its own.
    reached: Option<Vec<piles::Reached>>,
    /// `t.light` and `t.dark` are asked of a theme that only the running program knows.
    pub turned: [bool; 2],
    /// Templates that themes use for a component wherever it is shown.
    pub uses: Vec<uses::ThemeUse<'a>>,
    /// Tokens that are only there for these.
    hidden: Map<TokenId, uses::Hidden>,
    /// Values that are written out where there should be a token.
    pub literals: Vec<literals::Literal>,
    /// Backgrounds that views make from colors.
    shades: Vec<shades::Shade>,
    /// Those of the app, when they are known.
    pub app: Option<AppThemes>,
    /// What values do besides giving a value.
    pub effects: Vec<Vec<Effect>>,
}

/// What a theme says itself, next to [`mosaic_ir::Theme`].
#[derive(Clone)]
pub(crate) struct ThemeInfo<'a> {
    /// Its declaration. `None` for the dark or light form of another one.
    pub item: Option<OtherId>,
    pub module: ModuleId,
    /// The theme that it extends. Only `Plain` has none.
    pub base: Option<ThemeId>,
    /// Its own values.
    pub tokens: Map<TokenId, &'a ast::ThemeToken>,
    /// The code of its own values.
    pub values: Map<TokenId, Expr>,
    /// For the dark or light form of a theme: which one it is.
    pub is_dark: Option<bool>,
    /// The functions that its code can call.
    pub funcs: Arc<Map<Symbol, FuncId>>,
    /// Functions of themes that it extends, each with the one that takes its place.
    pub replaced: Arc<Map<FuncId, FuncId>>,
    /// `use T(…) for C`
    pub uses: Vec<(&'a ast::Use, &'a ast::Type)>,
    /// For themes that lie on each other: all of them, the highest first. Empty for one theme with those that it extends.
    pub sheets: Arc<[ThemeId]>,
}

impl<'a> Checker<'a> {
    /// Gives a theme its number, and looks for the one that it extends.
    pub fn declare_theme(&mut self, id: OtherId, theme: &'a ast::Theme) -> ThemeId {
        let module = self.others[id].module;
        let base = self.extended(id, theme);
        let (funcs, replaced) = match base {
            Some(base) => {
                let base = &self.themes.infos[base];
                (base.funcs.clone(), base.replaced.clone())
            }
            None => Default::default(),
        };
        let number = self.program.themes.push(Theme {
            name: theme.name.name,
            values: IndexVec::new(),
            spans: IndexVec::new(),
            span: theme.name.span,
        });
        if self.modules[module].is_std && !self.others[id].item.exported {
            self.program.hidden_themes.push(number);
        }
        self.themes.infos.push(ThemeInfo {
            item: Some(id),
            module,
            base,
            tokens: Map::default(),
            values: Map::default(),
            is_dark: None,
            funcs,
            replaced,
            uses: theme
                .entries
                .iter()
                .filter_map(|entry| match entry {
                    ThemeEntry::Use(of, ty) => Some((of, ty)),
                    _ => None,
                })
                .collect(),
            sheets: Arc::default(),
        });
        self.themes.by_item.insert(id, number);
        number
    }

    /// The theme that a theme extends, with a report if its name is wrong. Then it extends the usual one.
    fn extended(&mut self, id: OtherId, theme: &'a ast::Theme) -> Option<ThemeId> {
        let number = |c: &Self, of: Option<OtherId>| c.themes.by_item.get(&of?).copied();
        let base = number(self, self.usual_parent(id));
        let Some(path) = &theme.base else {
            return base;
        };
        let module = self.others[id].module;
        let (first, last) = (path.parts.first()?, path.parts.last()?);
        if path.parts.len() == 1 && self.lookup(module, first.name).is_none() {
            self.unknown_theme(*first, module);
            // One of the library that isn't imported is known all the same.
            return number(self, self.theme_base(id)).or(base);
        }
        let Some(entry) = self.path_entry(path, module, Wanted::Theme) else {
            return base;
        };
        let Def::Other(other) = entry.def else {
            if entry.def != Def::Error {
                self.not_a_theme(entry.def, *last);
            }
            return base;
        };
        if !matches!(self.others[other].item.kind, ItemKind::Theme(_)) {
            self.not_a_theme(entry.def, *last);
            return base;
        }
        let known = self.themes.by_item.get(&other).copied();
        if known.is_none() {
            // Themes come after those that they extend, so this one extends itself. The first of the circle says it.
            self.report(
                Diagnostic::error(
                    "theme.cycle",
                    first.span.to(last.span),
                    if other == id {
                        format!("the theme `{}` can't extend itself", theme.name.name)
                    } else {
                        format!(
                            "the theme `{}` extends `{}`, which extends it in turn",
                            theme.name.name, last.name
                        )
                    },
                )
                .note("a theme takes the values that it doesn't give from the one that it extends"),
            );
        }
        known.or(base)
    }

    fn unknown_theme(&mut self, name: Ident, module: ModuleId) {
        let near = |module_of: ModuleId| module_of == module || self.modules[module_of].is_std;
        let known = self
            .others
            .iter()
            .filter_map(|other| match &other.item.kind {
                ItemKind::Theme(theme) if near(other.module) => Some(theme.name.name.as_str()),
                _ => None,
            });
        let known = known.collect();
        self.unknown_of(name, module, Wanted::Theme, known);
    }

    fn not_a_theme(&mut self, def: Def, name: Ident) {
        let what = self.what(def);
        self.report(Diagnostic::error(
            "name.unknown",
            name.span,
            format!("`{}` is {what}, not a theme", name.name),
        ));
    }

    /// Notes that a theme gives a value to a token.
    pub fn give_token(&mut self, theme: ThemeId, id: TokenId, ast: &'a ast::ThemeToken) {
        let name = ast.name;
        let tokens = &mut self.themes.infos[theme].tokens;
        if let Some(first) = tokens.get(&id).map(|t| t.name.span) {
            let shown = self.token_name(id);
            let line = self.whole_lines(name.span.to(ast.value.span));
            self.report(
                Diagnostic::error(
                    "theme.duplicate_token",
                    name.span,
                    format!("the theme gives `{shown}` a value twice"),
                )
                .label(first, "the first value is here")
                .fix_edits(
                    FixStatus::Likely,
                    "keep only the first",
                    vec![Edit {
                        span: line,
                        text: String::new(),
                    }],
                ),
            );
            return;
        }
        tokens.insert(id, ast);
    }

    /// A place with the spaces before it and one separator beside it, and with the line break if it has lines for itself.
    fn whole_lines(&self, span: Span) -> Span {
        let text = &self.project.sources.file(span.file).text;
        let blank = [' ', '\t'];
        let mut before = text[..span.start as usize].trim_end_matches(blank);
        let after = &text[span.end as usize..];
        let rest = after.trim_start_matches(blank);
        let rest = match rest.strip_prefix([',', ';']) {
            Some(rest) => rest,
            None => {
                before = before.strip_suffix([',', ';']).unwrap_or(before);
                after
            }
        };
        if rest.trim_start_matches(blank).starts_with('\n') {
            before = before.strip_suffix('\n').unwrap_or(before);
        }
        let end = text.len() - rest.len();
        Span::new(span.file, before.len() as u32, end as u32)
    }

    /// Declares the functions of all themes, when all tokens are there.
    pub fn theme_functions(&mut self) {
        for theme in self.themes.infos.indices_from(self.known.themes) {
            let info = &self.themes.infos[theme];
            let (module, Some(item)) = (info.module, info.item) else {
                continue;
            };
            let ItemKind::Theme(ast) = &self.others[item].item.kind else {
                continue;
            };
            let parent = self.others[item].def;
            // Those of the theme that it extends are complete by now.
            if let Some(base) = info.base {
                let base = &self.themes.infos[base];
                let (funcs, replaced) = (base.funcs.clone(), base.replaced.clone());
                let info = &mut self.themes.infos[theme];
                (info.funcs, info.replaced) = (funcs, replaced);
            }
            let mut own: Map<Symbol, Span> = Map::default();
            for entry in &ast.entries {
                let ThemeEntry::Func(ast) = entry else {
                    continue;
                };
                let name = ast.name;
                let def = self.index.define(
                    name.name,
                    DefinitionKind::Func,
                    name.span,
                    ast.docs.as_deref(),
                    Some(parent),
                );
                let info = FuncInfo::written(ast, module, Owner::Theme(theme), def, false);
                let full = format!("{}.{}", self.program.themes[theme].name, name.name);
                let func = self.new_func(Symbol::new(&full), name.span, info);
                self.index.definitions[def].meaning = Meaning::Func(func);
                self.function(func, &TypeScope::module(module), &[], None);
                if let Some(first) = own.insert(name.name, name.span) {
                    self.report(
                        Diagnostic::error(
                            "name.duplicate",
                            name.span,
                            format!("the theme has two functions with the name `{}`", name.name),
                        )
                        .label(first, "the first one is here"),
                    );
                    continue;
                }
                self.replace_function(theme, name.name, func);
            }
        }
    }

    /// Makes a function known in a theme. One with the same name and type of a theme that it extends is replaced for all
    /// code under this theme; one with another type is only hidden.
    fn replace_function(&mut self, theme: ThemeId, name: Symbol, func: FuncId) {
        let before = self.themes.infos[theme].funcs.get(&name).copied();
        let same = before.filter(|before| self.have_same_type(*before, func));
        let info = &mut self.themes.infos[theme];
        Arc::make_mut(&mut info.funcs).insert(name, func);
        if let Some(before) = same {
            let replaced = Arc::make_mut(&mut info.replaced);
            for now in replaced.values_mut() {
                if *now == before {
                    *now = func;
                }
            }
            replaced.insert(before, func);
        }
    }

    fn have_same_type(&self, a: FuncId, b: FuncId) -> bool {
        let bounds = |g: &GenericParam| g.bounds.clone();
        let (a, b) = (&self.program.funcs[a], &self.program.funcs[b]);
        let types = |f: &mosaic_ir::Func| {
            let params = f.locals.iter().take(f.params as usize);
            params.map(|local| local.ty).collect::<Vec<_>>()
        };
        a.generics
            .iter()
            .map(bounds)
            .eq(b.generics.iter().map(bounds))
            && types(a) == types(b)
            && a.ret == b.ret
            && a.is_async == b.is_async
    }

    /// The type `Theme`.
    pub fn theme_ty(&mut self) -> Option<TyId> {
        match self.library_item("Theme")?.def {
            Def::Type(TypeDef::Opaque(decl)) => Some(self.opaque(decl, Vec::new())),
            _ => None,
        }
    }

    /// The name of a theme in an expression.
    pub fn theme_named(&mut self, id: OtherId, span: Span) -> Option<Expr> {
        let theme = *self.themes.by_item.get(&id)?;
        self.names_theme(theme, span);
        self.theme_value_of(theme, span)
    }

    /// Notes that a theme can be in force where the program says so. The library names some in its own tests, and no program has these.
    fn names_theme(&mut self, theme: ThemeId, span: Span) {
        if !self.project.is_std(span.file) {
            self.themes.named.entry(theme).or_insert(span);
        }
    }

    fn theme_value_of(&mut self, theme: ThemeId, span: Span) -> Option<Expr> {
        let ty = self.theme_ty()?;
        let number = Const::Int(i128::from(theme.0));
        Some(Expr::new(ExprKind::Const(number), ty, span))
    }

    /// `t.dark` or `t.light` of a theme that is known, or notes that the program asks for it.
    pub fn theme_turned(&mut self, theme: &Expr, dark: bool, span: Span) -> Option<Expr> {
        if Some(theme.ty) != self.theme_ty() {
            return None;
        }
        let ExprKind::Const(Const::Int(number)) = theme.kind else {
            self.themes.turned[usize::from(dark)] = true;
            return None;
        };
        let theme = ThemeId(number as u32);
        let form = self.theme_form(theme, dark);
        if self.themes.infos[form].item.is_some() {
            self.themes.formed.insert(span, (theme, dark));
        }
        self.names_theme(form, span);
        self.theme_value_of(form, span)
    }

    /// The theme that extends another one and only says whether it is dark.
    pub fn theme_form(&mut self, theme: ThemeId, dark: bool) -> ThemeId {
        let theme = self.without_form(theme);
        let known = self.themes.infos.iter_enumerated();
        let known = known
            .filter(|(_, info)| info.base == Some(theme))
            .find(|(_, info)| self.is_form(info, dark));
        if let Some((form, _)) = known {
            return form;
        }
        self.made_form(theme, dark)
    }

    /// The light form of a dark form changes the same token once more, so it is that of the theme.
    fn without_form(&self, theme: ThemeId) -> ThemeId {
        let info = &self.themes.infos[theme];
        info.base
            .filter(|_| info.is_dark.is_some())
            .unwrap_or(theme)
    }

    /// The same as a theme of its own, also if somebody has declared one that says no more.
    fn made_form(&mut self, theme: ThemeId, dark: bool) -> ThemeId {
        let theme = self.without_form(theme);
        let is_known =
            |info: &ThemeInfo<'_>| info.base == Some(theme) && info.is_dark == Some(dark);
        if let Some(form) = self.themes.infos.iter().position(is_known) {
            return ThemeId(form as u32);
        }
        let base = &self.themes.infos[theme];
        let info = ThemeInfo {
            item: None,
            module: base.module,
            base: Some(theme),
            tokens: Map::default(),
            values: Map::default(),
            is_dark: Some(dark),
            funcs: base.funcs.clone(),
            replaced: base.replaced.clone(),
            uses: Vec::new(),
            sheets: Arc::default(),
        };
        let of = &self.program.themes[theme];
        let ending = if dark { "Dark" } else { "Light" };
        self.program.themes.push(Theme {
            name: Symbol::new(&format!("{}{ending}", of.name)),
            values: IndexVec::new(),
            spans: IndexVec::new(),
            span: of.span,
        });
        self.themes.infos.push(info)
    }

    /// Whether a theme says nothing but that it is dark, or light.
    fn is_form(&self, info: &ThemeInfo<'a>, dark: bool) -> bool {
        if info.item.is_none() {
            return info.is_dark == Some(dark);
        }
        let Some(token) = self.dark_token() else {
            return false;
        };
        let value = info.tokens.get(&token).map(|t| &t.value.kind);
        let has_funcs = info
            .base
            .is_some_and(|b| !Arc::ptr_eq(&info.funcs, &self.themes.infos[b].funcs));
        matches!(value, Some(ast::ExprKind::Bool(is)) if *is == dark)
            && info.tokens.len() == 1
            && info.uses.is_empty()
            && !has_funcs
    }

    /// `look.dark`
    pub fn dark_token(&self) -> Option<TokenId> {
        self.token_called("look", "dark")
    }

    pub fn token_called(&self, group: &str, name: &str) -> Option<TokenId> {
        let group = self.tokens.groups.get(&Symbol::new(group))?;
        group.get(&Symbol::new(name)).copied()
    }

    /// A theme and those that it extends, or all that lie on each other.
    pub fn theme_chain(&self, theme: ThemeId) -> impl Iterator<Item = ThemeId> {
        let sheets = &self.themes.infos[theme].sheets;
        let first = Some(theme).filter(|_| sheets.is_empty());
        let chain = std::iter::successors(first, |id| self.themes.infos[*id].base);
        sheets.iter().copied().chain(chain)
    }

    /// The theme that gives a token its value under a theme.
    pub fn giver(&self, theme: ThemeId, token: TokenId) -> Option<ThemeId> {
        self.theme_chain(theme).find(|id| {
            let info = &self.themes.infos[*id];
            info.tokens.contains_key(&token)
                || info.is_dark.is_some() && Some(token) == self.dark_token()
        })
    }

    /// Whether a theme belongs to the project itself, so that its author reads what is wrong with it.
    pub fn is_own_theme(&self, theme: ThemeId) -> bool {
        let package = self.modules[self.themes.infos[theme].module].package;
        self.project.root() == Some(package)
    }

    /// Whether a type can't be the one of a token.
    pub fn token_kind(&mut self, id: TokenId) {
        let ty = self.program.tokens[id].ty;
        let what = match self.kind(ty) {
            Ty::Void => "has no value",
            Ty::Never => "never gets a value",
            Ty::View | Ty::ScenePart => "only exists in a component",
            Ty::Func { is_async, ret, .. } if *is_async || *ret == TypeTable::VOID => {
                "can have effects"
            }
            _ => return,
        };
        let Some(ast) = self.tokens.infos[id].ast else {
            return;
        };
        let span = ast.ty.as_ref().map_or(ast.name.span, |ty| ty.span);
        let shown = self.show(ty);
        self.report(Diagnostic::error(
            "const.type",
            span,
            format!("a token can't have the type `{shown}`, which {what}"),
        ));
        self.program.tokens[id].ty = TypeTable::ERROR;
    }
}
