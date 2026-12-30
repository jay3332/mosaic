//! Programs in a terminal, from the same scene as everywhere else.
//!
//! A program implements [`App`] and calls [`run`]. The [`Shell`] calls it back with events, and asks for a frame when
//! something has changed: nothing runs while nothing happens. The interface is that of `mosaic_shell` with one window,
//! except that a [`Target`] takes a [`Scene`](mosaic_scene::Scene) in place of pixels.
//!
//! ```no_run
//! use mosaic_scene::{Host, Scene};
//! use mosaic_tui::{App, Event, Options, Shell, Target};
//!
//! /// `P` is what the program does when something happens to its views.
//! struct Window<P> {
//!     program: P,
//!     scene: Option<Scene>,
//! }
//!
//! impl<P: Host> App for Window<P> {
//!     fn start(&mut self, cx: &mut Shell) {
//!         // With these fonts, a scene is one for a terminal.
//!         let scene = Scene::new(cx.fonts());
//!         // Make the views here.
//!         self.scene = Some(scene);
//!     }
//!     fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
//!         let Some(scene) = &mut self.scene else { return false };
//!         match event {
//!             Event::Input(input) => {
//!                 let is_used = scene.input(input, &mut self.program);
//!                 cx.answer(scene.take_asks());
//!                 cx.request_frame();
//!                 is_used
//!             }
//!             Event::CloseRequested => {
//!                 cx.quit();
//!                 true
//!             }
//!         }
//!     }
//!     fn frame(&mut self, cx: &mut Shell, mut target: Target<'_>) {
//!         let Some(scene) = &mut self.scene else { return };
//!         let frame = scene.frame(target.time, &mut self.program);
//!         target.show(scene, &frame);
//!         cx.follow(&frame, target.time);
//!     }
//!     fn wake(&mut self, cx: &mut Shell) {
//!         cx.request_frame();
//!     }
//! }
//!
//! fn show(program: impl Host) -> std::io::Result<()> {
//!     mosaic_tui::run(Options::default(), Window { program, scene: None })
//! }
//! ```
//!
//! A [`Screen`] makes the bytes for a terminal, and a [`Parser`] reads what comes from one. Both can be used alone, for
//! a terminal at the other end of a connection.

mod app;
mod caps;
mod color;
mod draw;
mod grid;
mod inline;
mod input;
mod modes;
mod run;
mod screen;
mod sys;

pub use app::{App, Appearance, Event, Notice, Options, RequestId, Shell, Target, Waker};
pub use caps::{Capabilities, Graphics};
pub use color::Depth;
pub use inline::Inline;
pub use input::{Item, Missing, Mouse, Parser, Reply};
pub use run::run;
pub use screen::{CELL_HEIGHT, CELL_WIDTH, Screen, Shown, block};

/// Gives the terminal back as it was, for a program that is going to end the process at once. What it writes afterwards stays readable. Does
/// nothing if [`run`] doesn't run.
pub fn restore() {
    sys::restore();
}

/// Whether [`run`] can show some lines below the prompt to somebody, with `full_screen: false`.
pub fn can_ask() -> bool {
    Capabilities::guess(sys::var).is_some() && sys::Terminal::is_there(true)
}

/// Milliseconds on the clock of [`Shell::now`], for a program that runs in the terminal only now and then.
pub fn now() -> f64 {
    app::now()
}

/// How far the clocks on this computer are ahead of UTC at a time, both in ms. The time counts from 1970.
pub fn utc_offset(at: f64) -> f64 {
    sys::utc_offset(at)
}

/// Opens an address, as [`Shell::open_url`] does, for a program that has no picture in the terminal.
pub fn open_url(url: &str) -> bool {
    let Some(mosaic_abi::Address::Outside(url)) = mosaic_abi::Address::read(url) else {
        return false;
    };
    sys::open_url(&url.replace(' ', "%20"))
}

/// The language that the person has set for programs in the terminal, such as `en-US`.
pub fn language() -> String {
    app::language(sys::var)
}
