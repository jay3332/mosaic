//! The probe as assistive programs see it on Linux: with a private message bus, the accessibility bus and a small screen reader.
#![cfg(all(target_os = "linux", feature = "x11", feature = "accessibility"))]

mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use support::bus::python;
use support::x11::Desktop;
use support::*;

/// The small screen reader, and the Python that runs it. None when something for these tests is missing.
fn reader() -> Option<(String, PathBuf)> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/atspi.py");
    if !installed(&["dbus-daemon", "gdbus"]) {
        return None;
    }
    if !Path::new(LAUNCHER).exists() {
        left_out(format_args!("{LAUNCHER} is not installed"));
        return None;
    }
    Some((python(&script)?, script))
}

const LAUNCHER: &str = "/usr/libexec/at-spi-bus-launcher";

/// Calls the service that knows whether there are assistive programs. False when it doesn't answer.
fn ask_service(command: impl Fn(&str) -> Command, words: &[&str]) -> bool {
    let object = [
        "call",
        "--session",
        "--dest",
        "org.a11y.Bus",
        "--object-path",
        "/org/a11y/bus",
    ];
    let answer = command("gdbus").args(object).args(words).output();
    answer.unwrap().status.success()
}

/// Starts that service.
fn start_service(command: impl Fn(&str) -> Command) -> Running {
    let service = Running::start(
        command(LAUNCHER)
            .arg("--launch-immediately")
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    );
    until("the accessibility bus", || {
        ask_service(&command, &["--method", "org.a11y.Bus.GetAddress"])
    });
    service
}

const ON: [&str; 5] = [
    "--method",
    "org.freedesktop.DBus.Properties.Set",
    "org.a11y.Status",
    "IsEnabled",
    "<true>",
];

#[test]
fn screen_readers_see_and_act() {
    let _alone = alone();
    let Some((python, script)) = reader() else {
        return;
    };
    let Some(mut x) = Desktop::start("access", false) else {
        return;
    };
    let _bus = x.start_bus();
    let command = |program: &str| x.command(program);
    let _service = start_service(command);

    // Nobody listens yet, so nothing may be described.
    let mut probe = Probe::start(
        command(probe_path("").to_str().unwrap()),
        &[("PROBE_LIVE", "1")],
    );
    probe.wait_for(&["frame 1 "]);
    let window = output(command("xdotool").args(["search", "--name", "^Probe 1$"]));
    output(command("xdotool").args(["windowfocus", "--sync", window.trim()]));
    probe.wait_for(&["Focus(true)"]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!probe.lines().iter().any(|l| l.starts_with("accessibility")));
    assert!(ask_service(command, &ON));
    probe.wait_for(&["accessibility 1"]);

    let said = output(command(&python).arg(&script));
    let pid = probe.child.id();
    let wanted = [
        &format!("toolkit Mosaic pid {pid}"),
        "application 'Probe' None",
        "  frame 'Probe' (0, 0, 480, 320) active",
        "    button 'Press me' (10, 10, 100, 30) enabled focusable focused",
        "    check box 'Check me' (10, 50, 100, 30) checkable enabled",
        "    entry 'Text' (10, 90, 300, 20) editable",
        "point Check me",
        "action click True",
        "checked True",
        "set True",
        "text 'hello wörld again' 17 17",
        "word 'wörld ' 6 12",
        "character 30 90 10 20",
        "offset 2",
        "caret True",
        "focus True",
        "event object:state-changed:checked 1 0 Check me",
        "event object:text-changed:insert 0 17 Text",
        "event object:text-caret-moved 17 0 Text",
        "event object:state-changed:focused 1 0 Text",
    ];
    // The name of this role is libatspi's own, and since version 2.54 it is shorter.
    let said = said.replace("push button", "button");
    let mut lines = said.lines();
    for wanted in wanted {
        let found = lines.any(|l| l.starts_with(wanted));
        assert!(
            found,
            "no {wanted:?} at its place in:\n{said}\n{}",
            probe.lines().join("\n")
        );
    }
    // Something that speaks for itself, and a number. The order of what changes together isn't fixed.
    for wanted in [
        "    label '0 letters' (10, 120, 100, 20)",
        "    slider 'Letters' (10, 150, 100, 20)",
        "event object:announcement 1 0 17 letters",
        "event object:property-change:accessible-value 0 0 Letters",
        "value 17.0 0.0 10.0 1.0 True",
    ] {
        let found = said.lines().any(|l| l.starts_with(wanted));
        assert!(found, "no {wanted:?} in:\n{said}");
    }
    probe.wait_for(&["Accessibility", "SetValue", "NumericValue(5.0)"]);
    probe.read = 0;
    probe.wait_for(&["Accessibility", "Click", "#3"]);
    probe.wait_for(&["Accessibility", "SetValue", "hello wörld again"]);
    probe.wait_for(&["Accessibility", "SetTextSelection", "character_index: 3"]);
    probe.wait_for(&["Accessibility", "Focus", "#2"]);
    drop(probe);
    // When the probe ends, so does its place in the desktop's tree.
    until("the probe leaves the bus", || {
        command(&python)
            .arg(&script)
            .arg("absent")
            .status()
            .unwrap()
            .success()
    });
}

/// Assistive programs count places as the desktop does: from the corner of the window with our title bar, and not in the pixels of a display.
#[cfg(feature = "wayland")]
#[track_caller]
fn places_are_those_of_the_desktop(desk: &mut support::desk::Desk, wanted: &[&str]) {
    let Some((python, script)) = reader() else {
        return;
    };
    let service = start_service(|program: &str| desk.command(program));
    assert!(ask_service(|program: &str| desk.command(program), &ON));
    let mut probe = desk.probe(&[]);
    // In either order.
    for wanted in ["accessibility 1", "Focus(true)"] {
        probe.read = 0;
        probe.wait_for(&[wanted]);
    }
    let said = output(desk.command(&python).arg(&script).arg("places"));
    for wanted in wanted {
        let found = said.lines().any(|l| l.trim_start().starts_with(wanted));
        assert!(found, "no {wanted:?} in:\n{said}");
    }
    drop(service);
}

#[cfg(feature = "wayland")]
#[test]
fn places_are_those_of_gnome() {
    let _alone = alone();
    if let Some(mut desk) = support::desk::Desk::gnome("gnome-access", &[1.5]) {
        let wanted = [
            "frame 'Probe' (0, 36, 480, 320)",
            "check box 'Check me' (7, 69, 67, 20)",
            "point 'Check me'",
            "character 7 96 7 13",
            "offset 2",
            "caret 40 96 0 13",
        ];
        places_are_those_of_the_desktop(&mut desk, &wanted);
    }
}

#[cfg(feature = "wayland")]
#[test]
fn places_are_those_of_kde() {
    let _alone = alone();
    if let Some(mut desk) = support::desk::Desk::kde("kde-access", &[1.5]) {
        // KWin draws the title bar, and it doesn't count.
        let wanted = [
            "frame 'Probe' (0, 0, 480, 320)",
            "check box 'Check me' (7, 33, 67, 20)",
            "point 'Check me'",
            "character 7 60 7 13",
            "offset 2",
            "caret 40 60 0 13",
        ];
        places_are_those_of_the_desktop(&mut desk, &wanted);
    }
}
