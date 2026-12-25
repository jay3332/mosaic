//! What a component finds out from its events, and was once told besides.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_syntax::ast::{self, ArgKind, Ident};

use super::super::Body;
use crate::comps::ViewSig;

impl Body<'_, '_> {
    /// `RowList(…, selectable: true, on select(n) => …)`: that somebody listens says it already.
    pub(super) fn said_by_listening(
        &self,
        diagnostic: &Diagnostic,
        sig: &ViewSig,
        name: Ident,
        args: &[ast::Arg],
    ) -> Option<Diagnostic> {
        let event = sig.event("select".into()).map(|i| &sig.events[i])?;
        if name.name.as_str() != "selectable" || !event.optional {
            return None;
        }
        let is_it = |arg: &ast::Arg| matches!(arg.kind, ArgKind::Value { name: Some(n), .. } if n.span == name.span);
        let at = args.iter().position(is_it)?;
        let ArgKind::Value { value, .. } = &args[at].kind else {
            return None;
        };
        let diagnostic = diagnostic
            .clone()
            .note("`on select` says it alone: what is in it can be pressed if somebody listens");
        Some(match self.c.text(value.span) {
            "true" => diagnostic.fix(
                FixStatus::Certain,
                "leave it out",
                self.with_its_comma(args, at),
                "",
            ),
            _ => diagnostic.note("where nothing can be pressed, there is no `on select`"),
        })
    }

    /// An argument with the comma between it and another one.
    fn with_its_comma(&self, args: &[ast::Arg], at: usize) -> Span {
        let own = args[at].span;
        let file = own.file;
        let text = &self.c.project.sources().file(file).text;
        let line = text[..own.start as usize].rfind('\n').map_or(0, |end| end + 1);
        let rest = text[own.end as usize..].strip_prefix(',').unwrap_or("");
        let is_alone = text[line..own.start as usize].trim().is_empty() && rest.starts_with('\n');
        if is_alone {
            return Span::new(file, line as u32, own.end + 2);
        }
        match (args.get(at + 1), at.checked_sub(1)) {
            (Some(next), _) => Span::new(file, own.start, next.span.start),
            (None, Some(before)) => Span::new(file, args[before].span.end, own.end),
            (None, None) => own,
        }
    }
}
