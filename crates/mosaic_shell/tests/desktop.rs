//! What the shell asks other programs of a Linux desktop for: preferences and file dialogs from the portal, files dragged from another window, and
//! text from an input method.
#![cfg(all(target_os = "linux", feature = "x11", feature = "wayland"))]

mod support;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use support::bus::python;
use support::wayland::{Desktop, User, focus};
use support::*;

fn script(name: &str) -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/support", name]
        .iter()
        .collect()
}

/// Starts the portal of the tests on this bus.
fn play_portal(command: Command) -> Probe {
    play_portal_as(command, &[])
}

fn play_portal_as(mut command: Command, how: &[&str]) -> Probe {
    command.arg(script("portal.py")).args(how);
    let mut portal = Probe::run(command);
    portal.wait_for(&["ready"]);
    portal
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
    let mut portal = play_portal(x.command(&python));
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
    portal.tell("set org.freedesktop.appearance accent-color (0.2, 0.5, 0.8)");
    probe.wait_for(&[
        "appearance",
        "accent: Some([51, 128, 204]), text_scale: 1.0",
    ]);
    // Not from 0 to 1, which means that nobody has chosen one.
    portal.tell("set org.freedesktop.appearance accent-color (-1.0, -1.0, -1.0)");
    probe.wait_for(&["appearance", "accent: None"]);
    // What we don't use, and what says the same again, is no news. In X11, larger text makes the scale larger, which says it already.
    probe.forget();
    portal.tell("set org.gnome.desktop.interface text-scaling-factor 1.25");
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
    for (key, kind) in [("ctrl+p", "directory=False"), ("ctrl+b", "directory=True")] {
        x.hands(&["key", key]);
        portal.wait_for(&["OpenFile", kind, "multiple=False"]);
        portal.tell("answer 0 file:///one");
        probe.wait_for(&["notice Dialog", r#"["/one"]"#]);
    }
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
    // A portal that ends takes its dialogs with it.
    x.hands(&["key", "ctrl+o"]);
    portal.wait_for(&["OpenFile"]);
    probe.wait_for(&["dialog"]);
    portal.tell("end");
    probe.wait_for(&["notice Dialog", "[]"]);
}

/// A desktop where the portal runs. The bus comes last, because the others end with it.
fn with_portal(name: &str) -> Option<(x11::Desktop, Probe, Running)> {
    with_portal_as(name, &[])
}

fn with_portal_as(name: &str, how: &[&str]) -> Option<(x11::Desktop, Probe, Running)> {
    let mut x = x11::Desktop::start(name, false)?;
    let python = python(&script("portal.py")).filter(|_| installed(&["dbus-daemon"]))?;
    let bus = x.start_bus();
    let portal = play_portal_as(x.command(&python), how);
    Some((x, portal, bus))
}

#[test]
fn a_zero_byte_in_a_title_is_harmless() {
    let _alone = alone();
    let Some((x, mut portal, _bus)) = with_portal("zero") else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1")]);
    for _ in 0..2 {
        probe.tell("choose A\\0B");
        portal.wait_for(&["OpenFile", "title=A\u{fffd}B"]);
        portal.tell("answer 0 file:///one");
        probe.wait_for(&["notice Dialog", r#"["/one"]"#]);
    }
}

/// Everybody on the bus can send signals that look like those of the portal, also programs in a sandbox.
#[test]
fn only_the_portal_is_believed() {
    let _alone = alone();
    let Some((x, mut portal, _bus)) = with_portal("stranger") else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1")]);
    let nothing_from = |portal: &mut Probe, probe: &mut Probe, line: &str| {
        portal.tell(&format!("stranger {line}"));
        portal.wait_for(&["tried"]);
        let news = probe.wait(&["notice"], Duration::from_millis(300));
        assert_eq!(news, None, "{line}");
    };
    let light = "set org.freedesktop.appearance color-scheme uint32 2";
    nothing_from(&mut portal, &mut probe, light);
    probe.tell("choose Something");
    portal.wait_for(&["OpenFile"]);
    nothing_from(&mut portal, &mut probe, "answer 0 file:///evil");
    nothing_from(&mut portal, &mut probe, "lost");
    portal.tell("answer 0 file:///good");
    probe.wait_for(&["notice Dialog", r#"["/good"]"#]);
    portal.tell(light);
    probe.wait_for(&["appearance Appearance { dark: false"]);
}

/// As when a developer or an update starts the portal anew: there never is a moment without one.
#[test]
fn dialogs_end_with_the_portal_that_has_opened_them() {
    let _alone = alone();
    let Some((x, mut portal, _bus)) = with_portal("replace") else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1")]);
    probe.tell("choose Something");
    portal.wait_for(&["OpenFile"]);
    let python = python(&script("portal.py")).unwrap();
    let mut next = play_portal_as(x.command(&python), &["replace"]);
    probe.wait_for(&["notice Dialog", "[]"]);
    probe.tell("choose Something");
    next.wait_for(&["OpenFile"]);
    next.tell("answer 0 file:///one");
    probe.wait_for(&["notice Dialog", r#"["/one"]"#]);
    next.tell("set org.freedesktop.appearance color-scheme uint32 2");
    probe.wait_for(&["appearance Appearance { dark: false"]);
}

#[test]
fn the_text_size_and_what_the_middle_button_does_come_from_the_portal() {
    let _alone = alone();
    let Some(mut sway) = Desktop::sway("middle", "") else {
        return;
    };
    let Some(python) = python(&script("portal.py")).filter(|_| installed(&["dbus-daemon"])) else {
        return;
    };
    let _bus = sway.start_bus();
    let mut portal = play_portal(sway.command(&python));
    let mut user = User::new(&sway.socket(), false);
    let mut probe = sway.probe(&[("PROBE_TOLD", "1"), ("PROBE_PRIMARY", "1")]);
    focus(&mut user, &mut probe);
    portal.tell("set org.gnome.desktop.interface text-scaling-factor 1.25");
    probe.wait_for(&["appearance", "text_scale: 1.25"]);
    portal.tell("set org.gnome.desktop.interface text-scaling-factor 100.0");
    probe.wait_for(&["appearance", "text_scale: 4.0"]);
    probe.tell("select mine");
    let mut pasted = |line: &str| {
        probe.tell("selected");
        probe.wait_for(&["notice Clipboard"]).contains(line)
    };
    assert!(pasted("Some(\"mine\")"));
    portal.tell("set org.gnome.desktop.interface gtk-enable-primary-paste false");
    until("nothing is pasted", || pasted("None"));
    portal.tell("set org.gnome.desktop.interface gtk-enable-primary-paste true");
    until("it is pasted again", || pasted("Some(\"mine\")"));
}

/// The real portal is silent for half a minute when a service that it needs doesn't start.
#[test]
fn preferences_come_from_elsewhere_while_the_portal_is_silent() {
    let _alone = alone();
    let Some((x, mut portal, _bus)) = with_portal_as("silent", &["silent"]) else {
        return;
    };
    let folder = x.folder.join("config");
    std::fs::create_dir(&folder).unwrap();
    let paint = |color: &str| {
        let text = format!("[Colors:Window]\nBackgroundNormal={color}\n");
        std::fs::write(folder.join("kdeglobals"), text).unwrap();
    };
    paint("239,240,241");
    let mut probe = x.probe(&[
        ("XDG_CURRENT_DESKTOP", "KDE"),
        ("XDG_CONFIG_HOME", folder.to_str().unwrap()),
    ]);
    portal.wait_for(&["asked"]);
    let mut news = |dark: bool| {
        // As KDE's settings do it.
        output(x.command("dbus-send").args([
            "--session",
            "--type=signal",
            "/kdeglobals",
            "org.kde.kconfig.notify.ConfigChanged",
        ]));
        let look = format!("appearance Appearance {{ dark: {dark}, reduced_motion: false");
        probe.wait(&[&look], Duration::from_millis(200))
    };
    // Until somebody listens.
    paint("42,46,50");
    until("the file is read again", || news(true).is_some());
    paint("239,240,241");
    until("the file is read again", || news(false).is_some());
    // What it says late still counts.
    portal.tell("speak");
    probe.wait_for(&["appearance Appearance { dark: true, reduced_motion: true"]);
}

#[test]
fn a_dialog_has_one_answer() {
    let _alone = alone();
    let Some((x, mut portal, _bus)) = with_portal("early") else {
        return;
    };
    let path = dialog_programs(&x.folder).into_string().unwrap();
    let mut probe = x.probe(&[("PROBE_TOLD", "1"), ("PATH", &path)]);
    portal.tell("early 0 file:///one");
    portal.wait_for(&["early"]);
    probe.tell("choose Something");
    probe.wait_for(&["notice Dialog", r#"["/one"]"#]);
    let second = probe.wait(&["notice Dialog"], Duration::from_millis(500));
    assert_eq!(second, None);
}

/// So long can it take to start a portal.
#[test]
#[ignore = "takes 25 seconds"]
fn a_dialog_comes_from_elsewhere_when_the_portal_hangs() {
    let _alone = alone();
    let Some((x, mut portal, _bus)) = with_portal_as("hangs", &["silent"]) else {
        return;
    };
    let path = dialog_programs(&x.folder).into_string().unwrap();
    let mut probe = x.probe(&[("PROBE_TOLD", "1"), ("PATH", &path)]);
    probe.tell("choose Something");
    portal.wait_for(&["OpenFile"]);
    let early = probe.wait(&["notice Dialog"], Duration::from_secs(20));
    assert_eq!(early, None);
    probe.wait_for(&["notice Dialog", "/one file"]);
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
    let mut portal = play_portal(sway.command(&python));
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

/// Programs for dialogs that say how they were started, and answer unless they have to wait for the user. Returns where programs are then.
fn dialog_programs(folder: &Folder) -> std::ffi::OsString {
    use std::os::unix::fs::PermissionsExt as _;
    let programs = folder.join("programs");
    std::fs::create_dir(&programs).unwrap();
    let answers = "#!/bin/sh
printf '%s\\n' \"${0##*/}\" \"started by $DESKTOP_STARTUP_ID.\" \"$@\" > \"$HOME/asked\"
if [ -e \"$HOME/slow\" ]; then echo $$ > \"$HOME/slow\"; exec sleep 100; fi
printf '/one file\\n/two\\n'
";
    for name in ["zenity", "kdialog"] {
        let program = programs.join(name);
        std::fs::write(&program, answers).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut path = programs.into_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());
    path
}

/// GNOME's library starts a bus when there is none, which stays in the background.
#[test]
fn no_message_bus_is_started() {
    use std::os::unix::fs::PermissionsExt as _;
    let _alone = alone();
    let Some(x) = x11::Desktop::start("no-bus", false) else {
        return;
    };
    let program = x.folder.join("gsettings");
    std::fs::write(
        &program,
        "#!/bin/sh\necho $DBUS_SESSION_BUS_ADDRESS > \"$HOME/bus\"",
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", x.folder.0.display());
    let _probe = x.probe(&[("PATH", &path), ("XDG_CURRENT_DESKTOP", "GNOME")]);
    let told = || std::fs::read_to_string(x.folder.join("bus")).unwrap_or_default();
    until("it asks for settings", || !told().is_empty());
    assert_eq!(told(), "disabled:\n");
}

#[test]
fn dialogs_come_from_another_program_without_a_portal() {
    let _alone = alone();
    let Some(mut x) = x11::Desktop::start("zenity", false).filter(|_| installed(&["dbus-daemon"]))
    else {
        return;
    };
    let path = dialog_programs(&x.folder);
    let choose = |x: &x11::Desktop, desktop: &str, key: &str| {
        let mut command = x.command(probe_path(""));
        command
            .env("PATH", &path)
            .env("XDG_CURRENT_DESKTOP", desktop)
            .env("DESKTOP_STARTUP_ID", "somebody");
        let mut probe = Probe::start(command, &[]);
        probe.wait_for(&["frame 1 "]);
        x.hands(&["windowfocus", "--sync", &x.window()]);
        probe.read = 0;
        probe.wait_for(&["Focus(true)"]);
        x.hands(&["key", key]);
        probe
    };
    let asked = x.folder.join("asked");
    let answered = |mut probe: Probe, by: &[&str]| {
        probe.wait_for(&["notice Dialog", r#"["/one file", "/two"]"#]);
        let asked = std::fs::read_to_string(&asked).unwrap();
        for part in by {
            assert!(asked.contains(part), "{asked}");
        }
        assert!(asked.contains("started by ."));
    };
    let zenity = ["zenity", "--file-selection", "--multiple"];
    // Without a bus, and with a bus where nobody answers.
    answered(choose(&x, "GNOME", "ctrl+o"), &zenity);
    let kdialog = ["kdialog", "--getopenfilename", "--multiple"];
    answered(choose(&x, "KDE", "ctrl+o"), &kdialog);
    let _bus = x.start_bus();
    answered(choose(&x, "", "ctrl+o"), &zenity);
    answered(choose(&x, "", "ctrl+b"), &["zenity", "--directory"]);
    answered(choose(&x, "KDE", "ctrl+b"), &["--getexistingdirectory"]);
    // A dialog that is still open when the program ends goes with it.
    let slow = x.folder.join("slow");
    std::fs::write(&slow, "").unwrap();
    let probe = choose(&x, "", "ctrl+o");
    let number = || std::fs::read_to_string(&slow).unwrap().trim().to_owned();
    until("the dialog is open", || !number().is_empty());
    let what = PathBuf::from("/proc").join(number()).join("cmdline");
    // It is empty, or gone, once the program has ended.
    let runs = || std::fs::read(&what).is_ok_and(|words| !words.is_empty());
    assert!(runs());
    x.hands(&["key", "ctrl+q"]);
    probe.finish();
    until("the dialog is gone", || !runs());
}

const FILES: [&str; 2] = ["file:///tmp/Gr%C3%B6%C3%9Fe%20a.png", "file:///b"];
const PATHS: &str = r#"files: ["/tmp/Größe a.png", "/b"], text: None"#;

/// The place of the probe's content on the screen.
fn place_of(probe: &Probe) -> (i32, i32) {
    let moved = probe.lines();
    let moved = moved.iter().rfind(|l| l.contains("Moved(")).unwrap();
    let number = |name: &str| -> i32 {
        let rest = moved.split(name).nth(1).unwrap();
        rest.split('.').next().unwrap().parse().unwrap()
    };
    (number("x: "), number("y: "))
}

/// Drags from the window "Source" at 700, 400 to this place, without letting go.
fn drag_on_x11(x: &x11::Desktop, to: (i32, i32)) {
    x.hands(&["mousemove", "800", "500", "mousedown", "1"]);
    for step in ["780", "700", "600", "400"] {
        x.hands(&["mousemove", step, "450", "sleep", "0.05"]);
    }
    let (to_x, to_y) = (to.0.to_string(), to.1.to_string());
    x.hands(&["mousemove", &to_x, &to_y, "sleep", "0.2"]);
}

fn drag_on_wayland(user: &mut User, to: (u32, u32)) {
    user.move_to(800, 500, wayland::SCREEN);
    user.button(0x110, true);
    for step in [780, 700, 600, 400] {
        user.move_to(step, 450, wayland::SCREEN);
    }
    let (x, y) = wayland::at(to.0, to.1);
    user.move_to(x, y, wayland::SCREEN);
    std::thread::sleep(Duration::from_millis(200));
}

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
    let (left, top) = place_of(&probe);
    drag_on_x11(&x, (left + 60, top + 70));
    probe.wait_for(&["Drop(Over(Point { x: 60.0, y: 70.0 }))"]);
    x.hands(&["mouseup", "1"]);
    probe.wait_for(&["Drop(Dropped { position: Point { x: 60.0, y: 70.0 }", PATHS]);
    // Copied, so the source keeps its files.
    source.wait_for(&["end copy"]);
    drag_on_x11(&x, (left + 60, top + 70));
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
    drag_on_wayland(&mut user, (60, 70));
    probe.wait_for(&["Drop(Over(Point { x: 60.0, y: 70.0 }))"]);
    user.button(0x110, false);
    probe.wait_for(&["Drop(Dropped { position: Point { x: 60.0, y: 70.0 }", PATHS]);
    source.wait_for(&["end copy"]);
    drag_on_wayland(&mut user, (60, 70));
    probe.wait_for(&["Drop(Over("]);
    user.move_to(900, 650, wayland::SCREEN);
    probe.wait_for(&["Drop(Left)"]);
    user.button(0x110, false);
    let lines = source.lines();
    assert!(!lines.iter().any(|l| l == "delete"), "{lines:?}");
}

/// A program in a sandbox can't open files of others, so it gets a key and asks the portal for the files.
#[test]
fn files_for_a_sandbox_come_from_the_portal() {
    let _alone = alone();
    let (Some(source), Some(portal)) = (python(&script("drag.py")), python(&script("portal.py")))
    else {
        return;
    };
    if !installed(&["dbus-daemon"]) {
        return;
    }
    let sandbox = [("FLATPAK_ID", "org.example.Probe")];
    let dropped = ["Drop(Dropped { position: Point { x: 60.0, y: 70.0 }", PATHS];
    if let Some(mut sway) = wayland::Desktop::sway("drop-key", "") {
        let _bus = sway.start_bus();
        let _portal = play_portal(sway.command(&portal));
        let mut probe = sway.probe(&sandbox);
        for (key, answer) in [("key", &dropped[..]), ("another", &["Drop(Left)"])] {
            let mut command = sway.command(&source);
            command.env("GDK_BACKEND", "wayland").arg(script("drag.py"));
            command.args(["key", key, "file:///hidden"]);
            let mut source = Probe::run(command);
            source.wait_for(&["ready"]);
            std::thread::sleep(Duration::from_millis(300));
            sway.tell(&["[title=\"^Source$\"]", "move", "position", "700", "400"]);
            let mut user = User::new(&sway.socket(), false);
            drag_on_wayland(&mut user, (60, 70));
            probe.wait_for(&["Drop(Over("]);
            user.button(0x110, false);
            probe.wait_for(answer);
        }
    }
    if let Some(mut x) = x11::Desktop::start("x-drop-key", true) {
        let _bus = x.start_bus();
        let _portal = play_portal(x.command(&portal));
        let mut probe = x.probe(&sandbox);
        for (key, answer) in [("key", &dropped[..]), ("another", &["Drop(Left)"])] {
            let mut command = x.command(&source);
            command.arg(script("drag.py"));
            command.args(["key", key, "file:///hidden"]);
            let mut source = Probe::run(command);
            source.wait_for(&["ready"]);
            let window = x.hands(&["search", "--sync", "--onlyvisible", "--name", "^Source$"]);
            x.hands(&["windowmove", "--sync", window.trim(), "700", "400"]);
            let (left, top) = place_of(&probe);
            drag_on_x11(&x, (left + 60, top + 70));
            probe.wait_for(&["Drop(Over("]);
            x.hands(&["mouseup", "1"]);
            probe.wait_for(answer);
        }
    }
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
        left_out("ibus-m17n is not installed");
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

/// fcitx shows the composition itself in programs of X11, so it has to know where the caret is.
#[test]
fn an_input_method_finds_the_caret_on_x11() {
    let _alone = alone();
    let Some(mut x) =
        x11::Desktop::start("x-fcitx", false).filter(|_| installed(&["dbus-daemon", "fcitx5"]))
    else {
        return;
    };
    if !std::path::Path::new("/usr/share/fcitx5/inputmethod/pinyin.conf").exists() {
        left_out("fcitx5-pinyin is not installed");
        return;
    }
    let _bus = x.start_bus();
    let settings = x.folder.join("config");
    std::fs::create_dir_all(settings.join("fcitx5")).unwrap();
    let profile = "[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=pinyin\n\n\
         [Groups/0/Items/0]\nName=pinyin\nLayout=\n\n[GroupOrder]\n0=Default\n";
    std::fs::write(settings.join("fcitx5/profile"), profile).unwrap();
    let _fcitx = Running::start(
        x.command("fcitx5")
            .env("XDG_CONFIG_HOME", &settings)
            .env("XDG_DATA_HOME", x.folder.join("data"))
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    );
    let mut probe = x.probe(&[("PROBE_TEXT", "1"), ("XMODIFIERS", "@im=fcitx")]);
    // The caret of the probe is at 20, 30 and 18 high.
    let covered = |x: &x11::Desktop, left: usize, top: usize| {
        x.screenshot().at(x11::LEFT + left, x11::TOP + top) != color(left, top, 480, 320)
    };
    // Until it is there and has read its words, keys are only what is on them. Newer versions then show their name at the caret for a
    // moment, which isn't a composition.
    until("the composition is below the caret", || {
        let before = probe.lines().len();
        x.hands(&["key", "--delay", "60", "a"]);
        std::thread::sleep(Duration::from_millis(500));
        let typed = probe.lines()[before..]
            .iter()
            .any(|l| l.starts_with("text "));
        !typed && covered(&x, 25, 60)
    });
    assert!(!covered(&x, 25, 40) && !covered(&x, 15, 60));
    x.hands(&["key", "--delay", "60", "space"]);
    probe.wait_for(&["Commit", "啊"]);
}
