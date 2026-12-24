//! The probe in GNOME: its real shell, without a display. GNOME leaves title bars to programs.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use support::desk::{self, Desk};
use support::*;

/// The buttons at the end of our title bar, from its right and from the content.
const CLOSE: (f64, f64) = (-19.0, -18.0);

#[test]
fn a_window_opens_hears_its_user_and_closes() {
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome", &[1.0]) else {
        return;
    };
    let mut probe = desk.probe(&[]);
    let window = desk.find(480.0, 320.0);
    // Our title bar is above it.
    until("the title bar of a window with the focus", || {
        desk.picture(0).at(window.left + 200, window.top - 18) == [0xeb; 3]
    });
    desk::hears_its_user(&mut desk, &mut probe, window);
    // Fingers have put the pointer away.
    desk.point_in(window, 60.0, 60.0);
    // The number of lines is GNOME's.
    desk.wheel(2);
    probe.wait_for(&["Wheel", "unit: Lines, phase: Single"]);
    desk.swipe(&[5.0, 7.5]);
    probe.wait_for(&["Wheel", "y: 5.0 }, unit: Pixels, phase: Started"]);
    probe.wait_for(&["Wheel", "y: 7.5 }, unit: Pixels, phase: Moved"]);
    // Mutter doesn't pass on that the fingers are lifted, when they aren't real.
    desk.point_in(window, 480.0 + CLOSE.0, CLOSE.1);
    desk.click();
    probe.wait_for(&["CloseRequested"]);
    probe.finish();
}

#[test]
fn pictures_are_exact_at_every_scale() {
    let _alone = alone();
    if let Some(mut desk) = Desk::gnome("gnome-scales", &[1.0]) {
        desk::is_exact_at_every_scale(&mut desk);
    }
}

#[test]
fn a_window_moves_to_a_display_with_another_scale() {
    let _alone = alone();
    if let Some(mut desk) = Desk::gnome("gnome-two", &[1.0, 1.5]) {
        desk::moves_to_the_other_display(&mut desk);
    }
}
