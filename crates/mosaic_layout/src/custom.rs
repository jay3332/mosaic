//! Layouts written in Mosaic: `layout Masonry(…) { func arrange(children: Children, limits: Limits) -> Size { … } }`.

use std::borrow::Cow;

use crate::{
    Layout, Rect, Size, Tree, UNLIMITED,
    child::Child,
    tree::{Flags, length},
};

/// How many `layout`s may be inside each other. Each one runs program code on the stack.
const DEEPEST: u32 = 64;

/// The children of a `layout`, for the program to measure and place.
pub struct Children<'a, T: Tree> {
    layout: &'a mut Layout<T::Id>,
    tree: &'a T,
    ids: Cow<'a, [T::Id]>,
    /// Width of the parent and distance of its content box from its start edge, for mirroring.
    outer: f32,
    lead_x: f32,
    lead_y: f32,
}

impl<T: Tree> Children<'_, T> {
    /// How many there are.
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    /// True when there are none.
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// The same children in another view of the same tree. A tree that borrows the program while it arranges needs one for `layout`s that are inside
    /// this one.
    pub fn through<'b, U: Tree<Id = T::Id>>(&'b mut self, tree: &'b U) -> Children<'b, U> {
        Children {
            layout: &mut *self.layout,
            tree,
            ids: Cow::Borrowed(&self.ids),
            outer: self.outer,
            lead_x: self.lead_x,
            lead_y: self.lead_y,
        }
    }

    /// Width of a child without wrapping. 0 for a child that doesn't exist.
    pub fn natural_width(&self, index: usize) -> f32 {
        self.ids.get(index).map_or(0.0, |&id| {
            Child::known(self.tree, id).contribution().natural
        })
    }

    /// Size of a child at a width, or at its natural width, without placing it.
    pub fn measure(&mut self, index: usize, width: Option<f32>) -> Size {
        let Some(&id) = self.ids.get(index) else {
            return Size::default();
        };
        let width = width.unwrap_or_else(|| self.natural_width(index));
        let child = Child::known(self.tree, id);
        let cache = child.cache;
        let width = child.limit_width(length(width));
        if cache.width.get() != width || !cache.has(Flags::WIDTHS.and(Flags::HEIGHT)) {
            if cache.width.replace(width) != width {
                cache.clear(Flags::WIDTHS);
            }
            self.layout.measure(self.tree, id);
        }
        Size {
            width,
            height: child.own_height() * child.room(),
        }
    }

    /// Puts a child at a distance from the start and top of the content box, and returns its size. Without a width or height it takes its natural size.
    pub fn place(
        &mut self,
        index: usize,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Size {
        let mut size = self.measure(index, width);
        let Some(&id) = self.ids.get(index) else {
            return size;
        };
        let child = Child::known(self.tree, id);
        let mut inner = child.own_height();
        if let Some(height) = height {
            size.height = child.limit_height(length(height));
            inner = size.height;
        }
        let x = self.lead_x + finite(x);
        let rect = Rect {
            x: if self.layout.rtl {
                self.outer - x - size.width
            } else {
                x
            },
            y: self.lead_y + finite(y),
            width: size.width,
            height: size.height,
        };
        child.cache.clear(Flags::HIDDEN);
        let given = child.wants.gives_height() || height.is_some();
        self.layout
            .give_box(child.id, child.cache, rect, inner, given);
        size
    }
}

/// Programs can compute anything, so a position that isn't a number counts as 0, and none is further away than [`UNLIMITED`].
fn finite(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(-UNLIMITED, UNLIMITED)
    }
}

impl<I: Copy + Eq> Layout<I> {
    /// Runs the program's code for one node, which measures and places the children. Returns the size it asks for, without padding and border.
    pub(crate) fn run_custom<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        id: I,
        width: f32,
        height: f32,
    ) -> Size {
        let all = tree.children(id);
        let is_layer = |&child: &I| tree.cache(child).has(Flags::LAYER);
        let ids = if all.iter().any(is_layer) {
            Cow::Owned(all.iter().copied().filter(|c| !is_layer(c)).collect())
        } else {
            Cow::Borrowed(all)
        };
        for &child in ids.iter() {
            tree.cache(child).set(Flags::HIDDEN);
        }
        tree.cache(id)
            .put(Flags::RAN_FOR_HEIGHT, height < UNLIMITED);
        let style = tree.style(id);
        let mut size = Size::default();
        self.trying += 1;
        if self.nesting < DEEPEST {
            self.nesting += 1;
            let mut children = Children {
                layout: self,
                tree,
                ids: ids.clone(),
                outer: width + style.inset_x(),
                lead_x: style.lead_x(),
                lead_y: style.lead_y(),
            };
            size = tree.arrange(id, &mut children, Size { width, height });
            self.nesting -= 1;
        } else {
            self.too_deep = Some(id);
        }
        for &child in ids.iter() {
            let cache = tree.cache(child);
            if cache.is_hidden() {
                self.give_box(child, cache, Rect::default(), 0.0, false);
                continue;
            }
            // The program may have asked for its size at another width since it placed it.
            let width = cache.rect.get().width;
            if cache.width.replace(width) != width {
                cache.clear(Flags::WIDTHS);
                self.measure(tree, child);
            }
        }
        self.trying -= 1;
        Size {
            width: length(size.width),
            height: length(size.height),
        }
    }
}
