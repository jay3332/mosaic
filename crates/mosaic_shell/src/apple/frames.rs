//! When to draw a window, and into what.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use objc2::encode::{Encode, Encoding};
use objc2::rc::Retained;
use objc2::{msg_send, sel};
use objc2_foundation::{NSObjectProtocol, NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::{CADisplayLink, CALayer};

use super::now;
use super::run_loop::Wake;
use super::surface::Screen;
use crate::app::{PixelFormat, Target};
use crate::geometry::{Damage, Metrics};
use crate::options::{Presentation, WindowId};
use crate::reactor;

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
    /// Calls the window with every picture of the display. Not there before macOS 14.
    link: RefCell<Option<Retained<CADisplayLink>>>,
    /// When the last one was drawn, and for when.
    last: Cell<(f64, f64)>,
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

    pub(super) fn set_link(&self, link: Retained<CADisplayLink>) {
        // SAFETY: a valid link. Common modes include those in which the user drags or resizes something.
        unsafe {
            link.setPaused(true);
            link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes);
        }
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
        if let Some(link) = &*self.link.borrow()
            && link.respondsToSelector(sel!(setPreferredFrameRateRange:))
        {
            // SAFETY: the method exists and has this type.
            let () =
                unsafe { msg_send![link, setPreferredFrameRateRange: Rates(60.0, most, most)] };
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
        } else {
            self.schedule();
        }
    }

    /// Ends it for good, and lets go of the window.
    pub(super) fn end(&self) {
        self.stop(true);
        if let Some(link) = self.link.take() {
            // SAFETY: a valid link.
            unsafe { link.invalidate() };
        }
    }

    fn pause(&self, on: bool) {
        if let Some(link) = &*self.link.borrow() {
            // SAFETY: a valid link.
            unsafe { link.setPaused(on) };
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

    /// The display is ready for another picture. Whether one is wanted; if not, it stops asking.
    pub(super) fn tick(&self) -> bool {
        let wanted = self.wanted.get() && !self.stopped.get();
        if !wanted {
            self.pause(true);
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
            if let Some(mut drawing) = drawing {
                let damage = app.frame(shell, self.window, drawing.target(scale, time));
                if let Some(screen) = self.screen.borrow_mut().as_mut() {
                    screen.end(drawing, metrics, damage.clipped(width, height));
                }
            }
        });
        self.schedule();
        done.is_some()
    }
}
