//! Tokens that were probably meant to be one that a theme extends.

use std::collections::BTreeSet;

use mosaic_base::{Diagnostic, FixStatus};
use mosaic_ir::TokenId;

use crate::checker::Checker;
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
        for id in own {
            let info = &self.tokens.infos[id];
            let (Some(ast), theme) = (info.ast, info.theme) else {
                continue;
            };
            if used.contains(&info.def) {
                continue;
            }
            let whole = self.program.tokens[id].name.as_str();
            let Some((group, _)) = whole.split_once('.') else {
                continue;
            };
            let all = self.tokens.groups[&mosaic_base::Symbol::new(group)].iter();
            let taken = &self.themes.infos[theme].tokens;
            // What the theme says itself isn't meant again.
            let others = all.filter(|(_, other)| {
                let of = self.tokens.infos[**other].theme;
                of != theme
                    && !taken.contains_key(other)
                    && self.theme_chain(theme).any(|t| t == of)
            });
            let mut others: Vec<&str> = others.map(|(name, _)| name.as_str()).collect();
            others.sort_unstable();
            let name = ast.name.name.as_str();
            // `shade_4` isn't meant as `shade_3`.
            let letters = |name: &str| name.replace(|c: char| c.is_ascii_digit(), "");
            let meant = similar(name, others).filter(|meant| letters(meant) != letters(name));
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
}
