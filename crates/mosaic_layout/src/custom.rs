//! Layouts written in Mosaic: `layout Masonry(…) { func arrange(children: Children, limits: Limits) -> Size { … } }`.

use std::borrow::Cow;

use crate::{
    Layout, Rect, Size, Tree, UNLIMITED,
    child::{Child, Within},
    tree::{Flags, length},
};

/// How many `layout`s may be inside each other. Each one runs program code on the stack.
pub(crate) const DEEPEST: u8 = 64;

/// How many of its last sizes are looked at to find one that a child had already.
const REMEMBERED: usize = 64;

/// The size of a child at a width that a program asked for.
///
/// Programs run several times in an update, and often ask for more than one width. Without this, each `layout` would run twice as often as the
/// one around it, and those deep inside never finish.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Answer {
    width: f32,
    height: f32,
    /// The one before it for the same child, or [`NONE`].
    before: u32,
}

const NONE: u32 = u32::MAX;

/// The children of a `layout`, for the program to measure and place.
pub struct Children<'a, T: Tree> {
    layout: &'a mut Layout<T::Id>,
    tree: &'a T,
    ids: Cow<'a, [T::Id]>,
    /// Width of the parent and distance of its content box from its start edge, for mirroring.
    outer: f32,
    rtl: bool,
    lead_x: f32,
    lead_y: f32,
    /// Where they begin in [`Layout::asked`].
    asked: usize,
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
            rtl: self.rtl,
            lead_x: self.lead_x,
            lead_y: self.lead_y,
            asked: self.asked,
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
        let width = self.limited(index, width);
        let cache = self.tree.cache(id);
        if cache.width.get() != width || !cache.has(Flags::WIDTHS.and(Flags::HEIGHT)) {
            let mut at = self.layout.asked[self.asked + index];
            for _ in 0..REMEMBERED {
                let Some(&answer) = self.layout.answers.get(at as usize) else {
                    break;
                };
                if answer.width == width {
                    return Size::new(width, answer.height);
                }
                at = answer.before;
            }
        }
        self.lay_out(index, id, width)
    }

    /// The width that a child has when the program asks for this one.
    fn limited(&self, index: usize, width: Option<f32>) -> f32 {
        let width = width.unwrap_or_else(|| self.natural_width(index));
        Child::known(self.tree, self.ids[index]).limit_width(length(width), Within::Unlimited)
    }

    /// Gives a child this width, and everything inside it what follows from that.
    fn lay_out(&mut self, index: usize, id: T::Id, width: f32) -> Size {
        let child = Child::known(self.tree, id);
        let cache = child.cache;
        let changes = cache.width.replace(width) != width;
        if changes {
            cache.clear(Flags::WIDTHS);
        }
        let measures = changes || !cache.has(Flags::WIDTHS.and(Flags::HEIGHT));
        if measures {
            self.layout.measure(self.tree, id);
            // That gives boxes to what is inside.
            self.layout.hidden.push(id);
        }
        let height = child.own_height() * child.room();
        if measures {
            let answers = &mut self.layout.answers;
            let last = &mut self.layout.asked[self.asked + index];
            let before = std::mem::replace(last, answers.len() as u32);
            answers.push(Answer {
                width,
                height,
                before,
            });
        }
        Size { width, height }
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
        let Some(&id) = self.ids.get(index) else {
            return Size::default();
        };
        let mut size = self.lay_out(index, id, self.limited(index, width));
        let child = Child::known(self.tree, id);
        let mut inner = child.own_height();
        if let Some(height) = height {
            size.height = child.limit_height(length(height), f32::NAN);
            inner = size.height;
        }
        let x = self.lead_x + finite(x);
        let rect = Rect {
            x: if self.rtl {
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
            .give_box(self.tree, child.id, child.cache, rect, inner, given);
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
    /// Where the sizes of the children of a `layout` begin in `asked`.
    fn run_of<T: Tree<Id = I>>(&mut self, tree: &T, id: I, children: usize) -> usize {
        let place = &tree.cache(id).baseline;
        if let Some(&(of, asked)) = self.runs.get(place.get().to_bits() as usize)
            && of == id
        {
            return asked;
        }
        let asked = self.asked.len();
        self.asked.resize(asked + children, NONE);
        place.set(f32::from_bits(self.runs.len() as u32));
        self.runs.push((id, asked));
        asked
    }

    /// Forgets the sizes of the children of a `layout`, because something inside changed.
    pub(crate) fn forget_run<T: Tree<Id = I>>(&self, tree: &T, id: I) {
        tree.cache(id).baseline.set(f32::from_bits(NONE));
    }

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
            let cache = tree.cache(child);
            if !cache.is_hidden() {
                self.hidden.push(child);
                cache.set(Flags::HIDDEN);
            }
        }
        tree.cache(id).put(Flags::RUNS_AGAIN, height < UNLIMITED);
        let style = tree.style(id);
        let mut size = Size::default();
        self.trying += 1;
        if tree.cache(id).around.get() < DEEPEST {
            let asked = self.run_of(tree, id, ids.len());
            let rtl = tree.is_rtl(id, self.rtl);
            let mut children = Children {
                layout: self,
                tree,
                ids: ids.clone(),
                outer: width + style.inset_x(),
                rtl,
                lead_x: style.lead_x(),
                lead_y: style.lead_y(),
                asked,
            };
            size = tree.arrange(id, &mut children, Size { width, height });
        } else {
            self.too_deep = Some(id);
        }
        for &child in ids.iter() {
            let cache = tree.cache(child);
            if cache.is_hidden() {
                self.give_box(tree, child, cache, Rect::default(), 0.0, false);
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
