//! What a program implements.

use crate::event::{Event, Notice};
use crate::geometry::{Damage, PxRect};
use crate::options::WindowId;
use crate::shell::Shell;

/// A program with windows. The shell calls it, always on the thread that called [`run`](crate::run), and never while a call is still going on.
pub trait App {
    /// Called once, when windows can be opened.
    fn start(&mut self, cx: &mut Shell);

    /// Something happened to a window.
    fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event);

    /// Draws a window. Called when [`Shell::request_frame`] was, when the display is ready for another picture, and whenever the system needs one.
    /// Returns what differs from the last frame; what it doesn't mention may or may not be shown. Without pixels, that is nothing exactly if the
    /// program has shown nothing itself.
    fn frame(&mut self, cx: &mut Shell, window: WindowId, target: Target<'_>) -> Damage;

    /// The time given to [`Shell::wake_at`] came, or a [`Waker`](crate::Waker) was used, or both.
    fn wake(&mut self, cx: &mut Shell) {
        let _ = cx;
    }

    /// Something happened to the program as a whole.
    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        let _ = (cx, notice);
    }

    /// Draws a window's title for desktops that leave title bars to the program (GNOME on Wayland): `title` in one line, vertically centered and
    /// cut to the width, in black or white after `dark`, on transparent pixels. Without it the bar has no text.
    fn title(&mut self, title: &str, dark: bool, target: Target<'_>) {
        let _ = (title, dark, target);
    }

    /// The whole accessibility tree of a window. Only called when an assistive program asks; later changes go to
    /// [`Shell::update_accessibility`].
    #[cfg(feature = "accessibility")]
    fn accessibility(&mut self, cx: &mut Shell, window: WindowId) -> Option<accesskit::TreeUpdate> {
        let _ = (cx, window);
        None
    }
}

/// The order of the channels in a pixel. Colors are always premultiplied with alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    /// Bytes B, G, R, A: `0xAARRGGBB`.
    Bgra,
    /// Bytes R, G, B, A: `0xAABBGGRR`.
    Rgba,
}

/// Where a frame is drawn.
///
/// These are the pixels that will be shown, so a window needs no other picture of itself. The system may still be showing the last one, so successive
/// frames can use different buffers. `stale` says where this one is behind the last frame. Either repaint `stale` too, or call
/// [`follow`](Self::follow) or [`catch_up`](Self::catch_up) first and repaint only what changed.
#[derive(Debug)]
pub struct Target<'a> {
    /// The pixels, row by row with `stride` pixels from one row to the next. Empty with
    /// [`Presentation::External`](crate::Presentation::External).
    pub pixels: &'a mut [u32],
    /// Width of the picture.
    pub width: u32,
    /// Height of the picture.
    pub height: u32,
    /// Pixels from the start of a row to the start of the next.
    pub stride: u32,
    /// Order of the channels.
    pub format: PixelFormat,
    /// Device pixels per logical pixel.
    pub scale: f32,
    /// How many frames ago this content was shown: 1 for the last one, 0 when it is undefined.
    pub age: u32,
    /// Where the content differs from the last frame. Everything when `age` is 0.
    pub stale: Damage,
    /// When this frame is expected to be seen, on the clock of [`Shell::now`]. Animations should use it.
    pub time: f64,
    /// The last frame, when it can still be read: same size and stride.
    pub(crate) previous: Option<&'a [u32]>,
}

/// Pixels of the last frame that are at another place in this one, because something scrolled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift {
    /// The part of the window that they stay in. What would leave it is lost.
    pub area: PxRect,
    /// How far to the right.
    pub x: i32,
    /// How far down.
    pub y: i32,
}

impl Shift {
    /// Where pixels of the area arrive in it.
    fn arrives(self) -> PxRect {
        let PxRect {
            x,
            y,
            width,
            height,
        } = self.area;
        let (x, y) = (x.saturating_add(self.x), y.saturating_add(self.y));
        self.area.intersect(PxRect::new(x, y, width, height))
    }

    /// Where the pixels come from that arrive in a part of that.
    fn source(self, rect: PxRect) -> PxRect {
        PxRect::new(rect.x - self.x, rect.y - self.y, rect.width, rect.height)
    }
}

impl Target<'_> {
    /// Copies what is stale from the last frame, so that only new changes need painting. False when that isn't possible and
    /// everything has to be painted.
    pub fn catch_up(&mut self) -> bool {
        self.follow(&[], &[])
    }

    /// Like [`catch_up`](Self::catch_up), for a program that knows what it is going to do: afterwards this is the last frame after `shifts`, one after
    /// the other, except in the areas `painted`. These may hold anything, and all of their pixels have to be painted.
    ///
    /// Nothing is copied that is painted anyway, and pixels that move are copied once.
    pub fn follow(&mut self, shifts: &[Shift], painted: &[PxRect]) -> bool {
        let stride = self.stride as usize;
        let bounds = PxRect::new(0, 0, self.width as i32, self.height as i32);
        let shifts = shifts.iter().map(|s| Shift {
            area: s.area.intersect(bounds),
            ..*s
        });
        if self.age != 0 && self.stale.is_none() {
            shifts.for_each(|s| move_within(self.pixels, stride, s));
            return true;
        }
        let Some(previous) = self.previous else {
            return false;
        };
        let shifts: Vec<Shift> = shifts.collect();
        // Usually nothing is moved twice. Then everything comes from the last frame.
        let apart = shifts.iter().enumerate().all(|(i, a)| {
            let mut others = shifts[..i].iter();
            others.all(|b| a.area.intersect(b.area).is_empty())
        });
        let mut old = self.stale.clipped(self.width, self.height).rects().to_vec();
        if apart {
            for shift in &shifts {
                let mut new = vec![shift.arrives()];
                cut(&mut old, new[0]);
                painted.iter().for_each(|&hole| cut(&mut new, hole));
                for part in new {
                    let from = shift.source(part);
                    copy_rect(self.pixels, part, previous, from, stride);
                }
            }
            painted.iter().for_each(|&hole| cut(&mut old, hole));
        }
        for part in old {
            copy_rect(self.pixels, part, previous, part, stride);
        }
        if !apart {
            let pixels = &mut *self.pixels;
            shifts.iter().for_each(|&s| move_within(pixels, stride, s));
        }
        self.stale = Damage::NONE;
        self.age = 1;
        true
    }

    /// One row of pixels.
    ///
    /// # Panics
    /// If there is no such row.
    pub fn row(&mut self, y: u32) -> &mut [u32] {
        assert!(y < self.height);
        let start = y as usize * self.stride as usize;
        &mut self.pixels[start..start + self.width as usize]
    }
}

/// Leaves out the pixels of `hole`.
fn cut(rects: &mut Vec<PxRect>, hole: PxRect) {
    let parts = rects.iter().flat_map(|r| r.without(hole));
    *rects = parts.filter(|r| !r.is_empty()).collect();
}

/// Copies an area between pictures with the same stride. The area must lie inside, and `source` too, which is as large.
fn copy_rect(to: &mut [u32], rect: PxRect, from: &[u32], source: PxRect, stride: usize) {
    if rect.is_empty() {
        return;
    }
    let width = rect.width as usize;
    let start = |r: PxRect, row: i32| (r.y + row) as usize * stride + r.x as usize;
    for row in 0..rect.height {
        let (to_start, from_start) = (start(rect, row), start(source, row));
        to[to_start..to_start + width].copy_from_slice(&from[from_start..from_start + width]);
    }
}

/// Moves pixels within a picture.
fn move_within(pixels: &mut [u32], stride: usize, shift: Shift) {
    let to = shift.arrives();
    if to.is_empty() {
        return;
    }
    let from = shift.source(to);
    let mut row = |row: i32| {
        let start = |r: PxRect| (r.y + row) as usize * stride + r.x as usize;
        pixels.copy_within(start(from)..start(from) + to.width as usize, start(to));
    };
    // In an order that never reads a row that was written already.
    if shift.y > 0 {
        (0..to.height).rev().for_each(&mut row);
    } else {
        (0..to.height).for_each(&mut row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target<'a>(pixels: &'a mut [u32], previous: Option<&'a [u32]>, stale: Damage) -> Target<'a> {
        Target {
            pixels,
            width: 3,
            height: 4,
            stride: 4,
            format: PixelFormat::Bgra,
            scale: 1.0,
            age: if stale.is_all() { 0 } else { 2 },
            stale,
            time: 0.0,
            previous,
        }
    }

    #[test]
    fn catching_up_copies_only_what_is_stale() {
        let last = [7; 16];
        let mut pixels = [0; 16];
        let mut t = target(
            &mut pixels,
            Some(&last),
            Damage::rect(PxRect::new(1, 1, 10, 2)),
        );
        assert!(t.catch_up());
        assert_eq!((t.age, t.stale), (1, Damage::NONE));
        #[rustfmt::skip]
        assert_eq!(pixels, [
            0, 0, 0, 0,
            0, 7, 7, 0,
            0, 7, 7, 0,
            0, 0, 0, 0,
        ]);
    }

    #[test]
    fn new_memory_gets_everything_from_the_last_frame() {
        let mut pixels = [0; 16];
        assert!(target(&mut pixels, Some(&[1; 16]), Damage::ALL).catch_up());
        assert_eq!(pixels, [1, 1, 1, 0].repeat(4)[..]);
    }

    /// Follows in every way and compares with the plain one: catch up with everything, and then move one after the other.
    #[test]
    fn following_moves_pixels_and_leaves_out_what_is_painted() {
        const STRIDE: usize = 13;
        const ROWS: usize = 11;
        let mut seed = 9_u32;
        let mut random = |n: i32| {
            seed = seed.wrapping_mul(0x9e37_79b1).wrapping_add(0x1234_5677) ^ (seed >> 15);
            ((seed >> 8) % n as u32) as i32
        };
        let last: Vec<u32> = (1..).take(STRIDE * ROWS).collect();
        for round in 0..20_000 {
            let mut rect = || PxRect::new(random(13) - 2, random(12) - 2, random(11), random(10));
            let mut stale = Damage::NONE;
            (0..round % 4).for_each(|_| stale.add(rect()));
            let painted: Vec<PxRect> = (0..round / 4 % 3).map(|_| rect()).collect();
            let areas: Vec<PxRect> = (0..round / 12 % 3).map(|_| rect()).collect();
            let shifts = areas.into_iter().map(|area| Shift {
                area,
                x: (random(15) - 7) * random(2),
                y: random(15) - 7,
            });
            let shifts: Vec<Shift> = shifts.collect();
            let mut right = last.clone();
            let inside = PxRect::new(0, 0, 11, ROWS as i32);
            for s in &shifts {
                let before = right.clone();
                let area = s.area.intersect(inside);
                for y in 0..ROWS as i32 {
                    for x in 0..11 {
                        let from = PxRect::new(x - s.x, y - s.y, 1, 1);
                        if area.contains(PxRect::new(x, y, 1, 1)) && area.contains(from) {
                            right[y as usize * STRIDE + x as usize] =
                                before[from.y as usize * STRIDE + from.x as usize];
                        }
                    }
                }
            }
            let mut pixels = last.clone();
            let is_new = round % 7 == 0;
            for y in 0..ROWS as i32 {
                for x in 0..STRIDE as i32 {
                    let one = PxRect::new(x, y, 1, 1);
                    if is_new || stale.rects().iter().any(|r| r.contains(one)) {
                        pixels[y as usize * STRIDE + x as usize] = 0;
                    }
                }
            }
            let mut target = Target {
                width: 11,
                height: ROWS as u32,
                stride: STRIDE as u32,
                age: if is_new { 0 } else { 2 },
                ..target(
                    &mut pixels,
                    Some(&last),
                    if is_new { Damage::ALL } else { stale },
                )
            };
            assert!(target.follow(&shifts, &painted));
            assert_eq!((target.age.min(1), target.stale), (1, Damage::NONE));
            for y in 0..ROWS as i32 {
                for x in 0..11 {
                    let one = PxRect::new(x, y, 1, 1);
                    let at = y as usize * STRIDE + x as usize;
                    if !painted.iter().any(|r| r.contains(one)) {
                        assert_eq!(pixels[at], right[at], "{round}: {x} {y}");
                    }
                }
            }
        }
    }

    #[test]
    fn undefined_content_needs_painting() {
        let mut pixels = [0; 16];
        assert!(!target(&mut pixels, None, Damage::ALL).catch_up());
        assert!(!target(&mut pixels, None, Damage::rect(PxRect::new(0, 0, 1, 1))).catch_up());
        assert!(target(&mut pixels, None, Damage::NONE).catch_up());
        assert_eq!(pixels, [0; 16]);
    }
}
