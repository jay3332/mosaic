//! The probe on X11, in a server without a display.
#![cfg(all(target_os = "linux", feature = "x11"))]

mod support;

use std::process::{Command, Stdio};
use std::time::Duration;

use support::x11::{Desktop, LEFT, TOP};
use support::*;

#[test]
fn pictures_are_exact_and_waiting_costs_nothing() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-idle", false) else {
        return;
    };
    let mut probe = x.probe(&[]);
    x.shows_probe(Place(LEFT, TOP, 480, 320), None);
    std::thread::sleep(Duration::from_secs(1));
    let before = probe.sleeps();
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(probe.sleeps() - before, 0, "it woke up without a reason");
    let window = x.window();
    for (width, height) in [(640, 400), (300, 200), (301, 201)] {
        x.hands(&[
            "windowsize",
            &window,
            &width.to_string(),
            &height.to_string(),
        ]);
        probe.wait_for(&["Resized", &format!("width: {width}, height: {height}")]);
        x.shows_probe(Place(LEFT, TOP, width, height), None);
    }
    // Something that covered it goes away: the picture comes back without the program.
    let frames = probe
        .lines()
        .iter()
        .filter(|l| l.starts_with("frame"))
        .count();
    let mut second = Probe::start(x.command(probe_path("")), &[("PROBE_SIZE", "200x100")]);
    second.wait_for(&["frame 1"]);
    drop(second);
    x.shows_probe(Place(LEFT, TOP, 301, 201), None);
    assert!(frames <= 5, "{frames} frames for four sizes");
    x.hands(&["windowunmap", "--sync", &window]);
    x.hands(&["windowmap", "--sync", &window]);
    x.shows_probe(Place(LEFT, TOP, 301, 201), None);
}

#[test]
fn a_window_manager_moves_maximizes_and_closes() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-managed", true) else {
        return;
    };
    let mut probe = x.probe(&[]);
    let window = x.window();
    let property = |name: &str| output(x.command("xprop").args(["-id", &window, name]));
    assert!(
        property("WM_CLASS").contains("\"org.mosaic.Probe\""),
        "{}",
        property("WM_CLASS")
    );
    assert!(property("_NET_WM_NAME").contains("\"Probe 1\""));
    assert!(property("WM_NORMAL_HINTS").contains("program specified minimum size: 120 by 80"));
    assert!(property("_NET_WM_PID").contains(&probe.child.id().to_string()));
    probe.forget();
    x.hands(&["key", "ctrl+m"]);
    probe.wait_for(&["State", "maximized: true"]);
    x.hands(&["key", "ctrl+m"]);
    probe.wait_for(&["State", "maximized: false"]);
    x.hands(&["key", "ctrl+f"]);
    probe.wait_for(&["Resized", "width: 1000, height: 700"]);
    x.shows_probe(Place(0, 0, 1000, 700), Some((900, 600)));
    x.hands(&["key", "ctrl+f"]);
    probe.wait_for(&["Resized", "width: 480, height: 320"]);
    x.hands(&["key", "ctrl+r"]);
    probe.wait_for(&["Resized", "width: 300, height: 200"]);
    x.hands(&["key", "ctrl+t"]);
    until("the new title", || {
        property("_NET_WM_NAME").contains("Probe with another title")
    });
    x.hands(&["key", "alt+F4"]);
    probe.wait_for(&["CloseRequested"]);
    probe.finish();
}

#[test]
fn mouse() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-mouse", false) else {
        return;
    };
    let mut probe = x.probe(&[]);
    let (at_x, at_y) = ((LEFT + 50).to_string(), (TOP + 60).to_string());
    x.hands(&["mousemove", &at_x, &at_y]);
    probe.wait_for(&[
        "Pointer",
        "phase: Move",
        "Point { x: 50.0, y: 60.0 }",
        "buttons: Buttons(0)",
    ]);
    x.hands(&["mousedown", "1"]);
    probe.wait_for(&["phase: Down", "button: Some(Primary), buttons: Buttons(1)"]);
    until("a red dot around the pointer", || {
        x.screenshot().at(LEFT + 46, TOP + 57) == [255, 0, 0]
    });
    x.shows_probe(Place(LEFT, TOP, 480, 320), Some((50, 60)));
    x.hands(&["mousemove", "20", "10"]);
    probe.wait_for(&[
        "phase: Move",
        "Point { x: -80.0, y: -70.0 }",
        "buttons: Buttons(1)",
    ]);
    x.hands(&["mouseup", "1"]);
    probe.wait_for(&["phase: Up", "button: Some(Primary), buttons: Buttons(0)"]);
    probe.wait_for(&["phase: Leave"]);
    x.hands(&[
        "mousemove",
        &at_x,
        &at_y,
        "keydown",
        "shift",
        "click",
        "3",
        "keyup",
        "shift",
    ]);
    probe.wait_for(&["phase: Down", "Some(Secondary)", "shift: true"]);
    x.hands(&["click", "5"]);
    probe.wait_for(&[
        "Wheel",
        "delta: Point { x: 0.0, y: 3.0 }, unit: Lines, phase: Single",
    ]);
    x.hands(&["click", "4"]);
    probe.wait_for(&[
        "Wheel",
        "delta: Point { x: 0.0, y: -3.0 }, unit: Lines, phase: Single",
    ]);
    x.hands(&["click", "7"]);
    probe.wait_for(&[
        "Wheel",
        "delta: Point { x: 3.0, y: 0.0 }, unit: Lines, phase: Single",
    ]);
    // The wheel is not a button.
    assert!(!probe.lines().iter().any(|l| l.contains("Some(Middle)")));
    x.hands(&["click", "8"]);
    probe.wait_for(&["phase: Down", "Some(Back)"]);
}

#[test]
fn keys_accents_and_repetition() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-keys", false).filter(|_| installed(&["setxkbmap"])) else {
        return;
    };
    output(x.command("setxkbmap").args(["us", "-variant", "intl"]));
    let mut probe = x.probe(&[("PROBE_TEXT", "1")]);
    x.hands(&["key", "a"]);
    probe.wait_for(&[r#"pressed: true, named: Character, character: "a", base: "a", text: "a", physical: KeyA, repeat: false"#]);
    x.hands(&["key", "shift+a"]);
    probe.wait_for(&["named: Shift"]);
    probe.wait_for(&[
        r#"character: "A", base: "a", text: "A", physical: KeyA"#,
        "shift: true",
    ]);
    // An accent and a letter make one character.
    x.hands(&["key", "dead_acute", "e"]);
    probe.wait_for(&["Commit", "é"]);
    probe.wait_for(&["text \"aAé\""]);
    x.hands(&["key", "ctrl+c"]);
    let line = probe.wait_for(&["pressed: true", "physical: KeyC"]);
    assert!(
        line.contains(r#"character: "c", base: "c", text: "", "#)
            && line.contains("shortcut: true"),
        "{line}"
    );
    x.hands(&["key", "Return", "Left", "F5", "BackSpace"]);
    for name in ["Enter", "Left", "F5", "Backspace"] {
        probe.wait_for(&["pressed: true", &format!("named: {name},")]);
    }
    let repeated = |p: &Probe| {
        p.lines()
            .iter()
            .filter(|l| l.contains("repeat: true"))
            .count()
    };
    x.hands(&["keydown", "a"]);
    std::thread::sleep(Duration::from_millis(1000));
    x.hands(&["keyup", "a"]);
    std::thread::sleep(Duration::from_millis(200));
    let count = repeated(&probe);
    assert!((10..=22).contains(&count), "{count} repetitions");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        repeated(&probe),
        count,
        "it goes on after the key was released"
    );
    // One press and one release, although the server sends pairs.
    let lines = probe.lines();
    let held = lines
        .iter()
        .filter(|l| l.contains("physical: KeyA"))
        .skip(4);
    let once = held.filter(|l| !l.contains("repeat: true")).count();
    assert_eq!(once, 2, "{}", lines.join("\n"));
}

#[test]
fn the_clipboard_goes_both_ways() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-clipboard", false).filter(|_| installed(&["xclip"])) else {
        return;
    };
    let long = "Größe 1234 ".repeat(60_000);
    let file = x.folder.join("text");
    std::fs::write(&file, &long).unwrap();
    let quietly = |command: &mut Command| {
        let status = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        assert!(status.unwrap().success());
    };
    let paste = || {
        output(
            x.command("xclip")
                .args(["-o", "-selection", "clipboard", "-t", "UTF8_STRING"]),
        )
    };
    let mut probe = x.probe(&[("PROBE_PASTE", "1")]);
    probe.read = 0;
    probe.wait_for(&["Clipboard", "None"]);
    drop(probe);
    let mut probe = x.probe(&[
        ("PROBE_TEXT", "1"),
        ("PROBE_COPY", &format!("@{}", file.display())),
    ]);
    // Too long for one property, so it goes in parts.
    assert!(paste() == long, "{} bytes of {}", paste().len(), long.len());
    x.hands(&["key", "a", "ctrl+c"]);
    until("another copy replaces it", || paste() == "copied a");
    x.hands(&["key", "ctrl+v"]);
    probe.wait_for(&["Clipboard", "Some(\"copied a\")"]);
    quietly(
        x.command("xclip")
            .args(["-i", "-selection", "clipboard"])
            .arg(&file),
    );
    probe.forget();
    x.hands(&["key", "ctrl+v"]);
    let line = probe.wait_for(&["Clipboard"]);
    assert!(
        line.contains(long.trim_end()),
        "{} bytes of {}",
        line.len(),
        long.len()
    );
}

#[test]
fn displays_with_many_pixels() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-scale", false).filter(|_| installed(&["xrdb"])) else {
        return;
    };
    let resources = x.folder.join("resources");
    std::fs::write(&resources, "Xft.dpi: 144\n").unwrap();
    output(x.command("xrdb").arg("-merge").arg(&resources));
    let mut probe = x.probe(&[("PROBE_SIZE", "200x100")]);
    x.shows_probe(Place(LEFT, TOP, 300, 150), None);
    let (at_x, at_y) = ((LEFT + 150).to_string(), (TOP + 75).to_string());
    x.hands(&["mousemove", &at_x, &at_y]);
    probe.wait_for(&["Pointer", "Point { x: 100.0, y: 50.0 }"]);
    probe.forget();
    std::fs::write(&resources, "Xft.dpi: 192\n").unwrap();
    output(x.command("xrdb").arg("-merge").arg(&resources));
    probe.wait_for(&[
        "Resized",
        "size: Size { width: 200.0, height: 100.0 }, width: 400, height: 200, scale: 2.0",
    ]);
    drop(probe);
    x.hands(&["mousemove", "900", "600"]);
    let mut probe = x.probe(&[("PROBE_SIZE", "200x100"), ("MOSAIC_SCALE", "3")]);
    probe.forget();
    x.shows_probe(Place(LEFT, TOP, 600, 300), None);
}

#[test]
fn the_desktop_ends_before_the_program() {
    let _alone = alone();
    let Some(mut desktop) = Desktop::start("x-ends", false) else {
        return;
    };
    let bus = installed(&["dbus-daemon"]).then(|| desktop.start_bus());
    let quiet = desktop.probe(&[]);
    std::thread::sleep(Duration::from_millis(500));
    // Without the message bus everything else goes on, and nobody asks for it again and again.
    drop(bus);
    std::thread::sleep(Duration::from_millis(200));
    let before = quiet.sleeps();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(quiet.sleeps() - before, 0, "it woke up without a reason");
    let animate = [("PROBE_ANIMATE", "1")];
    let mut busy = Probe::start(desktop.command(probe_path("")), &animate);
    busy.wait_for(&["frame 1 "]);
    drop(desktop);
    for probe in [quiet, busy] {
        let error = probe.finish_without_a_desktop();
        assert!(error.contains("server"), "{error}");
    }
}

/// The library goes on with collecting requests then, behind the end of its memory.
#[test]
fn the_desktop_ends_while_the_program_talks_to_it() {
    let _alone = alone();
    let Some(desktop) = Desktop::start("x-talks", false) else {
        return;
    };
    let mut probe = desktop.probe(&[("PROBE_TOLD", "1")]);
    probe.tell("titles 200000");
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(probe.wait(&["done titles"], Duration::ZERO), None);
    drop(desktop);
    let error = probe.finish_without_a_desktop();
    assert!(error.contains("server"), "{error}");
}

#[test]
fn two_windows_and_animation() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-two", false) else {
        return;
    };
    let mut probe = x.probe(&[
        ("PROBE_WINDOWS", "2"),
        ("PROBE_ANIMATE", "1"),
        ("PROBE_LOG_FRAMES", "1"),
    ]);
    probe.wait_for(&["frame 2 "]);
    std::thread::sleep(Duration::from_secs(1));
    let lines = probe.lines();
    for window in ["frame 1 ", "frame 2 "] {
        let mine = || lines.iter().filter(|l| l.starts_with(window));
        let times: Vec<f64> = mine()
            .map(|l| l.split("time=").nth(1).unwrap().parse().unwrap())
            .collect();
        let rate = (times.len() - 1) as f64 / (times[times.len() - 1] - times[0]) * 1000.0;
        assert!((40.0..63.0).contains(&rate), "{rate} frames per second");
        assert!(times.windows(2).all(|t| t[1] > t[0] + 5.0), "{times:?}");
        assert!(!mine().next_back().unwrap().contains("age=0"));
    }
    x.hands(&["key", "ctrl+w"]);
    probe.wait_for(&["closed"]);
    let window = output(
        x.command("xdotool")
            .args(["search", "--onlyvisible", "--name", "^Probe"]),
    );
    assert_eq!(window.lines().count(), 1);
}

#[test]
fn windows_can_be_transparent_and_without_a_frame() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-clear", true).filter(|_| installed(&["xwininfo", "xprop"]))
    else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_CLEAR", "1"), ("PROBE_BARE", "1")]);
    probe.read = 0;
    let window = x.window();
    // Alpha goes to the server. What shows through is up to a compositor, which this server doesn't have.
    let about = output(x.command("xwininfo").args(["-id", &window]));
    assert!(about.contains("Depth: 32"), "{about}");
    let extents = output(
        x.command("xprop")
            .args(["-id", &window, "_NET_FRAME_EXTENTS"]),
    );
    assert!(extents.contains("= 0, 0, 0, 0"), "{extents}");
    let opaque = about_an_opaque_window(&x);
    assert!(opaque.contains("Depth: 24"), "{opaque}");
}

fn about_an_opaque_window(x: &Desktop) -> String {
    let mut probe = Probe::start(x.command(probe_path("")), &[("PROBE_SIZE", "150x100")]);
    probe.wait_for(&["frame 1 "]);
    let windows = x.hands(&["search", "--sync", "--onlyvisible", "--name", "^Probe 1$"]);
    windows
        .lines()
        .map(|id| output(x.command("xwininfo").args(["-id", id])))
        .find(|about| about.contains("Width: 150"))
        .unwrap()
}

/// The size and the frame of the window of the probe that nobody said a size for, as other programs see them.
fn usual_window(x: &Desktop, variables: &[(&str, &str)]) -> ([usize; 2], [usize; 2]) {
    let command = x.command(probe_path(""));
    let mut probe = Probe::start(command, &[&[("PROBE_SIZE", "usual")], variables].concat());
    probe.wait_for(&["frame 1 "]);
    let window = x.window();
    let numbers = |text: &str| -> Vec<usize> {
        let words = text.split(|c: char| !c.is_ascii_digit());
        words.filter_map(|word| word.parse().ok()).collect()
    };
    let place = x.hands(&["getwindowgeometry", "--shell", &window]);
    let line = |name: &str| {
        let line = place.lines().find(|line| line.starts_with(name));
        numbers(line.unwrap())[0]
    };
    let mut command = x.command("xprop");
    let frame = output(command.args(["-id", &window, "_NET_FRAME_EXTENTS"]));
    let frame = match numbers(&frame)[..] {
        [left, right, top, bottom] => [left + right, top + bottom],
        _ => [0, 0],
    };
    ([line("WIDTH="), line("HEIGHT=")], frame)
}

#[test]
fn a_window_without_a_size_fits_on_the_screen() {
    let _alone = alone();
    if !installed(&["xprop"]) {
        return;
    }
    let Some(x) = Desktop::with_screen("x-large", true, "1920x1080") else {
        return;
    };
    assert_eq!(usual_window(&x, &[]).0, [1280, 800]);
    // The screen has only 960 by 540 px then.
    let ([width, height], [sides, bars]) = usual_window(&x, &[("MOSAIC_SCALE", "2")]);
    assert!(
        (1918..=1920).contains(&(width + sides)),
        "{width} and {sides}"
    );
    assert!(
        (1078..=1080).contains(&(height + bars)),
        "{height} and {bars}"
    );
    drop(x);
    let Some(x) = Desktop::with_screen("x-small", true, "1024x768") else {
        return;
    };
    let ([width, height], [sides, bars]) = usual_window(&x, &[]);
    assert!(bars > 0, "openbox has title bars");
    assert_eq!([width + sides, height + bars], [1024, 768]);
    assert_eq!(usual_window(&x, &[("PROBE_BARE", "1")]).0, [1024, 768]);
    // Who says that it can't be resized gets what was asked for.
    assert_eq!(usual_window(&x, &[("PROBE_FIXED", "1")]).0, [1280, 800]);
    drop(x);
    let Some(x) = Desktop::with_screen("x-panel", false, "1024x768") else {
        return;
    };
    assert_eq!(usual_window(&x, &[]).0, [1024, 768]);
    // Two desktops, and a panel at the top of the second one, where the person is.
    for (name, value) in [
        ("_NET_WORKAREA", "0, 0, 1024, 768, 0, 28, 1024, 740"),
        ("_NET_CURRENT_DESKTOP", "1"),
    ] {
        let mut command = x.command("xprop");
        output(command.args(["-root", "-f", name, "32c", "-set", name, value]));
    }
    assert_eq!(usual_window(&x, &[]).0, [1024, 740]);
}

#[test]
fn what_is_selected_goes_both_ways() {
    let _alone = alone();
    let Some(x) = Desktop::start("x-primary", false).filter(|_| installed(&["xclip"])) else {
        return;
    };
    let read = |selection: &str| {
        let mut command = x.command("xclip");
        command.args(["-o", "-selection", selection, "-t", "UTF8_STRING"]);
        let result = command.output().unwrap();
        // When nobody has any at first, xclip asks once more for the old type in Latin 1. Somebody may have some by then.
        let text = String::from_utf8(result.stdout).ok();
        text.filter(|_| result.status.success())
    };
    // Only programs that have said so take part in it.
    let mut other = x.probe(&[("PROBE_TOLD", "1")]);
    other.tell("select mine");
    other.tell("selected");
    other.wait_for(&["notice Clipboard", "None"]);
    assert_eq!(read("primary"), None);
    drop(other);
    let long = "Größe 1234 ".repeat(60_000);
    let mut probe = x.probe(&[
        ("PROBE_TOLD", "1"),
        ("PROBE_PRIMARY", "1"),
        ("PROBE_COPY", "copied"),
    ]);
    until("the clipboard has the text", || {
        read("clipboard").as_deref() == Some("copied")
    });
    assert_eq!(read("primary"), None);
    let middle = |probe: &mut Probe| {
        probe.forget();
        x.hands(&["mousemove", "150", "150", "click", "2"]);
        probe.wait_for(&["paste"]);
        probe.wait_for(&["notice Clipboard"])
    };
    assert!(middle(&mut probe).contains("None"));
    probe.tell(&format!("select {long}"));
    until("the long text arrives", || {
        read("primary").as_ref() == Some(&long)
    });
    assert!(middle(&mut probe).contains(long.trim_end()));
    // Nothing selected leaves it there.
    probe.tell("select ");
    probe.wait_for(&["done select "]);
    assert_eq!(read("primary").as_ref(), Some(&long));
    let file = x.folder.join("text");
    std::fs::write(&file, format!("other {long}")).unwrap();
    let mut command = x.command("xclip");
    command.args(["-i", "-selection", "primary"]).arg(&file);
    let quiet = command.stdout(Stdio::null()).stderr(Stdio::null());
    assert!(quiet.status().unwrap().success());
    let line = middle(&mut probe);
    assert!(line.contains("other Größe") && line.contains(long.trim_end()));
    // Both at once, and the clipboard is what it was.
    probe.forget();
    probe.tell("selected");
    probe.tell("v");
    probe.wait_for(&["notice Clipboard", "Some(\"copied\")"]);
    probe.wait_for(&["notice Clipboard", "other"]);
    assert_eq!(read("clipboard").as_deref(), Some("copied"));
}
