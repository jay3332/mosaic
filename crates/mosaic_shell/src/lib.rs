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

// Where thread locals need the help of the system, this is said of the constant ones, too.
#![cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local))]

mod app;
#[cfg(all(
    feature = "accessibility",
    any(windows, target_os = "macos", target_os = "ios", target_os = "android")
))]
mod assist;
mod clipboard;
mod event;
#[cfg(any(target_vendor = "apple", target_os = "android", test))]
mod field;
mod geometry;
#[cfg(feature = "gpu")]
pub mod gpu;
mod key;
#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;
mod menus;
mod options;
#[cfg(any(windows, target_vendor = "apple", target_os = "android"))]
mod reactor;
mod shell;

/// Only for its tests: what it does with numbers is the same everywhere.
#[cfg(all(test, not(target_os = "android")))]
#[path = "android/input.rs"]
mod android_input;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[path = "unix/mod.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod platform;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "apple/mod.rs"]
mod platform;
#[cfg(target_os = "android")]
#[path = "android/mod.rs"]
mod platform;

pub use app::{App, PixelFormat, Shift, Target};
pub use clipboard::{Content, Form, Offer};
pub use event::{
    Appearance, Button, Buttons, Drop, Event, Ime, Key, NotAwake, Notice, NotificationEvent,
    Pointer, PointerKind, PointerPhase, RequestId, Wheel, WheelPhase, WheelUnit, WindowState,
};
pub use geometry::{Damage, Insets, Metrics, Point, PxRect, Rect, Size};
pub use key::{Modifiers, NamedKey, Physical};
pub use menus::{MenuEntry, MenuItem, MenuKeys};
pub use options::{
    Cursor, Dialog, DialogKind, Edge, Icon, Notification, Options, Presentation, Purpose,
    TextInput, WindowId, WindowOptions,
};
pub use shell::{Error, RawWindow, Shell, Waker};

#[cfg(feature = "accessibility")]
pub use accesskit;
pub use mosaic_abi::{NoLocation, Place, Tap};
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

/// The time now, in ms, on the clock of [`Shell::now`]: for programs that aren't always in windows.
pub fn now() -> f64 {
    platform::now()
}

/// Gives a short tap that a finger feels: on phones, and on a Mac while a finger is on its trackpad. Elsewhere it does nothing. Must be called on the main
/// thread.
pub fn tap(tap: Tap) {
    platform::tap(tap);
}

/// The language that the person has chosen, as a BCP 47 tag, also for programs without windows. On Android only those know it.
pub fn language() -> Option<String> {
    #[cfg(target_os = "android")]
    return None;
    #[cfg(not(target_os = "android"))]
    platform::language()
}

#[cfg(target_os = "android")]
#[doc(hidden)]
pub use platform::android_start;

/// Names the program's main function for Android, where the program is a library (`crate-type = ["cdylib"]`) that the activity
/// `dev.mosaic.MosaicActivity` loads. The function sets everything up and calls [`run`], as elsewhere. On other systems this does nothing.
///
/// ```no_run
/// fn main() {
///     // mosaic_shell::run(…)
/// }
///
/// mosaic_shell::android_main!(main);
/// ```
#[macro_export]
macro_rules! android_main {
    ($main:path) => {
        #[cfg(target_os = "android")]
        const _: () = {
            fn start() {
                // It may return an error, too. That goes where errors always go, which here is nowhere: `run` writes its own to the log.
                let main: fn() -> _ = $main;
                let _ = ::std::process::Termination::report(main());
            }

            /// Called by the activity.
            #[unsafe(no_mangle)]
            extern "system" fn Java_dev_mosaic_MosaicActivity_main(
                env: *mut ::std::ffi::c_void,
                class: *mut ::std::ffi::c_void,
            ) {
                // SAFETY: the activity declares it as a static native method without arguments.
                unsafe { $crate::android_start(env, class, start) }
            }
        };
    };
}
