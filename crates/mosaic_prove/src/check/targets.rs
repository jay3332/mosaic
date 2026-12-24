//! `access.small_target`: a control of the library is called with a size that is too small to hit.
//!
//! This only looks at what is written at the call, so it needs no solver. That a control becomes small in another way is for `spec`s.

use mosaic_abi::{EventId, NodeKind, PropId, Role};
use mosaic_base::Diagnostic;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Attr, BinaryOp, CompId, CompUse, Const, Expr, ExprKind, HandlerEvent, Node, Program, Theme,
    UnaryOp, View,
};

use super::words::px;

/// The least width and height of a control, in px.
const LEAST: f64 = 24.0;

/// Roles of things that people press or change.
const CONTROLS: [Role; 11] = [
    Role::Button,
    Role::Checkbox,
    Role::Link,
    Role::MenuItem,
    Role::Option,
    Role::Radio,
    Role::Slider,
    Role::Switch,
    Role::Tab,
    Role::TextField,
    Role::TreeItem,
];

/// The number of the case of a size that has a length.
const LENGTH: u32 = 3;

/// Calls of controls in the views of a component. `is_library` says where a component is from.
pub(super) fn small_targets(
    program: &Program,
    comp: CompId,
    is_library: &dyn Fn(CompId) -> bool,
) -> Vec<Diagnostic> {
    struct Calls<'a> {
        program: &'a Program,
        is_library: &'a dyn Fn(CompId) -> bool,
        found: Vec<Diagnostic>,
    }
    impl Visitor for Calls<'_> {
        fn comp_use(&mut self, usage: &CompUse) {
            if (self.is_library)(usage.comp) && is_control(self.program, usage.comp) {
                let name = self.program.comps[usage.comp].name;
                let sizes = usage.outer.iter().filter_map(|attr| {
                    let what = size_name(attr.prop)?;
                    Some((what, attr, largest(self.program, attr)?))
                });
                if let Some((what, attr, size)) = sizes
                    .filter(|(.., size)| *size < LEAST)
                    .min_by(|a, b| a.2.total_cmp(&b.2))
                {
                    let message = format!(
                        "`{name}` is only {} {what}, and controls need at least {}",
                        px(size),
                        px(LEAST)
                    );
                    let span = attr.value.expr.span;
                    let found = Diagnostic::error("access.small_target", span, message);
                    self.found.push(found.note(
                        "a finger, or a hand that trembles, can't hit less. What is painted inside of the control may be smaller",
                    ));
                }
            }
            read::walk_comp_use(self, usage);
        }
    }
    let mut calls = Calls {
        program,
        is_library,
        found: Vec::new(),
    };
    calls.component(&program.comps[comp]);
    calls.found
}

fn size_name(prop: PropId) -> Option<&'static str> {
    match prop {
        PropId::Width | PropId::MaxWidth => Some("wide"),
        PropId::Height | PropId::MaxHeight => Some("high"),
        _ => None,
    }
}

/// Whether the outermost view of a component is something to press or change.
fn is_control(program: &Program, comp: CompId) -> bool {
    let Some(root) = program.comps[comp].blocks.iter().next() else {
        return false;
    };
    root.views.iter().any(|view| match view {
        View::Node(node) => is_control_node(node),
        View::Comp(usage) => usage.comp != comp && is_control(program, usage.comp),
        _ => false,
    })
}

fn is_control_node(node: &Node) -> bool {
    let has_role = node.attrs.iter().any(|attr| {
        let mut value = &attr.value.expr;
        while let ExprKind::Some(inner) = &value.kind {
            value = inner;
        }
        let role = match &value.kind {
            ExprKind::Variant(case, _) => u8::try_from(*case).ok().and_then(Role::from_u8),
            _ => None,
        };
        attr.prop == PropId::Role && role.is_some_and(|role| CONTROLS.contains(&role))
    });
    has_role
        || node.kind == NodeKind::TextInput
        || node.attrs.iter().any(|attr| attr.prop == PropId::Href)
        || node
            .handlers
            .iter()
            .any(|h| h.event == HandlerEvent::Scene(EventId::Click))
}

/// The size that is given, in the theme in which it is largest. `None` if it isn't always the same.
fn largest(program: &Program, attr: &Attr) -> Option<f64> {
    let value = &attr.value.expr;
    if program.themes.is_empty() {
        return constant(None, value);
    }
    let sizes = program
        .themes
        .iter()
        .map(|theme| constant(Some(theme), value));
    sizes.reduce(|a, b| Some(a?.max(b?))).flatten()
}

fn constant(theme: Option<&Theme>, e: &Expr) -> Option<f64> {
    match &e.kind {
        ExprKind::Const(Const::Float(value)) => Some(*value),
        ExprKind::Const(Const::Int(value)) => Some(*value as f64),
        ExprKind::Token(id) => constant(theme, theme?.values.get(*id)?),
        ExprKind::Some(inner) | ExprKind::Convert(_, inner) => constant(theme, inner),
        ExprKind::Variant(LENGTH, parts) => constant(theme, parts.first()?),
        ExprKind::Unary(UnaryOp::Neg, inner) => Some(-constant(theme, inner)?),
        ExprKind::Binary(op, a, b) => {
            let (a, b) = (constant(theme, a)?, constant(theme, b)?);
            match op {
                BinaryOp::Add => Some(a + b),
                BinaryOp::Sub => Some(a - b),
                BinaryOp::Mul => Some(a * b),
                BinaryOp::Div => Some(a / b),
                _ => None,
            }
        }
        _ => None,
    }
}
