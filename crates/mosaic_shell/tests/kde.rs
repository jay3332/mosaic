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

#[test]
fn a_display_goes_away_and_comes_back() {
    let _alone = alone();
    if let Some(mut desk) = Desk::kde("kde-off", &[1.0, 1.5]) {
        desk::survives_without_its_display(&mut desk);
    }
}

#[test]
fn a_window_fills_the_screen_and_hides() {
    let _alone = alone();
    if let Some(mut desk) = Desk::kde("kde-states", &[1.0]) {
        desk::fills_the_screen_and_hides(&mut desk, 36.0);
    }
}

#[test]
fn programs_of_x11_work_too() {
    let _alone = alone();
    if !installed(&["Xwayland", "xrdb"]) {
        return;
    }
    if let Some(mut desk) = Desk::kde_with("kde-x11", &[1.5], Some(1.5)) {
        desk::x11_works(&mut desk, 1.5);
    }
}

#[test]
fn our_own_title_bar_works_and_colors_come_from_files() {
    let _alone = alone();
    let Some(mut desk) = Desk::kde("kde-own", &[1.0]) else {
        return;
    };
    let mut probe = desk.probe(&[("MOSAIC_TITLE_BAR", "own")]);
    let window = desk.find(480.0, 320.0);
    let bar = |desk: &mut Desk| desk.picture(0).at(window.left + 100, window.top - 18);
    until("a light title bar", || bar(&mut desk) == [0xeb; 3]);
    let file = desk.folder.join("config/kdeglobals");
    let dark = "[Colors:Window]\nBackgroundNormal=42,46,50\n[KDE]\nAnimationDurationFactor=1\n\
                [Colors:Selection]\nBackgroundNormal=61,174,233\n[General]\nfont=Noto Sans,12,-1,5,50,0,0,0,0,0\n";
    std::fs::write(file, dark).unwrap();
    // As KDE's settings do it.
    output(desk.command("dbus-send").args([
        "--session",
        "--type=signal",
        "/kdeglobals",
        "org.kde.kconfig.notify.ConfigChanged",
    ]));
    probe.wait_for(&[
        "appearance",
        "dark: true, reduced_motion: false",
        "accent: Some([61, 174, 233]), text_scale: 1.2",
    ]);
    until("a dark title bar", || bar(&mut desk) == [0x30; 3]);
    let from = desk.global(window, 484.0, 100.0);
    desk.drag(from, (from.0 + 40.0, from.1));
    let wide = desk.find(520.0, 320.0);
    assert_eq!(wide, window);
    // Twice on the title bar.
    desk.point_in(window, 200.0, -18.0);
    desk.click();
    desk.click();
    probe.wait_for(&["State", "maximized: true"]);
    let (width, height) = (f64::from(desk::SCREEN.0), f64::from(desk::SCREEN.1));
    let large = desk.find(width, height - 36.0);
    desk.point_in(large, width - 53.0, -18.0);
    desk.click();
    probe.wait_for(&["State", "maximized: false"]);
    assert_eq!(desk.find(520.0, 320.0), window);
    desk.point_in(window, 520.0 - 19.0, -18.0);
    desk.click();
    probe.finish();
}
