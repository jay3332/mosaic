//! Where a program wants scrolls to be: `position` of a `Scroll`.
//!
//! What it wants may not be there yet. Then the scroll goes as far as it can, and each layout tries again, until it is there, somebody
//! scrolls, or the program wants something else.

use mosaic_abi::{Axis, PropId, ScrollAlign, ScrollGoal, Sticky};

use crate::input::least_move;
use crate::look::{case, finite, yes};
use crate::node::Flags;
use crate::sheet::Group;
use crate::{Point, Scene, Str, Value, motion};

/// A `ScrollPosition` as a program gives it.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Wish {
    goal: ScrollGoal,
    /// For a distance, counted from the start side and the top.
    to: Point,
    /// The `id` of a view. With a distance, it is only for as long as there is no such view.
    name: Str,
    align: ScrollAlign,
}

/// What a `Scroll` has besides its look.
#[derive(Default)]
pub(crate) struct ScrollStyle {
    pub sticks: bool,
    pub wish: Option<Wish>,
}

/// Closer than this is there, in px.
const NEAR: f32 = 1.0;

impl Scene {
    pub(crate) fn scroll_style(&self, ix: u32) -> ScrollStyle {
        let mut style = ScrollStyle::default();
        let mut goal = None;
        let mut wish = Wish {
            goal: ScrollGoal::Nowhere,
            to: Point::default(),
            name: Str::default(),
            align: ScrollAlign::Nearest,
        };
        self.each_value(ix, Group::Content, |prop, value| match prop {
            PropId::StickToEnd => style.sticks = yes(value),
            PropId::ScrollGoal if *value != Value::Unset => {
                goal = Some(case(value, ScrollGoal::from_u8, ScrollGoal::Nowhere));
            }
            PropId::ScrollX => wish.to.x = finite(value),
            PropId::ScrollY => wish.to.y = finite(value),
            PropId::ScrollName => {
                if let Value::Str(name) = value {
                    wish.name = name.clone();
                }
            }
            PropId::ScrollAlign => {
                wish.align = case(value, ScrollAlign::from_u8, ScrollAlign::Nearest);
            }
            _ => {}
        });
        style.wish = goal.map(|goal| Wish { goal, ..wish });
        style
    }

    /// Takes in the position that the program gives now. Only a new one does something, and not one that the scroll has told itself.
    pub(crate) fn wish(&mut self, ix: u32, new: Option<Wish>) {
        let Some(scroll) = self.nodes[ix].scroll_mut() else {
            return;
        };
        if scroll.given == new {
            return;
        }
        scroll.given.clone_from(&new);
        if let Some(wish) = &new
            && wish.goal == ScrollGoal::Nowhere
        {
            let known = scroll.told.map_or(scroll.offset, |(offset, ..)| offset);
            if near(wish.to.x, known.x.abs()) && near(wish.to.y, known.y) {
                return;
            }
        }
        scroll.wish = new;
        self.scroll_moved = true;
    }

    /// Somebody scrolls, so the program doesn't anymore.
    pub(crate) fn drop_wish(&mut self, ix: u32) {
        if let Some(scroll) = self.nodes[ix].scroll_mut() {
            scroll.wish = None;
        }
    }

    /// Scrolls to where the program wants to be, or as close to it as possible. After layout.
    pub(crate) fn follow_wishes(&mut self) {
        for at in 0..self.scrolls.len() {
            let ix = self.scrolls[at];
            let node = &self.nodes[ix];
            // Without a size it has no place either.
            if !node.has(Flags::ATTACHED) || node.has(Flags::SCROLL_CHECK) {
                continue;
            }
            let Some(wish) = node.scroll().and_then(|scroll| scroll.wish.clone()) else {
                continue;
            };
            let Some(to) = self.place_of_wish(ix, &wish) else {
                continue;
            };
            motion::hold(self, ix);
            self.set_pull(ix, Point::default());
            self.set_offset(ix, to);
            if wish.goal == ScrollGoal::Nowhere
                && let Some(scroll) = self.nodes[ix].scroll_mut()
                && let Some((offset, ..)) = &mut scroll.told
            {
                // Whoever gives it what another scroll has told knows the place already, but not the sizes.
                *offset = scroll.offset;
            }
        }
    }

    /// Forgets the wishes that came true, when nothing changes anymore.
    pub(crate) fn end_wishes(&mut self) {
        for at in 0..self.scrolls.len() {
            let ix = self.scrolls[at];
            let Some(scroll) = self.nodes[ix].scroll() else {
                continue;
            };
            let Some(wish) = &scroll.wish else {
                continue;
            };
            let is_there = match wish.goal {
                ScrollGoal::Start => true,
                // Something that fits has no end yet: what it is waiting for may still come.
                ScrollGoal::End => {
                    let (view, content) = (scroll.viewport, scroll.content);
                    match self.nodes[ix].layout.axis {
                        Axis::Horizontal => content.width > view.width + NEAR,
                        Axis::Vertical | Axis::Both => content.height > view.height + NEAR,
                    }
                }
                _ if !wish.name.as_str().is_empty() => self.item_of(ix, wish).is_some(),
                ScrollGoal::Item => false,
                ScrollGoal::At | ScrollGoal::Nowhere => {
                    let to = self.place_of_wish(ix, wish);
                    to.is_some_and(|to| near(to.x, scroll.offset.x) && near(to.y, scroll.offset.y))
                }
            };
            if is_there {
                self.drop_wish(ix);
            }
        }
    }

    /// The offset that a wish leads to, even if the content isn't long enough. Nothing if it is about a view that isn't there.
    fn place_of_wish(&self, ix: u32, wish: &Wish) -> Option<Point> {
        let node = &self.nodes[ix];
        let scroll = node.scroll()?;
        let (axis, rtl) = (node.layout.axis, node.is_rtl());
        let now = scroll.offset;
        Some(match wish.goal {
            ScrollGoal::Start if axis == Axis::Horizontal => Point::new(0.0, now.y),
            ScrollGoal::Start => Point::new(now.x, 0.0),
            ScrollGoal::End => scroll.end(axis, rtl),
            ScrollGoal::At if self.item_of(ix, wish).is_some() => {
                self.offset_for_item(ix, self.item_of(ix, wish)?, wish.align)
            }
            ScrollGoal::At | ScrollGoal::Nowhere => Point {
                x: match axis {
                    Axis::Vertical => now.x,
                    _ if rtl => -wish.to.x,
                    _ => wish.to.x,
                },
                y: match axis {
                    Axis::Horizontal => now.y,
                    _ => wish.to.y,
                },
            },
            ScrollGoal::Item => self.offset_for_item(ix, self.item_of(ix, wish)?, wish.align),
        })
    }

    /// The view that a wish names, if it is there.
    fn item_of(&self, ix: u32, wish: &Wish) -> Option<u32> {
        if wish.name.as_str().is_empty() {
            return None;
        }
        self.named_in(ix, &wish.name)
    }

    /// The first view with an `id` in a scroll. What is in a layer isn't in it.
    fn named_in(&self, scroll: u32, name: &Str) -> Option<u32> {
        let mut work: Vec<u32> = self.nodes.children(scroll).iter().rev().copied().collect();
        while let Some(ix) = work.pop() {
            let node = &self.nodes[ix];
            if node.is_layer() || node.has(Flags::LEAVING) {
                continue;
            }
            if matches!(self.value(ix, PropId::Id), Value::Str(id) if id == *name)
                && !node.cache.is_hidden()
            {
                return Some(ix);
            }
            work.extend(self.nodes.children(ix).iter().rev());
        }
        None
    }

    /// How much of the upper end of a scroll is covered while a view in it is there, by what stays at the top.
    pub(crate) fn covered_at_top(&self, scroll: u32, view: u32) -> f32 {
        let mut covered: f32 = 0.0;
        let mut at = view;
        while at != scroll {
            let Some(parent) = self.nodes.parent(at) else {
                break;
            };
            let children = self.nodes.children(parent).iter();
            // What comes later is below it.
            for &other in children.take_while(|other| **other != at) {
                let node = &self.nodes[other];
                if node.layout.sticky == Sticky::Top && !node.is_layer() {
                    covered = covered.max(node.rect().height);
                }
            }
            at = parent;
        }
        covered
    }

    /// Where a scroll has to be to show a view in it.
    fn offset_for_item(&self, scroll: u32, item: u32, align: ScrollAlign) -> Point {
        let node = &self.nodes[scroll];
        let (axis, rtl, border) = (node.layout.axis, node.is_rtl(), node.layout.border);
        let Some(state) = node.scroll() else {
            return Point::default();
        };
        let (now, view) = (state.offset, state.viewport);
        let size = self.nodes[item].rect().size();
        let left = if rtl { border.end } else { border.start };
        let (mut x, mut y) = (-left.max(0.0), -border.top.max(0.0));
        let covered = self.covered_at_top(scroll, item);
        let mut at = item;
        while at != scroll {
            let rect = self.nodes[at].rect();
            (x, y) = (x + rect.x, y + rect.y);
            at = self.nodes[at].parent;
        }
        let place = |now: f32, view: f32, from: f32, size: f32, rtl: bool| match align {
            ScrollAlign::Nearest => least_move(now, view, from, size, rtl),
            ScrollAlign::Center if size <= view => from + (size - view) / 2.0,
            ScrollAlign::End if !rtl => from + size - view,
            ScrollAlign::Start | ScrollAlign::Center if rtl => from + size - view,
            ScrollAlign::Start | ScrollAlign::Center | ScrollAlign::End => from,
        };
        Point {
            x: match axis {
                Axis::Vertical => now.x,
                _ => place(now.x, view.width, x, size.width, rtl),
            },
            y: match axis {
                Axis::Horizontal => now.y,
                _ => {
                    let room = (view.height - covered).max(0.0);
                    let seen = now.y + covered;
                    place(seen, room, y, size.height, false) - covered
                }
            },
        }
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= NEAR
}
