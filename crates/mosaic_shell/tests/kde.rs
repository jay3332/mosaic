//! The probe in KDE: its real KWin, without a display. KWin draws title bars.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use support::desk::{self, Desk};
use support::*;

/// The buttons at the end of the title bar, from its right and from the content.
const CLOSE: (f64, f64) = (-18.0, -18.0);

#[test]
fn a_window_opens_hears_its_user_and_closes() {
    let _alone = alone();
    let Some(mut desk) = Desk::kde("kde", &[1.0]) else {
        return;
    };
    let mut probe = desk.probe(&[]);
    let window = desk.find(480.0, 320.0);
    desk::hears_its_user(&mut desk, &mut probe, window);
    desk.point_in(window, 480.0 + CLOSE.0, CLOSE.1);
    desk.click();
    probe.wait_for(&["CloseRequested"]);
    probe.finish();
}

#[test]
fn pictures_are_exact_at_every_scale() {
    let _alone = alone();
    if let Some(mut desk) = Desk::kde("kde-scales", &[1.0]) {
        desk::is_exact_at_every_scale(&mut desk);
    }
}

#[test]
fn a_window_moves_to_a_display_with_another_scale() {
    let _alone = alone();
    if let Some(mut desk) = Desk::kde("kde-two", &[1.0, 1.5]) {
        desk::moves_to_the_other_display(&mut desk);
    }
}
