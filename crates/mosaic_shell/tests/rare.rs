//! What Wayland servers do in rare moments, played by one that the tests are.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use std::time::Duration;

use support::wayland_server::*;
use support::*;

const A: u32 = 30;
const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

// Numbers of requests.
/// `xdg_activation_token_v1.set_serial`
const SERIAL: u16 = 0;
/// `wl_seat.get_keyboard`
const KEYBOARD: u16 = 1;
/// `wl_pointer.set_cursor`
const CURSOR: u16 = 0;
/// `wl_data_offer.accept`
const ACCEPT: u16 = 0;
/// `wl_data_device.set_selection`
const SELECTION: u16 = 1;
/// `xdg_toplevel.show_window_menu`
const MENU: u16 = 4;
/// `xdg_toplevel.set_max_size`
const MAX: u16 = 7;
/// `xdg_toplevel.set_min_size`
const MIN: u16 = 8;
/// `xdg_toplevel.set_maximized`
const MAXIMIZE: u16 = 9;
/// `xdg_toplevel.set_minimized`
const MINIMIZE: u16 = 13;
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

/// Nobody said a size here, and this server says how much room there is.
#[test]
fn a_window_without_a_size_fits_on_the_screen() {
    let _alone = alone();
    let mut server = Server::start("rare-usual");
    let _probe = server.probe(&[("PROBE_SIZE", "usual")]);
    let words = server.wait_for("xdg_surface", GEOMETRY).words;
    assert_eq!(words, [0, -36i32 as u32, 1024, 738]);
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

/// Most programs have no use for what is selected with the mouse, so they don't even connect to the protocol for it.
#[test]
fn what_is_selected_is_only_for_programs_that_ask() {
    const PROTOCOL: &str = "zwp_primary_selection_device_manager_v1";
    const DEVICE: &str = "zwp_primary_selection_device_v1";
    const SOURCE: &str = "zwp_primary_selection_source_v1";
    const OFFER: &str = "zwp_primary_selection_offer_v1";
    let _alone = alone();
    let begin = |variables: &[(&str, &str)]| {
        let server = Server::start_with("rare-primary", &[(PROTOCOL, 1)]);
        let probe = server.probe(variables);
        let keyboard = server.keyboard_enters();
        server.press(keyboard, A, true, 0);
        server.press(keyboard, A, false, 0);
        let pointer = server.pointer_enters(server.window(), 10.0, 10.0);
        server.press(pointer, 0x112, true, 0);
        server.press(pointer, 0x112, false, 0);
        (server, probe)
    };
    let (mut server, mut probe) = begin(&[("PROBE_TOLD", "1")]);
    probe.tell("select mine");
    probe.tell("selected");
    probe.wait_for(&["notice Clipboard", "None"]);
    probe.tell("copy one");
    server.wait_for("wl_data_device", SELECTION);
    server.rewind();
    let bound: Vec<_> = std::iter::from_fn(|| server.next("wl_registry", 0)).collect();
    assert!(
        bound.len() >= 6 && bound.iter().all(|r| r.words[0] != 7),
        "{bound:?}"
    );
    drop(probe);

    let (mut server, mut probe) = begin(&[("PROBE_TOLD", "1"), ("PROBE_PRIMARY", "1")]);
    probe.wait_for(&["notice Clipboard", "None"]);
    let device = server.last(DEVICE);
    let offer = 0xff00_0000;
    server.send(device, 0, &[Number(offer)]);
    server.send(offer, 0, &[Text("text/plain")]);
    server.send(device, 1, &[Number(offer)]);
    // Until the program has read this.
    until("it asks for the text", || {
        probe.tell("selected");
        probe.wait_for(&["done selected"]);
        server.next(OFFER, 0).is_some()
    });
    probe.tell("select mine");
    let source = server.wait_for(DEVICE, 0).words[0];
    let (mut ours, theirs) = std::io::pipe().unwrap();
    server.send_file(source, 0, &[Text("text/plain")], theirs);
    let mut text = String::new();
    std::io::Read::read_to_string(&mut ours, &mut text).unwrap();
    assert_eq!(text, "mine");
    // Somebody else has selected something, and it goes when nothing is selected any more.
    server.send(source, 1, &[]);
    server.wait_for(SOURCE, 1);
    server.send(device, 1, &[Number(0)]);
    server.wait_for(OFFER, 1);
    // With another seat it goes on.
    let seat = server.announce("wl_seat", 5);
    server.withdraw(6);
    server.wait_for(DEVICE, 1);
    let device = server.wait_for(PROTOCOL, 1).words;
    assert_eq!(device[1], server.last("wl_seat"), "seat {seat}");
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

/// A busy server says late that a key is pressed, and just as late that it is released.
#[test]
fn a_key_that_comes_late_is_not_repeated() {
    let _alone = alone();
    let server = Server::start("rare-late");
    let mut probe = server.probe(&[]);
    let keyboard = server.keyboard_enters();
    server.press(keyboard, A, true, 1000);
    probe.wait_for(&["physical: KeyA", "pressed: true"]);
    std::thread::sleep(Duration::from_millis(100));
    server.press(keyboard, A, false, 900);
    let line = probe.wait_for(&["physical: KeyA"]);
    assert!(line.contains("pressed: false"), "{line}");
}

/// Without a word about the window they were in.
#[test]
fn devices_go_while_they_are_used() {
    let _alone = alone();
    let server = Server::start("rare-devices");
    let mut probe = server.probe(&[]);
    let seat = server.last("wl_seat");
    let pointer = server.pointer_enters(server.window(), 50.0, 60.0);
    let keyboard = server.keyboard_enters();
    const SHIFT: u32 = 1;
    let shift = [
        server.serial(),
        Number(SHIFT),
        Number(0),
        Number(0),
        Number(0),
    ];
    server.send(keyboard, 4, &shift);
    server.press(pointer, LEFT, true, 0);
    server.press(keyboard, A, true, 0);
    probe.wait_for(&["physical: KeyA", "pressed: true"]);
    server.send(seat, 0, &[Number(0)]);
    probe.wait_for(&["phase: Cancel"]);
    probe.wait_for(&["phase: Leave"]);
    probe.wait_for(&["Modifiers", "shift: false"]);
    probe.wait_for(&["Focus(false)"]);
    assert_eq!(probe.wait(&["KeyA"], Duration::from_millis(400)), None);
}

/// GNOME also takes an answer that comes when the pointer is in the next window for one of that.
#[test]
fn every_movement_of_a_drag_is_answered() {
    let _alone = alone();
    let mut server = Server::start("rare-drag");
    let mut probe = server.probe(&[]);
    let device = server.last("wl_data_device");
    const OFFER: u32 = 0xff00_0000;
    server.send(device, 0, &[Number(OFFER)]);
    server.send(OFFER, 0, &[Text("text/plain")]);
    let entered = server.serial();
    let window = Number(server.window());
    let args = [entered, window, fixed(10.0), fixed(20.0), Number(OFFER)];
    server.send(device, 1, &args);
    let Number(entered) = entered else { return };
    for x in [10.0, 11.0, 12.0] {
        probe.wait_for(&["Drop", &format!("x: {x:?}, y: 20.0")]);
        assert_eq!(server.wait_for("wl_data_offer", ACCEPT).words[0], entered);
        server.send(device, 3, &[Number(0), fixed(x + 1.0), fixed(20.0)]);
    }
}

#[test]
fn the_menu_of_a_window_opens_at_the_pointer() {
    let _alone = alone();
    let mut server = Server::start("rare-menu");
    let _probe = server.probe(&[]);
    let pointer = server.pointer_enters(server.title_bar(), 100.0, 20.0);
    server.press(pointer, RIGHT, true, 0);
    // Below the title bar is 0.
    let words = server.wait_for("xdg_toplevel", MENU).words;
    assert_eq!(words[2..], [100, -16i32 as u32]);
}

#[test]
fn a_title_bar_has_only_buttons_that_work() {
    let _alone = alone();
    let mut server = Server::start("rare-buttons");
    let _probe = server.probe(&[]);
    let pointer = server.pointer_enters(server.title_bar(), 427.0, 20.0);
    let click = |server: &Server| [true, false].map(|down| server.press(pointer, LEFT, down, 0));
    click(&server);
    server.wait_for("xdg_toplevel", MAXIMIZE);
    // The server can only show the menu and minimize. The button is where the other one was.
    server.send(server.last("xdg_toplevel"), 3, &[List(&[1, 4])]);
    server.configure(480, 320, &[4]);
    server.wait_for("xdg_surface", GEOMETRY);
    click(&server);
    server.wait_for("xdg_toplevel", MINIMIZE);
}

#[test]
fn a_window_stays_sharp_when_its_scale_changes() {
    let _alone = alone();
    const MORE: [(&str, u32); 2] = [("wp_viewporter", 1), ("wp_fractional_scale_manager_v1", 1)];
    let server = Server::start_with("rare-scale", &MORE);
    let mut probe = server.probe(&[("PROBE_SIZE", "481x321")]);
    let scale = server.last("wp_fractional_scale_v1");
    // In parts of 120. It takes a size near its own that is a whole number of pixels.
    server.send(scale, 0, &[Number(150)]);
    probe.wait_for(&[
        "Resized",
        "width: 480.0, height: 320.0",
        "width: 600, height: 400",
    ]);
}

/// Mutter forgets a key soon, and knows for how long a window has the keyboard. Others want to hear of the key.
#[test]
fn a_window_is_raised_with_what_the_server_remembers() {
    let _alone = alone();
    const MUTTER: [(&str, u32); 2] = [("xdg_activation_v1", 1), ("gtk_shell1", 5)];
    const PHOC: [(&str, u32); 3] = [MUTTER[0], MUTTER[1], ("zwlr_layer_shell_v1", 4)];
    for (offers, by_key) in [(&MUTTER[..], false), (&PHOC[..], true)] {
        let mut server = Server::start_with("rare-raise", offers);
        let mut probe = server.probe(&[("PROBE_TOLD", "1")]);
        let Number(before) = server.serial() else {
            return;
        };
        let keyboard = server.keyboard_enters();
        server.press(keyboard, A, true, 0);
        probe.wait_for(&["physical: KeyA"]);
        probe.tell("g");
        let serial = server.wait_for("xdg_activation_token_v1", SERIAL).words[0];
        assert_eq!(serial, before + 1 + u32::from(by_key));
    }
}
