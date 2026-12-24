//! On a Mac, text has to look as Core Text shows it. The fonts for that are only there, so elsewhere nothing is tested.
//! The example `core_text` prints what differs.
//!
//! This is a program of its own, because Core Text only takes the languages of the user from the start of a process.

#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "core_text/check.rs"]
mod check;

fn main() {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    check::run();
}
