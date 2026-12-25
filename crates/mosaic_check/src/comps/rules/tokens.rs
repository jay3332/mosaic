//! A service belongs to no place on the screen, so it has no theme. Functions that it calls can't use tokens either.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{CompId, FuncId};

use crate::checker::Checker;
use crate::comps::Sort;
use crate::decl::Owner;
use crate::effects::{Does, Effect, EffectKind};

impl Checker<'_> {
    /// Finds the tokens that services use through functions. Those that they use themselves are reported where they stand.
    pub fn tokens_in_services(&mut self, does: &[Does]) {
        let is_service = |comp: CompId| matches!(self.comps[comp].sort, Sort::Service(_));
        let mut own: Vec<FuncId> = Vec::new();
        let mut found: Vec<(FuncId, Span)> = Vec::new();
        let mut look = |effects: &[Effect]| {
            found.extend(effects.iter().filter_map(|e| match e.kind {
                EffectKind::Call(func) if does[func.0 as usize].reads => Some((func, e.span)),
                _ => None,
            }));
        };
        for comp in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            if is_service(comp) {
                for noted in self.comps[comp].codes.iter().filter(|noted| !noted.quiet) {
                    look(&noted.effects);
                    own.extend(&noted.closures);
                }
            }
        }
        for (id, info) in self.funcs.iter_enumerated() {
            if matches!(info.owner, Owner::Component(comp) if is_service(comp)) {
                own.push(id);
            }
        }
        let mut next = 0;
        while let Some(id) = own.get(next) {
            let info = &self.funcs[*id];
            look(&info.effects);
            let more = info.closures.iter().filter(|c| !own.contains(c));
            let more: Vec<FuncId> = more.copied().collect();
            own.extend(more);
            next += 1;
        }
        found.sort_by_key(|(_, span)| (span.file, span.start));
        found.dedup();
        for (func, span) in found {
            let mut through = Vec::new();
            let is_token = |kind| matches!(kind, EffectKind::Token(_));
            let Some(EffectKind::Token(token)) =
                self.what_is_read(func, does, is_token, &mut through)
            else {
                continue;
            };
            let (name, token) = (self.func_name(func), self.program.tokens[token].name);
            let diagnostic = Diagnostic::error(
                "token.no_theme",
                span,
                format!(
                    "`{name}` uses the token `{token}`, and a service belongs to no place on the screen, so it has no theme"
                ),
            );
            let diagnostic = self.with_calls(diagnostic, &through);
            self.report(
                diagnostic
                    .note("components, templates and functions that they call can use tokens"),
            );
        }
    }

    /// Adds which functions are between one that is called and one that does what a message is about.
    pub fn with_calls(&self, diagnostic: Diagnostic, through: &[FuncId]) -> Diagnostic {
        let named = through
            .iter()
            .filter(|f| self.funcs[**f].owner != Owner::Made);
        let names: Vec<_> = named.map(|f| format!("`{}`", self.func_name(*f))).collect();
        match &names[..] {
            [first, others @ ..] if !others.is_empty() => {
                diagnostic.note(format!("{first} calls {}", others.join(", which calls ")))
            }
            _ => diagnostic,
        }
    }
}
