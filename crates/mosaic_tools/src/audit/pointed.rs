//! Whether controls can still be seen under the pointer. A row that has the pointer or is chosen has another color, so the edge of a checkbox in
//! it may be gone.

use std::collections::HashSet;

use mosaic_abi::{NodeKind, PropId, Role};
use mosaic_base::Span;
use mosaic_interp::tools::{Action, Target};
use mosaic_scene::{NodeId, Problem, ProblemKind, Scene, Value};

use super::appearing::leave;
use super::running::{Seen, measured, place};
use super::views::{around, inside, role};
use crate::stage::Stage;

/// What makes a control another one than those that were looked at.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Kind {
    /// Where the program makes it, and where the library or the program does.
    own: Span,
    source: Option<Span>,
    on: Option<u8>,
    /// Whether it is in something that is chosen.
    is_chosen: bool,
    is_dark: bool,
}

impl Kind {
    /// The same with other colors around it.
    pub fn among(&self, is_dark: bool) -> Self {
        Self {
            is_dark,
            ..self.clone()
        }
    }
}

/// Those that were looked at in all states.
pub(super) type Known = HashSet<Kind>;

/// The controls of a window that have an edge, one of each kind.
pub(super) fn controls(stage: &mut Stage) -> Vec<(NodeId, Kind)> {
    let scene = stage.session().scene();
    let has_edge = |node: NodeId| match scene.kind(node) {
        Some(NodeKind::TextInput) => true,
        _ => {
            let role = role(scene, node);
            matches!(role, Role::Checkbox | Role::Radio | Role::Switch)
        }
    };
    let all = inside(scene, scene.root(), &[]).into_iter();
    let all = all.filter(|node| scene.is_placed(*node) && has_edge(*node));
    let all: Vec<NodeId> = all
        .filter(|node| scene.visible_part(*node).is_some())
        .collect();
    let mut kinds: Vec<(NodeId, Kind)> = Vec::new();
    for node in all {
        let Some(own) = place(stage, Some(node)) else {
            continue;
        };
        let source = stage.session().source_of(node);
        let scene = stage.session().scene();
        let kind = Kind {
            own,
            source,
            on: is_on(scene, node),
            is_chosen: is_chosen(scene, node),
            is_dark: false,
        };
        if !kinds.iter().any(|(_, other)| *other == kind) {
            kinds.push((node, kind));
        }
    }
    kinds
}

fn is_on(scene: &Scene, node: NodeId) -> Option<u8> {
    match scene.prop(node, PropId::Checked) {
        Value::Enum(on) => Some(on),
        _ => None,
    }
}

fn is_chosen(scene: &Scene, node: NodeId) -> bool {
    around(scene, node).any(|outer| scene.prop(outer, PropId::Selected) == Value::Bool(true))
}

/// Puts the pointer on these, and takes it out of the window at the end. What is wrong without it is known already.
pub(super) fn look(stage: &mut Stage, controls: &[(NodeId, Kind)], found: &mut Vec<Seen>) {
    if controls.is_empty() || leave(stage.session()).is_err() {
        return;
    }
    let before: Vec<NodeId> = faint(stage).iter().map(|problem| problem.node).collect();
    for (node, _) in controls {
        if stage
            .session()
            .act(&Action::Hover(Target::View(*node)))
            .is_err()
        {
            if stage.session().stopped().is_some() {
                return;
            }
            // Something is in front of it.
            continue;
        }
        for problem in faint(stage) {
            let scene = stage.session().scene();
            if before.contains(&problem.node) || !around(scene, problem.node).any(|at| at == *node)
            {
                continue;
            }
            let span = place(stage, Some(problem.node));
            found.push(Seen {
                of: Some("1.4.11"),
                measured: measured(&problem),
                message: format!("Under the pointer: {}", problem.wrong),
                change: problem.change,
                span,
            });
        }
    }
    let _ = leave(stage.session());
}

/// The edges and icons that can hardly be seen now.
fn faint(stage: &mut Stage) -> Vec<Problem> {
    let mut all = stage.session().each_problem();
    all.retain(|problem| {
        problem.kind == ProblemKind::Contrast && !problem.is_text && problem.is_sure
    });
    all
}
