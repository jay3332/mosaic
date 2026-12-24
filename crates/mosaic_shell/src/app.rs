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
/// The system may still be showing the last picture, so successive frames can use different buffers. `stale` says where this one is behind the last
/// frame. Either repaint `stale` too, or call [`catch_up`](Self::catch_up) first and repaint only what changed.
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

impl Target<'_> {
    /// Copies what is stale from the last frame, so that only new changes need painting. False when that isn't possible and
    /// everything has to be painted.
    pub fn catch_up(&mut self) -> bool {
        if self.age == 0 {
            return false;
        }
        if self.stale.is_none() {
            return true;
        }
        let Some(previous) = self.previous else {
            return false;
        };
        let stride = self.stride as usize;
        for &rect in self.stale.clipped(self.width, self.height).rects() {
            copy_rect(self.pixels, previous, stride, rect);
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

/// Copies an area between pictures with the same stride. The area must lie inside.
pub(crate) fn copy_rect(to: &mut [u32], from: &[u32], stride: usize, rect: PxRect) {
    let (x, width) = (rect.x as usize, rect.width as usize);
    for y in rect.y as usize..(rect.y + rect.height) as usize {
        let start = y * stride + x;
        to[start..start + width].copy_from_slice(&from[start..start + width]);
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
    fn undefined_content_needs_painting() {
        let mut pixels = [0; 16];
        assert!(!target(&mut pixels, Some(&[1; 16]), Damage::ALL).catch_up());
        assert!(!target(&mut pixels, None, Damage::rect(PxRect::new(0, 0, 1, 1))).catch_up());
        assert!(target(&mut pixels, None, Damage::NONE).catch_up());
        assert_eq!(pixels, [0; 16]);
    }
}
