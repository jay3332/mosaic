//! The probe as assistive programs see it on Linux: with a private message bus, the accessibility bus and a small screen reader.
#![cfg(all(target_os = "linux", feature = "x11", feature = "accessibility"))]

mod support;

use std::path::Path;
use std::process::Stdio;

use support::bus::python;
use support::x11::Desktop;
use support::*;

#[test]
fn screen_readers_see_and_act() {
    let _alone = alone();
    let launcher = Path::new("/usr/libexec/at-spi-bus-launcher");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/atspi.py");
    if !installed(&["dbus-daemon", "gdbus"]) {
        return;
    }
    if !launcher.exists() {
        eprintln!("skipped: {} is not installed", launcher.display());
        return;
    }
    let Some(python) = python(&script) else {
        return;
    };
    let Some(mut x) = Desktop::start("access", false) else {
        return;
    };
    let _bus = x.start_bus();
    let command = |program: &str| x.command(program);
    let _launcher = Running::start(
        command(launcher.to_str().unwrap())
            .arg("--launch-immediately")
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    );
    let bus_call = |words: &[&str]| {
        let object = [
            "call",
            "--session",
            "--dest",
            "org.a11y.Bus",
            "--object-path",
            "/org/a11y/bus",
        ];
        command("gdbus")
            .args(object)
            .args(words)
            .output()
            .unwrap()
            .status
            .success()
    };
    until("the accessibility bus", || {
        bus_call(&["--method", "org.a11y.Bus.GetAddress"])
    });

    // Nobody listens yet, so nothing may be described.
    let mut probe = Probe::start(command(probe_path("").to_str().unwrap()), &[]);
    probe.wait_for(&["frame 1 "]);
    let window = output(command("xdotool").args(["search", "--name", "^Probe 1$"]));
    output(command("xdotool").args(["windowfocus", "--sync", window.trim()]));
    probe.wait_for(&["Focus(true)"]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!probe.lines().iter().any(|l| l.starts_with("accessibility")));
    let on = [
        "--method",
        "org.freedesktop.DBus.Properties.Set",
        "org.a11y.Status",
        "IsEnabled",
        "<true>",
    ];
    assert!(bus_call(&on));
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
