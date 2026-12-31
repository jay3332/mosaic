//! The code of values, and what every theme gives to every token.

use std::sync::Arc;

use mosaic_base::{BitSet, Diagnostic, Idx, IndexVec, Span, Symbol};
use mosaic_ir::visit::read;
use mosaic_ir::visit::{Visitor, VisitorMut, write};
use mosaic_ir::{
    Code, Const, Expr, ExprKind, FuncBody, FuncId, RefinedId, ThemeId, TokenId, TyId, TypeTable,
};
use mosaic_syntax::ast;

use crate::checker::Checker;
use crate::decl::{FuncInfo, Owner};
use crate::hash::Map;
use crate::types::TypeScope;

/// Functions that code mentions.
#[derive(Default)]
struct Funcs(Vec<FuncId>);

impl Visitor for Funcs {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.0.push(*id);
    }
    fn refined_id(&mut self, _: &RefinedId) {}
}

/// Puts other functions in the place of those in code.
struct Replace<'m>(&'m Map<FuncId, FuncId>);

impl VisitorMut for Replace<'_> {
    fn func_id(&mut self, id: &mut FuncId, _: Option<&mut Vec<TyId>>) {
        if let Some(new) = self.0.get(id) {
            *id = *new;
        }
    }
    fn refined_id(&mut self, _: &mut RefinedId) {}
}

/// What themes with the same functions in the place of others share.
struct Swapped {
    replaced: Arc<Map<FuncId, FuncId>>,
    /// Functions with the ones that are called in their place.
    new: Map<FuncId, FuncId>,
}

impl<'a> Checker<'a> {
    /// Checks the values of all themes that are looked at.
    pub fn theme_values(&mut self) {
        self.token_types();
        for theme in self.themes.infos.indices() {
            let info = &self.themes.infos[theme];
            if self.is_stopped() {
                return;
            }
            if info.item.is_none() || !self.is_looked_at(info.module) {
                continue;
            }
            let mut tokens: Vec<(TokenId, &'a ast::ThemeToken)> =
                info.tokens.iter().map(|(id, ast)| (*id, *ast)).collect();
            let is_there = |(_, ast): &(_, &ast::ThemeToken)| {
                self.is_code_looked_at(info.module, Some(ast.name.span))
            };
            tokens.retain(is_there);
            tokens.sort_unstable_by_key(|(_, ast)| ast.name.span.start);
            for (id, ast) in tokens {
                let value = self.own_value(theme, id, ast);
                self.themes.infos[theme].values.insert(id, value);
            }
        }
    }

    /// Types of tokens that aren't written where they are first declared.
    fn token_types(&mut self) {
        for id in self.program.tokens.indices() {
            let module = self.tokens.infos[id].module;
            if self.look.files.is_none() || self.is_looked_at(module) {
                self.token_type(id);
                self.token_kind(id);
            }
        }
    }

    /// The value that a theme gives to a token.
    fn own_value(&mut self, theme: ThemeId, id: TokenId, ast: &'a ast::ThemeToken) -> Expr {
        let ty = self.token_type(id);
        let first = self.tokens.infos[id].ast;
        if let Some(written) = &ast.ty
            && let Some(first) = first.filter(|first| !std::ptr::eq(*first, ast))
        {
            let module = self.themes.infos[theme].module;
            let again = self.written(written, &TypeScope::module(module));
            if again != ty && ty != TypeTable::ERROR && again != TypeTable::ERROR {
                let (shown, token) = (self.show(ty), self.token_name(id));
                self.report(
                    Diagnostic::error(
                        "type.mismatch",
                        written.span,
                        format!("`{token}` is a `{shown}`, and a theme can't change that"),
                    )
                    .label(first.name.span, "declared here"),
                );
            }
        }
        // A value that should have given the token its type, and couldn't, says so only if nothing is expected.
        let is_first = first.is_some_and(|first| std::ptr::eq(first, ast));
        let is_failed = ty == TypeTable::ERROR && is_first && ast.ty.is_none();
        let want = (!is_failed).then_some(ty);
        let (code, effects, closures) = self.token_code(theme, id, &ast.value, want);
        self.themes.effects.push(effects);
        self.plain_value(theme, id, code, closures)
    }

    /// The code of a value as an expression without variables.
    pub(super) fn plain_value(
        &mut self,
        theme: ThemeId,
        id: TokenId,
        code: Code,
        closures: Vec<FuncId>,
    ) -> Expr {
        let (expr, locals) = (code.expr, code.locals);
        if locals.is_empty() {
            return expr;
        }
        // Values have no variables, but functions do.
        let info = FuncInfo::made(self.themes.infos[theme].module, Owner::Made, Arc::from([]));
        let name = self.program.tokens[id].name;
        let func = self.new_func(name, expr.span, info);
        self.funcs[func].closures = closures;
        let made = &mut self.program.funcs[func];
        (made.locals, made.ret) = (locals, expr.ty);
        let (ty, span) = (expr.ty, expr.span);
        made.body = FuncBody::Expr(expr);
        Expr::new(ExprKind::Call(func, Vec::new(), Vec::new()), ty, span)
    }

    /// Gives every theme from this one on a value for every token, when all code has been checked.
    pub fn fill_themes(&mut self, first: ThemeId) {
        let mut shared: Vec<Swapped> = Vec::new();
        for theme in self.themes.infos.indices_from(first.index()) {
            let replaced = self.themes.infos[theme].replaced.clone();
            let (mut values, mut spans) = (IndexVec::new(), IndexVec::new());
            for token in self.program.tokens.indices() {
                let value = self.value_under(theme, token);
                spans.push(self.place_under(theme, token));
                values.push(value);
            }
            if !replaced.is_empty() {
                let known = shared
                    .iter()
                    .position(|s| Arc::ptr_eq(&s.replaced, &replaced));
                let known = known.unwrap_or_else(|| {
                    let new = self.swapped(&replaced);
                    shared.push(Swapped { replaced, new });
                    shared.len() - 1
                });
                for value in values.iter_mut() {
                    Replace(&shared[known].new).expr(value);
                }
            }
            let into = &mut self.program.themes[theme];
            (into.values, into.spans) = (values, spans);
        }
    }

    /// The code that gives a token its value under a theme. One that has none gets that of the theme that declares it, which
    /// is only used where that has been reported, or where nobody knows yet which theme there will be.
    fn value_under(&self, theme: ThemeId, token: TokenId) -> Expr {
        if let Some(value) = self.hidden_value(theme, token) {
            return value;
        }
        let ty = self.program.tokens[token].ty;
        if let Some(giver) = self.giver(theme, token) {
            let info = &self.themes.infos[giver];
            if let Some(dark) = info.is_dark.filter(|_| Some(token) == self.dark_token()) {
                let kind = ExprKind::Const(Const::Bool(dark));
                return Expr::new(kind, ty, self.program.themes[giver].span);
            }
            if let Some(value) = info.values.get(&token) {
                return value.clone();
            }
        }
        let declared = self.tokens.infos[token].theme;
        match self.themes.infos[declared].values.get(&token) {
            Some(value) => value.clone(),
            None => Expr::new(ExprKind::Error, ty, self.place_under(theme, token)),
        }
    }

    /// Where the value of a token under a theme is written.
    pub fn place_under(&self, theme: ThemeId, token: TokenId) -> Span {
        if let Some(place) = self.hidden_place(token) {
            return place;
        }
        let giver = self.giver(theme, token);
        let info = giver.map(|id| &self.themes.infos[id]);
        match (giver, info) {
            (Some(giver), Some(info)) if info.is_dark.is_some() => self.program.themes[giver].span,
            (_, Some(info)) => info.tokens[&token].value.span,
            _ => match self.tokens.infos[token].ast {
                Some(ast) => ast.value.span,
                None => Span::default(),
            },
        }
    }

    /// Functions of themes whose code calls something that is replaced get copies which call what takes its place.
    fn swapped(&mut self, replaced: &Map<FuncId, FuncId>) -> Map<FuncId, FuncId> {
        // Everything that values can get to.
        let mut calls: Map<FuncId, Vec<FuncId>> = Map::default();
        let mut todo = Funcs::default();
        for info in &self.themes.infos {
            info.values.values().for_each(|value| todo.expr(value));
        }
        todo.0.extend(replaced.values());
        while let Some(func) = todo.0.pop() {
            if calls.contains_key(&func) {
                continue;
            }
            let mut inside = Funcs::default();
            // Other functions can't call those of a theme.
            if matches!(self.funcs[func].owner, Owner::Theme(_) | Owner::Made)
                && let FuncBody::Expr(body) = &self.program.funcs[func].body
            {
                inside.expr(body);
            }
            todo.0.extend(&inside.0);
            calls.insert(func, inside.0);
        }
        // Those that get to something that is replaced.
        let mut order: Vec<FuncId> = calls.keys().copied().collect();
        order.sort_unstable();
        let mut found = BitSet::new();
        let mut before = usize::MAX;
        while before != found.len() {
            before = found.len();
            for func in &order {
                let mut inside = calls[func].iter();
                if inside.any(|f| replaced.contains_key(f) || found.contains(f.index())) {
                    found.insert(func.index());
                }
            }
        }
        let mut new: Map<FuncId, FuncId> = Map::default();
        for func in order.iter().filter(|f| found.contains(f.index())) {
            let of = &self.funcs[*func];
            let info = FuncInfo::made(of.module, Owner::Made, of.names.clone());
            let copy = self.program.funcs[*func].clone();
            let id = self.new_func(copy.name, copy.span, info);
            self.program.funcs[id] = copy;
            new.insert(*func, id);
        }
        let copies: Vec<FuncId> = new.values().copied().collect();
        for (from, to) in replaced {
            let to = new.get(to).copied().unwrap_or(*to);
            new.insert(*from, to);
        }
        for copy in copies {
            write::walk_func(&mut Replace(&new), &mut self.program.funcs[copy]);
        }
        new
    }

    /// The types of values and the functions that they use, for the message about something wrong with a token.
    pub fn token_name(&self, token: TokenId) -> Symbol {
        Symbol::new(self.program.tokens[token].written())
    }
}

/// Tokens that code uses, with their places, and functions that it calls.
#[derive(Default)]
pub(super) struct Used {
    pub tokens: Vec<(TokenId, Span)>,
    pub funcs: Vec<(FuncId, Span)>,
    at: Span,
}

impl Visitor for Used {
    fn expr(&mut self, e: &Expr) {
        self.at = e.span;
        read::walk_expr(self, e);
    }
    fn token_id(&mut self, id: &TokenId) {
        self.tokens.push((*id, self.at));
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.funcs.push((*id, self.at));
    }
    fn refined_id(&mut self, _: &RefinedId) {}
}
