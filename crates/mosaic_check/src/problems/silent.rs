//! What is said for people who only hear the program, in a place where nobody hears it.

use mosaic_abi::{EventId, NodeKind, PropId, Role};
use mosaic_base::Diagnostic;
use mosaic_ir::{Attr, CompUse, Const, Expr, ExprKind, Node, View};

use super::around::{Step, listens};
use super::targets::is_control_node;
use super::{Look, has_any};

/// What decides how a view is called.
const NAMES: [PropId; 2] = [PropId::Role, PropId::Label];

pub(super) fn given(attrs: &[Attr], prop: PropId) -> Option<&Attr> {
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
            && self.is_in_named(around)
        {
            self.found.push(
                Diagnostic::warning(
                    "access.no_effect",
                    label.value.expr.span,
                    "nobody hears this label: the control around it is called by the texts in it",
                )
                .note("write `label` at the control, if it should be called this way"),
            );
        }
    }

    /// Whether a view is inside of something that is called by the texts in it. Then only controls are heard there.
    fn is_in_named(&self, around: &[Step<'_>]) -> bool {
        for step in around.iter().rev() {
            match step {
                Step::Node(node) if node.kind == NodeKind::Layer => return false,
                Step::Node(node) => {
                    if named_by_texts(node) && !self.facts.is_given(self.of, node, &NAMES) {
                        return true;
                    }
                }
                Step::Given(usage) => return self.is_named(usage),
                Step::Unknown => return false,
            }
        }
        false
    }

    /// Whether a component is called by the texts in it, wherever it puts what it is given.
    fn is_named(&self, usage: &CompUse) -> bool {
        if has_any(&usage.outer, &usage.outer_rules, &NAMES) || self.facts.has_layer(usage.comp) {
            return false;
        }
        let root = self.program.comps[usage.comp].blocks.iter().next();
        match root.map(|block| &block.views[..]) {
            Some([View::Node(node)]) => named_by_texts(node),
            Some([View::Comp(inner)]) if inner.comp != usage.comp => self.is_named(inner),
            _ => false,
        }
    }
}

/// Whether a view is called by the texts in it, and nothing gives it another name.
fn named_by_texts(node: &Node) -> bool {
    given(&node.attrs, PropId::Label).is_none()
        && !has_any(&[], &node.rules, &NAMES)
        && takes_texts(node)
}

/// Whether a view is called by the texts in it if it has no label.
pub(super) fn takes_texts(node: &Node) -> bool {
    /// Those of the roles that a control can have.
    const BY_TEXTS: [Role; 9] = [
        Role::Button,
        Role::Link,
        Role::Checkbox,
        Role::Switch,
        Role::Radio,
        Role::Option,
        Role::Tab,
        Role::MenuItem,
        Role::TreeItem,
    ];
    match node.attrs.iter().find(|attr| attr.prop == PropId::Role) {
        Some(role) => every_case(&role.value.expr, &mut |role| {
            Role::from_u8(role).is_some_and(|role| BY_TEXTS.contains(&role))
        }),
        None => {
            let is_link = node.attrs.iter().any(|attr| attr.prop == PropId::Href);
            node.kind != NodeKind::TextInput && (is_link || listens(&node.handlers, EventId::Click))
        }
    }
}

/// Whether `test` holds for each case that a value can have, whatever its conditions say.
fn every_case(value: &Expr, test: &mut dyn FnMut(u8) -> bool) -> bool {
    match &value.kind {
        ExprKind::Some(inner) => every_case(inner, test),
        ExprKind::If(_, yes, Some(no)) => every_case(yes, test) && every_case(no, test),
        ExprKind::Variant(case, _) => u8::try_from(*case).is_ok_and(test),
        _ => false,
    }
}
