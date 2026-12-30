//! Bringing a tree up to date with as little work as possible.

use mosaic_abi::{Align, Extent};

use crate::{
    Rect, Size, Tree, Widths,
    child::{Child, Within},
    custom::Answer,
    flex::{self, Item},
    grid::{Spanning, Track},
    heights::{Line, column_item},
    tree::{Flags, length},
    wants::{Main, Model, Place, Tall, Wants},
    widths::{around_children, is_leaf},
};

/// Computes layout. Keeps the memory it works with, so use one for the life of a tree.
#[derive(Debug)]
pub struct Layout<I> {
    /// Nodes whose own style, content or children changed, and whether it was the style.
    changed: Vec<(I, bool)>,
    /// The changed nodes and all their ancestors, parents before children.
    path: Vec<I>,
    /// The same while it is being found, with [`NodeCache::height`], which holds the depth meanwhile.
    found: Vec<(I, f32)>,
    /// Nodes whose box changed.
    pub(crate) moved: Vec<I>,
    /// Nodes that were given a box while trying something out, and the box they had before unless they are new.
    pub(crate) tried: Vec<(I, Option<Rect>)>,
    /// Children that a `layout` hides, if something in them may have a box.
    pub(crate) hidden: Vec<I>,
    /// Above 0 while boxes may not be the last ones of this update.
    pub(crate) trying: u32,
    window: Size,
    pub(crate) rtl: bool,
    pub(crate) too_deep: Option<I>,
    /// The `layout`s that ran in this update, and where the sizes of their children begin in `asked`.
    pub(crate) runs: Vec<(I, usize)>,
    /// For each child of these, the size in `answers` that its program asked for last.
    pub(crate) asked: Vec<u32>,
    pub(crate) answers: Vec<Answer>,

    // Working memory of the passes.
    /// Nodes to visit, last one first, and whether what is inside was visited. Passes that run inside other passes use the end of it.
    pub(crate) order: Vec<(I, bool)>,
    pub(crate) items: Vec<Item>,
    pub(crate) lines: Vec<Line>,
    pub(crate) tracks: Vec<Track>,
    pub(crate) rows: Vec<Track>,
    pub(crate) spanning: Vec<Spanning>,
    pub(crate) extra: Vec<f32>,
    pub(crate) taken: Vec<u32>,
    pub(crate) ascents: Vec<f32>,
}

impl<I> Default for Layout<I> {
    fn default() -> Self {
        Self {
            changed: Vec::new(),
            path: Vec::new(),
            found: Vec::new(),
            moved: Vec::new(),
            tried: Vec::new(),
            hidden: Vec::new(),
            trying: 0,
            window: Size::default(),
            rtl: false,
            too_deep: None,
            runs: Vec::new(),
            asked: Vec::new(),
            answers: Vec::new(),
            order: Vec::new(),
            items: Vec::new(),
            lines: Vec::new(),
            tracks: Vec::new(),
            rows: Vec::new(),
            spanning: Vec::new(),
            extra: Vec::new(),
            taken: Vec::new(),
            ascents: Vec::new(),
        }
    }
}

/// What a parent sees of a node when it divides widths. If it stays the same, the parent's work does too.
#[derive(PartialEq)]
struct Seen {
    wants: Wants,
    widths: Widths,
    facts: Flags,
}

fn seen<T: Tree>(tree: &T, id: T::Id, main: Main) -> Seen {
    let child = Child::new(tree, id, main);
    let goes_by_content = || {
        let style = tree.style(id);
        style.min_width.is_hug() || style.max_width.is_hug()
    };
    Seen {
        wants: child.wants,
        widths: match child.wants.x() {
            Extent::Px(_) if !goes_by_content() => Widths::default(),
            _ => child.content_widths(),
        },
        facts: child.cache.flags.get().only(Flags::CONTENT),
    }
}

impl<I: Copy + Eq> Layout<I> {
    /// Makes one that hasn't seen any nodes yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Call after the [`LayoutStyle`] of a node changed.
    pub fn changed_style(&mut self, id: I) {
        self.changed.push((id, true));
    }

    /// Call after the text or picture of a node changed, or after children were added, removed or moved: then for the parent.
    /// New nodes don't need a call of their own.
    pub fn changed_content(&mut self, id: I) {
        self.changed.push((id, false));
    }

    /// Call for each removed node before its id becomes invalid. A node that may come back must not be forgotten.
    pub fn forget(&mut self, id: I) {
        self.changed.retain(|(other, _)| *other != id);
    }

    /// A `layout` that the last update didn't run because it is inside 64 others. Its children are hidden.
    pub fn too_deep(&self) -> Option<I> {
        self.too_deep
    }

    /// Brings the boxes of all nodes up to date and returns the nodes whose box changed, including new nodes.
    ///
    /// `roots` holds the root view and all in the tree that are [laid out alone](mosaic_abi::NodeKind::is_laid_out_alone). The root view is laid out as the only child of a column as large as the
    /// window. A layer hugs its content within the size of the window; [`crate::place_layer`] says where it goes.
    pub fn update<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        roots: &[I],
        window: Size,
        rtl: bool,
    ) -> &[I] {
        self.moved.clear();
        self.too_deep = None;
        self.runs.clear();
        self.asked.clear();
        self.answers.clear();
        let turned = self.rtl != rtl;
        self.rtl = rtl;
        let window = Size {
            width: length(window.width),
            height: length(window.height),
        };
        let resized = self.window != window;
        self.window = window;
        if turned {
            self.forget_boxes(tree, roots);
        }
        self.find_path(tree, roots, resized || turned);

        for i in (0..self.path.len()).rev() {
            self.update_content(tree, self.path[i]);
        }
        for i in 0..self.path.len() {
            self.update_widths(tree, self.path[i]);
        }
        for i in (0..self.path.len()).rev() {
            let id = self.path[i];
            if !tree.cache(id).has(Flags::HEIGHT) {
                let before = tree.cache(id).natural_height.get();
                self.find_height(tree, id);
                self.tell_parent_height(tree, id, before);
            }
        }
        for i in 0..self.path.len() {
            let id = self.path[i];
            let cache = tree.cache(id);
            if cache.has(Flags::ROOT) {
                self.place_root(tree, id);
            } else if !tree
                .parent(id)
                .is_some_and(|p| tree.cache(p).has(Flags::ARRANGED))
            {
                // Inside something that a `layout` hides.
                continue;
            }
            if cache.is_hidden() {
                // Now, so that nothing inside it is placed after all.
                self.empty(tree, id);
            } else if !cache.has(Flags::ARRANGED) {
                self.arrange(tree, id);
            }
        }
        self.empty_hidden(tree);

        for &id in roots {
            tree.cache(id).clear(Flags::ROOT);
        }
        for &id in &self.path {
            tree.cache(id).clear(Flags::ON_PATH.and(Flags::CHANGED));
        }
        for (id, before) in self.tried.drain(..) {
            let cache = tree.cache(id);
            cache.clear(Flags::MOVED);
            let is_arranged = |parent| tree.cache(parent).has(Flags::ARRANGED);
            if before.is_none() && !tree.parent(id).is_none_or(is_arranged) {
                // Inside something hidden, and only tried out so far: it is new when it is shown.
                cache.clear(Flags::PLACED);
            } else if before != Some(cache.rect.get()) {
                self.moved.push(id);
            }
        }
        &self.moved
    }

    /// Takes the boxes away from everything inside of hidden children, whatever they were before.
    fn empty_hidden<T: Tree<Id = I>>(&mut self, tree: &T) {
        while let Some(top) = self.hidden.pop() {
            if tree.cache(top).is_hidden() {
                self.empty(tree, top);
            }
        }
    }

    /// Takes the boxes away from everything inside a node.
    fn empty<T: Tree<Id = I>>(&mut self, tree: &T, top: I) {
        tree.cache(top).clear(Flags::ARRANGED);
        self.order.push((top, false));
        while let Some((id, _)) = self.order.pop() {
            // A `layout` has to place its children again when it is shown.
            tree.cache(id).set(Flags::RUNS_AGAIN);
            for &child in tree.children(id) {
                let cache = tree.cache(child);
                // It has a box of its own.
                if cache.has(Flags::LAYER) {
                    continue;
                }
                cache.clear(Flags::ARRANGED);
                let old = cache.rect.replace(Rect::default());
                if old != Rect::default() && cache.has(Flags::PLACED) && !cache.has(Flags::MOVED) {
                    self.moved.push(child);
                }
                self.order.push((child, false));
            }
        }
    }

    /// Makes every node divide its width and place its children again.
    fn forget_boxes<T: Tree<Id = I>>(&mut self, tree: &T, roots: &[I]) {
        self.order.extend(roots.iter().map(|&id| (id, false)));
        while let Some((id, _)) = self.order.pop() {
            let all = Flags::WIDTHS.and(Flags::HEIGHT).and(Flags::ARRANGED);
            tree.cache(id).clear(all);
            if !is_leaf(tree.kind(id)) {
                self.order.extend(
                    tree.children(id)
                        .iter()
                        .filter(|&&child| !tree.kind(child).is_laid_out_alone())
                        .map(|&child| (child, false)),
                );
            }
        }
    }

    /// Fills `path` with the changed nodes and their ancestors, parents first.
    fn find_path<T: Tree<Id = I>>(&mut self, tree: &T, roots: &[I], all: bool) {
        self.path.clear();
        for &root in roots {
            let cache = tree.cache(root);
            cache.set(Flags::ROOT);
            if tree.kind(root).is_laid_out_alone() {
                cache.set(Flags::LAYER);
            }
            if cache.around.replace(0) != 0 {
                // It was in a `layout` before.
                cache.clear(Flags::VALID);
            }
            if (all || !cache.has(Flags::VALID)) && !cache.has(Flags::ON_PATH) {
                cache.set(Flags::ON_PATH);
                self.found.push((root, cache.height.get()));
                cache.set_depth(0);
            }
        }
        for i in 0..self.changed.len() {
            let (id, style) = self.changed[i];
            let cache = tree.cache(id);
            cache.clear(Flags::VALID);
            if style {
                cache.set(Flags::CHANGED);
            }
            // Climb to something already on the path, or to a root.
            let from = self.found.len();
            let mut at = id;
            let mut attached = true;
            while !tree.cache(at).has(Flags::ON_PATH) {
                tree.cache(at).set(Flags::ON_PATH);
                self.found.push((at, tree.cache(at).height.get()));
                if tree.cache(at).has(Flags::ROOT) {
                    break;
                }
                match tree.parent(at) {
                    Some(parent) if !tree.kind(at).is_laid_out_alone() => at = parent,
                    _ => {
                        attached = false;
                        break;
                    }
                }
            }
            if !attached {
                // Not on the screen. Forget what was known, for when it comes back.
                for (at, _) in self.found.drain(from..) {
                    tree.cache(at).clear(Flags::VALID.and(Flags::ON_PATH));
                }
                continue;
            }
            let climbed_from_root = self.found[from..]
                .last()
                .is_some_and(|&(last, _)| tree.cache(last).has(Flags::ROOT));
            let above = if climbed_from_root {
                0
            } else {
                tree.cache(at).depth() + 1
            };
            for (depth, &(at, _)) in (above..).zip(self.found[from..].iter().rev()) {
                tree.cache(at).set_depth(depth);
            }
        }
        self.changed.clear();
        self.found
            .sort_unstable_by_key(|&(id, _)| tree.cache(id).depth());
        for (id, height) in self.found.drain(..) {
            let cache = tree.cache(id);
            cache.height.set(height);
            if cache.around.get() > 0 {
                // A program may ask for its size before its turn comes.
                cache.clear(Flags::WIDTHS.and(Flags::HEIGHT).and(Flags::ARRANGED));
            }
            self.path.push(id);
        }
    }

    /// The node that shares its space with `id`, and how. `None` for roots.
    fn parent_of<T: Tree<Id = I>>(&self, tree: &T, id: I) -> Option<(I, Main)> {
        if tree.cache(id).has(Flags::ROOT) {
            return None;
        }
        let parent = tree.parent(id)?;
        Some((
            parent,
            Model::of(tree.kind(parent), tree.style(parent)).main(),
        ))
    }

    /// Finds the content widths of a node on the path again if something inside changed them.
    fn update_content<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let cache = tree.cache(id);
        let parent = self.parent_of(tree, id);
        if let Some((parent, Main::Free)) = parent {
            // A program may have looked at more than the results that are kept here.
            tree.cache(parent).clear(Flags::VALID);
        }
        if cache.has(Flags::INTRINSIC) {
            return;
        }
        let Some((parent, main)) = parent else {
            self.refresh_content(tree, id, 0);
            return;
        };
        let around = around_children(tree.kind(parent), tree.cache(parent));
        let before = seen(tree, id, main);
        self.refresh_content(tree, id, around);
        if cache.has(Flags::CHANGED) || seen(tree, id, main) != before {
            tree.cache(parent).clear(Flags::VALID);
        }
    }

    /// Divides the width of a node on the path again if that may come out differently.
    fn update_widths<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let cache = tree.cache(id);
        if tree.cache(id).has(Flags::ROOT) {
            let width = self.root_width(tree, id);
            if cache.width.replace(width) != width {
                cache.clear(Flags::WIDTHS);
            }
        }
        if !cache.has(Flags::WIDTHS) {
            let before = cache.natural_height.get();
            self.measure(tree, id);
            self.tell_parent_height(tree, id, before);
        }
    }

    /// Makes the parent find its height again if that of a child changed.
    fn tell_parent_height<T: Tree<Id = I>>(&self, tree: &T, id: I, before: f32) {
        let Some((parent, main)) = self.parent_of(tree, id) else {
            return;
        };
        let cache = tree.cache(id);
        let goes_by_content = || {
            let style = tree.style(id);
            style.min_height.is_hug() || style.max_height.is_hug()
        };
        let fixed =
            matches!(cache.wants().y(), Tall::Px(_)) && !goes_by_content() || tree.uses_height(id);
        let same = fixed || cache.natural_height.get() == before;
        if !same || cache.has(Flags::BASELINE_USED) || main == Main::Free {
            tree.cache(parent).clear(Flags::HEIGHT);
        }
    }

    fn root_width<T: Tree<Id = I>>(&self, tree: &T, id: I) -> f32 {
        let root = Child::new(tree, id, Main::Vertical);
        let space = self.window.width;
        if root.cache.has(Flags::LAYER) {
            let mut width = root.cross_width(space, false);
            if root.wants.y() == Tall::ByWidth
                && matches!(root.wants.x(), Extent::Auto | Extent::Hug)
            {
                // The window limits its height too, and so the width that goes with that.
                let window = self.window.height.max(root.frame_y());
                let most = window.max(root.lengths_y().0);
                width = width.min(root.width_for(most));
            }
            let (least, _) = root.limits_x(Within::Space(space));
            width.min(space).max(least).max(root.frame_x())
        } else {
            let stretch = root.place_x(Align::Stretch) == Place::Stretch;
            root.cross_width(space, stretch)
        }
    }

    /// Gives a root its height, and its place in the window or, for a layer, no place yet.
    fn place_root<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let root = Child::new(tree, id, Main::Vertical);
        // It may have been in a `layout` before that didn't place it.
        root.cache.clear(Flags::HIDDEN);
        let space = self.window.height;
        let width = root.cache.width.get();
        let mut rect = Rect::new(0.0, 0.0, width, 0.0);
        let full;
        let given = if root.cache.has(Flags::LAYER) {
            let height = match root.wants.y() {
                Tall::Px(v) => v,
                Tall::Part(p) => p * space,
                Tall::Fill(_) => space,
                _ => root.content_height(),
            };
            let (least, most) = root.limits_y(space);
            rect.height = height.min(most).min(space).max(least).max(root.frame_y());
            full = rect.height;
            rect.height *= root.room();
            root.wants.gives_height() || matches!(root.wants.y(), Tall::Part(_) | Tall::Fill(_))
        } else {
            self.items.clear();
            self.items.push(column_item(&root, space, true, false));
            flex::resolve(&mut self.items, space);
            rect.height = self.items[0].size;
            full = rect.height;
            let free = self.window.width - width;
            let x = root.place_x(Align::Stretch).offset(free);
            rect.x = if self.rtl { free - x } else { x };
            true
        };
        self.give_box(tree, id, root.cache, rect, full, given);
    }
}
