//! What Wayland servers do in rare moments, played by one that the tests are.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use std::time::Duration;

use support::wayland_server::*;
use support::*;

const A: u32 = 30;

// Numbers of requests.
/// `wl_seat.get_keyboard`
const KEYBOARD: u16 = 1;
/// `wl_pointer.set_cursor`
const CURSOR: u16 = 0;
/// `wl_data_device.set_selection`
const SELECTION: u16 = 1;
/// `xdg_toplevel.set_max_size`
const MAX: u16 = 7;
/// `xdg_toplevel.set_min_size`
const MIN: u16 = 8;
/// `xdg_surface.set_window_geometry`
const GEOMETRY: u16 = 3;

#[test]
fn a_key_is_heard() {
    let _alone = alone();
    let server = Server::start("rare-key");
    let mut probe = server.probe(&[]);
    let keyboard = server.keyboard_enters();
    probe.wait_for(&["Focus(true)"]);
    server.press(keyboard, A, true, 0);
    probe.wait_for(&["physical: KeyA", "pressed: true"]);
    probe.wait_for(&["physical: KeyA", "repeat: true"]);
    server.press(keyboard, A, false, 0);
    probe.wait_for(&["physical: KeyA", "pressed: false"]);
    assert_eq!(probe.wait(&["KeyA"], Duration::from_millis(400)), None);
}

/// Servers end programs whose smallest size is larger than their largest.
#[test]
fn limits_never_contradict_each_other() {
    let _alone = alone();
    let mut server = Server::start("rare-limits");
    let mut probe = server.probe(&[("PROBE_TOLD", "1")]);
    for (limits, min, max) in [
        // Our title bar is 36 high.
        ("300x300 200x400", [300, 336], [300, 436]),
        ("100x100 200x50", [130, 136], [200, 136]),
        ("1x1 0x0", [130, 37], [130, 37]),
        ("x 300x200", [130, 37], [300, 236]),
        ("300x200 x", [300, 236], [0, 0]),
    ] {
        server.forget();
        probe.tell(&format!("limits {limits}"));
        assert_eq!(server.wait_for("xdg_toplevel", MIN).words, min, "{limits}");
        assert_eq!(server.wait_for("xdg_toplevel", MAX).words, max, "{limits}");
    }
}

#[test]
fn a_window_may_have_less_space_than_its_title_bar() {
    let _alone = alone();
    let mut server = Server::start("rare-low");
    let mut probe = server.probe(&[]);
    const TILED: [u32; 4] = [5, 6, 7, 8];
    server.forget();
    server.configure(300, 20, &TILED);
    probe.wait_for(&["Resized", "width: 300.0, height: 1.0"]);
    let words = server.wait_for("xdg_surface", GEOMETRY).words;
    assert_eq!(words, [0, -36i32 as u32, 300, 37]);
}

/// Some servers name a new seat before they take the old one away, as when a person logs in at another place.
#[test]
fn another_seat_takes_the_place_of_the_first() {
    let _alone = alone();
    let mut server = Server::start("rare-seat");
    let mut probe = server.probe(&[]);
    server.announce("wl_seat", 5);
    server.wait_for("wl_seat", KEYBOARD);
    // The first one is the last that was offered at first.
    server.withdraw(6);
    server.wait_for("wl_seat", KEYBOARD);
    let keyboard = server.keyboard_enters();
    probe.wait_for(&["Focus(true)"]);
    server.press(keyboard, A, true, 0);
    probe.wait_for(&["physical: KeyA", "pressed: true"]);
}

/// Nobody has said that the keyboard has left the first window.
#[test]
fn a_held_key_ends_with_its_window() {
    let _alone = alone();
    let server = Server::start("rare-enter");
    let mut probe = server.probe(&[]);
    let keyboard = server.keyboard_enters();
    server.press(keyboard, A, true, 0);
    probe.wait_for(&["physical: KeyA", "repeat: true"]);
    server.keyboard_enters();
    std::thread::sleep(Duration::from_millis(100));
    probe.forget();
    assert_eq!(probe.wait(&["KeyA"], Duration::from_millis(500)), None);
}

/// Each has an open file here, and a program can only have about a thousand.
#[test]
fn those_who_never_read_a_copy_are_forgotten() {
    let _alone = alone();
    let mut server = Server::start("rare-readers");
    let mut probe = server.probe(&[("PROBE_TOLD", "1")]);
    let keyboard = server.keyboard_enters();
    server.press(keyboard, A, true, 0);
    // More than fits into a pipe.
    let text = "0123456789".repeat(20_000);
    probe.tell(&format!("copy {text}"));
    let source = server.wait_for("wl_data_device", SELECTION).words[0];
    let mut pipes = Vec::new();
    for _ in 0..300 {
        let (ours, theirs) = std::io::pipe().unwrap();
        server.send_file(source, 1, &[Text("text/plain")], theirs);
        pipes.push(ours);
    }
    let mut last = String::new();
    std::io::Read::read_to_string(&mut pipes.pop().unwrap(), &mut last).unwrap();
    assert_eq!(last.len(), text.len());
    let files = std::fs::read_dir(format!("/proc/{}/fd", probe.child.id())).unwrap();
    let count = files.count();
    assert!(count < 100, "{count} files are open");
}

/// Themes of pointers can inherit from others. Older versions of the system's library follow a circle until the stack is full.
#[test]
fn pointers_that_inherit_from_each_other_are_not_used() {
    let _alone = alone();
    let folder = Folder::new("rare-themes");
    let write = |theme: &str, inherits: &str| {
        std::fs::create_dir(folder.join(theme)).unwrap();
        let text = format!("[Icon Theme]\nInherits = {inherits}\n");
        std::fs::write(folder.join(theme).join("index.theme"), text).unwrap();
    };
    let point = |theme: &str| {
        let server = Server::start("rare-pointer");
        let path = folder.0.to_str().unwrap();
        let mut probe = server.probe(&[("XCURSOR_PATH", path), ("XCURSOR_THEME", theme)]);
        server.pointer_enters(server.window(), 50.0, 60.0);
        probe.wait_for(&["Pointer", "x: 50.0"]);
        server.pointer_enters(server.window(), 60.0, 70.0);
        probe.wait_for(&["Pointer", "x: 60.0"]);
        server
    };
    write("one", "two");
    write("two", "other, one");
    // The library has a few pictures itself.
    assert_ne!(point("one").wait_for("wl_pointer", CURSOR).words[1], 0);
    // It takes this one when another has no pictures.
    write("default", "default");
    point("missing");
}
