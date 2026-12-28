//! The one window that a program has here.

use std::cell::Cell;
#[cfg(feature = "accessibility")]
use std::cell::RefCell;
#[cfg(feature = "accessibility")]
use std::rc::Rc;

use super::State;
use super::now;
use super::text::Text;
use crate::app::{PixelFormat, Target};
#[cfg(feature = "accessibility")]
use crate::assist::{Activation, Status};
use crate::event::{Buttons, Event, WindowState};
use crate::geometry::{Damage, Metrics};
use crate::key::Modifiers;
use crate::options::{Presentation, WindowId, WindowOptions};
use crate::reactor::{self, Item};

pub(super) struct Window {
    pub(super) id: WindowId,
    presentation: Presentation,
    transparent: bool,
    pub(super) state: Cell<WindowState>,
    pub(super) text: Text,
    /// Those of the mouse or pen.
    pub(super) buttons: Cell<Buttons>,
    modifiers: Cell<Modifiers>,
    /// A frame has to be drawn.
    wanted: Cell<bool>,
    /// For when the last one was drawn.
    last: Cell<f64>,
    #[cfg(feature = "accessibility")]
    pub(super) adapter: RefCell<accesskit_android::Adapter>,
    #[cfg(feature = "accessibility")]
    pub(super) accessible: Rc<Cell<Status>>,
}

impl Window {
    pub(super) fn new(id: WindowId, options: &WindowOptions, hidden: bool) -> Self {
        Self {
            id,
            presentation: options.presentation,
            transparent: options.transparent,
            state: Cell::new(WindowState {
                maximized: false,
                fullscreen: options.fullscreen,
                hidden,
                covered: false,
            }),
            text: Text::default(),
            buttons: Cell::default(),
            modifiers: Cell::default(),
            wanted: Cell::new(true),
            last: Cell::new(f64::NEG_INFINITY),
            #[cfg(feature = "accessibility")]
            adapter: RefCell::default(),
            #[cfg(feature = "accessibility")]
            accessible: Rc::default(),
        }
    }

    pub(super) fn event(&self, event: Event) {
        reactor::post(Item::Event(self.id, event));
    }

    pub(super) fn change_state(&self, change: impl FnOnce(&mut WindowState)) {
        let mut state = self.state.get();
        change(&mut state);
        if self.state.replace(state) != state {
            self.event(Event::State(state));
        }
    }

    pub(super) fn set_modifiers(&self, new: Modifiers) {
        if self.modifiers.replace(new) != new {
            self.event(Event::Modifiers(new));
        }
    }

    pub(super) fn request_frame(&self, state: &State) {
        self.wanted.set(true);
        self.schedule(state);
    }

    /// Asks the activity for a time to draw, if a frame is wanted and somebody sees it. The surface may stay for a while when nobody does.
    pub(super) fn schedule(&self, state: &State) {
        if self.wanted.get() && !state.suspended.get() && state.surface.borrow().is_some() {
            state.activity.request_frame();
        }
    }

    /// Draws a frame if one is wanted.
    pub(super) fn on_frame(&self, state: &State, time: f64) {
        if self.wanted.get() && !state.suspended.get() {
            self.draw(state, time);
        }
    }

    /// Draws a frame that will be seen at this time.
    pub(super) fn draw(&self, state: &State, time: f64) {
        // First what the program may not know yet, such as the size.
        reactor::drain();
        let Metrics {
            width,
            height,
            scale,
            ..
        } = state.metrics.get();
        if width == 0 || height == 0 || state.surface.borrow().is_none() {
            return;
        }
        reactor::with(|app, shell| {
            self.wanted.set(false);
            // Animations never go back, nor stand still.
            let time = time.max(self.last.get() + 0.5);
            self.last.set(time);
            if self.presentation == Presentation::External {
                let target = Target {
                    pixels: &mut [],
                    width,
                    height,
                    stride: 0,
                    format: PixelFormat::Rgba,
                    scale,
                    age: 0,
                    stale: Damage::ALL,
                    time,
                    previous: None,
                };
                app.frame(shell, self.id, target);
                return;
            }
            // Taken out, because the program may do anything meanwhile.
            let mut picture = state.picture.take();
            let damage = app.frame(shell, self.id, picture.target(width, height, scale, time));
            if let Some(surface) = &*state.surface.borrow() {
                picture.show(surface, self.transparent, &damage);
            }
            state.picture.replace(picture);
        });
        self.schedule(state);
    }

    /// What was left for later.
    pub(super) fn turn(&self, state: &State) {
        // Gives the system the tree that it still waits for.
        #[cfg(feature = "accessibility")]
        if let Some(tree) = crate::assist::wanted(self.id, &self.accessible) {
            self.update_accessibility(state, tree);
        }
        #[cfg(not(feature = "accessibility"))]
        let _ = state;
    }

    /// The time to give when nobody knows when the frame will be seen.
    pub(super) fn soon(period: f64) -> f64 {
        now() + period
    }
}

#[cfg(feature = "accessibility")]
impl Window {
    pub(super) fn activation(&self) -> Activation {
        Activation {
            window: self.id,
            status: self.accessible.clone(),
        }
    }

    pub(super) fn update_accessibility(&self, state: &State, update: accesskit::TreeUpdate) {
        let events = self.adapter.borrow_mut().update_if_active(|| update);
        if let Some(events) = events {
            state.activity.raise(events);
        }
    }
}

/// Passes on what assistive programs want.
#[cfg(feature = "accessibility")]
pub(super) struct Actions(pub(super) WindowId);

#[cfg(feature = "accessibility")]
impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        // Not now, because the adapter is in use.
        reactor::queue(Item::Event(self.0, Event::Accessibility(Box::new(request))));
    }
}
