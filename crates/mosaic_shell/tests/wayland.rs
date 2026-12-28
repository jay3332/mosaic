//! The probe on Wayland: with sway, which draws title bars itself, and with weston, which doesn't. Both run without a display.
#![cfg(all(target_os = "linux", feature = "wayland"))]

mod support;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use support::wayland::{Desktop, LEFT, SCREEN, TOP, User, at, focus};
use support::*;

const ENTER: u32 = 28;
const CONTROL: u32 = 29;
const APOSTROPHE: u32 = 40;
const SHIFT: u32 = 42;
const A: u32 = 30;
const C: u32 = 46;
const E: u32 = 18;
const V: u32 = 47;
const X: u32 = 45;

#[test]
fn pictures_are_exact_and_waiting_costs_nothing() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("idle", "") else {
        return;
    };
    let mut probe = sway.probe(&[]);
    sway.shows_probe(Place(LEFT, TOP, 480, 320), None);
    let image = sway.screenshot();
    assert_eq!(image.at(LEFT - 1, TOP), [0x20, 0x40, 0x60]);
    assert_eq!(image.at(LEFT + 480, TOP + 319), [0x20, 0x40, 0x60]);
    // Things settle, then nothing happens for five seconds.
    std::thread::sleep(Duration::from_secs(1));
    let before = probe.sleeps();
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(probe.sleeps() - before, 0, "it woke up without a reason");
    probe.forget();
    sway.tell(&["resize", "set", "640", "400"]);
    probe.wait_for(&["Resized", "width: 640, height: 400"]);
    probe.wait_for(&["frame 1 640x400"]);
    // Sway keeps the middle where it was.
    sway.shows_probe(Place(LEFT - 80, TOP - 40, 640, 400), None);
    sway.tell(&["fullscreen", "enable"]);
    probe.wait_for(&["State", "fullscreen: true"]);
    let (width, height) = (SCREEN.0 as usize, SCREEN.1 as usize);
    sway.shows_probe(Place(0, 0, width, height), None);
    sway.tell(&["kill"]);
    probe.wait_for(&["CloseRequested"]);
    probe.finish();
}

#[test]
fn mouse_and_trackpad() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("mouse", "") else {
        return;
    };
    let mut user = User::new(&sway.socket(), false);
    let mut probe = sway.probe(&[]);
    let (x, y) = at(50, 60);
    user.move_to(x, y, SCREEN);
    probe.wait_for(&[
        "Pointer",
        "phase: Move",
        "position: Point { x: 50.0, y: 60.0 }",
    ]);
    user.button(0x110, true);
    let line = probe.wait_for(&["Pointer", "phase: Down"]);
    assert!(
        line.contains("button: Some(Primary), buttons: Buttons(1)"),
        "{line}"
    );
    // The arrow covers what is below and to the right of its tip.
    sway.shows("a red dot around the pointer", |i| {
        i.at(x as usize - 4, y as usize - 3) == [255, 0, 0]
    });
    sway.shows_probe(Place(LEFT, TOP, 480, 320), Some((50, 60)));
    // Holding the button, the window hears of the pointer outside, too.
    user.move_to(x - 100, y, SCREEN);
    probe.wait_for(&["Pointer", "phase: Move", "x: -50.0"]);
    user.button(0x110, false);
    probe.wait_for(&["Pointer", "phase: Up", "buttons: Buttons(0)"]);
    probe.wait_for(&["Pointer", "phase: Leave"]);
    user.move_to(x + 10, y, SCREEN);
    user.button(0x111, true);
    user.button(0x111, false);
    probe.wait_for(&["phase: Down", "Some(Secondary)"]);
    user.wheel(2);
    let line = probe.wait_for(&["Wheel"]);
    assert!(
        line.contains("delta: Point { x: 0.0, y: 6.0 }, unit: Lines, phase: Single"),
        "{line}"
    );
    user.swipe(&[5.0, 7.5]);
    probe.wait_for(&["Wheel", "y: 5.0 }, unit: Pixels, phase: Started"]);
    probe.wait_for(&["Wheel", "y: 7.5 }, unit: Pixels, phase: Moved"]);
    probe.wait_for(&["Wheel", "y: 0.0 }, unit: Pixels, phase: Ended"]);
}

#[test]
fn keys_accents_and_repetition() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("keys", "") else {
        return;
    };
    let mut user = User::new(&sway.socket(), false);
    let mut probe = sway.probe(&[("PROBE_TEXT", "1")]);
    focus(&mut user, &mut probe);
    user.tap(A);
    let line = probe.wait_for(&["Key", "pressed: true"]);
    assert!(
        line.contains(
            r#"named: Character, character: "a", base: "a", text: "a", physical: KeyA, repeat: false"#
        ),
        "{line}"
    );
    user.chord(SHIFT, A);
    probe.wait_for(&["named: Shift", "shift: true"]);
    probe.wait_for(&[r#"character: "A", base: "a", text: "A""#, "shift: true"]);
    probe.wait_for(&["Modifiers { shift: false"]);
    // An accent and a letter make one character, shown while it is composed.
    user.tap(APOSTROPHE);
    probe.wait_for(&["named: Process"]);
    probe.wait_for(&["Preedit", "´"]);
    user.tap(E);
    probe.wait_for(&["named: Process"]);
    probe.wait_for(&["Commit", "é"]);
    probe.wait_for(&["text \"aAé\""]);
    user.chord(CONTROL, C);
    let line = probe.wait_for(&["Key", "physical: KeyC", "pressed: true"]);
    assert!(
        line.contains(r#"character: "c", base: "c", text: "", "#)
            && line.contains("shortcut: true"),
        "{line}"
    );
    // Sway repeats 25 times a second after 600 ms.
    probe.forget();
    user.key(A, true);
    std::thread::sleep(Duration::from_millis(1000));
    user.key(A, false);
    std::thread::sleep(Duration::from_millis(300));
    let repeated = |p: &Probe| {
        p.lines()
            .iter()
            .filter(|l| l.contains("repeat: true"))
            .count()
    };
    let count = repeated(&probe);
    assert!((6..=13).contains(&count), "{count} repetitions");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        repeated(&probe),
        count,
        "it goes on after the key was released"
    );
    user.tap(ENTER);
    probe.wait_for(&["named: Enter", r#"text: "", "#]);
}

#[test]
fn the_clipboard_goes_both_ways() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("clipboard", "").filter(|_| installed(&["wl-copy", "wl-paste"]))
    else {
        return;
    };
    let mut user = User::new(&sway.socket(), false);
    // Much more than fits into a pipe.
    let long = "Größe 1234 ".repeat(30_000);
    let file = sway.folder.join("text");
    std::fs::write(&file, &long).unwrap();
    let mut probe = sway.probe(&[("PROBE_TEXT", "1"), ("PROBE_COPY", "before any key")]);
    focus(&mut user, &mut probe);
    user.tap(A);
    probe.wait_for(&["text \"a\""]);
    let paste = || {
        // Fails while there is nothing.
        let result = sway.command("wl-paste").arg("-n").output().unwrap();
        String::from_utf8_lossy(&result.stdout).into_owned()
    };
    until(
        "what was copied without a key arrives with the next one",
        || paste() == "before any key",
    );
    user.chord(CONTROL, C);
    until("another copy replaces it", || paste() == "copied a");
    // Our own text comes back without the server.
    user.chord(CONTROL, V);
    probe.wait_for(&["Clipboard", "Some(\"copied a\")"]);
    quietly(
        sway.command("sh")
            .args(["-c", "wl-copy < \"$0\""])
            .arg(&file),
    );
    std::thread::sleep(Duration::from_millis(200));
    probe.forget();
    user.chord(CONTROL, V);
    let line = probe.wait_for(&["Clipboard"]);
    assert!(
        line.contains(long.trim_end()),
        "{} bytes of {}",
        line.len(),
        long.len()
    );
    quietly(sway.command("wl-copy").args(["-t", "image/png", "x"]));
    std::thread::sleep(Duration::from_millis(200));
    user.chord(CONTROL, V);
    probe.wait_for(&["Clipboard", "None"]);
}

#[test]
fn what_is_selected_goes_both_ways() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("primary", "").filter(|_| installed(&["wl-copy", "wl-paste"]))
    else {
        return;
    };
    let read = |more: &[&str]| {
        let mut command = sway.command("wl-paste");
        // Fails while there is nothing.
        let result = command.arg("-n").args(more).output().unwrap();
        String::from_utf8_lossy(&result.stdout).into_owned()
    };
    let mut user = User::new(&sway.socket(), false);
    quietly(sway.command("wl-copy").args(["--primary", "from before"]));
    let mut probe = sway.probe(&[
        ("PROBE_TOLD", "1"),
        ("PROBE_PRIMARY", "1"),
        ("PROBE_COPY", "copied"),
    ]);
    focus(&mut user, &mut probe);
    let (x, y) = at(100, 100);
    user.move_to(x, y, SCREEN);
    let mut middle = |probe: &mut Probe| {
        probe.forget();
        user.button(0x112, true);
        user.button(0x112, false);
        probe.wait_for(&["paste"]);
        probe.wait_for(&["notice Clipboard"])
    };
    // Also what was there before the program.
    let line = middle(&mut probe);
    assert!(line.contains("Some(\"from before\")"), "{line}");
    let long = "Größe 1234 ".repeat(30_000);
    probe.tell(&format!("select {long}"));
    until("the long text arrives", || read(&["--primary"]) == long);
    let line = middle(&mut probe);
    assert!(line.contains(long.trim_end()));
    // Nothing selected leaves it there.
    probe.tell("select ");
    probe.wait_for(&["done select "]);
    assert_eq!(read(&["--primary"]), long);
    quietly(sway.command("wl-copy").args(["--primary", "of another"]));
    std::thread::sleep(Duration::from_millis(200));
    let line = middle(&mut probe);
    assert!(line.contains("Some(\"of another\")"), "{line}");
    quietly(sway.command("wl-copy").args(["--primary", "--clear"]));
    std::thread::sleep(Duration::from_millis(200));
    assert!(middle(&mut probe).contains("None"));
    assert_eq!(read(&[]), "copied");
}

/// Stops a program in the middle of what it does, or lets it go on.
fn stop(program: &Running, stopped: bool) {
    let signal = if stopped {
        libc::SIGSTOP
    } else {
        libc::SIGCONT
    };
    // SAFETY: a signal to a child that hasn't been waited for.
    unsafe { libc::kill(program.0.id() as i32, signal) };
}

/// Runs a program that stays in the background, so nobody may wait for its output.
#[track_caller]
fn quietly(command: &mut Command) {
    let status = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    assert!(status.unwrap().success());
}

/// The server refuses a copy after somebody else has copied something, until there is another key or button, and says nothing about it.
#[test]
fn a_copy_that_was_refused_is_not_on_the_clipboard() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("refused", "").filter(|_| installed(&["wl-copy", "wl-paste"]))
    else {
        return;
    };
    let mut user = User::new(&sway.socket(), false);
    let mut probe = sway.probe(&[("PROBE_TOLD", "1")]);
    focus(&mut user, &mut probe);
    let paste = || output(sway.command("wl-paste").arg("-n"));
    let mut agree = |sent: &str, there: &str| {
        probe.tell(&format!("copy {sent}"));
        // At once, and when the server has answered.
        probe.tell("v");
        probe.wait_for(&["Clipboard"]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(paste(), there);
        probe.tell("v");
        probe.wait_for(&[&format!("Some({there:?})")]);
    };
    agree("first", "first");
    agree("second", "second");
    quietly(sway.command("wl-copy").arg("newer"));
    agree("late", "newer");
    agree("later", "newer");
    user.tap(A);
    agree("with a key", "with a key");
    // A window without the keyboard hears of it when it gets that again.
    let other = sway.probe(&[]);
    probe.wait_for(&["Focus(false)"]);
    quietly(sway.command("wl-copy").arg("newest"));
    probe.tell("copy from behind");
    probe.wait_for(&["done copy"]);
    drop(other);
    probe.wait_for(&["Focus(true)"]);
    probe.tell("v");
    probe.wait_for(&["Some(\"newest\")"]);
}

/// The program waits a moment at its end for those who want its last copy, but not as long as somebody asks again and again.
#[test]
fn a_program_ends_although_its_copy_is_wanted() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("wanted", "").filter(|_| installed(&["wl-paste"])) else {
        return;
    };
    let mut user = User::new(&sway.socket(), false);
    let mut probe = sway.probe(&[]);
    focus(&mut user, &mut probe);
    let again = "while true; do wl-paste -n > /dev/null 2>&1; sleep 0.05; done";
    let _curious = Running::start(sway.command("sh").args(["-c", again]));
    user.chord(CONTROL, X);
    probe.finish();
}

#[test]
fn others_are_slow_with_the_clipboard() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("slow", "").filter(|_| installed(&["wl-copy", "wl-paste"]))
    else {
        return;
    };
    let mut user = User::new(&sway.socket(), false);
    let long = "Größe 1234 ".repeat(30_000);
    let file = sway.folder.join("text");
    std::fs::write(&file, &long).unwrap();
    let copied = format!("@{}", file.display());
    let mut probe = sway.probe(&[("PROBE_TEXT", "1"), ("PROBE_COPY", &copied)]);
    focus(&mut user, &mut probe);
    user.tap(A);
    probe.wait_for(&["text \"a\""]);
    // Somebody asks for more than fits into a pipe, and doesn't read it. Nobody here may turn in circles or wait for that.
    let mut reader = Running::start(sway.command("wl-paste").stdout(Stdio::piped()));
    std::thread::sleep(Duration::from_millis(500));
    let before = probe.sleeps();
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(probe.sleeps() - before, 0, "it woke up without a reason");
    user.tap(A);
    probe.wait_for(&["text \"aa\""]);
    let mut text = String::new();
    let mut rest = reader.0.stdout.take().unwrap();
    std::io::Read::read_to_string(&mut rest, &mut text).unwrap();
    assert!(text.trim_end() == long.trim_end(), "{} bytes", text.len());
    // Somebody has something, under a name in capitals, but says nothing.
    let mut command = sway.command("wl-copy");
    command.args(["--foreground", "-t", "TEXT/PLAIN", "Größe"]);
    let owner = Running::start(&mut command);
    until("it has the clipboard", || {
        let types = sway.command("wl-paste").arg("-l").output().unwrap();
        String::from_utf8_lossy(&types.stdout).contains("TEXT/PLAIN")
    });
    stop(&owner, true);
    probe.forget();
    user.chord(CONTROL, V);
    user.tap(A);
    probe.wait_for(&["text \"aaa\""]);
    assert_eq!(probe.wait(&["Clipboard"], Duration::ZERO), None);
    probe.wait_for(&["Clipboard", "None"]);
    stop(&owner, false);
    user.chord(CONTROL, V);
    probe.wait_for(&["Clipboard", "Some(\"Größe\")"]);
}

#[test]
fn input_methods_compose_delete_and_commit() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("ime", "") else {
        return;
    };
    let mut user = User::new(&sway.socket(), true);
    let mut probe = sway.probe(&[("PROBE_TEXT", "1")]);
    user.wait_for_field();
    user.compose(Some(("ni", 0, 2)), (0, 0), None);
    probe.wait_for(&["Preedit { text: \"ni\", cursor: Some(0..2), replace: None }"]);
    user.compose(None, (0, 0), Some("你好"));
    probe.wait_for(&["Commit { text: \"你好\", replace: None }"]);
    probe.wait_for(&["text \"你好\""]);
    // What it says before that is about the old text, and the server throws it away.
    let sees = |user: &mut User, text: &str| {
        until("the input method sees the new text", || {
            user.sync();
            user.surrounding == Some((text.into(), 6, 6))
        });
    };
    sees(&mut user, "你好");
    // Deletes the last character and puts another in its place.
    user.compose(None, (3, 0), Some("们"));
    probe.wait_for(&["Commit { text: \"们\", replace: Some(3..6) }"]);
    probe.wait_for(&["text \"你们\""]);
    sees(&mut user, "你们");
    user.compose(Some(("x", -1, -1)), (0, 0), None);
    probe.wait_for(&["Preedit { text: \"x\", cursor: None, replace: None }"]);
    user.compose(None, (0, 0), None);
    probe.wait_for(&["Preedit { text: \"\", cursor: None, replace: None }"]);
    // Without a field there is nothing to compose in.
    user.chord(CONTROL, 23);
    until("the field is left", || {
        user.sync();
        !user.active
    });
}

#[test]
fn fractional_scales_are_sharp() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("scale", "output HEADLESS-1 mode 1200x900@60Hz scale 1.5")
    else {
        return;
    };
    let mut probe = sway.probe(&[("PROBE_SIZE", "300x200")]);
    std::thread::sleep(Duration::from_millis(200));
    let lines = probe.lines();
    let frames: Vec<_> = lines.iter().filter(|l| l.starts_with("frame")).collect();
    assert!(frames.last().unwrap().contains("450x300"), "{frames:?}");
    assert!(frames.last().unwrap().contains("scale=1.5"), "{frames:?}");
    // One device pixel for each of ours. The screen's size is a multiple of the scale, otherwise the screenshot isn't exact.
    sway.shows_probe(Place(LEFT * 3 / 2, TOP * 3 / 2, 450, 300), None);
    sway.tell(&["output", "HEADLESS-1", "scale", "2"]);
    probe.wait_for(&["Resized", "width: 600, height: 400, scale: 2.0"]);
}

#[test]
fn the_desktop_ends_before_the_program() {
    let _alone = alone();
    let Some(mut desktop) = Desktop::sway("ends", "") else {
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
    let busy = desktop.probe(&[("PROBE_ANIMATE", "1")]);
    drop(desktop);
    for probe in [quiet, busy] {
        let error = probe.finish_without_a_desktop();
        assert!(error.contains("server"), "{error}");
    }
}

#[test]
fn two_windows_and_animation() {
    let _alone = alone();
    // Beside each other: newer versions of sway don't ask for pictures of a window that another one covers.
    let Some(sway) = Desktop::sway(
        "two",
        "for_window [title=\"Probe 2\"] move position 520 330",
    ) else {
        return;
    };
    let mut probe = sway.probe(&[
        ("PROBE_WINDOWS", "2"),
        ("PROBE_ANIMATE", "1"),
        ("PROBE_LOG_FRAMES", "1"),
    ]);
    probe.wait_for(&["frame 2 "]);
    std::thread::sleep(Duration::from_secs(1));
    let lines = probe.lines();
    for window in ["frame 1 ", "frame 2 "] {
        let times: Vec<f64> = lines
            .iter()
            .filter(|l| l.starts_with(window))
            .map(|l| l.split("time=").nth(1).unwrap().parse().unwrap())
            .collect();
        // 60 a second, no more, and each for a later picture. The first ones come sooner, because a new window doesn't wait for the display.
        let steady = &times[3..];
        let span = steady[steady.len() - 1] - steady[0];
        let rate = (steady.len() - 1) as f64 / span * 1000.0;
        assert!((40.0..63.0).contains(&rate), "{rate} frames per second");
        assert!(times.windows(2).all(|t| t[1] > t[0]), "{times:?}");
        assert!(steady.windows(2).all(|t| t[1] > t[0] + 5.0), "{times:?}");
        // After the first frames the buffers are used again.
        let last = lines.iter().rfind(|l| l.starts_with(window)).unwrap();
        assert!(!last.contains("age=0"), "{last}");
    }
    sway.tell(&["kill"]);
    probe.wait_for(&["closed"]);
    sway.tell(&["kill"]);
    probe.wait_for(&["closed"]);
}

#[test]
fn transparent_windows_show_what_is_behind() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("clear", "") else {
        return;
    };
    let _probe = sway.probe(&[("PROBE_CLEAR", "1"), ("PROBE_BARE", "1")]);
    let (width, height) = (480, 320);
    sway.shows("half of the probe on the background", |image| {
        [(0, 0), (100, 50), (479, 319)].iter().all(|&(x, y)| {
            let wanted = color(x, y, width, height);
            let is = image.at(LEFT + x, TOP + y);
            (0..3).all(|i| {
                let behind = f64::from([0x20, 0x40, 0x60][i]);
                let mixed = (f64::from(wanted[i]) * 128.0 + behind * 127.0) / 255.0;
                (f64::from(is[i]) - mixed).abs() <= 2.0
            })
        })
    });
}

/// Labwc does what windows ask for, while sway keeps their size to itself.
#[test]
fn our_own_title_bar_works() {
    let _alone = alone();
    if !installed(&["labwc", "grim"]) {
        return;
    }
    let folder = Folder::new("bar");
    let config = "<labwc_config><placement><policy>center</policy></placement></labwc_config>";
    std::fs::write(folder.join("rc.xml"), config).unwrap();
    let labwc = Desktop::start(folder, "labwc", "wayland-0");
    // What wlroots chooses.
    let screen = (1280, 720);
    let bar = 36;
    let mut user = User::new(&labwc.socket(), false);
    user.move_to(1, 1, screen);
    let mut probe = labwc.probe(&[("MOSAIC_TITLE_BAR", "own")]);
    // The window's place includes the bar, which is above the content.
    let (left, top) = ((1280 - 480) / 2, (720 - 320 - bar) / 2);
    labwc.shows_probe(Place(left, top + bar, 480, 320), None);
    assert_eq!(labwc.screenshot().at(left + 200, top + 5), [0xeb; 3]);
    // Around it is a shadow that the edge of the desktop doesn't count.
    let shadow = labwc.screenshot().at(left + 200, top + bar + 320 + 1);
    assert_ne!(shadow, [0xeb; 3]);
    let button = |n: usize, width: usize| (width - 34 * n - 19, 18);
    let to = |user: &mut User, x: usize, y: usize| {
        user.move_to((left + x) as u32, (top + y) as u32, screen)
    };
    let (x, y) = button(1, 480);
    to(&mut user, x, y);
    user.click();
    probe.wait_for(&["Resized", "width: 1280, height: 684"]);
    probe.wait_for(&["State", "maximized: true"]);
    user.move_to(700, 18, screen);
    labwc.shows_probe(Place(0, bar, 1280, 684), Some((700, 0)));
    // A double click brings the old size back.
    user.click();
    user.click();
    probe.wait_for(&["Resized", "width: 480, height: 320"]);
    labwc.shows_probe(Place(left, top + bar, 480, 320), Some((700 - left, 0)));
    // Dragging the corner changes the size.
    to(&mut user, 480 + 3, bar + 320 + 3);
    user.button(0x110, true);
    to(&mut user, 480 + 30, bar + 320 + 20);
    to(&mut user, 480 + 63, bar + 320 + 43);
    user.button(0x110, false);
    probe.wait_for(&["Resized", "width: 540, height: 360"]);
    labwc.shows_probe(Place(left, top + bar, 540, 360), Some((540, 360)));
    // Dragging the bar moves the window, from the first movement that is more than a trembling hand.
    to(&mut user, 200, 18);
    user.button(0x110, true);
    to(&mut user, 210, 28);
    to(&mut user, 250, 68);
    user.button(0x110, false);
    labwc.shows_probe(Place(left + 40, top + 40 + bar, 540, 360), Some((200, 0)));
    let (x, y) = button(0, 540);
    to(&mut user, 40 + x, 40 + y);
    user.click();
    probe.wait_for(&["CloseRequested"]);
}

#[test]
fn weston_leaves_title_bars_to_programs() {
    let _alone = alone();
    if !installed(&["weston", "weston-screenshooter"]) {
        return;
    }
    let folder = Folder::new("weston");
    let config = "[shell]\npanel-position=none\nbackground-color=0xff204060\n\
                  startup-animation=none\nanimation=none\n";
    std::fs::write(folder.join("weston.ini"), config).unwrap();
    let mut command = isolated("weston", &folder);
    command
        .args([
            "--backend=headless",
            "--renderer=pixman",
            "--width=1000",
            "--height=700",
            "--debug",
        ])
        .args(["--idle-time=0", "--socket=wl"])
        .arg(format!("--config={}", folder.join("weston.ini").display()))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _server = Running::start(&mut command);
    until("weston starts", || folder.join("wl").exists());
    let client = |program: PathBuf| {
        let mut command = isolated(program, &folder);
        command.env("WAYLAND_DISPLAY", "wl").current_dir(&folder.0);
        command
    };
    let mut probe = Probe::start(client(probe_path("")), &[("PROBE_SIZE", "400x300")]);
    probe.wait_for(&["frame 1 400x300"]);
    std::thread::sleep(Duration::from_millis(700));
    output(&mut client("weston-screenshooter".into()));
    let mut files = std::fs::read_dir(&folder.0)
        .unwrap()
        .flatten()
        .map(|e| e.path());
    let shot = files
        .find(|p| p.extension().is_some_and(|e| e == "png"))
        .unwrap();
    if !installed(&["convert"]) {
        return;
    }
    let file = folder.join("shot.ppm");
    output(
        Command::new("convert")
            .arg(&shot)
            .args(["-depth", "8"])
            .arg(&file),
    );
    let image = Image::read(&file);
    // Weston chooses the place.
    let blue = color(0, 0, 400, 300);
    let next = color(16, 0, 400, 300);
    let corner = (0..image.width * image.height)
        .map(|i| (i % image.width, i / image.width))
        .find(|&(x, y)| {
            image.at(x, y) == blue
                && x + 400 <= image.width
                && y + 300 <= image.height
                && image.at(x + 16, y) == next
        });
    let (x, y) = corner.expect("the window isn't there");
    assert_eq!(image.difference(Place(x, y, 400, 300), None), None);
    let bar = image.at(x + 100, y - 18);
    assert!(
        bar[0] == bar[1] && bar[0] > 0xe0,
        "{bar:?} instead of a title bar"
    );
}

#[test]
fn devices_and_displays_come_and_go() {
    let _alone = alone();
    let Some(sway) = Desktop::sway("devices", "") else {
        return;
    };
    // Without a keyboard the window that the desktop shows as active has the focus.
    let mut probe = sway.probe(&[]);
    probe.wait_for(&["Focus(true)"]);
    let mut user = User::new(&sway.socket(), false);
    let (x, y) = at(50, 60);
    user.move_to(x, y, SCREEN);
    probe.wait_for(&["phase: Move", "x: 50.0, y: 60.0"]);
    focus(&mut user, &mut probe);
    probe.forget();
    user.button(0x110, true);
    probe.wait_for(&["phase: Down"]);
    // Everything is unplugged at once, with a button held down.
    drop(user);
    // Some versions of the desktop let go of it themselves, and others say nothing, which ends the press without a click.
    let end = probe.wait_for(&["kind: Mouse", "buttons: Buttons(0)"]);
    assert!(
        ["phase: Up", "phase: Cancel"]
            .iter()
            .any(|w| end.contains(w)),
        "{end}"
    );
    probe.wait_for(&["kind: Mouse", "phase: Leave"]);
    probe.forget();
    sway.tell(&["output", "HEADLESS-1", "scale", "2"]);
    probe.wait_for(&["Resized", "scale: 2.0"]);
    // The only display is unplugged, and another one comes.
    sway.tell(&["output", "HEADLESS-1", "unplug"]);
    std::thread::sleep(Duration::from_millis(500));
    let before = probe.sleeps();
    std::thread::sleep(Duration::from_secs(1));
    let woke = probe.sleeps() - before;
    assert!(woke <= 1, "it woke up {woke} times without a display");
    sway.tell(&["create_output"]);
    let mode = format!("{}x{}@60Hz", SCREEN.0, SCREEN.1);
    sway.tell(&["output", "HEADLESS-2", "mode", &mode]);
    sway.tell(&["output", "HEADLESS-2", "bg", "#204060", "solid_color"]);
    probe.wait_for(&["Resized", "scale: 1.0"]);
    // Newer versions of sway keep the middle of the window where it was in the display before, not its corner.
    let place = [&LEFT.to_string(), &TOP.to_string()];
    sway.tell(&["[app_id=\".*\"]", "move", "position", place[0], place[1]]);
    sway.shows_probe(Place(LEFT, TOP, 480, 320), None);
}
