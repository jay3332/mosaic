//! Controls that are too small to hit.

use mosaic_abi::{EventId, NodeKind, PropId, Role};
use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::const_intrinsics::dimension_to_string;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{CompId, CompUse, Const, Dim, Expr, ExprKind, Node, Program, View};

use super::around::{Step, listens};
use super::{Look, case, has_any};

/// The least width and height of a control, in px.
const LEAST: f64 = 24.0;

/// A line of a terminal, which is as high as something in it can be.
const CELL: f64 = 16.0;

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

/// What makes a view larger than the size that it has otherwise.
const ENLARGES: [PropId; 3] = [PropId::MinWidth, PropId::MinHeight, PropId::Scale];

/// The properties that say how large a view is.
const SIZES: [PropId; 4] = [
    PropId::Width,
    PropId::MaxWidth,
    PropId::Height,
    PropId::MaxHeight,
];

impl Look<'_> {
    /// Calls of controls of the library with a size that is too small, wherever they stand.
    pub(super) fn small_controls(&mut self) {
        struct Calls<'l, 'c> {
            look: &'l Look<'c>,
            found: Vec<Diagnostic>,
        }
        impl Visitor for Calls<'_, '_> {
            fn comp_use(&mut self, usage: &CompUse) {
                let program = self.look.program;
                if (self.look.is_library)(usage.comp) && is_control(program, usage.comp) {
                    let of = &program.comps[usage.comp];
                    let outer = usage.outer.iter();
                    let outer =
                        outer.filter_map(|attr| Some((size_name(attr.prop)?, &attr.value.expr)));
                    // Some have a height of their own.
                    let own = usage.props.iter().filter_map(|(cell, value)| {
                        let what = match of.cells[*cell].name.as_str() {
                            "width" => "wide",
                            "height" => "high",
                            _ => return None,
                        };
                        Some((what, &value.expr))
                    });
                    let sizes: Vec<_> = outer.chain(own).collect();
                    let found = self.look.too_small(&format!("`{}`", of.name), &sizes);
                    self.found.extend(
                        found.map(|small| {
                            small.diagnostic(Diagnostic::error, "access.small_target")
                        }),
                    );
                }
                read::walk_comp_use(self, usage);
            }
        }
        let mut calls = Calls {
            look: self,
            found: Vec::new(),
        };
        calls.component(&self.program.comps[self.of]);
        let mut found = calls.found;
        self.found.append(&mut found);
    }

    /// A view of the program's own that is pressed, and is always too small for that.
    pub(super) fn small_view(&mut self, node: &Node, around: &[Step<'_>]) {
        // A word in a text can be hit where there is space around it, and everybody knows the thin lines between panes.
        let is_pressed = listens(&node.handlers, EventId::Click)
            && !matches!(node.kind, NodeKind::Text | NodeKind::Span)
            && case(&node.attrs, PropId::Role).and_then(Role::from_u8) != Some(Role::Separator);
        if !is_pressed
            || has_any(&node.attrs, &node.rules, &ENLARGES)
            || has_any(&[], &node.rules, &SIZES)
            || self.facts.is_given(self.of, node, &ENLARGES)
            || self.facts.is_given(self.of, node, &SIZES)
            || self.facts.is_pressed_around(self.of, around)
            || sticks_out(node)
        {
            return;
        }
        let sizes = node.attrs.iter();
        let sizes = sizes.filter_map(|attr| Some((size_name(attr.prop)?, &attr.value.expr)));
        let sizes: Vec<_> = sizes.collect();
        if let Some(small) = self.too_small("this", &sizes) {
            self.found
                .push(small.diagnostic(Diagnostic::warning, "access.small_view"));
        }
    }

    /// `sizes` are how wide or high something called `name` is.
    fn too_small(&self, name: &str, sizes: &[(&str, &Expr)]) -> Option<Small> {
        let sizes = sizes.iter().filter_map(|(what, value)| {
            let least = if self.has_terminal && *what == "high" {
                CELL
            } else {
                LEAST
            };
            let size = self.largest(value).filter(|size| *size < least)?;
            Some((what, value.span, size, least))
        });
        let small: Vec<_> = sizes.collect();
        let (what, at, size, least) = small.iter().min_by(|a, b| a.2.total_cmp(&b.2))?;
        // `size` is two of them, at the same place.
        let mut edits: Vec<Edit> = Vec::new();
        for (_, span, _, least) in &small {
            if edits.iter().all(|edit| edit.span != *span) {
                let (span, text) = (*span, px(*least));
                edits.push(Edit { span, text });
            }
        }
        Some(Small {
            at: *at,
            message: format!(
                "{name} is only {} {what}, and controls need at least {}",
                px(*size),
                px(*least)
            ),
            edits,
        })
    }
}

/// Whether something in a view can be larger than the view, and is pressed for it.
fn sticks_out(node: &Node) -> bool {
    let clips = node.attrs.iter().any(|attr| {
        attr.prop == PropId::Clip
            && matches!(attr.value.expr.kind, ExprKind::Const(Const::Bool(true)))
    });
    let is_picture = |view: &View| match view {
        View::Node(inside) => {
            matches!(inside.kind, NodeKind::Icon | NodeKind::Image)
                && !has_any(&inside.attrs, &inside.rules, &SIZES)
                && !has_any(&inside.attrs, &inside.rules, &ENLARGES)
        }
        _ => false,
    };
    !clips && !node.children.iter().all(is_picture)
}

/// Something that is always too small.
struct Small {
    at: Span,
    message: String,
    /// Makes it large enough.
    edits: Vec<Edit>,
}

impl Small {
    fn diagnostic(
        self,
        kind: fn(&'static str, Span, String) -> Diagnostic,
        code: &'static str,
    ) -> Diagnostic {
        kind(code, self.at, self.message)
            .note("a finger, or a hand that trembles, can't hit less. What is painted inside of the control may be smaller")
            .fix_edits(FixStatus::Likely, "make it large enough", self.edits)
    }
}

/// A length for people, without more digits than anybody can see.
fn px(value: f64) -> String {
    let value = (value * 100.0).round() / 100.0;
    dimension_to_string(Dim::Px, value + 0.0)
}

fn size_name(prop: PropId) -> Option<&'static str> {
    match prop {
        PropId::Width | PropId::MaxWidth => Some("wide"),
        PropId::Height | PropId::MaxHeight => Some("high"),
        _ => None,
    }
}

/// Whether the outermost view of a component is something to press or change.
pub(super) fn is_control(program: &Program, comp: CompId) -> bool {
    let Some(root) = program.comps[comp].blocks.iter().next() else {
        return false;
    };
    root.views.iter().any(|view| match view {
        View::Node(node) => is_control_node(node),
        View::Comp(usage) => usage.comp != comp && is_control(program, usage.comp),
        _ => false,
    })
}

pub(super) fn is_control_node(node: &Node) -> bool {
    let role = case(&node.attrs, PropId::Role).and_then(Role::from_u8);
    role.is_some_and(|role| CONTROLS.contains(&role))
        || node.kind == NodeKind::TextInput
        || node.attrs.iter().any(|attr| attr.prop == PropId::Href)
        || listens(&node.handlers, EventId::Click)
}
