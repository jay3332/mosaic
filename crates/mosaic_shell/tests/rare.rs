//! What Wayland servers do in rare moments, played by one that the tests are.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use std::time::Duration;

use support::wayland_server::*;
use support::*;

const A: u32 = 30;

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
