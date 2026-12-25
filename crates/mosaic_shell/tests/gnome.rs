//! The probe in GNOME: its real shell, without a display. GNOME leaves title bars to programs.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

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

#[test]
fn a_display_goes_away_and_comes_back() {
    let _alone = alone();
    if let Some(mut desk) = Desk::gnome("gnome-off", &[1.0, 1.5]) {
        desk::survives_without_its_display(&mut desk);
    }
}

#[test]
fn a_window_fills_the_screen_and_hides() {
    let _alone = alone();
    if let Some(mut desk) = Desk::gnome("gnome-states", &[1.0]) {
        // The bar of the screen and ours.
        desk::fills_the_screen_and_hides(&mut desk, 32.0 + 36.0);
    }
}

#[test]
fn half_of_the_screen_has_one_edge_to_drag() {
    const CONTROL: u32 = 29;
    const M: u32 = 50;
    const SUPER: u32 = 125;
    const ARROW_LEFT: u32 = 105;
    const ARROW_DOWN: u32 = 108;
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome-half", &[1.0]) else {
        return;
    };
    let mut probe = desk.probe(&[]);
    desk.find(480.0, 320.0);
    desk.chord(SUPER, ARROW_LEFT);
    let height = f64::from(desk::SCREEN.1) - 32.0 - 36.0;
    let half = desk.find(960.0, height);
    assert_eq!((half.left, half.top), (0, 68));
    desk.drag((963.0, 600.0), (1063.0, 600.0));
    assert_eq!(desk.find(1060.0, height), half);
    // The others have no shadow, and no pointer that promises something.
    let image = desk.picture(0);
    assert_eq!(image.at(0, 40), [0xeb; 3], "the corner isn't round");
    desk.chord(SUPER, ARROW_DOWN);
    // From 50 on GNOME leaves every window in the corner.
    desk.find(480.0, 320.0);
    // It isn't maximized, so the probe's key makes it that.
    desk.chord(SUPER, ARROW_LEFT);
    desk.find(960.0, height);
    probe.forget();
    desk.chord(CONTROL, M);
    probe.wait_for(&["State", "maximized: true"]);
}

#[test]
fn a_window_fits_on_a_small_display() {
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome-small", &[2.0]) else {
        return;
    };
    let display = desk.displays[0];
    let height = display.height - 32.0 - 36.0;
    let wide = desk.probe(&[("PROBE_SIZE", "1900x300")]);
    let place = desk.find(display.width, 300.0);
    assert!(place.left == 0 && place.top >= 68 * 2);
    drop(wide);
    let mut high = desk.probe(&[("PROBE_SIZE", "300x2000")]);
    desk.find(300.0, height);
    // Its buttons can be reached.
    let place = desk.find(300.0, height);
    desk.point_in(place, 300.0 + CLOSE.0, CLOSE.1);
    desk.click();
    high.wait_for(&["CloseRequested"]);
}

#[test]
fn preferences_come_without_a_portal() {
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome-dconf", &[1.0]) else {
        return;
    };
    let service = Path::new("/usr/libexec/dconf-service");
    if !service.exists() || !installed(&["gdbus", "gsettings"]) {
        skipped(format_args!("no {}", service.display()));
        return;
    }
    let with_dconf = |mut command: Command| {
        command.env("GSETTINGS_BACKEND", "dconf");
        command
    };
    let mut command = desk.command(service);
    desk.run(&mut command);
    // Without it settings are lost, and nobody says so.
    let mut wait = desk.command("gdbus");
    output(wait.args(["wait", "--session", "--timeout", "20", "ca.desrt.dconf"]));
    let set = |desk: &Desk, group: &str, key: &str, value: &str| {
        let mut command = with_dconf(desk.command("gsettings"));
        output(command.args(["set", &format!("org.gnome.desktop.{group}"), key, value]));
    };
    set(&desk, "interface", "color-scheme", "prefer-dark");
    set(&desk, "wm.preferences", "button-layout", "close:");
    let mut probe = Probe::start(with_dconf(desk.command(probe_path(""))), &[]);
    // It doesn't wait for them with its first picture.
    probe.wait_for(&["appearance", "dark: true"]);
    let window = desk.find(480.0, 320.0);
    until("the button is there", || {
        buttons(&mut desk, window, 480) == "x....."
    });
    set(&desk, "a11y.interface", "high-contrast", "true");
    probe.wait_for(&["appearance", "dark: true", "high_contrast: true"]);
    set(&desk, "interface", "color-scheme", "default");
    probe.wait_for(&["appearance", "dark: false", "high_contrast: true"]);
    set(&desk, "interface", "text-scaling-factor", "1.25");
    probe.wait_for(&["appearance", "text_scale: 1.25"]);
    // GNOME has it from 47 on.
    let mut keys = desk.command("gsettings");
    if output(keys.args(["list-keys", "org.gnome.desktop.interface"])).contains("accent-color") {
        set(&desk, "interface", "accent-color", "purple");
        probe.wait_for(&["appearance", "accent: Some([145, 65, 172])"]);
    }
    set(&desk, "wm.preferences", "button-layout", ":minimize,close");
    until("the buttons are on the other side", || {
        buttons(&mut desk, window, 480) == "....xx"
    });
}

#[test]
fn fingers_use_the_title_bar() {
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome-fingers", &[1.0]) else {
        return;
    };
    let mut probe = desk.probe(&[]);
    let window = desk.find(480.0, 320.0);
    let from = desk.global(window, 200.0, -18.0);
    desk.finger(1, Some(from));
    for step in 1..=8 {
        let by = f64::from(step) * 25.0;
        desk.finger(1, Some((from.0 + by, from.1 + by)));
    }
    desk.finger(1, None);
    let moved = desk.find(480.0, 320.0);
    assert_eq!(
        (moved.left, moved.top),
        (window.left + 200, window.top + 200)
    );
    let close = desk.global(moved, 480.0 + CLOSE.0, CLOSE.1);
    desk.finger(1, Some(close));
    desk.finger(1, Some((close.0 - 200.0, close.1)));
    desk.finger(1, None);
    desk.finger(1, Some(close));
    desk.finger(1, None);
    let line = probe.wait_for(&["CloseRequested"]);
    let lines = probe.finish();
    let requests = lines.iter().filter(|l| **l == line).count();
    assert_eq!(requests, 1);
    assert!(!lines.iter().any(|l| l.contains("Pointer(")), "{lines:?}");
}

#[test]
fn programs_of_x11_work_too() {
    let _alone = alone();
    if let Some(mut desk) = Desk::gnome("gnome-x11", &[1.0]) {
        desk::x11_works(&mut desk, 1.0);
    }
}

#[test]
fn the_pointer_has_the_size_of_the_desktop() {
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome-pointer", &[1.0]) else {
        return;
    };
    const INTERFACE: &str = "org.gnome.desktop.interface";
    let mut portal = desk.portal(&[
        &format!("{INTERFACE} cursor-theme 'Adwaita'"),
        &format!("{INTERFACE} cursor-size 24"),
    ]);
    let _probe = desk.probe(&[]);
    let look = |desk: &mut Desk, scale: f64, wanted: f64| {
        desk.set_scales(&[scale]);
        let window = desk.find(480.0, 320.0);
        // The upper part of the pattern has no color that is nearly black.
        desk.point_in(window, 200.0, 60.0);
        let mut height = 0;
        until("the pointer has the right size", || {
            height = desk.shape_of_pointer().size().1;
            wanted == 0.0 || (height as f64 / wanted - 1.0).abs() < 0.13
        });
        height as f64
    };
    let usual = look(&mut desk, 1.0, 0.0);
    look(&mut desk, 1.25, usual * 1.25);
    look(&mut desk, 1.5, usual * 1.5);
    portal.tell(&format!("set {INTERFACE} cursor-size 32"));
    // From 48 on GNOME draws the usual shapes itself.
    output(
        desk.command("gsettings")
            .args(["set", INTERFACE, "cursor-size", "32"]),
    );
    look(&mut desk, 1.0, usual * 32.0 / 24.0);
    look(&mut desk, 1.25, usual * 1.25 * 32.0 / 24.0);
}

/// Clicks at this place in what GNOME shows of a notification, from the middle of the upper edge of the screen.
fn click_banner(desk: &mut Desk, x: f64, y: f64) {
    // It comes a moment after GNOME has said that it has it.
    std::thread::sleep(Duration::from_millis(700));
    desk.picture(0).keep("notification");
    desk.point(960.0 + x, y);
    desk.click();
}

#[test]
fn notifications_are_clicked_and_bring_the_window_to_the_front() {
    let _alone = alone();
    let Some(mut desk) = Desk::gnome("gnome-notes", &[1.0]) else {
        return;
    };
    if !desk.show_notifications() {
        return;
    }
    let mut c = desk.command("dbus-monitor"); c.arg("--session"); desk.run(&mut c);
    // GNOME has one of its own for users who are root, which mustn't come first.
    let settings = desk.folder.join("config/glib-2.0/settings/keyfile");
    let text = std::fs::read_to_string(&settings).unwrap();
    std::fs::write(settings, text.replace("banners=false", "banners=true")).unwrap();
    // Before version 50, only an installed program gets what lets its window have the focus.
    let programs = desk.folder.join("data/applications");
    std::fs::create_dir_all(&programs).unwrap();
    let entry = "[Desktop Entry]\nType=Application\nName=Probe\nExec=true\n";
    std::fs::write(programs.join("org.mosaic.Probe.desktop"), entry).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let mut probe = desk.probe(&[("PROBE_TOLD", "1"),("WAYLAND_DEBUG","1")]);
    probe.wait_for(&["Focus(true)"]);
    let mut other = desk.probe(&[("PROBE_SIZE", "300x200")]);
    other.wait_for(&["Focus(true)"]);
    probe.wait_for(&["Focus(false)"]);
    probe.tell("notify Hello|<b>bold</b> & &lt;more|Yes|No");
    probe.wait_for(&["RequestId(1), Shown"]);
    click_banner(&mut desk, 0.0, 90.0);
    probe.wait_for(&["notice Notification(RequestId(1), Clicked)"]);
    probe.wait_for(&["Focus(true)"]);
    // The arrow shows the buttons.
    probe.tell("notify Second||Yes|No");
    probe.wait_for(&["RequestId(2), Shown"]);
    click_banner(&mut desk, 188.0, 58.0);
    click_banner(&mut desk, 150.0, 140.0);
    probe.wait_for(&["notice Notification(RequestId(2), Action(1))"]);
    // The cross closes it.
    probe.tell("notify Third|text");
    probe.wait_for(&["RequestId(3), Shown"]);
    click_banner(&mut desk, 226.0, 58.0);
    probe.wait_for(&["notice Notification(RequestId(3), Closed)"]);
    // One that the program takes away is gone from the screen.
    probe.tell("notify Fourth|");
    probe.wait_for(&["RequestId(4), Shown"]);
    probe.tell("withdraw 4");
    click_banner(&mut desk, 0.0, 90.0);
    let half = Duration::from_millis(500);
    assert_eq!(probe.wait(&["notice"], half), None);
}
