//! Text that people write in GNOME and KDE: keyboard layouts, and input methods for languages that have more letters than a keyboard has keys.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use std::path::PathBuf;
use std::time::Duration;

use support::bus::python;
use support::desk::{Desk, Found, Kde};
use support::*;

/// Keys, by their numbers in Linux.
const CTRL: u32 = 29;
const SPACE: u32 = 57;
const A: u32 = 30;
const D: u32 = 32;
const E: u32 = 18;
const H: u32 = 35;
const I: u32 = 23;
const N: u32 = 49;
const O: u32 = 24;
const S: u32 = 31;
/// Right of the zero and one more: `=`, or an accent in German.
const ACUTE: u32 = 13;

fn script() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/support/engine.py"]
        .iter()
        .collect()
}

/// Where the probe says that the caret is.
const CARET: (f64, f64) = (20.0, 30.0);

#[test]
fn an_input_method_composes_text_in_gnome() {
    let _alone = alone();
    let Some(python) = python(&script()).filter(|_| installed(&["ibus-daemon"])) else {
        return;
    };
    let Some(mut desk) = Desk::gnome("gnome-ibus", &[1.0]) else {
        return;
    };
    let mut probe = desk.probe(&[("PROBE_TEXT", "1")]);
    let window = desk.find(480.0, 320.0);
    // GNOME starts IBus itself, but only once it has the time.
    let mut engine = None;
    until("IBus takes the engine", || {
        let mut command = desk.command(&python);
        command.arg(script());
        let mut new = Probe::run(command);
        let ready = new.wait(&["ready"], Duration::from_secs(5)).is_some();
        engine = ready.then_some(new);
        ready
    });
    let mut engine = engine.unwrap();
    engine.read = 0;
    // Our own title bar isn't part of the field's window.
    let (x, y) = desk.global(window, CARET.0, CARET.1);
    engine.wait_for(&[&format!("caret {x} {y} 1 18")]);
    desk.tap(A);
    probe.wait_for(&["Preedit", "\"あ\", cursor: Some(3..3)"]);
    desk.tap(A);
    probe.wait_for(&["Preedit", "\"ああ\", cursor: Some(6..6)"]);
    desk.tap(S);
    probe.wait_for(&["Commit", "\"ああ。\", replace: None"]);
    engine.wait_for(&["around ああ。 3"]);
    desk.tap(D);
    probe.wait_for(&["Commit", "\"\", replace: Some(6..9)"]);
    probe.wait_for(&["text \"ああ\""]);
    // Without a field, keys are keys, and afterwards nothing is left of the composition.
    desk.tap(A);
    probe.wait_for(&["Preedit", "\"あ\""]);
    desk.chord(CTRL, I);
    desk.tap(A);
    probe.wait_for(&["pressed: true", "physical: KeyA"]);
}

#[test]
fn an_input_method_composes_text_in_kde() {
    let _alone = alone();
    if !installed(&["fcitx5"])
        || !std::path::Path::new("/usr/share/fcitx5/inputmethod/pinyin.conf").exists()
    {
        eprintln!("skipped: fcitx5 with pinyin is not installed");
        return;
    }
    let profile = "[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=pinyin\n\n\
         [Groups/0/Items/0]\nName=pinyin\nLayout=\n\n[GroupOrder]\n0=Default\n";
    let setup = Kde {
        settings: &[("fcitx5/profile", profile)],
        input_method: Some("fcitx5"),
        ..Kde::default()
    };
    let Some(mut desk) = Desk::kde_as("kde-fcitx", &[1.5], &setup) else {
        return;
    };
    let mut probe = desk.probe(&[("PROBE_TEXT", "1")]);
    let window = desk.find(480.0, 320.0);
    probe.wait_for(&["Focus(true)"]);
    // It takes a while to read its words, and until then keys are only what is on them.
    until("fcitx composes", || {
        desk.tap(A);
        probe
            .wait(&["Preedit", "\"a\""], Duration::from_secs(1))
            .is_some()
    });
    desk.tap(SPACE);
    probe.wait_for(&["Commit", "啊"]);
    for key in [N, I, H, A, O] {
        desk.tap(key);
    }
    probe.wait_for(&["Preedit", "\"ni hao\""]);
    until("the words are below the caret", || {
        shows_words(&mut desk, window)
    });
    desk.tap(SPACE);
    probe.wait_for(&["Commit", "\"你好\", replace: None"]);
}

/// Whether something covers the window below the caret, but neither the caret nor what is left of it.
fn shows_words(desk: &mut Desk, window: Found) -> bool {
    let image = desk.picture(window.display);
    let scale = desk.displays[window.display].scale;
    let covered = |x: f64, y: f64| {
        let (x, y) = ((x * scale) as usize, (y * scale) as usize);
        let (width, height) = ((480.0 * scale) as usize, (320.0 * scale) as usize);
        image.at(window.left + x, window.top + y) != color(x, y, width, height)
    };
    let (x, y) = CARET;
    covered(x + 5.0, y + 30.0) && !covered(x + 5.0, y + 10.0) && !covered(x - 5.0, y + 30.0)
}

#[test]
fn keys_follow_the_layout_in_kde() {
    let _alone = alone();
    if !installed(&["gdbus"]) {
        return;
    }
    let setup = Kde {
        settings: &[
            ("kxkbrc", "[Layout]\nUse=true\nLayoutList=us,de\n"),
            ("kcminputrc", "[Keyboard]\nRepeatDelay=250\nRepeatRate=50\n"),
        ],
        ..Kde::default()
    };
    let Some(mut desk) = Desk::kde_as("kde-layouts", &[1.0], &setup) else {
        return;
    };
    let mut probe = desk.probe(&[("PROBE_TEXT", "1")]);
    probe.wait_for(&["Focus(true)"]);
    desk.tap(ACUTE);
    probe.wait_for(&["text \"=\""]);
    let mut switch = desk.command("gdbus");
    switch
        .args(["call", "--session", "--dest", "org.kde.keyboard"])
        .args(["--object-path", "/Layouts", "--method"])
        .args(["org.kde.KeyboardLayouts.setLayout", "1"]);
    assert_eq!(output(&mut switch).trim(), "(true,)");
    desk.tap(ACUTE);
    probe.wait_for(&["Preedit", "\"´\", cursor: Some(2..2)"]);
    desk.tap(E);
    probe.wait_for(&["Commit", "\"é\""]);
    probe.wait_for(&["text \"=é\""]);
    // As fast as the person wants it.
    probe.forget();
    desk.key(A, true);
    let time = |line: String| -> f64 {
        let time = line.rsplit("time: ").next().unwrap();
        time.trim_end_matches([' ', '}', ')']).parse().unwrap()
    };
    let times = [(); 4].map(|()| time(probe.wait_for(&["Key(", "repeat: true"])));
    desk.key(A, false);
    let between = |i: usize| times[i + 1] - times[i];
    let shortest = between(0).min(between(1)).min(between(2));
    assert!((19.0..40.0).contains(&shortest), "{times:?}");
}
