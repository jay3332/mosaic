//! Positions, sizes and areas.

/// A position in logical pixels, from the top left corner of a window's content.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// To the right.
    pub x: f32,
    /// Down.
    pub y: f32,
}

impl Point {
    /// A position.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A size in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Size {
    /// A size.
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// An area in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Rect {
    /// An area.
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Distances from the edges of a window, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    /// From the top.
    pub top: f32,
    /// From the right.
    pub right: f32,
    /// From the bottom.
    pub bottom: f32,
    /// From the left.
    pub left: f32,
}

/// How large a window is, and how its logical pixels relate to those of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    /// Size of the content in logical pixels.
    pub size: Size,
    /// Width of the content in device pixels: the width of [`Target::pixels`](crate::Target::pixels).
    pub width: u32,
    /// Height of the content in device pixels.
    pub height: u32,
    /// Device pixels per logical pixel.
    pub scale: f32,
    /// Parts of the content covered by the system: notches, rounded corners, status and navigation bars.
    pub safe_area: Insets,
    /// Height at the bottom that is covered by an on-screen keyboard.
    pub keyboard: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            size: Size::default(),
            width: 0,
            height: 0,
            scale: 1.0,
            safe_area: Insets::default(),
            keyboard: 0.0,
        }
    }
}

impl Metrics {
    /// The metrics of a window with this many device pixels.
    #[cfg(not(target_vendor = "apple"))]
    pub(crate) fn from_pixels(width: u32, height: u32, scale: f32) -> Self {
        Self {
            size: Size::new(width as f32 / scale, height as f32 / scale),
            width,
            height,
            scale,
            ..Self::default()
        }
    }
}

/// An area in device pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PxRect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width. Areas without width or height are empty.
    pub width: i32,
    /// Height.
    pub height: i32,
}

impl PxRect {
    /// An area.
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Whether it contains no pixel.
    pub const fn is_empty(self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// Number of pixels in it.
    pub const fn pixels(self) -> i64 {
        if self.is_empty() {
            0
        } else {
            self.width as i64 * self.height as i64
        }
    }

    /// The part inside `other`, empty when there is none.
    pub fn intersect(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self
            .x
            .saturating_add(self.width)
            .min(other.x.saturating_add(other.width));
        let bottom = self
            .y
            .saturating_add(self.height)
            .min(other.y.saturating_add(other.height));
        Self::new(
            x,
            y,
            right.saturating_sub(x).max(0),
            bottom.saturating_sub(y).max(0),
        )
    }

    /// The smallest area containing both.
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = self
            .x
            .saturating_add(self.width)
            .max(other.x.saturating_add(other.width));
        let bottom = self
            .y
            .saturating_add(self.height)
            .max(other.y.saturating_add(other.height));
        Self::new(x, y, right.saturating_sub(x), bottom.saturating_sub(y))
    }

    /// Whether every pixel of `other` is in it.
    pub fn contains(self, other: Self) -> bool {
        other.is_empty() || self.intersect(other) == other
    }

    /// What is left without the pixels of `other`: the parts above, below, to the left and to the right. Some may be
    /// empty.
    pub(crate) fn without(self, other: Self) -> [Self; 4] {
        let hole = self.intersect(other);
        if hole.is_empty() {
            let none = Self::default();
            return [self, none, none, none];
        }
        let (right, bottom) = (hole.x + hole.width, hole.y + hole.height);
        [
            Self::new(self.x, self.y, self.width, hole.y - self.y),
            Self::new(self.x, bottom, self.width, self.y + self.height - bottom),
            Self::new(self.x, hole.y, hole.x - self.x, hole.height),
            Self::new(right, hole.y, self.x + self.width - right, hole.height),
        ]
    }
}

/// The most areas a [`Damage`] keeps apart.
const MAX_RECTS: usize = 8;

/// Which pixels changed: nothing, everything, or a few areas.
///
/// It never allocates. When there are too many areas, those that waste the least are joined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Damage {
    rects: [PxRect; MAX_RECTS],
    len: u8,
    all: bool,
}

impl Damage {
    /// Nothing changed.
    pub const NONE: Self = Self {
        rects: [PxRect::new(0, 0, 0, 0); MAX_RECTS],
        len: 0,
        all: false,
    };

    /// Everything changed.
    pub const ALL: Self = Self {
        all: true,
        ..Self::NONE
    };

    /// One area changed.
    pub fn rect(rect: PxRect) -> Self {
        let mut damage = Self::NONE;
        damage.add(rect);
        damage
    }

    /// Whether nothing changed.
    pub fn is_none(&self) -> bool {
        !self.all && self.len == 0
    }

    /// Whether everything changed.
    pub fn is_all(&self) -> bool {
        self.all
    }

    /// The areas, without a size to cut them to. Empty when everything changed: see [`clipped`](Self::clipped).
    pub fn rects(&self) -> &[PxRect] {
        &self.rects[..usize::from(self.len)]
    }

    /// Adds an area.
    pub fn add(&mut self, rect: PxRect) {
        if self.all || rect.is_empty() || self.rects().iter().any(|r| r.contains(rect)) {
            return;
        }
        // Areas inside the new one are no longer needed.
        let mut kept = 0;
        for i in 0..usize::from(self.len) {
            if !rect.contains(self.rects[i]) {
                self.rects[kept] = self.rects[i];
                kept += 1;
            }
        }
        self.len = kept as u8;
        if kept < MAX_RECTS {
            self.rects[kept] = rect;
            self.len += 1;
            return;
        }
        // Full: join the new area with the one where that covers the fewest pixels that didn't change.
        let waste = |r: PxRect| r.union(rect).pixels() - r.pixels() - rect.pixels();
        let mut best = 0;
        for i in 1..MAX_RECTS {
            if waste(self.rects[i]) < waste(self.rects[best]) {
                best = i;
            }
        }
        let joined = self.rects[best].union(rect);
        self.len -= 1;
        self.rects[best] = self.rects[usize::from(self.len)];
        self.add(joined);
    }

    /// Adds everything in `other`.
    pub fn add_all(&mut self, other: &Self) {
        if other.all {
            *self = Self::ALL;
        }
        for &rect in other.rects() {
            self.add(rect);
        }
    }

    /// The same areas cut to a picture of this size. "Everything" becomes one area.
    pub fn clipped(&self, width: u32, height: u32) -> Self {
        let bounds = PxRect::new(0, 0, width as i32, height as i32);
        if self.all {
            return Self::rect(bounds);
        }
        let mut out = Self::NONE;
        for r in self.rects() {
            out.add(r.intersect(bounds));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covers(damage: &Damage, x: i32, y: i32) -> bool {
        damage
            .rects()
            .iter()
            .any(|r| r.contains(PxRect::new(x, y, 1, 1)))
    }

    #[test]
    fn what_is_left_without_an_area() {
        let all = PxRect::new(2, 3, 6, 5);
        for hole in [
            PxRect::new(4, 4, 2, 2),
            PxRect::new(0, 0, 4, 5),
            PxRect::new(5, 0, 1, 20),
            PxRect::new(0, 0, 20, 20),
            PxRect::new(8, 3, 5, 5),
            PxRect::new(4, 4, 0, 2),
        ] {
            let parts = all.without(hole);
            for y in 0..12 {
                for x in 0..12 {
                    let one = PxRect::new(x, y, 1, 1);
                    let count = parts.iter().filter(|p| p.contains(one)).count();
                    let is_left = all.contains(one) && !hole.contains(one);
                    assert_eq!(count, usize::from(is_left), "{hole:?} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn intersections_never_have_negative_sizes() {
        let a = PxRect::new(0, 0, 10, 10);
        assert_eq!(
            a.intersect(PxRect::new(5, 6, 10, 10)),
            PxRect::new(5, 6, 5, 4)
        );
        assert!(a.intersect(PxRect::new(20, 0, 5, 5)).is_empty());
        assert!(a.intersect(PxRect::new(-20, 0, 5, 5)).is_empty());
        assert_eq!(a.intersect(PxRect::new(20, 20, 5, 5)).pixels(), 0);
        let huge = PxRect::new(i32::MAX - 1, 0, i32::MAX, 1);
        assert_eq!(huge.intersect(a).pixels(), 0);
    }

    #[test]
    fn damage_keeps_every_changed_pixel() {
        // More areas than it can keep apart, in a scattered order.
        let mut damage = Damage::NONE;
        let rects: Vec<PxRect> = (0..40)
            .map(|i| PxRect::new((i * 37) % 200, (i * 91) % 150, 1 + i % 7, 1 + i % 5))
            .collect();
        for &r in &rects {
            damage.add(r);
            assert!(damage.rects().len() <= MAX_RECTS);
        }
        for r in rects {
            for y in r.y..r.y + r.height {
                for x in r.x..r.x + r.width {
                    assert!(covers(&damage, x, y), "lost {x},{y}");
                }
            }
        }
    }

    #[test]
    fn areas_inside_others_are_dropped() {
        let mut damage = Damage::rect(PxRect::new(2, 2, 2, 2));
        damage.add(PxRect::new(10, 10, 5, 5));
        damage.add(PxRect::new(0, 0, 8, 8));
        assert_eq!(damage.rects().len(), 2);
        damage.add(PxRect::new(1, 1, 3, 3));
        assert_eq!(damage.rects().len(), 2);
        damage.add(PxRect::new(5, 5, 0, 9));
        assert_eq!(damage.rects().len(), 2);
    }

    #[test]
    fn everything_absorbs_and_clips() {
        let mut damage = Damage::rect(PxRect::new(-5, -5, 10, 10));
        assert_eq!(
            damage.clipped(100, 100),
            Damage::rect(PxRect::new(0, 0, 5, 5))
        );
        assert!(damage.clipped(0, 0).is_none());
        damage.add_all(&Damage::ALL);
        damage.add(PxRect::new(0, 0, 1, 1));
        assert!(damage.is_all() && !damage.is_none());
        assert_eq!(damage.clipped(7, 9), Damage::rect(PxRect::new(0, 0, 7, 9)));
    }
}
