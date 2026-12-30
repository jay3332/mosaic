//! Where layers go: `place_layer` of `mosaic_layout`, with conditions.

use std::rc::Rc;

use mosaic_abi::{Anchor, NodeKind};
use mosaic_solver::{Formula, Term};

use super::{Cases, Ext, Geometry, Limit, NodeId, Style, Within};
use crate::math::{Range, is_false, is_true};

/// How many gaps to the edges of the window stay free, along x and y.
pub(crate) fn gaps_around(anchor: Anchor) -> (i64, i64) {
    match anchor {
        Anchor::Window => (2, 2),
        Anchor::WindowTop | Anchor::WindowBottom => (0, 1),
        Anchor::WindowStart | Anchor::WindowEnd => (1, 0),
        Anchor::WindowTopEnd
        | Anchor::WindowBottomEnd
        | Anchor::WindowTopStart
        | Anchor::WindowBottomStart => (1, 1),
        _ => (0, 0),
    }
}

impl Geometry<'_> {
    /// Gives a layer the limits that its scene does: percentages are of what it is attached to, and it isn't larger than the window.
    pub(crate) fn limit_layer(&mut self, id: NodeId) {
        let node = self.node(id);
        if node.kind != NodeKind::Layer || !self.limits_layers || self.limited.contains(&id) {
            return;
        }
        let (parent, style) = (node.parent, node.style.clone());
        self.limited.push(id);
        let mut limited = |sideways: bool| {
            let window = if sideways {
                self.window.0.clone()
            } else {
                self.window.1.clone()
            };
            let room = self.pick(&style.anchor, |g, anchor| {
                let gaps = gaps_around(*anchor);
                let gaps = if sideways { gaps.0 } else { gaps.1 };
                g.cx.positive(&window - &style.gap * gaps)
            });
            let part = |e: &Ext| matches!(e, Ext::Part(_));
            let own = if sideways {
                &style.width
            } else {
                &style.height
            };
            let mut whole = room.clone();
            let parts = [&style.min_width, &style.max_width];
            let has_part = own.iter().any(|(_, e)| part(e))
                || sideways && parts.iter().any(|limit| !is_false(&limit.part));
            if let (true, Some(parent)) = (has_part, parent) {
                let in_window = style
                    .anchor
                    .is(|a| gaps_around(*a) != (0, 0) || *a == Anchor::Pointer);
                if !is_true(&in_window) {
                    let around = if sideways {
                        self.width(parent)
                    } else {
                        self.height(parent)
                    };
                    whole = self.cx.ite(&in_window, whole, around);
                }
            }
            let own: Vec<(Formula, Ext)> = own
                .iter()
                .map(|(when, ext)| {
                    let ext = match ext {
                        Ext::Part(part) => Ext::Px(self.cx.mul(part, &whole)),
                        other => other.clone(),
                    };
                    (when.clone(), ext)
                })
                .collect();
            let (least, most) = if sideways {
                let within = Within::Space(&whole);
                let least = self.limit_x(id, &style.min_width, within);
                (least, self.limit_x(id, &style.max_width, within))
            } else {
                (style.min_height.clone(), style.max_height.clone())
            };
            let most = most.at_most(&mut self.cx, room);
            (Cases::new(own), least, Limit::always(most))
        };
        let (width, min_width, max_width) = limited(true);
        let (height, min_height, max_height) = limited(false);
        self.node_mut(id).style = Rc::new(Style {
            width,
            min_width,
            max_width,
            height,
            min_height,
            max_height,
            ..(*style).clone()
        });
    }

    /// Distance of a layer from the start or top of the window.
    pub(crate) fn layer_edge(&mut self, id: NodeId, sideways: bool) -> Term {
        let anchors = self.style(id).anchor.clone();
        let gap = self.style(id).gap.clone();
        let (size, window) = if sideways {
            (self.width(id), self.window.0.clone())
        } else {
            (self.height(id), self.window.1.clone())
        };
        // Its start is that of the view that it is in.
        let turned = match self.node(id).parent {
            Some(parent) if sideways => self.turned(parent),
            _ => Formula::FALSE,
        };
        let last = &window - &size - &gap;
        let middle = (&window - &size) / 2;
        let place = self.pick(&anchors, |g, anchor| {
            use Anchor::*;
            let (from, to) = match anchor {
                // Nobody knows where the caret is, or whether there is one.
                Caret => {
                    let mut place = |what: &str| {
                        let why = g.cx.note(what);
                        g.cx.loose_real(why, Range::ANY)
                    };
                    let from = place("where the caret is");
                    if sideways {
                        (from.clone(), from)
                    } else {
                        (from, place("where the line with the caret ends"))
                    }
                }
                Below | BelowEnd | BelowCenter | Above | AboveCenter | After | Before => {
                    let (from, to) = g.around(id, sideways);
                    if is_false(&turned) {
                        (from, to)
                    } else {
                        let back = (&window - &to, &window - &from);
                        (
                            g.cx.ite(&turned, back.0, from),
                            g.cx.ite(&turned, back.1, to),
                        )
                    }
                }
                Pointer => {
                    let why = g.cx.note("where the pointer is");
                    let at = g.cx.loose_real(why, Range::ANY);
                    (at.clone(), at)
                }
                _ => (Term::zero(), Term::zero()),
            };
            let mut beside = |after: bool| {
                let room_before = &from - &gap;
                let room_after = &window - &to - &gap;
                let (room, other) = if after {
                    (&room_after, &room_before)
                } else {
                    (&room_before, &room_after)
                };
                let flipped = g.cx.lt(room, &size) & g.cx.lt(room, other);
                let goes_after = if after { !flipped } else { flipped };
                g.cx.ite(&goes_after, &to + &gap, &from - &gap - &size)
            };
            if sideways {
                match anchor {
                    Window | WindowTop | WindowBottom => middle.clone(),
                    WindowStart | WindowTopStart | WindowBottomStart => gap.clone(),
                    WindowEnd | WindowBottomEnd | WindowTopEnd => last.clone(),
                    Below | Above | Caret => from,
                    BelowEnd => to - &size,
                    BelowCenter | AboveCenter => (from + to - &size) / 2,
                    After | Pointer => beside(true),
                    Before => beside(false),
                }
            } else {
                match anchor {
                    Window | WindowStart | WindowEnd => middle.clone(),
                    WindowTop | WindowTopEnd | WindowTopStart => gap.clone(),
                    WindowBottom | WindowBottomEnd | WindowBottomStart => last.clone(),
                    Below | BelowEnd | BelowCenter | Caret => beside(true),
                    Above | AboveCenter => beside(false),
                    After | Before | Pointer => from,
                }
            }
        });
        let place = self.cx.min([place, &window - &size]);
        let place = self.cx.positive(place);
        let place = (self.cx).ite(&turned, window - size - &place, place);
        // It is moved from there like any other view.
        place + self.moved(id, sideways)
    }

    /// Both edges of the view that a layer is in.
    fn around(&mut self, id: NodeId, sideways: bool) -> (Term, Term) {
        let Some(parent) = self.node(id).parent else {
            return (Term::zero(), Term::zero());
        };
        if sideways {
            let from = self.left(parent);
            let to = &from + self.width(parent);
            (from, to)
        } else {
            let from = self.top(parent);
            let to = &from + self.height(parent);
            (from, to)
        }
    }
}
