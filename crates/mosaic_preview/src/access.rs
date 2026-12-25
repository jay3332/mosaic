//! What a window tells assistive programs: what lies on top, the program or what is wrong with it, as a tree for AccessKit.

use mosaic_shell::accesskit::{NodeId, TreeUpdate};

use crate::shown::Shown;

/// What the assistive programs know of a window.
#[derive(Default)]
pub struct Told {
    /// The title of the window, which the scene doesn't know. It is the name of the outermost element.
    title: String,
    root: Option<NodeId>,
}

impl Told {
    /// Everything, for when somebody asks the first time, or when something else lies on top than before.
    pub fn all(&mut self, shown: &mut Shown, title: &str) -> Option<TreeUpdate> {
        // After this only what changes is new.
        shown.has_another_on_top();
        let update = shown.top()?.scene().accesskit_tree();
        self.title = shown.window(title).title;
        Some(self.name(update))
    }

    /// What the last frame has changed.
    pub fn changes(&mut self, shown: &mut Shown, title: &str) -> Option<TreeUpdate> {
        if shown.has_another_on_top()
            || self.root.is_none()
            || self.title != shown.window(title).title
        {
            return self.all(shown, title);
        }
        let update = shown.top()?.scene().accesskit_update()?;
        Some(self.name(update))
    }

    /// Writes the title where there is no other name.
    fn name(&mut self, mut update: TreeUpdate) -> TreeUpdate {
        if let Some(tree) = &update.tree {
            self.root = Some(tree.root);
        }
        let nodes = update.nodes.iter_mut();
        for (_, node) in nodes.filter(|(id, _)| Some(*id) == self.root) {
            if node.label().is_none() {
                node.set_label(self.title.as_str());
            }
        }
        update
    }
}
