//! `Text` and the `Span`s in it.

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::ViewKind;
use mosaic_syntax::ast::ArgKind;

use super::super::Body;
use super::super::infer::Given;
use crate::comps::{ViewSig, ViewTarget};
use crate::text::list_of_names;

/// What a `Span` can have besides its own properties.
const SPAN: [&str; 6] = ["color", "font", "background", "radius", "href", "click"];

impl<'a> Body<'_, 'a> {
    /// Reports what stands in a `Text` and doesn't belong there, and what belongs only there.
    pub(super) fn text_and_spans(&mut self, sig: &ViewSig, given: Given<'a>) {
        let is_node = sig.target == ViewTarget::Node(NodeKind::Span);
        let is_span = self.c.shows_span(sig);
        let name = sig.sig.name;
        if self.in_text && !is_span {
            if let ViewTarget::Comp(_) = sig.target {
                self.report(
                    Diagnostic::error(
                        "text.children",
                        given.name,
                        format!("`{name}` can't stand in a `Text`, because its outermost view isn't a `Span`"),
                    )
                    .note("a `Row` or `Flow` puts views next to a text"),
                );
            } else {
                self.not_in_text(given.name, &format!("`{name}`"));
            }
        } else if is_node && !self.in_text {
            let diagnostic = Diagnostic::error(
                "text.children",
                given.name,
                "a `Span` is a part of a `Text`, and there is none around it",
            );
            self.report(diagnostic.fix(
                FixStatus::Likely,
                "show it as a text of its own",
                given.name,
                "Text",
            ));
        } else if is_span {
            self.span_arguments(sig, given);
        }
        if sig.target == ViewTarget::Node(NodeKind::Text)
            && let Some(children) = given.children
            && let Some(value) =
                (given.args.iter().enumerate()).find_map(|(n, arg)| match &arg.kind {
                    ArgKind::Value { name, value, .. }
                        if name.map_or(n == 0, |name| name.name == "text") =>
                    {
                        Some(value)
                    }
                    _ => None,
                })
        {
            let brace = Span::new(
                children.span.file,
                children.span.start,
                children.span.start + 1,
            );
            self.report(
                Diagnostic::error(
                    "text.children",
                    brace,
                    "this `Text` has a text already, so it can't have children too",
                )
                .label(value.span, "the text is here")
                .note("put the string into the braces, before the others"),
            );
        }
    }

    /// Arguments of a `Span` that would do nothing, because it has no box.
    fn span_arguments(&mut self, sig: &ViewSig, given: Given<'a>) {
        for arg in given.args {
            let name = match &arg.kind {
                ArgKind::Value {
                    name: Some(name), ..
                } => *name,
                ArgKind::On(handler) => handler.event,
                _ => continue,
            };
            let every = self.c.every(ViewKind::Flat);
            let is_known = every.prop(name.name).is_some() || every.event(name.name).is_some();
            if !is_known || sig.prop(name.name).is_some() || SPAN.iter().any(|n| name.name == **n) {
                continue;
            }
            let all = [
                "text",
                "color",
                "font",
                "background",
                "radius",
                "underline",
                "strikethrough",
                "href",
            ];
            self.report(
                Diagnostic::error(
                    "text.children",
                    name.span,
                    format!(
                        "`{}` does nothing for a `Span`, which has no box of its own",
                        name.name
                    ),
                )
                .note(match sig.target {
                    ViewTarget::Node(_) => format!(
                        "it takes {}, and `on click`; the `Text` around it takes everything else",
                        list_of_names(all.iter())
                    ),
                    _ => format!(
                        "the outermost view of `{}` is a `Span`; the `Text` around it takes this",
                        sig.sig.name
                    ),
                }),
            );
        }
    }

    /// Reports something in the children of a `Text`.
    pub(super) fn not_in_text(&mut self, span: Span, what: &str) {
        self.report(
            Diagnostic::error(
                "text.children",
                span,
                format!("{what} can't stand in a `Text`, which holds only strings and `Span`s"),
            )
            .note("a `Row` or `Flow` puts views next to a text"),
        );
    }
}
