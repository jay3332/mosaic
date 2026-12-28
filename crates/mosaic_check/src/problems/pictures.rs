//! Controls inside of a picture. Whoever only hears the program is told what a picture shows, and nothing about what is in it.

use mosaic_abi::{PropId, Role};
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{CompUse, Node};

use super::around::Step;
use super::targets::{is_control, is_control_node};
use super::{Look, case};

fn is_picture(node: &Node) -> bool {
    case(&node.attrs, PropId::Role).and_then(Role::from_u8) == Some(Role::Image)
}

impl Look<'_> {
    pub(super) fn control_in_picture(&mut self, node: &Node, around: &[Step<'_>]) {
        if is_control_node(node) {
            self.in_picture(node.span, around);
        }
    }

    pub(super) fn component_in_picture(&mut self, usage: &CompUse, around: &[Step<'_>]) {
        if is_control(self.program, usage.comp) {
            self.in_picture(usage.span, around);
        }
    }

    fn in_picture(&mut self, control: Span, around: &[Step<'_>]) {
        // A control in a control is said once.
        let mut picture = None;
        for step in around {
            match step {
                Step::Node(node) if is_picture(node) => picture = Some(*node),
                Step::Node(node) if picture.is_some() && is_control_node(node) => return,
                _ => {}
            }
        }
        let Some(picture) = picture else { return };
        let role = picture.attrs.iter().find(|attr| attr.prop == PropId::Role);
        let mut found = Diagnostic::warning(
            "access.in_picture",
            control,
            "this can be used, and is inside of a picture, so people who only hear the program never find it",
        );
        if let Some(role) = role {
            found = found.label(
                role.value.expr.span,
                "this makes one picture of all that is inside",
            );
        }
        self.found.push(found.note(
            "a view with several things in it is a `.group`, and only the part that shows something is the picture",
        ));
    }
}
