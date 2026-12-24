//! The probe in GNOME: its real shell, without a display. GNOME leaves title bars to programs.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use support::desk::{self, Desk, Found, LEFT, MIDDLE, RIGHT};
use support::*;

/// The buttons at the end of our title bar, from its right and from the content.
const CLOSE: (f64, f64) = (-19.0, -18.0);
/// The number of buttons of a title bar in a window this wide that show something at these places: the first and last three, from the left.
fn buttons(desk: &mut Desk, window: Found, width: usize) -> String {
    let image = desk.picture(window.display);
    let places = [19, 53, 87, width - 87, width - 53, width - 19];
    let has_ink = |middle: &usize| {
        let (left, top) = (window.left + middle - 6, window.top - 24);
        let back = image.at(left, window.top - 34);
        let differs = |x, y| image.at(left + x, top + y)[0].abs_diff(back[0]) > 60;
        (0..12).any(|y| (0..12).any(|x| differs(x, y)))
    };
    places
        .iter()
        .map(|p| if has_ink(p) { 'x' } else { '.' })
        .collect()
}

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

#[test]
fn title_bars_are_as_the_user_wants_them() {
    const PREFERENCES: &str = "org.gnome.desktop.wm.preferences";
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome-bar", &[1.0]) else {
        return;
    };
    let mut portal = desk.portal(&[
        "org.freedesktop.appearance color-scheme uint32 0",
        &format!("{PREFERENCES} button-layout 'appmenu:close'"),
    ]);
    let mut probe = desk.probe(&[]);
    let window = desk.find(480.0, 320.0);
    let has = |desk: &mut Desk, wanted| {
        until(wanted, || buttons(desk, window, 480) == wanted);
    };
    has(&mut desk, ".....x");
    let mut prefers = |what: &str| portal.tell(&format!("set {PREFERENCES} {what}"));
    prefers("button-layout 'close,maximize:minimize'");
    has(&mut desk, "xx...x");
    // The title gives way to them.
    let title = |desk: &mut Desk| {
        let image = desk.picture(0);
        let dark = |x: &usize| image.at(window.left + x, window.top - 18) == [0; 3];
        let columns: Vec<_> = (100..380).filter(dark).collect();
        (columns[0], columns[columns.len() - 1] + 1)
    };
    let (from, to) = title(&mut desk);
    assert_eq!(from + to, 480, "in the middle");
    prefers("button-layout 'close,minimize,maximize:'");
    has(&mut desk, "xxx...");
    assert_eq!(title(&mut desk), (from, to));
    // Whoever moves away before letting go has changed their mind.
    desk.point_in(window, 19.0, -18.0);
    desk.button(LEFT, true);
    desk.point_in(window, 19.0, 100.0);
    desk.button(LEFT, false);
    desk.point_in(window, 300.0, -18.0);
    let time = "org.gnome.desktop.peripherals.mouse double-click";
    prefers("action-double-click-titlebar 'none'");
    desk.click();
    desk.click();
    prefers("action-double-click-titlebar 'toggle-maximize'");
    prefers("action-middle-click-titlebar 'toggle-maximize'");
    portal.tell(&format!("set {time} 1"));
    // The probe hears of the last one when the others are there, too.
    portal.tell("set org.freedesktop.appearance contrast uint32 1");
    probe.wait_for(&["appearance", "high_contrast: true"]);
    desk.click();
    desk.click();
    let quiet = probe.lines();
    let calm = |l: &String| !l.contains("CloseRequested") && !l.contains("maximized: true");
    assert!(quiet.iter().all(calm), "{quiet:?}");
    portal.tell(&format!("set {time} 500"));
    portal.tell("set org.freedesktop.appearance contrast uint32 0");
    probe.wait_for(&["appearance", "high_contrast: false"]);
    desk.button(MIDDLE, true);
    desk.button(MIDDLE, false);
    probe.wait_for(&["State", "maximized: true"]);
    // The first pixel of the screen is a part of the button there.
    let height = f64::from(desk::SCREEN.1) - 32.0 - 36.0;
    let large = desk.find(f64::from(desk::SCREEN.0), height);
    desk.point_in(large, 500.0, -36.0);
    desk.click();
    desk.click();
    probe.wait_for(&["State", "maximized: false"]);
    let window = desk.find(480.0, 320.0);
    desk.point_in(window, 300.0, -18.0);
    probe.forget();
    desk.button(RIGHT, true);
    desk.button(RIGHT, false);
    probe.wait_for(&["Focus(false)"]);
    const ESCAPE: u32 = 1;
    desk.tap(ESCAPE);
    probe.wait_for(&["Focus(true)"]);
    desk.point_in(window, 19.0, -18.0);
    desk.click();
    // Only what a window has pressed is released in it.
    let lines = probe.finish();
    assert!(!lines.iter().any(|l| l.contains("Key(")), "{lines:?}");
}

#[test]
fn edges_and_corners_resize_a_window() {
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome-edges", &[1.0]) else {
        return;
    };
    let mut probe = desk.probe(&[]);
    let mut size = (480.0, 320.0);
    let mut window = desk.find(size.0, size.1);
    // In the shadow, from the middle: which edge, and how the pointer looks there.
    let mut looks = Vec::new();
    for (x, y) in [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ] {
        let place = |at: i32, size: f64, before: f64| match at {
            -1 => -before - 4.0,
            0 => size / 2.0,
            _ => size + 3.0,
        };
        let from = desk.global(window, place(x, size.0, 0.0), place(y, size.1, 36.0));
        desk.point(from.0, from.1);
        looks.push(desk.shape_of_pointer());
        // Outwards, but not below the bar of the screen, and a little to the side, which only matters at corners.
        let by = (f64::from(x) * 24.0, f64::from(y) * 8.0);
        let side = |at: i32| if at == 0 { 10.0 } else { 0.0 };
        desk.drag(from, (from.0 + by.0 + side(x), from.1 + by.1 + side(y)));
        size = (size.0 + by.0.abs(), size.1 + by.1.abs());
        let new = desk.find(size.0, size.1);
        let moved = |old: usize, at: i32, by: f64| old - if at < 0 { -by as usize } else { 0 };
        let wanted = (moved(window.left, x, by.0), moved(window.top, y, by.1));
        assert_eq!((new.left, new.top), wanted, "{x}, {y}");
        window = new;
    }
    for (i, a) in looks.iter().enumerate() {
        for (j, b) in looks.iter().enumerate() {
            // Opposite edges have the same.
            assert_eq!(a.is_like(b), i == j || i + j == 7, "{i}, {j}: {a:?}\n{b:?}");
        }
    }
    // There is a least width, and the other edge stays where it is.
    let right = window.left + size.0 as usize;
    let from = desk.global(window, -4.0, 100.0);
    probe.forget();
    desk.drag(from, (from.0 + 700.0, from.1));
    let line = probe.wait_for(&["Resized", "width: 130.0"]);
    let narrow = desk.find(130.0, size.1);
    assert_eq!(narrow.left + 130, right, "{line}");
    desk.point_in(narrow, 130.0 + CLOSE.0, CLOSE.1);
    desk.click();
    probe.finish();
}
