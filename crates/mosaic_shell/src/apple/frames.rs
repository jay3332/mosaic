//! When to draw a window, and into what.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use objc2::encode::{Encode, Encoding};
use objc2::{msg_send, sel};
use objc2_foundation::NSObjectProtocol;
use objc2_quartz_core::CALayer;

use super::now;
use super::run_loop::Wake;
use super::surface::Screen;
use super::system::link::Link;
use crate::app::{PixelFormat, Target};
use crate::geometry::{Damage, Metrics};
use crate::options::{Presentation, WindowId};
use crate::reactor;

/// How many times the display may ask in vain until the compositor has given back what it doesn't show any more.
const PATIENCE: u8 = 8;

/// The frames of a window.
pub(super) struct Frames {
    window: WindowId,
    presentation: Cell<Presentation>,
    wake: Arc<Wake>,
    wanted: Cell<bool>,
    /// The next one can't wait for the display.
    urgent: Cell<bool>,
    /// Nobody can see them.
    stopped: Cell<bool>,
    /// Asks for every picture of the display. Not there before macOS 14.
    link: RefCell<Option<Link>>,
    /// When the last one was drawn, and for when.
    last: Cell<(f64, f64)>,
    /// How many times the display has asked in vain since then.
    idle: Cell<u8>,
    screen: RefCell<Option<Screen>>,
}

impl Frames {
    pub(super) fn new(window: WindowId, presentation: Presentation, wake: Arc<Wake>) -> Self {
        Self {
            window,
            presentation: Cell::new(presentation),
            wake,
            wanted: Cell::new(true),
            urgent: Cell::new(true),
            stopped: Cell::new(false),
            link: RefCell::new(None),
            last: Cell::new((f64::NEG_INFINITY, f64::NEG_INFINITY)),
            idle: Cell::new(0),
            screen: RefCell::new(None),
        }
    }

    /// Shows them in a layer inside this one, if they are pixels. If they aren't any more, the last ones stay until there is something else.
    pub(super) fn set_layer(&self, parent: &CALayer, opaque: bool) {
        if self.presentation.get() == Presentation::Pixels {
            self.screen.replace(Some(Screen::new(parent, opaque)));
        }
    }

    /// From the next one on. The layer has to be set again.
    pub(super) fn set_presentation(&self, presentation: Presentation) {
        self.presentation.set(presentation);
        self.invalidate();
    }

    pub(super) fn set_link(&self, link: Link) {
        self.link.replace(Some(link));
    }

    /// How many pictures a second the display can show. A phone that can do more than 60 only does it for programs that ask, which is possible
    /// from iOS 15 on and wants an entry in `Info.plist` too. Macs don't say what they do without being asked.
    pub(super) fn set_rate(&self, most: f32) {
        #[repr(C)]
        struct Rates(f32, f32, f32);
        // SAFETY: this is how the structure is defined.
        unsafe impl Encode for Rates {
            const ENCODING: Encoding = Encoding::Struct(
                "CAFrameRateRange",
                &[f32::ENCODING, f32::ENCODING, f32::ENCODING],
            );
        }
        let most = most.max(60.0);
        if let Some(link) = &*self.link.borrow() {
            link.with(move |link| {
                if link.respondsToSelector(sel!(setPreferredFrameRateRange:)) {
                    // SAFETY: the method exists and has this type.
                    let () = unsafe {
                        msg_send![link, setPreferredFrameRateRange: Rates(60.0, most, most)]
                    };
                }
            });
        }
    }

    /// The program has something new to show.
    pub(super) fn request(&self) {
        self.wanted.set(true);
        self.schedule();
    }

    /// The last one doesn't fit anymore.
    pub(super) fn invalidate(&self) {
        self.wanted.set(true);
        self.urgent.set(true);
    }

    pub(super) fn stop(&self, on: bool) {
        self.stopped.set(on);
        if on {
            self.pause(true);
            self.rest();
        } else {
            self.schedule();
        }
    }

    /// Ends it for good, and lets go of the window.
    pub(super) fn end(&self) {
        self.stop(true);
        if let Some(link) = self.link.take() {
            link.end();
        }
    }

    /// Gives back the memory of what isn't shown. False if some of it is still in use.
    fn rest(&self) -> bool {
        let screen = self.screen.try_borrow();
        screen.is_ok_and(|s| s.as_ref().is_none_or(Screen::rest))
    }

    fn pause(&self, on: bool) {
        if let Some(link) = &*self.link.borrow() {
            link.pause(on);
        }
    }

    /// Sees to it that the frame is drawn that is wanted.
    fn schedule(&self) {
        if !self.wanted.get() || self.stopped.get() {
            return;
        }
        if self.urgent.get() || self.link.borrow().is_none() {
            self.wake.post();
        } else {
            self.pause(false);
        }
    }

    /// When a frame has to be drawn that the display doesn't ask for.
    pub(super) fn due(&self, period: f64) -> Option<f64> {
        if !self.wanted.get() || self.stopped.get() {
            None
        } else if self.urgent.get() {
            Some(f64::NEG_INFINITY)
        } else {
            self.link
                .borrow()
                .is_none()
                .then(|| self.last.get().0 + period)
        }
    }

    /// When the picture will be seen that the display has asked for since the last call.
    #[cfg(target_os = "macos")]
    pub(super) fn asked(&self) -> Option<f64> {
        self.link.borrow().as_ref()?.take()
    }

    /// The display is ready for another picture. Whether one is wanted; if not, it stops asking, once the memory of the others is given back.
    pub(super) fn tick(&self) -> bool {
        let wanted = self.wanted.get() && !self.stopped.get();
        if !wanted {
            let idle = self.idle.get() + 1;
            let stops = self.rest() || idle >= PATIENCE || self.stopped.get();
            self.idle.set(if stops { 0 } else { idle });
            if stops {
                self.pause(true);
            }
        }
        wanted
    }

    /// Draws a frame that will be seen at this time. False while the program is running already; the frame is still wanted then.
    pub(super) fn draw(&self, metrics: &Metrics, time: Option<f64>, period: f64) -> bool {
        let is_external = self.presentation.get() == Presentation::External;
        if cfg!(target_os = "ios") && self.stopped.get() && is_external {
            // The graphics processor can't be used in the background, where the system still changes the size.
            self.invalidate();
            return false;
        }
        let time = time.unwrap_or_else(|| now() + period);
        let done = reactor::with(|app, shell| {
            self.wanted.set(false);
            self.urgent.set(false);
            self.idle.set(0);
            let Metrics {
                width,
                height,
                scale,
                ..
            } = *metrics;
            if width == 0 || height == 0 {
                return;
            }
            // Animations never go back, nor stand still.
            let time = time.max(self.last.get().1 + 0.5);
            self.last.set((now(), time));
            if is_external {
                let target = Target {
                    pixels: &mut [],
                    width,
                    height,
                    stride: 0,
                    format: PixelFormat::Bgra,
                    scale,
                    age: 0,
                    stale: Damage::ALL,
                    time,
                    previous: None,
                };
                let shown = app.frame(shell, self.window, target);
                if shown != Damage::NONE {
                    // Together with the first picture of the graphics processor.
                    self.screen.replace(None);
                }
                return;
            }
            let drawing = self
                .screen
                .borrow_mut()
                .as_mut()
                .and_then(|s| s.begin(width, height));
            let Some(mut drawing) = drawing else {
                // There was no memory for it. The window would stay as it is, empty at the start, until the program has something new.
                self.wanted.set(true);
                return;
            };
            let damage = app.frame(shell, self.window, drawing.target(scale, time));
            if let Some(screen) = self.screen.borrow_mut().as_mut() {
                screen.end(drawing, metrics, damage.clipped(width, height));
            }
        });
        self.schedule();
        done.is_some()
    }
}
