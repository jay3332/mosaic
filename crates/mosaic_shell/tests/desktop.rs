//! What the shell asks other programs of a Linux desktop for: preferences and file dialogs from the portal, files dragged from another window, and
//! text from an input method.
#![cfg(all(target_os = "linux", feature = "x11", feature = "wayland"))]

mod support;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use support::bus::python;
use support::wayland::User;
use support::*;

fn script(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/support", name]
        .iter()
        .collect()
}

#[test]
fn preferences_and_dialogs_come_from_the_portal() {
    let _alone = alone();
    let Some(mut x) = x11::Desktop::start("portal", false) else {
        return;
    };
    let Some(python) = python(&script("portal.py")).filter(|_| installed(&["dbus-daemon"])) else {
        return;
    };
    let _bus = x.start_bus();
    let mut command = x.command(&python);
    command.arg(script("portal.py"));
    let mut portal = Probe::run(command);
    portal.wait_for(&["ready"]);
    let mut probe = x.probe(&[]);
    probe.read = 0;
    // The first picture already has the right colors.
    probe.wait_for(&["start Appearance { dark: true, reduced_motion: true, high_contrast: false"]);
    let window = x.window();
    let theme = || {
        output(
            x.command("xprop")
                .args(["-id", &window, "_GTK_THEME_VARIANT"]),
        )
    };
    assert!(theme().contains("\"dark\""), "{}", theme());
    portal.tell("set org.freedesktop.appearance color-scheme uint32 2");
    probe.wait_for(&["appearance Appearance { dark: false, reduced_motion: true"]);
    until("the title bar becomes light", || {
        theme().contains("\"light\"")
    });
    portal.tell("set org.freedesktop.appearance contrast uint32 1");
    probe.wait_for(&["appearance", "high_contrast: true"]);
    portal.tell("set org.gnome.desktop.interface enable-animations true");
    probe.wait_for(&["appearance", "reduced_motion: false"]);
    // What we don't use, and what says the same again, is no news.
    probe.forget();
    portal.tell("set org.gnome.desktop.interface clock-format '24h'");
    portal.tell("set org.freedesktop.appearance contrast uint32 1");
    let news = probe.wait(&["notice"], Duration::from_millis(500));
    assert_eq!(news, None);

    x.hands(&["key", "ctrl+o"]);
    probe.wait_for(&["dialog"]);
    portal.wait_for(&[
        "OpenFile parent=x11 title=Probe directory=False",
        "filters=[('Pictures', [(0, '*.[pP][nN][gG]'), (0, '*.[pP][pP][mM]')])]",
        "modal=True multiple=True",
    ]);
    portal.tell("answer 0 file:///tmp/Gr%C3%B6%C3%9Fe%20a%25.png file:///b");
    probe.wait_for(&["notice Dialog", r#"["/tmp/Größe a%.png", "/b"]"#]);
    x.hands(&["key", "ctrl+s"]);
    portal.wait_for(&["SaveFile", "current_name=probe.png", "multiple=False"]);
    portal.tell("answer 1");
    probe.wait_for(&["notice Dialog", "[]"]);
    // Two at once, and the answers in the other order.
    x.hands(&["key", "ctrl+s", "ctrl+o"]);
    portal.wait_for(&["SaveFile"]);
    portal.wait_for(&["OpenFile"]);
    portal.tell("answer 0 file:///open");
    let open = probe.wait_for(&["notice Dialog", "/open"]);
    portal.tell("answer 0 file:///save");
    let save = probe.wait_for(&["notice Dialog", "/save"]);
    assert_ne!(
        open.split('[').next(),
        save.split('[').next(),
        "both have the same number"
    );
}

#[test]
fn our_own_title_bar_follows_the_theme() {
    let _alone = alone();
    let Some(mut sway) = wayland::Desktop::sway("theme", "") else {
        return;
    };
    let Some(python) = python(&script("portal.py")).filter(|_| installed(&["dbus-daemon"])) else {
        return;
    };
    let _bus = sway.start_bus();
    let mut command = sway.command(&python);
    command.arg(script("portal.py"));
    let mut portal = Probe::run(command);
    portal.wait_for(&["ready"]);
    let mut probe = sway.probe(&[("MOSAIC_TITLE_BAR", "own")]);
    // Between the title and the buttons. The window's own content is below.
    let bar = || {
        let [r, g, b] = sway.screenshot().at(wayland::LEFT + 240, wayland::TOP + 8);
        (u32::from(r) + u32::from(g) + u32::from(b)) / 3
    };
    until("a dark title bar", || bar() < 0x50);
    portal.tell("set org.freedesktop.appearance color-scheme uint32 0");
    probe.wait_for(&["appearance Appearance { dark: false"]);
    until("a light title bar", || bar() > 0xc0);
}

#[test]
fn dialogs_come_from_another_program_without_a_portal() {
    use std::os::unix::fs::PermissionsExt as _;
    let _alone = alone();
    let Some(mut x) = x11::Desktop::start("zenity", false).filter(|_| installed(&["dbus-daemon"]))
    else {
        return;
    };
    let folder = x.folder.join("programs");
    std::fs::create_dir(&folder).unwrap();
    let program = folder.join("zenity");
    std::fs::write(
        &program,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$HOME/asked\"\nprintf '/one file\\n/two\\n'\n",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut path = folder.clone().into_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    let choose = |x: &x11::Desktop| {
        let mut command = x.command(probe_path(""));
        command.env("PATH", &path);
        let mut probe = Probe::start(command, &[]);
        probe.wait_for(&["frame 1 "]);
        x.hands(&["windowfocus", "--sync", &x.window()]);
        probe.read = 0;
        probe.wait_for(&["Focus(true)"]);
        x.hands(&["key", "ctrl+o"]);
        probe.wait_for(&["notice Dialog", r#"["/one file", "/two"]"#]);
        let asked = std::fs::read_to_string(x.folder.join("asked")).unwrap();
        assert!(
            asked.contains("--file-selection") && asked.contains("--multiple"),
            "{asked}"
        );
    };
    // Without a bus, and with a bus where nobody answers.
    choose(&x);
    let _bus = x.start_bus();
    choose(&x);
}

const FILES: [&str; 2] = ["file:///tmp/Gr%C3%B6%C3%9Fe%20a.png", "file:///b"];
const PATHS: &str = r#"files: ["/tmp/Größe a.png", "/b"], text: None"#;

#[test]
fn files_are_dropped_on_x11() {
    let _alone = alone();
    let Some(x) = x11::Desktop::start("x-drop", true) else {
        return;
    };
    let Some(python) = python(&script("drag.py")) else {
        return;
    };
    let mut probe = x.probe(&[]);
    let mut command = x.command(&python);
    command.arg(script("drag.py")).args(FILES);
    let mut source = Probe::run(command);
    source.wait_for(&["ready"]);
    let window = x.hands(&["search", "--sync", "--onlyvisible", "--name", "^Source$"]);
    x.hands(&["windowmove", "--sync", window.trim(), "700", "400"]);
    // The window manager has put a title bar above it.
    let moved = probe.lines();
    let moved = moved.iter().rfind(|l| l.contains("Moved(")).unwrap();
    let number = |name: &str| -> i32 {
        let rest = moved.split(name).nth(1).unwrap();
        rest.split('.').next().unwrap().parse().unwrap()
    };
    let (left, top) = (number("x: "), number("y: "));
    let drag = |x_: i32, y: i32| {
        x.hands(&["mousemove", "800", "500", "mousedown", "1"]);
        for step in ["780", "700", "600", "400"] {
            x.hands(&["mousemove", step, "450", "sleep", "0.05"]);
        }
        x.hands(&["mousemove", &x_.to_string(), &y.to_string(), "sleep", "0.2"]);
    };
    drag(left + 60, top + 70);
    probe.wait_for(&["Drop(Over(Point { x: 60.0, y: 70.0 }))"]);
    x.hands(&["mouseup", "1"]);
    probe.wait_for(&["Drop(Dropped { position: Point { x: 60.0, y: 70.0 }", PATHS]);
    // Copied, so the source keeps its files.
    source.wait_for(&["end copy"]);
    drag(left + 60, top + 70);
    probe.wait_for(&["Drop(Over("]);
    x.hands(&["mousemove", "900", "650", "sleep", "0.1", "mouseup", "1"]);
    probe.wait_for(&["Drop(Left)"]);
    let lines = source.lines();
    assert!(!lines.iter().any(|l| l == "delete"), "{lines:?}");
}

#[test]
fn files_are_dropped_on_wayland() {
    let _alone = alone();
    let Some(sway) = wayland::Desktop::sway("drop", "") else {
        return;
    };
    let Some(python) = python(&script("drag.py")) else {
        return;
    };
    let mut probe = sway.probe(&[]);
    let mut command = sway.command(&python);
    command
        .env("GDK_BACKEND", "wayland")
        .arg(script("drag.py"))
        .args(FILES);
    let mut source = Probe::run(command);
    source.wait_for(&["ready"]);
    std::thread::sleep(Duration::from_millis(300));
    sway.tell(&["[title=\"^Source$\"]", "move", "position", "700", "400"]);
    let mut user = User::new(&sway.socket(), false);
    let drag = |user: &mut User| {
        user.move_to(800, 500, wayland::SCREEN);
        user.button(0x110, true);
        for step in [780, 700, 600, 400] {
            user.move_to(step, 450, wayland::SCREEN);
        }
        let (x, y) = wayland::at(60, 70);
        user.move_to(x, y, wayland::SCREEN);
        std::thread::sleep(Duration::from_millis(200));
    };
    drag(&mut user);
    probe.wait_for(&["Drop(Over(Point { x: 60.0, y: 70.0 }))"]);
    user.button(0x110, false);
    probe.wait_for(&["Drop(Dropped { position: Point { x: 60.0, y: 70.0 }", PATHS]);
    source.wait_for(&["end copy"]);
    drag(&mut user);
    probe.wait_for(&["Drop(Over("]);
    user.move_to(900, 650, wayland::SCREEN);
    probe.wait_for(&["Drop(Left)"]);
    user.button(0x110, false);
    let lines = source.lines();
    assert!(!lines.iter().any(|l| l == "delete"), "{lines:?}");
}

/// Vietnamese letters: typing "aa" makes "â", which shows as a composition until it is finished.
#[test]
fn an_input_method_composes_text_on_x11() {
    let _alone = alone();
    let engines = "/usr/share/ibus/component/m17n.xml";
    let Some(mut x) = x11::Desktop::start("x-ibus", false)
        .filter(|_| installed(&["dbus-daemon", "ibus-daemon", "ibus"]))
    else {
        return;
    };
    if !std::path::Path::new(engines).exists() {
        eprintln!("skipped: ibus-m17n is not installed");
        return;
    }
    let _bus = x.start_bus();
    let quiet = |command: &mut Command| {
        command.stdout(Stdio::null()).stderr(Stdio::null());
        Running::start(command)
    };
    let daemon = |x: &x11::Desktop| {
        quiet(
            x.command("ibus-daemon")
                .args(["--xim", "--panel", "disable", "--config", "disable"]),
        )
    };
    let _daemon = daemon(&x);
    until("ibus takes the engine", || {
        // The result says nothing: it is an error when only the keyboard layout can't be set.
        let ibus = |words: &[&str]| {
            let result = x.command("ibus").args(words).output().unwrap();
            String::from_utf8_lossy(&result.stdout).into_owned()
        };
        ibus(&["engine", "m17n:vi:telex"]);
        ibus(&["engine"]).trim() == "m17n:vi:telex"
    });
    let mut probe = x.probe(&[("PROBE_TEXT", "1"), ("XMODIFIERS", "@im=ibus")]);
    // The engine is started for the first window, and nobody says when it is there. Until then keys are only what is on them.
    until("the engine composes", || {
        x.hands(&["key", "--delay", "60", "a"]);
        let composed = probe.wait(&["Ime(Preedit", "\"a\""], Duration::from_secs(1));
        composed.is_some()
    });
    x.hands(&["key", "--delay", "60", "a"]);
    probe.wait_for(&["Ime(Preedit", "\"â\""]);
    x.hands(&["key", "--delay", "60", "space"]);
    probe.wait_for(&["Commit", "â"]);
    probe.wait_for(&["text \"", "â"]);
    x.hands(&["key", "--delay", "60", "Return"]);
    probe.wait_for(&["pressed: true, named: Enter"]);
}
