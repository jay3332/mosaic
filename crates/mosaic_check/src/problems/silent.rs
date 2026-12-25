//! What is said for people who only hear the program, in a place where nobody hears it.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::Diagnostic;
use mosaic_ir::{Attr, Const, ExprKind, Node};

use super::Look;
use super::around::Step;
use super::targets::{is_control, is_control_node};

fn given(attrs: &[Attr], prop: PropId) -> Option<&Attr> {
    let is_empty = |attr: &Attr| match &attr.value.expr.kind {
        ExprKind::Const(Const::Str(text)) => text.as_str().is_empty(),
        _ => false,
    };
    attrs
        .iter()
        .find(|attr| attr.prop == prop && !is_empty(attr))
}

impl Look<'_> {
    pub(super) fn silent(&mut self, node: &Node, around: &[Step<'_>]) {
        if node.kind == NodeKind::TextInput
            && let Some(value) = given(&node.attrs, PropId::ValueText)
        {
            self.found.push(
                Diagnostic::warning(
                    "access.no_effect",
                    value.value.expr.span,
                    "nobody hears this: the value of a field is the text in it",
                )
                .note("`hint` says more about a field"),
            );
        }
        // Pictures add their label to the name.
        let adds_label = matches!(
            node.kind,
            NodeKind::Image | NodeKind::Icon | NodeKind::Layer
        );
        if !adds_label
            && !is_control_node(node)
            && let Some(label) = given(&node.attrs, PropId::Label)
            && self.is_in_button(around)
        {
            self.found.push(
                Diagnostic::warning(
                    "access.no_effect",
                    label.value.expr.span,
                    "nobody hears this label: what is around it is a control, and is called by its own `label` or by the texts in it",
                )
                .note("write `label` at the control, if it should be called this way"),
            );
        }
    }

    /// Whether the innermost thing around a view that says something is a control that takes its name from what is in it.
    fn is_in_button(&self, around: &[Step<'_>]) -> bool {
        for step in around.iter().rev() {
            match step {
                Step::Node(node) if node.kind == NodeKind::Layer => return false,
                Step::Node(node) if is_control_node(node) => return true,
                Step::Node(_) => {}
                Step::Given(comp) => {
                    return is_control(self.program, *comp) && !self.facts.has_layer(*comp);
                }
                Step::Unknown => return false,
            }
        }
        false
    }
}
