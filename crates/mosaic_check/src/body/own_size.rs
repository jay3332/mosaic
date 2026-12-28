//! `self.width` and `self.height` in a `draw`, a `layout` or a `gesture`, which aren't components: the size comes to them in another way.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::CompKind;
use mosaic_syntax::ast;

use super::Body;
use crate::comps::Sort;

impl<'a> Body<'_, 'a> {
    /// Whether the code belongs to a drawing, a layout or a gesture, whose size `self` doesn't have.
    pub(super) fn is_without_size(&self) -> bool {
        self.word_without_size().is_some()
    }

    fn word_without_size(&self) -> Option<&'static str> {
        let comp = self.comp()?;
        match (self.c.comps[comp].sort, &self.c.program.comps[comp].kind) {
            (Sort::Gesture, _) => Some("gesture"),
            (_, CompKind::Draw(_)) => Some("drawing"),
            (_, CompKind::Layout(_)) => Some("layout"),
            _ => None,
        }
    }

    /// Reports `self.width` or `self.height` there. False if the code belongs to something else.
    pub(super) fn size_comes_otherwise(&mut self, fact: &str, span: Span) -> bool {
        let Some(word) = self.word_without_size() else {
            return false;
        };
        let side = fact.trim_start_matches("self.");
        let message = format!("a {word} has no `{fact}`");
        let mut diagnostic = Diagnostic::error("layout.no_component", span, message);
        diagnostic = match word {
            "gesture" => diagnostic.note(format!(
                "the pointer brings the size of the view: `p.view_size.{side}` in `on pointer_down(p) {{ … }}`"
            )),
            "layout" => diagnostic.note(format!(
                "a `layout` decides its size itself: `arrange(children, limits)` gets what there is room for, as in `limits.{side}`, and gives the size"
            )),
            _ => {
                if let Some(size) = self.size_param() {
                    let size = format!("{size}.{side}");
                    let title = format!("use `{size}`");
                    diagnostic = diagnostic.fix(FixStatus::Likely, title, span, size);
                }
                diagnostic.note(format!(
                    "`paint(canvas, size)` and `pixel(at, size)` get the size, as in `size.{side}`, and can give it to other functions"
                ))
            }
        };
        self.report(diagnostic);
        true
    }

    /// What `paint` or `pixel` around the code calls the size.
    fn size_param(&self) -> Option<&'a str> {
        let func = self.func?;
        let name = self.c.func_name(func);
        let ast: &'a ast::Func = self.c.funcs[func].source.func()?;
        let does_it = matches!(name.as_str(), "paint" | "pixel");
        let size = ast.params.get(1).filter(|_| does_it)?;
        Some(size.name.name.as_str())
    }
}
