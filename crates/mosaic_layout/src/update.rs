//! Bringing a tree up to date with as little work as possible.

use mosaic_abi::{Align, Extent, NodeKind};

use crate::{
    LayoutStyle, NodeCache, Rect, Size, Tree, Widths,
    flex::{self, Item},
    grid::{Spanning, Track},
    heights::{Line, column_item},
    tree::Flags,
    wants::{
        Main, Model, Place, Tall, Wants, content_height, content_widths, cross_width, frame_x,
        frame_y, sideways, wants, width_for,
    },
};

/// Computes layout. Keeps the memory it works with, so use one for the life of a tree.
#[derive(Debug)]
pub struct Layout<I> {
    /// Nodes whose own style, content or children changed, and whether it was the style.
    changed: Vec<(I, bool)>,
    /// The changed nodes and all their ancestors, parents before children.
    path: Vec<I>,
    /// Nodes whose box changed.
    pub(crate) moved: Vec<I>,
    window: Size,
    pub(crate) rtl: bool,
    /// How many `layout`s are running inside each other.
    pub(crate) nesting: u32,
    pub(crate) too_deep: Option<I>,

    // Working memory of the passes.
    /// Nodes to visit. Passes that run inside other passes use the end of it.
    pub(crate) order: Vec<I>,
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
            moved: Vec::new(),
            window: Size::default(),
            rtl: false,
            nesting: 0,
            too_deep: None,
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

fn seen(style: &LayoutStyle, cache: &NodeCache, main: Main) -> Seen {
    let wants = wants(style, cache, main);
    Seen {
        wants,
        widths: match wants.x {
            Extent::Px(_) => Widths::default(),
            _ => content_widths(style, cache, wants),
        },
        facts: cache.flags.get().only(Flags::CONTENT),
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

    /// Call before the id of a removed node becomes invalid.
    pub fn forget(&mut self, id: I) {
        self.changed.retain(|(other, _)| *other != id);
    }

    /// A `layout` that didn't run because it was inside 64 others. Its children are hidden.
    pub fn too_deep(&self) -> Option<I> {
        self.too_deep
    }

    /// Brings the boxes of all nodes up to date and returns the nodes whose box changed, including new nodes.
    ///
    /// `roots` holds the root view and every [`NodeKind::Layer`] in the tree. The root view is laid out as the only child of a column as large as the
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
        // Every node remembers its own writing direction, so that it notices when it is placed again.
        let turned = self.rtl != rtl;
        self.rtl = rtl;
        let resized = self.window != window;
        self.window = window;
        self.find_path(tree, roots, resized || turned);

        for i in (0..self.path.len()).rev() {
            self.update_content(tree, roots, self.path[i]);
        }
        for i in 0..self.path.len() {
            self.update_widths(tree, roots, self.path[i]);
        }
        for i in (0..self.path.len()).rev() {
            let id = self.path[i];
            if !tree.cache(id).has(Flags::HEIGHT) {
                let before = tree.cache(id).natural_height.get();
                self.find_height(tree, id);
                self.tell_parent_height(tree, roots, id, before);
            }
        }
        for i in 0..self.path.len() {
            let id = self.path[i];
            let cache = tree.cache(id);
            if roots.contains(&id) {
                self.place_root(tree, id);
            }
            if !cache.has(Flags::ARRANGED) && !cache.is_hidden() {
                self.arrange(tree, id);
            }
        }

        for &id in &self.path {
            tree.cache(id).clear(Flags::ON_PATH.and(Flags::CHANGED));
        }
        for &id in &self.moved {
            tree.cache(id).clear(Flags::MOVED);
        }
        &self.moved
    }

    /// Fills `path` with the changed nodes and their ancestors, parents first.
    fn find_path<T: Tree<Id = I>>(&mut self, tree: &T, roots: &[I], all: bool) {
        self.path.clear();
        for &root in roots {
            let cache = tree.cache(root);
            if tree.kind(root) == NodeKind::Layer {
                cache.set(Flags::LAYER);
            }
            cache.depth.set(0);
            if all || !cache.has(Flags::VALID) {
                cache.set(Flags::ON_PATH);
                self.path.push(root);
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
            let from = self.path.len();
            let mut at = id;
            let mut attached = true;
            while !tree.cache(at).has(Flags::ON_PATH) {
                tree.cache(at).set(Flags::ON_PATH);
                self.path.push(at);
                if roots.contains(&at) {
                    break;
                }
                match tree.parent(at) {
                    Some(parent) if tree.kind(at) != NodeKind::Layer => at = parent,
                    _ => {
                        attached = false;
                        break;
                    }
                }
            }
            if !attached {
                // Not on the screen. Forget what was known, for when it comes back.
                for at in self.path.drain(from..) {
                    tree.cache(at).clear(Flags::VALID.and(Flags::ON_PATH));
                }
                continue;
            }
            let climbed_from_root =
                self.path.len() > from && roots.contains(&self.path[self.path.len() - 1]);
            let mut depth = if climbed_from_root {
                0
            } else {
                tree.cache(at).depth.get() + 1
            };
            for &at in self.path[from..].iter().rev() {
                tree.cache(at).depth.set(depth);
                depth += 1;
            }
        }
        self.changed.clear();
        self.path
            .sort_unstable_by_key(|&id| tree.cache(id).depth.get());
    }

    /// The node that shares its space with `id`, and how. `None` for roots.
    fn parent_of<T: Tree<Id = I>>(&self, tree: &T, roots: &[I], id: I) -> Option<(I, Main)> {
        if roots.contains(&id) {
            return None;
        }
        let parent = tree.parent(id)?;
        Some((
            parent,
            Model::of(tree.kind(parent), tree.style(parent)).main(),
        ))
    }

    /// Finds the content widths of a node on the path again if something inside changed them.
    fn update_content<T: Tree<Id = I>>(&mut self, tree: &T, roots: &[I], id: I) {
        let cache = tree.cache(id);
        let parent = self.parent_of(tree, roots, id);
        if let Some((parent, Main::Free)) = parent {
            // A program may have looked at more than the results that are kept here.
            tree.cache(parent).clear(Flags::VALID);
        }
        if cache.has(Flags::INTRINSIC) {
            return;
        }
        let Some((parent, main)) = parent else {
            self.refresh_content(tree, id);
            return;
        };
        let style = tree.style(id);
        let before = seen(style, cache, main);
        self.refresh_content(tree, id);
        if cache.has(Flags::CHANGED) || seen(style, cache, main) != before {
            tree.cache(parent).clear(Flags::VALID);
        }
    }

    /// Divides the width of a node on the path again if that may come out differently.
    fn update_widths<T: Tree<Id = I>>(&mut self, tree: &T, roots: &[I], id: I) {
        let cache = tree.cache(id);
        if roots.contains(&id) {
            let width = self.root_width(tree, id);
            if cache.width.replace(width) != width {
                cache.clear(Flags::WIDTHS);
            }
        }
        if !cache.has(Flags::WIDTHS) {
            let before = cache.natural_height.get();
            self.measure(tree, id);
            self.tell_parent_height(tree, roots, id, before);
        }
    }

    /// Makes the parent find its height again if that of a child changed.
    fn tell_parent_height<T: Tree<Id = I>>(&self, tree: &T, roots: &[I], id: I, before: f32) {
        let Some((parent, main)) = self.parent_of(tree, roots, id) else {
            return;
        };
        let cache = tree.cache(id);
        let fixed = matches!(wants(tree.style(id), cache, main).y, Tall::Px(_));
        let same = fixed || cache.natural_height.get() == before;
        if !same || cache.has(Flags::BASELINE_USED) || main == Main::Free {
            tree.cache(parent).clear(Flags::HEIGHT);
        }
    }

    fn root_width<T: Tree<Id = I>>(&self, tree: &T, id: I) -> f32 {
        let (style, cache) = (tree.style(id), tree.cache(id));
        let wants = wants(style, cache, Main::Vertical);
        let space = self.window.width.max(0.0);
        if cache.has(Flags::LAYER) {
            let mut width = cross_width(style, cache, wants, space, false);
            if wants.y == Tall::ByWidth && matches!(wants.x, Extent::Auto | Extent::Hug) {
                // The window limits its height too, and so the width that goes with that.
                let most = self.window.height.max(style.min_height).max(0.0);
                width = width.min(width_for(style, cache, most));
            }
            width
                .min(space)
                .max(style.min_width)
                .max(frame_x(style, cache))
        } else {
            let align = sideways(style.align_self.unwrap_or(Align::Stretch));
            cross_width(style, cache, wants, space, align == Place::Stretch)
        }
    }

    /// Gives a root its height, and its place in the window or, for a layer, no place yet.
    fn place_root<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let (style, cache) = (tree.style(id), tree.cache(id));
        let wants = wants(style, cache, Main::Vertical);
        let space = self.window.height.max(0.0);
        let width = cache.width.get();
        let mut rect = Rect::new(0.0, 0.0, width, 0.0);
        let given = if cache.has(Flags::LAYER) {
            let height = match wants.y {
                Tall::Px(v) => v,
                Tall::Part(p) => p * space,
                Tall::Fill(_) => space,
                _ => content_height(style, cache, wants),
            };
            rect.height = height
                .min(style.max_height)
                .min(space)
                .max(style.min_height)
                .max(frame_y(style, cache));
            matches!(
                wants.y,
                Tall::Px(_) | Tall::Part(_) | Tall::Fill(_) | Tall::ByWidth
            )
        } else {
            self.items.clear();
            self.items
                .push(column_item(style, cache, wants, space, true, false));
            flex::resolve(&mut self.items, space);
            rect.height = self.items[0].size;
            let align = sideways(style.align_self.unwrap_or(Align::Stretch));
            let x = align.offset(self.window.width.max(0.0) - width);
            rect.x = if self.rtl {
                self.window.width.max(0.0) - x - width
            } else {
                x
            };
            true
        };
        self.give_box(id, cache, rect, given);
    }
}
