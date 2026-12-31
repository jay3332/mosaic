//! Scroll bars: thin lines over the content at the edges of a scroll. They show up while it moves and while the pointer
//! is at that edge, and can be dragged with a mouse. Their color is that of the text around them.

use mosaic_paint::{IRect, Point as PxPoint, RRect};

use super::press::{Claim, Press};
use crate::cells::{CellWalk, CellsBar};
use crate::geometry::{Geometry, When, blur_reach};
use crate::node::{Flags, Node};
use crate::paint::Walk;
use crate::place::{round, to_px};
use crate::{NodeId, Point, PointerKind, Scene, motion};

/// How thick a bar is, in px, and how thick while the pointer is there.
const THICKNESS: (f32, f32) = (4.0, 8.0);

/// Space between a bar and the edges.
const MARGIN: f32 = 2.0;

/// The pointer is at a bar when it is this close to the edge.
const REACH: f32 = 12.0;

/// The least length of a bar.
const SHORTEST: f32 = 24.0;

/// How much of the text's color a bar has.
const OPACITY: f32 = 0.4;

/// How long a bar stays after the last movement, and how long it takes to go away then, in ms.
const LINGER: f64 = 800.0;
const FADE: f64 = 200.0;

/// The two bars of a scroll.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Bars {
    /// The one that goes down, and the one that goes sideways.
    each: [Bar; 2],
    /// How far the scroll was moved when anyone last looked, in device pixels.
    seen: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Bar {
    /// From 0 to 1.
    opacity: f32,
    /// The pointer is there.
    wide: bool,
    /// When it starts to go away.
    until: Option<f64>,
}

/// Which of the two bars of a scroll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Which {
    scroll: NodeId,
    sideways: bool,
}

/// What is known about the bars of the window.
#[derive(Default)]
pub(super) struct Shown {
    /// The bar whose edge the pointer is at, and whether it is on the bar itself.
    hover: Option<(Which, bool)>,
    held: Option<Held>,
    painted: Vec<Painted>,
    /// Those of them that are where they were in the frame before, and look the same.
    stayed: Vec<Painted>,
}

/// A bar that is dragged.
struct Held {
    bar: Which,
    pointer: (PointerKind, i32),
    /// From the start of the bar to where it is held, in device pixels.
    at: f32,
}

/// A bar on the screen.
#[derive(Clone, Copy, PartialEq)]
struct Painted {
    bar: Which,
    /// In device pixels, also what is cut off, because the ends are round.
    shape: IRect,
    /// What it covers in the window.
    area: IRect,
    opacity: f32,
    /// That of the text around it.
    color: u32,
}

impl Shown {
    /// A pointer was lifted.
    pub fn let_go(&mut self, kind: PointerKind, id: i32) {
        if self.held.as_ref().is_some_and(|h| h.pointer == (kind, id)) {
            self.held = None;
        }
    }

    fn is_active(&self, bar: Which) -> bool {
        self.held.as_ref().is_some_and(|held| held.bar == bar)
            || self.held.is_none() && self.hover.is_some_and(|(hover, _)| hover == bar)
    }
}

/// Where the bar of a scroll is and how far it can go, in the coordinates of the scroll's edges, in device pixels.
struct Rail {
    /// Along the edge, from one end to the other.
    from: f32,
    length: f32,
    /// The bar.
    bar: IRect,
    bar_length: f32,
}

fn rail(geometry: &Geometry<'_>, node: &Node, edges: IRect, sideways: bool) -> Option<Rail> {
    let scroll = node.scroll()?;
    let s = geometry.scale;
    let rest = |content: f32, view: f32| content - view > 0.5;
    let down = rest(scroll.content.height, scroll.viewport.height);
    let across = rest(scroll.content.width, scroll.viewport.width);
    if !(if sideways { across } else { down }) {
        return None;
    }
    let inside = to_px(geometry.inside(node, edges));
    let margin = MARGIN * s;
    // The two don't meet in the corner.
    let corner = if down && across {
        (THICKNESS.1 + MARGIN) * s
    } else {
        0.0
    };
    let (view, content, offset, pull) = match sideways {
        true => (
            scroll.viewport.width,
            scroll.content.width,
            scroll.offset.x,
            scroll.pull.x,
        ),
        false => (
            scroll.viewport.height,
            scroll.content.height,
            scroll.offset.y,
            scroll.pull.y,
        ),
    };
    let (mut from, mut to) = match sideways {
        true => (inside.left + margin, inside.right - margin),
        false => (inside.top + margin, inside.bottom - margin),
    };
    if sideways && node.is_rtl() {
        from += corner;
    } else {
        to -= corner;
    }
    let bar = &scroll.bars.each[usize::from(sideways)];
    let thick = if bar.wide { THICKNESS.1 } else { THICKNESS.0 };
    let thick = (thick * s).round().max(1.0);
    let length = to - from;
    if length < 2.0 * thick {
        return None;
    }
    // Shorter while the scroll is pulled beyond its end.
    let least = (SHORTEST * s).min(length);
    let bar_length = (length * view / content).max(least) - pull.abs() * s;
    let bar_length = bar_length.max(thick * 2.0);
    let range = content - view;
    let part = match sideways && node.is_rtl() {
        true => (offset + range) / range,
        false => offset / range,
    };
    let start = round(from + (length - bar_length) * part.clamp(0.0, 1.0));
    let end = start.saturating_add(round(bar_length));
    let far = match (sideways, node.is_rtl()) {
        (true, _) => round(inside.bottom - margin - thick),
        (false, false) => round(inside.right - margin - thick),
        (false, true) => round(inside.left + margin),
    };
    let thick = thick as i32;
    let bar = match sideways {
        true => IRect {
            left: start,
            right: end,
            top: far,
            bottom: far.saturating_add(thick),
        },
        false => IRect {
            left: far,
            right: far.saturating_add(thick),
            top: start,
            bottom: end,
        },
    };
    Some(Rail {
        from,
        length,
        bar,
        bar_length,
    })
}

impl Scene {
    /// The edges of a scroll and a point in the window, relative to its corner, in device pixels.
    fn at_scroll(&self, ix: u32, point: Point) -> (IRect, PxPoint) {
        let s = self.window.scale;
        let size = self.nodes[ix].rect().size();
        let edges = IRect {
            left: 0,
            top: 0,
            right: round(size.width * s),
            bottom: round(size.height * s),
        };
        let at = self.point_in(ix, point);
        (edges, PxPoint::new(at.x * s, at.y * s))
    }

    /// Finds the bar that the pointer is at.
    pub(super) fn update_bar_hover(&mut self) {
        let at = self.input.hover.at;
        let hover = at.and_then(|at| {
            let hit = self.hit(at)?;
            self.chain(hit).find_map(|ix| self.bar_at(ix, at))
        });
        self.input.bars.hover = hover;
    }

    fn bar_at(&self, ix: u32, at: Point) -> Option<(Which, bool)> {
        let node = &self.nodes[ix];
        node.scroll()?;
        let geometry = self.geometry();
        let (edges, p) = self.at_scroll(ix, at);
        let inside = to_px(geometry.inside(node, edges));
        let reach = REACH * self.window.scale;
        [false, true].into_iter().find_map(|sideways| {
            let rail = rail(&geometry, node, edges, sideways)?;
            let bar = to_px(rail.bar);
            let (at_edge, on_bar) = match (sideways, node.is_rtl()) {
                (true, _) => (
                    p.y >= inside.bottom - reach,
                    bar.left <= p.x && p.x < bar.right,
                ),
                (false, false) => (
                    p.x >= inside.right - reach,
                    bar.top <= p.y && p.y < bar.bottom,
                ),
                (false, true) => (
                    p.x < inside.left + reach,
                    bar.top <= p.y && p.y < bar.bottom,
                ),
            };
            let scroll = self.nodes.id(ix);
            at_edge.then_some((Which { scroll, sideways }, on_bar))
        })
    }

    pub(super) fn is_on_bar(&self) -> bool {
        self.input.bars.held.is_some() || self.input.bars.hover.is_some_and(|(_, on)| on)
    }

    /// Takes hold of the bar under a mouse. True if there is one.
    pub(super) fn press_bar(&mut self, press: &mut Press) -> bool {
        let Some((bar, true)) = self.input.bars.hover else {
            return false;
        };
        let Some(ix) = self.there(bar.scroll) else {
            return false;
        };
        let (edges, p) = self.at_scroll(ix, press.start);
        let Some(rail) = rail(&self.geometry(), &self.nodes[ix], edges, bar.sideways) else {
            return false;
        };
        let at = match bar.sideways {
            true => p.x - rail.bar.left as f32,
            false => p.y - rail.bar.top as f32,
        };
        self.drop_wish(ix);
        motion::hold(self, ix);
        self.set_pull(ix, Point::default());
        press.claim = Some(Claim::Taken);
        self.input.bars.held = Some(Held {
            bar,
            pointer: (press.kind, press.id),
            at,
        });
        true
    }

    /// Scrolls if this press holds a bar. False if it doesn't.
    pub(super) fn drag_bar(&mut self, at: usize) -> bool {
        let press = &self.input.presses[at];
        let Some(held) = &self.input.bars.held else {
            return false;
        };
        if held.pointer != (press.kind, press.id) {
            return false;
        }
        let Some(ix) = self.there(held.bar.scroll) else {
            return true;
        };
        let sideways = held.bar.sideways;
        let (edges, p) = self.at_scroll(ix, press.now.position);
        let node = &self.nodes[ix];
        let (Some(rail), Some(scroll)) =
            (rail(&self.geometry(), node, edges, sideways), node.scroll())
        else {
            return true;
        };
        let start = if sideways { p.x } else { p.y } - held.at - rail.from;
        let room = rail.length - rail.bar_length;
        let part = if room > 0.0 {
            (start / room).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut to = scroll.offset;
        if sideways {
            let range = scroll.content.width - scroll.viewport.width;
            to.x = range
                * if self.nodes[ix].is_rtl() {
                    part - 1.0
                } else {
                    part
                };
        } else {
            to.y = (scroll.content.height - scroll.viewport.height) * part;
        }
        self.set_offset(ix, to);
        true
    }

    /// When a bar will look different without anything happening.
    pub(super) fn next_bars(&self) -> Option<f64> {
        let scrolls = self.scrolls.iter();
        scrolls
            .filter(|&&ix| self.nodes[ix].has(Flags::ATTACHED))
            .filter_map(|&ix| Some((self.nodes.id(ix), self.nodes[ix].scroll()?)))
            .flat_map(|(scroll, state)| {
                let which = move |sideways| Which { scroll, sideways };
                [false, true]
                    .map(|sideways| (which(sideways), state.bars.each[usize::from(sideways)]))
            })
            .filter(|(which, bar)| bar.opacity > 0.0 && !self.input.bars.is_active(*which))
            .filter_map(|(_, bar)| Some(bar.until?.max(self.now)))
            .reduce(f64::min)
    }
}

/// Decides how bars look now, and adds what they cover to what has to be painted if that is different from before.
/// Everything is in its place.
pub(crate) fn update_bars(scene: &mut Scene) {
    let now = scene.now;
    let window = scene.window.pixels();
    let before = std::mem::take(&mut scene.input.bars.painted);
    let mut painted = Vec::new();
    for at in 0..scene.scrolls.len() {
        let ix = scene.scrolls[at];
        if !scene.nodes[ix].has(Flags::ATTACHED) {
            continue;
        }
        let id = scene.nodes.id(ix);
        let scale = scene.window.scale;
        let still = scene.takes_no_time();
        let active = [false, true].map(|sideways| {
            let which = Which {
                scroll: id,
                sideways,
            };
            scene.input.bars.is_active(which)
        });
        let Some(scroll) = scene.nodes[ix].scroll_mut() else {
            continue;
        };
        let pixels = scroll.pixels(scale);
        let seen = scroll.bars.seen.replace(pixels).unwrap_or(pixels);
        let moved = [seen.1 != pixels.1, seen.0 != pixels.0];
        let looks = |bars: &[Bar; 2]| bars.map(|bar| (bar.opacity, bar.wide));
        let looked = looks(&scroll.bars.each);
        for ((bar, moved), active) in scroll.bars.each.iter_mut().zip(moved).zip(active) {
            if moved || active {
                bar.until = Some(now + LINGER);
            }
            bar.wide = active;
            bar.opacity = match bar.until {
                Some(until) if now < until => 1.0,
                Some(until) if !still => (1.0 - (now - until) / FADE).max(0.0) as f32,
                _ => 0.0,
            };
            if bar.opacity == 0.0 {
                bar.until = None;
            }
        }
        let bars = scroll.bars.each;
        if looks(&bars) != looked {
            scene.damage_picture_of(ix);
        }
        for sideways in [false, true] {
            let opacity = bars[usize::from(sideways)].opacity;
            if opacity == 0.0 {
                continue;
            }
            let geometry = scene.geometry();
            let Some(found) = geometry.locate(ix, When::Now, window) else {
                continue;
            };
            let node = &scene.nodes[ix];
            let Some(rail) = rail(&geometry, node, found.edges, sideways) else {
                continue;
            };
            let area = match &found.turn {
                Some(turn) => turn.bounds(&to_px(rail.bar)).outer().grow(1),
                None => rail.bar,
            };
            // The scroll may be blurred, together with its bars.
            let area = area.grow(blur_reach(node.look.blur * scale));
            painted.push(Painted {
                bar: Which {
                    scroll: id,
                    sideways,
                },
                shape: rail.bar,
                area: found.in_window(area),
                opacity,
                color: node.inherited.color,
            });
        }
    }
    for old in before.iter().filter(|old| !painted.contains(old)) {
        scene.damage.add(old.area);
    }
    for new in painted.iter().filter(|new| !before.contains(new)) {
        scene.damage.add(new.area);
    }
    let mut stayed = before;
    stayed.retain(|old| painted.contains(old));
    scene.input.bars.stayed = stayed;
    scene.input.bars.painted = painted;
}

/// Adds what [`paint_over`] paints for a scroll and those around it, in device pixels: it doesn't move when the scroll
/// does.
pub(crate) fn over_scroll(scene: &Scene, ix: u32, out: &mut Vec<IRect>) {
    for painted in &scene.input.bars.painted {
        // They may be on their way out, so `find` wouldn't know them.
        let mut around = std::iter::successors(Some(ix), |&at| scene.nodes.parent(at));
        if around.any(|at| scene.nodes.id(at) == painted.bar.scroll) {
            out.push(painted.area);
        }
    }
    // One in the scroll moves with everything else there, but its own scroll may have moved it back just as far.
    for stayed in &scene.input.bars.stayed {
        let inner = scene.nodes.find_any(stayed.bar.scroll);
        if inner.is_some_and(|inner| inner != ix && scene.contains(ix, inner)) {
            out.push(stayed.area);
        }
    }
}

/// Paints what lies over the content of a scroll with these edges. The painter's clip is still that of the content.
pub(crate) fn paint_over(walk: &mut Walk<'_>, node: &Node, edges: IRect) {
    let Some(scroll) = node.scroll() else {
        return;
    };
    for (sideways, bar) in [false, true].into_iter().zip(scroll.bars.each) {
        if bar.opacity == 0.0 {
            continue;
        }
        let Some(rail) = rail(&walk.geometry, node, edges, sideways) else {
            continue;
        };
        let before = walk.filler.opacity;
        walk.filler.opacity *= bar.opacity * OPACITY;
        let color = walk.filler.color(node.inherited.color);
        walk.filler.opacity = before;
        let radius = rail.bar.width().min(rail.bar.height()) as f32 / 2.0;
        let shape = RRect::uniform(to_px(rail.bar), radius);
        walk.painter.fill_rrect(&shape, &color.into());
    }
}

/// Hands out the bars of a scroll with these edges in a terminal.
pub(crate) fn bars_in_cells(walk: &mut CellWalk<'_>, node: &Node, edges: IRect) {
    let Some(scroll) = node.scroll() else {
        return;
    };
    let grid = walk.geometry.grid;
    for (sideways, bar) in [false, true].into_iter().zip(scroll.bars.each) {
        if bar.opacity == 0.0 {
            continue;
        }
        let Some(rail) = rail(&walk.geometry, node, edges, sideways) else {
            continue;
        };
        let (from, to, step) = match sideways {
            true => (rail.bar.left, rail.bar.right, grid.x),
            false => (rail.bar.top, rail.bar.bottom, grid.y),
        };
        let bar = CellsBar {
            area: walk.cells(walk.geometry.inside(node, edges)),
            from: from as f32 / f32::from(step),
            to: to as f32 / f32::from(step),
            sideways,
            rtl: node.is_rtl(),
            wide: bar.wide,
            clip: walk.cells(walk.clip),
            opacity: walk.opacity * bar.opacity,
            color: node.inherited.color,
        };
        walk.out.bar(&bar);
    }
}
