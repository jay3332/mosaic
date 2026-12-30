//! macOS and iOS: what both have in common, which is Core Foundation, Core Animation and the clock.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as system;

#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios as system;

mod frames;
mod keys;
mod location;
mod notes;
mod run_loop;
mod surface;
mod types;

use objc2_foundation::{NSLocale, NSRange};

pub(crate) use location::{ask_location, locate};
pub(crate) use notes::{
    hear_places, plan_notification, show_notification, withdraw_notification, withdraw_planned,
};
pub(crate) use run_loop::Wake;
#[cfg(target_os = "macos")]
pub(crate) use system::set_menus;
pub(crate) use system::{
    Native, clipboard_forms, keep_awake, offer_clipboard, read_clipboard_as, run, tap,
    watch_session,
};

/// Not found, for positions and ranges.
const NOWHERE: usize = isize::MAX as usize;

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {
    fn CACurrentMediaTime() -> f64;
}

/// Milliseconds on the clock that events and display links use, too.
pub(crate) fn now() -> f64 {
    // SAFETY: no arguments.
    unsafe { CACurrentMediaTime() * 1000.0 }
}

/// The user's first language.
pub(crate) fn language() -> Option<String> {
    // SAFETY: a plain query.
    let languages = unsafe { NSLocale::preferredLanguages() };
    languages.first().map(|l| l.to_string())
}

/// A range that exists.
fn some_range(range: NSRange) -> Option<std::ops::Range<usize>> {
    (range.location < NOWHERE).then(|| range.location..range.location.saturating_add(range.length))
}

/// Passes on what assistive programs want.
#[cfg(feature = "accessibility")]
struct Actions {
    window: crate::options::WindowId,
    wake: std::sync::Arc<Wake>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        // Not now, because the adapter is in use.
        let event = crate::event::Event::Accessibility(Box::new(request));
        crate::reactor::queue(crate::reactor::Item::Event(self.window, event));
        self.wake.post();
    }
}
