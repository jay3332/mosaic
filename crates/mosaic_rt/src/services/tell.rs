//! Messages of the system: `notifications.ask` and `notifications.show`. For another thread, because services of the system may take a while.

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[path = "tell/bus.rs"]
mod system;
#[cfg(windows)]
#[path = "tell/windows.rs"]
mod system;
#[cfg(target_os = "android")]
use super::android as system;
#[cfg(target_vendor = "apple")]
use super::apple as system;

#[cfg(target_family = "wasm")]
use crate::front::web as system;

/// Lets the user send this to someone, and answers the operation then. False if the system has nothing for it.
#[cfg(feature = "desktop")]
pub(crate) fn share(ticket: crate::ops::Ticket, title: &str, text: &str, url: &str) -> bool {
    #[cfg(any(target_vendor = "apple", target_os = "android"))]
    return system::share(ticket, title, text, url);
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    {
        let _ = (ticket, title, text, url);
        false
    }
}

/// Asks the user whether messages may be shown, where the system wants that.
#[cfg_attr(not(any(feature = "desktop", feature = "terminal")), allow(dead_code))]
pub(crate) fn ask() -> bool {
    #[cfg(any(target_vendor = "apple", target_os = "android"))]
    return system::ask();
    #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
    true
}

/// Shows a message of a program in a terminal. False if nobody will see it. Windows have `Shell::show_notification`.
#[cfg_attr(not(feature = "terminal"), allow(dead_code))]
pub(crate) fn notify(app: &str, title: &str, text: &str) -> bool {
    system::notify(app, title, text)
}
