//! What goes from one program to another in GNOME and KDE: the clipboard, what is dragged from windows of other toolkits, and the focus.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use std::path::PathBuf;
use std::time::Duration;

use support::bus::python;
use support::desk::{Desk, Found, LEFT, MIDDLE};
use support::*;

/// Keys, by their numbers in Linux.
const CTRL: u32 = 29;
const ESCAPE: u32 = 1;
const A: u32 = 30;
const X: u32 = 45;
const C: u32 = 46;
const V: u32 = 47;

fn script() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/support/drag.py"]
        .iter()
        .collect()
}

/// Opens a window to drag these from.
fn source(desk: &Desk, what: &[&str]) -> Option<Probe> {
    let mut command = desk.command(python(&script())?);
    command
        .env("GDK_BACKEND", "wayland")
        .arg(script())
        .args(what);
    let mut source = Probe::run(command);
    source.wait_for(&["ready"]);
    Some(source)
}

/// The color of that window.
const SOURCE: [u8; 3] = [200, 30, 160];

/// Drags from there to a place in the probe's window, without letting go.
fn drag(desk: &mut Desk, window: Found, x: f64, y: f64) {
    // The desktop decides where the window is. Its upper end shows even when the probe's window is above it.
    let from = desk.find_color(SOURCE);
    desk.point(from.0, from.1);
    desk.button(LEFT, true);
    let to = desk.global(window, x, y);
    for step in 1..=10 {
        let part = |from: f64, to: f64| from + (to - from) * f64::from(step) / 10.0;
        desk.point(part(from.0, to.0), part(from.1, to.1));
    }
}

#[track_caller]
fn takes_what_is_dropped(desk: &mut Desk) {
    // Low, so that none of the two windows covers the places in the other one that matter when both are in the middle.
    let mut probe = desk.probe(&[("PROBE_SIZE", "480x120")]);
    let window = desk.find(480.0, 120.0);
    let files = ["file:///tmp/Gr%C3%B6%C3%9Fe%20a.png", "file:///b"];
    let cases: [(&[&str], &str); 3] = [
        (&files, r#"files: ["/tmp/Größe a.png", "/b"], text: None"#),
        (
            &["https://example.org/a?b=1"],
            r#"files: [], text: Some("https://example.org/a?b=1")"#,
        ),
        (&["Grüße 语"], r#"files: [], text: Some("Grüße 语")"#),
    ];
    for (what, arrives) in cases {
        let Some(mut source) = source(desk, what) else {
            return;
        };
        drag(desk, window, 60.0, 70.0);
        probe.wait_for(&["Drop(Over(Point { x: 60.0, y: 70.0 }))"]);
        desk.button(LEFT, false);
        let place = "Drop(Dropped { position: Point { x: 60.0, y: 70.0 }";
        probe.wait_for(&[place, arrives]);
        source.wait_for(&["end copy"]);
        // Escape and other places end it without anything.
        drag(desk, window, 60.0, 70.0);
        probe.wait_for(&["Drop(Over("]);
        desk.tap(ESCAPE);
        probe.wait_for(&["Drop(Left)"]);
        desk.button(LEFT, false);
        source.wait_for(&["failed"]);
        drag(desk, window, 60.0, 70.0);
        probe.wait_for(&["Drop(Over("]);
        desk.away();
        probe.wait_for(&["Drop(Left)"]);
        desk.button(LEFT, false);
        source.wait_for(&["failed"]);
        let lines = source.lines();
        assert!(!lines.iter().any(|l| l == "delete"), "{lines:?}");
        assert_eq!(probe.wait(&["Dropped"], Duration::ZERO), None);
    }
}

/// What is on the clipboard, for other programs.
fn clipboard(desk: &Desk) -> String {
    let result = desk.command("wl-paste").arg("-n").output().unwrap();
    String::from_utf8_lossy(&result.stdout).into_owned()
}

/// Copies long text in both directions.
#[track_caller]
fn shares_the_clipboard(desk: &mut Desk) {
    let long = "Grüße 语 🙂\n".repeat(100_000);
    let file = desk.folder.join("long");
    std::fs::write(&file, &long).unwrap();
    let copied = format!("@{}", file.display());
    let mut probe = desk.probe(&[("PROBE_COPY", &copied)]);
    probe.wait_for(&["Focus(true)"]);
    // Only somebody who does something in a window may copy.
    desk.tap(A);
    until("the long text arrives", || clipboard(desk) == long);
    // Without a type it asks xdg-mime, if that is there, which may say in KDE that this is no text.
    let mut other = desk.command("sh");
    other
        .args(["-c", "exec wl-copy -t text/plain < \"$0\""])
        .arg(&file);
    assert!(other.status().unwrap().success());
    desk.chord(CTRL, V);
    probe.wait_for(&["notice Clipboard", "Grüße 语 🙂"]);
    // What we copy ourselves replaces it for everybody, also for us.
    desk.chord(CTRL, C);
    until("the short text arrives", || clipboard(desk) == "copied ");
    desk.chord(CTRL, V);
    probe.wait_for(&["notice Clipboard", "Some(\"copied \")"]);
}

/// Selects something in one window, and pastes it in others with the middle button.
#[track_caller]
fn shares_what_is_selected(desk: &mut Desk) {
    let selected = |desk: &Desk| {
        let mut command = desk.command("wl-paste");
        let result = command.args(["-n", "--primary"]).output().unwrap();
        String::from_utf8_lossy(&result.stdout).into_owned()
    };
    let told = [("PROBE_TOLD", "1"), ("PROBE_PRIMARY", "1")];
    let mut large = desk.probe(&told);
    let behind = desk.find(480.0, 320.0);
    large.wait_for(&["Focus(true)"]);
    let mut small = desk.probe(&[told[0], told[1], ("PROBE_SIZE", "200x100")]);
    desk.find(200.0, 100.0);
    large.wait_for(&["Focus(false)"]);
    desk.tap(A);
    small.tell("select mine");
    until("others get it", || selected(desk) == "mine");
    // The click also brings the keyboard to the window, and with it what is selected.
    small.wait_for(&["done select"]);
    large.forget();
    desk.point_in(behind, 12.0, 300.0);
    desk.button(MIDDLE, true);
    desk.button(MIDDLE, false);
    large.wait_for(&["paste"]);
    large.wait_for(&["notice Clipboard", "Some(\"mine\")"]);
    let mut other = desk.command("wl-copy");
    assert!(
        other
            .args(["--primary", "of another"])
            .status()
            .unwrap()
            .success()
    );
    std::thread::sleep(Duration::from_millis(300));
    large.forget();
    desk.button(MIDDLE, true);
    desk.button(MIDDLE, false);
    large.wait_for(&["notice Clipboard", "Some(\"of another\")"]);
}

/// Copies something in the moment in which the program ends.
#[track_caller]
fn leaves_its_text_behind(desk: &mut Desk) {
    let mut probe = desk.probe(&[]);
    probe.wait_for(&["Focus(true)"]);
    desk.chord(CTRL, X);
    probe.finish();
    until("somebody has kept the text", || clipboard(desk) == "last ");
}

#[test]
fn others_drop_something_in_gnome() {
    let _alone = alone();
    if let Some(mut desk) = Desk::gnome("gnome-drop", &[1.0]) {
        takes_what_is_dropped(&mut desk);
    }
}

#[test]
fn others_drop_something_in_kde() {
    let _alone = alone();
    if let Some(mut desk) = Desk::kde("kde-drop", &[1.0]) {
        takes_what_is_dropped(&mut desk);
    }
}

#[test]
fn text_is_copied_in_gnome() {
    let _alone = alone();
    if installed(&["wl-copy", "wl-paste"])
        && let Some(mut desk) = Desk::gnome("gnome-clipboard", &[1.0])
    {
        leaves_its_text_behind(&mut desk);
        shares_the_clipboard(&mut desk);
    }
}

#[test]
fn what_is_selected_is_pasted_in_gnome() {
    let _alone = alone();
    if installed(&["wl-copy", "wl-paste"])
        && let Some(mut desk) = Desk::gnome("gnome-primary", &[1.0])
    {
        // From 50 on, GNOME has it only for those who turn it on.
        let mut settings = desk.command("gsettings");
        settings.args(["set", "org.gnome.desktop.interface"]);
        output(settings.args(["gtk-enable-primary-paste", "true"]));
        shares_what_is_selected(&mut desk);
    }
}

#[test]
fn what_is_selected_is_pasted_in_kde() {
    let _alone = alone();
    if installed(&["wl-copy", "wl-paste"])
        && let Some(mut desk) = Desk::kde("kde-primary", &[1.0])
    {
        shares_what_is_selected(&mut desk);
    }
}

#[test]
fn text_is_copied_in_kde() {
    let _alone = alone();
    if installed(&["gdbus", "klipper", "wl-copy", "wl-paste"])
        && let Some(mut desk) = Desk::kde("kde-clipboard", &[1.0])
    {
        // It keeps the text of programs that end. In GNOME the shell does that itself.
        let mut klipper = desk.command("klipper");
        klipper.env("QT_QPA_PLATFORM", "wayland");
        // Its reports of crashes are windows, and it doesn't always survive the long text.
        desk.run(klipper.env("KDE_DEBUG", "1"));
        let mut wait = desk.command("gdbus");
        wait.args(["wait", "--session", "--timeout", "20", "org.kde.klipper"]);
        assert!(wait.status().unwrap().success());
        // It has the name before it listens.
        std::thread::sleep(Duration::from_millis(1500));
        leaves_its_text_behind(&mut desk);
        shares_the_clipboard(&mut desk);
    }
}

/// A link that was opened with the keyboard brings the window of the program that shows it to the front, even where the desktop is strict.
#[track_caller]
fn links_raise_other_programs(desk: &mut Desk) {
    use std::os::unix::fs::PermissionsExt as _;
    const U: u32 = 22;
    // This is what the probe opens links with.
    let folder = desk.folder.join("programs");
    std::fs::create_dir(&folder).unwrap();
    let (opener, said) = (folder.join("xdg-open"), desk.folder.join("token"));
    let part = said.with_extension("part");
    let says = format!(
        "#!/bin/sh\necho $XDG_ACTIVATION_TOKEN > {0}\nmv {0} {1}\n",
        part.display(),
        said.display()
    );
    std::fs::write(&opener, says).unwrap();
    std::fs::set_permissions(&opener, std::fs::Permissions::from_mode(0o755)).unwrap();
    let script = script().with_file_name("raise.py");
    let Some(python) = python(&script) else {
        return;
    };
    let mut command = desk.command(python);
    command
        .env("GTK_A11Y", "none")
        .env("GSK_RENDERER", "cairo")
        .arg(script);
    let mut other = Probe::run(command);
    other.wait_for(&["active True"]);
    let paths = format!("{}:/usr/bin:/bin", folder.display());
    let mut probe = desk.probe(&[("PATH", &paths)]);
    let window = desk.find(480.0, 320.0);
    desk.point_in(window, 100.0, 100.0);
    desk.click();
    other.wait_for(&["active False"]);
    other.tell("raise nonsense");
    desk.chord(CTRL, U);
    until("the link is opened", || said.exists());
    // By then the keys are up, as when a browser needs a moment.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(other.wait(&["active True"], Duration::ZERO), None);
    let token = std::fs::read_to_string(&said).unwrap();
    other.tell(&format!("raise {}", token.trim()));
    other.wait_for(&["active True"]);
    probe.wait_for(&["Focus(false)"]);
}

#[test]
fn links_raise_other_programs_in_gnome() {
    let _alone = alone();
    if let Some(mut desk) = Desk::gnome("gnome-links", &[1.0]) {
        links_raise_other_programs(&mut desk);
    }
}

#[test]
fn links_raise_other_programs_in_kde() {
    let _alone = alone();
    if let Some(mut desk) = Desk::kde("kde-links", &[1.0]) {
        links_raise_other_programs(&mut desk);
    }
}
