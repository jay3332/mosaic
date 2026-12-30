//! Messages that somebody who doesn't see them never hears of, for 4.1.3: whether something went well, or what is wrong.

use std::collections::HashMap;

use mosaic_abi::{EventId, NodeKind, PropId, Role};
use mosaic_interp::data::Data;
use mosaic_scene::{NodeId, Scene, Value};

use super::appearing::{is_message, shown_texts};
use super::running::{Seen, place};
use super::views::{around, inside, role, text, words};
use crate::stage::Stage;

/// What was on the screen each time before a test did something, and what of it was new.
#[derive(Default)]
pub(super) struct Unheard {
    windows: HashMap<u32, Before>,
    /// Texts that have come while everything else stayed, each with its window.
    came: Vec<(u32, NodeId)>,
}

struct Before {
    texts: Vec<NodeId>,
    /// Whatever people use or look at.
    others: Vec<NodeId>,
    /// How often the program has said something itself.
    announced: usize,
}

impl Unheard {
    /// Compares a window with what it was the last time.
    pub fn look(&mut self, window: u32, scene: &Scene) {
        let texts = shown_texts(scene);
        let all = inside(scene, scene.root(), &[]).into_iter();
        let is_other = |node: &NodeId| {
            let kind = scene.kind(*node);
            scene.listens(*node, EventId::Click)
                || matches!(
                    kind,
                    Some(
                        NodeKind::TextInput | NodeKind::Image | NodeKind::Canvas | NodeKind::Layer
                    )
                )
        };
        let now = Before {
            texts,
            others: all.filter(is_other).collect(),
            announced: scene.announced().len(),
        };
        let Some(before) = self.windows.get(&window) else {
            self.windows.insert(window, now);
            return;
        };
        let new = now.texts.iter().filter(|text| !before.texts.contains(text));
        let new: Vec<NodeId> = new.copied().collect();
        // Another message may have gone.
        let is_left =
            |text: &NodeId| now.texts.contains(text) || self.came.contains(&(window, *text));
        let has_same = before.texts.iter().all(is_left)
            && now.others.iter().all(|node| before.others.contains(node))
            && now.announced == before.announced;
        if has_same {
            self.came.extend(new.into_iter().map(|text| (window, text)));
        }
        self.windows.insert(window, now);
    }

    /// Those that are still there at the end of the test, in the colors for mistakes and for what went well. A text in another color, in a control
    /// or in an entry of a list may be anything.
    pub fn end(mut self, stage: &mut Stage, found: &mut Vec<Seen>) {
        for window in stage.windows() {
            stage.session().use_window(window);
            let session = stage.session();
            let colors =
                ["color.text_danger", "color.text_success"].map(|name| session.token(name));
            let scene = session.scene();
            self.look(window, scene);
            let is_meant = |node: NodeId| {
                let Value::Color(color) = scene.prop(node, PropId::Color) else {
                    return false;
                };
                let is_entry = |outer: NodeId| {
                    scene.listens(outer, EventId::Click)
                        || matches!(
                            role(scene, outer),
                            Role::ListItem
                                | Role::TableRow
                                | Role::Cell
                                | Role::Option
                                | Role::TreeItem
                        )
                };
                colors.contains(&Some(Data::Color(color)))
                    && !around(scene, node).any(|outer| {
                        is_message(scene, outer)
                            || is_entry(outer)
                            || scene.focused() == Some(outer)
                    })
                    && !is_hint(scene, &text(scene, node))
            };
            let shown = shown_texts(scene);
            let all = self.came.iter().filter(|(of, _)| *of == window);
            let mut all: Vec<NodeId> = all.map(|(_, node)| *node).collect();
            all.retain(|node| shown.contains(node) && is_meant(*node));
            for node in all {
                found.push(Seen::of(
                    "4.1.3",
                    "this message appears without the focus, and no screen reader says it",
                    "Give the `Text` a `live: .polite`, or say it with `window.announce`.",
                    place(stage, Some(node)),
                ));
            }
        }
    }
}

/// Whether a text is said with a field or another view that it is about.
fn is_hint(scene: &Scene, text: &str) -> bool {
    let all = inside(scene, scene.root(), &[]).into_iter();
    all.map(|node| words(scene, node, PropId::Hint))
        .any(|hint| hint.contains(text))
}
