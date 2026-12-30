//! Tokens that were probably meant to be one that a theme extends.

use std::collections::BTreeSet;

use mosaic_base::{Diagnostic, FixStatus, Symbol};
use mosaic_ir::TokenId;
use mosaic_syntax::ast::{ItemKind, ThemeEntry};

use crate::checker::Checker;
use crate::index::DefinitionId;
use crate::suggest::{look_group, look_token};
use crate::text::similar;

impl Checker<'_> {
    /// `color { acent = #ff0000 }` declares a token, and changes nothing. If nothing uses it and there is one that is called
    /// almost the same, that one was meant.
    pub(super) fn misspelled_tokens(&mut self) {
        let is_own = |id: TokenId| {
            let info = &self.tokens.infos[id];
            info.ast.is_some_and(|ast| ast.ty.is_none()) && self.is_own_theme(info.theme)
        };
        let own: Vec<TokenId> = self
            .tokens
            .infos
            .indices()
            .filter(|id| is_own(*id))
            .collect();
        if own.is_empty() {
            return;
        }
        // Where something is declared, it refers to itself.
        let uses = self.index.references.iter();
        let uses = uses.filter(|(at, def)| self.index.definitions[*def].span != *at);
        let used: BTreeSet<_> = uses.map(|(_, def)| *def).collect();
        // The themes of a package without an app can have tokens for others.
        let is_app = self.program.app.is_some();
        if is_app {
            self.misspelled_groups(&used);
        }
        for id in own {
            let info = &self.tokens.infos[id];
            let (Some(ast), theme) = (info.ast, info.theme) else {
                continue;
            };
            if used.contains(&info.def) {
                continue;
            }
            let whole = self.token_name(id).as_str();
            let Some((group, _)) = whole.split_once('.') else {
                continue;
            };
            let group_name = Symbol::new(group);
            let all = self.tokens.groups[&group_name].iter();
            let module = self.themes.infos[theme].module;
            let taken = &self.themes.infos[theme].tokens;
            // What the theme says itself isn't meant again.
            let others = all.filter(|(name, other)| {
                let of = self.tokens.infos[**other].theme;
                of != theme
                    && !taken.contains_key(other)
                    && (self.theme_chain(theme).any(|t| t == of)
                        || self.known_token(module, group_name, **name) == Some(**other))
            });
            let mut others: Vec<&str> = others.map(|(name, _)| name.as_str()).collect();
            others.sort_unstable();
            let name = ast.name.name.as_str();
            // `shade_4` isn't meant as `shade_3`.
            let letters = |name: &str| name.replace(|c: char| c.is_ascii_digit(), "");
            let known = |meant: &str| is_app && others.contains(&meant);
            let meant = look_token(name, known).or_else(|| {
                similar(name, others.iter().copied())
                    .filter(|meant| letters(meant) != letters(name))
            });
            let Some(meant) = meant else {
                continue;
            };
            let message = format!("this is a new token, and nothing uses `{whole}`");
            let diagnostic = Diagnostic::warning("name.unused", ast.name.span, message)
                .note(format!("`{group}.{meant}` is another one"))
                .fix(
                    FixStatus::Likely,
                    format!("use `{meant}`"),
                    ast.name.span,
                    meant,
                );
            self.report(diagnostic);
        }
    }
    /// The same for whole groups: `spacing { … }` instead of `space { … }`.
    fn misspelled_groups(&mut self, used: &BTreeSet<DefinitionId>) {
        let is_new = |id: &TokenId| {
            let info = &self.tokens.infos[*id];
            self.is_own_theme(info.theme) && !used.contains(&info.def)
        };
        let (new, known): (Vec<_>, Vec<_>) =
            (self.tokens.groups.iter()).partition(|(_, tokens)| tokens.values().all(is_new));
        let new: BTreeSet<&str> = new.iter().map(|(name, _)| name.as_str()).collect();
        let mut known: Vec<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
        known.sort_unstable();
        let mut found = Vec::new();
        for theme in self.themes.infos.iter() {
            let Some(item) = theme.item else { continue };
            let ItemKind::Theme(ast) = &self.others[item].item.kind else {
                continue;
            };
            for entry in &ast.entries {
                if let ThemeEntry::Group(group, _) = entry
                    && let name = group.name.as_str()
                    && new.contains(name)
                    && let Some(meant) = look_group(name, |meant| known.contains(&meant))
                        .or_else(|| similar(name, known.iter().copied()))
                {
                    let message = format!("this is a new group, and nothing uses `{name}`");
                    found.push(
                        Diagnostic::warning("name.unused", group.span, message)
                            .note(format!("`{meant}` is another one"))
                            .fix(
                                FixStatus::Likely,
                                format!("use `{meant}`"),
                                group.span,
                                meant,
                            ),
                    );
                }
            }
        }
        for diagnostic in found {
            self.report(diagnostic);
        }
    }
}
