//! Scrolling while something is held near an edge: a view that is carried, or files from another program.

use super::super::plus;
use crate::geometry::When;
use crate::place::to_px;
use crate::{Point, Scene, motion};

/// How close to an edge that is, in px.
const EDGE: f32 = 48.0;

/// How fast it scrolls at the edge itself, in px per ms.
const FASTEST: f32 = 1.2;

/// The longest time that counts between two frames, in ms.
const LONGEST: f64 = 100.0;

/// How fast something scrolls whose visible part goes `from` one place `to` another.
fn speed(at: f32, from: f32, to: f32) -> f32 {
    let edge = EDGE.min((to - from) / 5.0);
    if edge <= 0.0 {
        return 0.0;
    }
    let part = |distance: f32| ((edge - distance) / edge).clamp(0.0, 1.0);
    FASTEST * (part(to - at) - part(at - from))
}

impl Scene {
    /// Whether something scrolls now because the pointer is at its edge. That goes on without anything happening.
    pub fn scrolls_at_edge(&self) -> bool {
        self.input.carrying.edge.is_some()
    }

    /// Called in every frame: scrolls by what has passed since the last one.
    pub(in crate::input) fn scroll_at_edges(&mut self) {
        let before = self.input.carrying.edge.take();
        let Some((ix, speed)) = self.edge_at_pointer() else {
            return;
        };
        self.input.carrying.edge = Some(self.now);
        let passed = before.map_or(0.0, |before| (self.now - before).clamp(0.0, LONGEST)) as f32;
        let Some(from) = self.nodes[ix].scroll().map(|scroll| scroll.offset) else {
            return;
        };
        if passed > 0.0 {
            motion::hold(self, ix);
            self.set_pull(ix, Point::default());
            self.drop_wish(ix);
            let by = Point::new(speed.x * passed, speed.y * passed);
            self.set_offset(ix, plus(from, by));
        }
    }

    /// The innermost `Scroll` with the pointer at an edge to which it can go on, and how fast it does.
    fn edge_at_pointer(&self) -> Option<(u32, Point)> {
        let at = match &self.input.carrying.now {
            // Where keys have chosen a place, the pointer says nothing.
            Some(carry) if self.is_carrying() => {
                let is_held = carry.chosen.is_none() && carry.ends.is_none();
                is_held.then_some(carry.pointer)
            }
            _ => self.input.hover.over,
        }?;
        let size = self.window.size;
        // A mouse whose button is held can be outside of the window.
        let at = Point {
            x: at.x.min(size.width - 0.5).max(0.0),
            y: at.y.min(size.height - 0.5).max(0.0),
        };
        let hit = self.hit(at)?;
        let mut around = self
            .chain(hit)
            .filter(|&ix| self.nodes[ix].scroll().is_some());
        around.find_map(|ix| {
            let window = self.window.pixels();
            let found = self.geometry().locate(ix, When::Now, window)?;
            let (r, s) = (to_px(found.clip.intersect(&found.edges)), self.window.scale);
            let mut by = Point {
                x: speed(at.x, r.left / s, r.right / s),
                y: speed(at.y, r.top / s, r.bottom / s),
            };
            if !self.can_scroll(ix, Point::new(by.x, 0.0)) {
                by.x = 0.0;
            }
            if !self.can_scroll(ix, Point::new(0.0, by.y)) {
                by.y = 0.0;
            }
            (by != Point::default()).then_some((ix, by))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_the_closer_the_edge_is() {
        assert_eq!(speed(300.0, 0.0, 600.0), 0.0);
        assert_eq!(speed(0.0, 0.0, 600.0), -1.2);
        assert_eq!(speed(24.0, 0.0, 600.0), -0.6);
        assert_eq!(speed(600.0, 0.0, 600.0), 1.2);
        // A fifth of what is seen, where that is less.
        assert_eq!(speed(20.0, 0.0, 100.0), 0.0);
        assert_eq!(speed(10.0, 0.0, 100.0), -0.6);
        assert_eq!(speed(10.0, 10.0, 10.0), 0.0);
    }
}
