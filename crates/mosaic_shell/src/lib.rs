//! Windows, input and presentation for a program that draws its own pixels, on Linux (Wayland and X11), Windows, macOS, iOS and Android.
//!
//! A program implements [`App`] and calls [`run`]. The [`Shell`] calls it back with events, and asks for a frame when the display is ready for one:
//! nothing runs while nothing happens. Frames are drawn into a [`Target`], whose old content is described precisely enough that only what changed
//! has to be painted; or with a GPU, into [`Shell::raw_window`].
//!
//! ```no_run
//! use mosaic_shell::{App, Damage, Event, Options, Shell, Target, WindowId, WindowOptions};
//!
//! struct Blue;
//!
//! impl App for Blue {
//!     fn start(&mut self, cx: &mut Shell) {
//!         cx.open_window(WindowOptions { title: "Blue".into(), ..WindowOptions::default() }).unwrap();
//!     }
//!     fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event) {
//!         if event == Event::CloseRequested {
//!             cx.close_window(window);
//!         }
//!     }
//!     fn frame(&mut self, _: &mut Shell, _: WindowId, target: Target<'_>) -> Damage {
//!         target.pixels.fill(0xff20_60ff);
//!         Damage::ALL
//!     }
//! }
//!
//! mosaic_shell::run(Options::default(), Blue).unwrap();
//! ```
//!
//! All sizes and positions are in logical pixels, except in [`Target`], [`Damage`] and [`Metrics`], which say so.

mod app;
mod event;
mod geometry;
mod key;
mod options;
mod shell;

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[path = "unix/mod.rs"]
mod platform;

pub use app::{App, PixelFormat, Target};
pub use event::{
    Appearance, Button, Buttons, Drop, Event, Ime, Key, Notice, Pointer, PointerKind, PointerPhase, RequestId, Wheel,
    WheelPhase, WheelUnit, WindowState,
};
pub use geometry::{Damage, Insets, Metrics, Point, PxRect, Rect, Size};
pub use key::{Modifiers, NamedKey, Physical};
pub use options::{
    Cursor, Dialog, DialogKind, Edge, Icon, Options, Presentation, Purpose, TextInput, WindowId, WindowOptions,
};
pub use shell::{Error, RawWindow, Shell, Waker};

#[cfg(feature = "accessibility")]
pub use accesskit;
pub use raw_window_handle;

/// Runs a program until its last window is closed or it asks to end. Must be called on the main thread.
///
/// On iOS it never returns, because the system ends programs. On Android it returns at once, and the program goes on when the system calls it.
///
/// # Errors
/// When there is no display, or the connection to it breaks.
pub fn run(options: Options, app: impl App + 'static) -> Result<(), Error> {
    platform::run(options, Box::new(app))
}
