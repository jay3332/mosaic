//! The probe on macOS, on the desktop of whoever runs the tests, who should leave mouse and keyboard alone meanwhile.
//!
//! Typing and clicking needs the permission to control the computer, for the terminal that the tests run in. Without it those tests are skipped.
#![cfg(target_os = "macos")]

mod support;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use support::mac::{self, COMMAND, OPTION, SHIFT, code};
use support::*;

/// Where the content of the window goes, in points.
const LEFT: usize = 200;
const TOP: usize = 150;
/// The same, for the mouse.
const X: f64 = LEFT as f64;
const Y: f64 = TOP as f64;

fn probe(variables: &[(&str, &str)]) -> Probe {
    let mut probe = Probe::start(Command::new(probe_path("")), variables);
    probe.wait_for(&["frame 1 "]);
    probe
}

#[test]
fn pictures_are_the_right_way_up_and_waiting_costs_nothing() {
    let _alone = alone();
    let probe = probe(&[
        ("PROBE_AT", &format!("{LEFT},{TOP}")),
        ("PROBE_BARE", "1"),
        ("PROBE_SECONDS", "20"),
    ]);
    let metrics = probe.lines().join("\n");
    // In the first five seconds the system wakes every program a hundred times a second, to find out how long the start takes: samples show
    // `__alm_execute_when_main_queue_idle_with_condition` in libapp_launch_measurement.dylib.
    let id = probe.child.id();
    let mut before = work(id);
    until("the system has measured the start", || {
        std::thread::sleep(Duration::from_secs(1));
        let last = std::mem::replace(&mut before, work(id));
        before.1 - last.1 <= 2
    });
    std::thread::sleep(Duration::from_secs(4));
    let after = work(id);
    let (used, wakes) = (after.0 - before.0, after.1 - before.1);
    eprintln!(
        "waiting for 4 seconds: {used:.2} ms of work, {wakes} wake-ups, {:.1} MB",
        after.2
    );
    assert!(
        used <= 5.0 && wakes <= 8,
        "{used} ms of work, {wakes} wake-ups without a reason"
    );

    let folder = Folder::new("mac");
    if let Some(image) = screenshot(&folder) {
        // Pixels in a point, from the line about the first frame: its width was asked for as 480 points.
        let scale = metrics.split("frame 1 ").nth(1).unwrap();
        let width: usize = scale.split('x').next().unwrap().parse().unwrap();
        let scale = width / 480;
        let (width, height) = (480 * scale, 320 * scale);
        for (x, y) in [(5, 5), (470, 5), (5, 310), (470, 310), (245, 155)] {
            let (x, y) = (x * scale, y * scale);
            let is = image.at(LEFT * scale + x, TOP * scale + y);
            let wanted = color(x, y, width, height);
            // The display has its own idea of these colors.
            let close = is.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 48);
            assert!(close, "{is:?} instead of {wanted:?} at {x}, {y}");
        }
    }
    probe.finish();
}

/// Milliseconds of work so far, how often it woke the processor, and its memory in megabytes.
fn work(process: u32) -> (f64, u64, f64) {
    // `rusage_info_v0`
    #[repr(C)]
    #[derive(Default)]
    struct Usage {
        uuid: [u8; 16],
        user: u64,
        system: u64,
        package_wakes: u64,
        wakes: u64,
        page_ins: u64,
        wired: u64,
        resident: u64,
        footprint: u64,
        start: u64,
        exit: u64,
    }
    unsafe extern "C" {
        fn proc_pid_rusage(process: i32, flavor: i32, usage: *mut Usage) -> i32;
        fn mach_timebase_info(info: *mut [u32; 2]) -> i32;
    }
    let (mut usage, mut base) = (Usage::default(), [1, 1]);
    // SAFETY: the structure is the one for this flavor, and there is room for both answers.
    unsafe {
        assert_eq!(proc_pid_rusage(process as i32, 0, &raw mut usage), 0);
        mach_timebase_info(&raw mut base);
    }
    let ticks = (usage.user + usage.system) as f64;
    (
        ticks * f64::from(base[0]) / f64::from(base[1]) / 1e6,
        usage.wakes + usage.package_wakes,
        usage.footprint as f64 / 1e6,
    )
}

/// How many frames of the first window were shown in a second.
fn rate(lines: &[String]) -> f64 {
    let times: Vec<f64> = lines
        .iter()
        .filter(|l| l.starts_with("frame 1 "))
        .map(|l| l.split("time=").nth(1).unwrap().parse().unwrap())
        .collect();
    assert!(times.windows(2).all(|t| t[1] > t[0]), "{times:?}");
    (times.len() - 1) as f64 / (times[times.len() - 1] - times[0]) * 1000.0
}

#[test]
fn animation_follows_the_display() {
    let _alone = alone();
    let probe = probe(&[
        ("PROBE_ANIMATE", "1"),
        ("PROBE_LOG_FRAMES", "1"),
        ("PROBE_SECONDS", "3"),
    ]);
    let lines = probe.finish();
    // Displays have 60 to 240 pictures a second. Virtual machines may be slower.
    let rate = rate(&lines);
    assert!((20.0..250.0).contains(&rate), "{rate} frames per second");
    // Nearly all of them go into a picture that was there before. When the compositor is late, it can take another one at any time.
    let frames: Vec<_> = lines.iter().filter(|l| l.starts_with("frame 1 ")).collect();
    let new = frames.iter().filter(|l| l.contains("age=0")).count();
    assert!(new * 4 < frames.len(), "{new} of {frames:#?}");
}

#[test]
fn the_clipboard_goes_both_ways() {
    let _alone = alone();
    let utf8 = ("LC_CTYPE", "UTF-8");
    let paste = || output(Command::new("pbpaste").env(utf8.0, utf8.1));
    let before = paste();
    let mut first = probe(&[("PROBE_COPY", "Größe"), ("PROBE_SECONDS", "1")]);
    until("pbpaste sees the copy", || paste() == "Größe");
    first.read = 0;
    first.finish();
    let mut second = probe(&[("PROBE_PASTE", "1"), ("PROBE_SECONDS", "1")]);
    second.read = 0;
    second.wait_for(&["Clipboard", "Some(\"Größe\")"]);
    second.finish();
    // What the user had there, as far as it was text.
    let mut copy = Command::new("pbcopy")
        .env(utf8.0, utf8.1)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut copy.stdin.take().unwrap(), before.as_bytes()).unwrap();
    copy.wait().unwrap();
}

/// Another program that uses the clipboard, with the parts of the system for that.
struct Board(Folder);

impl Board {
    fn run(&self, script: &str) -> Command {
        let mut command = Command::new("osascript");
        let start = "ObjC.import('AppKit'); const board = $.NSPasteboard.generalPasteboard; \
                     const file = name => $.NSData.dataWithContentsOfFile(name);";
        command.args(["-l", "JavaScript", "-e", &format!("{start} {script}")]);
        command.current_dir(self.0.join("."));
        command
    }

    fn types(&self) -> Vec<String> {
        let script = "ObjC.deepUnwrap(board.pasteboardItems.valueForKey('types')).join().replace(/,/g, '\\n')";
        output(&mut self.run(script))
            .lines()
            .map(str::to_owned)
            .collect()
    }

    /// What is there in this type.
    fn paste(&self, kind: &str) -> Vec<u8> {
        let to = self.0.join("pasted");
        let _ = std::fs::remove_file(&to);
        let data = format!("board.dataForType('{kind}').writeToFileAtomically('pasted', false)");
        output(&mut self.run(&data));
        std::fs::read(to).unwrap_or_default()
    }

    fn copy(&self, kind: &str, bytes: &[u8]) {
        std::fs::write(self.0.join("copied"), bytes).unwrap();
        let script = format!("board.clearContents; board.setDataForType(file('copied'), '{kind}')");
        output(&mut self.run(&script));
    }
}

/// The number that the probe says for these bytes.
fn sum(bytes: &[u8]) -> String {
    let add = |sum: u32, &b: &u8| sum.wrapping_mul(31).wrapping_add(b as i8 as u32);
    let sum = bytes.iter().fold(1, add);
    format!("content {} bytes, sum {sum}", bytes.len())
}

#[test]
fn many_forms_go_both_ways() {
    let _alone = alone();
    let other = Board(Folder::new("board"));
    let mut probe = probe(&[("PROBE_TOLD", "1")]);
    let (file, folder) = (other.0.join("a b"), other.0.join("c"));
    std::fs::write(&file, "one").unwrap();
    std::fs::create_dir(&folder).unwrap();
    let (file, folder) = (file.display(), folder.display());
    probe.tell(&format!(
        "offer html=<b>Größe</b> 语|later:700:png=64x48|text=Größe 语|files={file};{folder}|application/x-own=1\\02"
    ));
    probe.wait_for(&["done offer"]);
    let mut types = Vec::new();
    until("it is there", || {
        types = other.types();
        types.iter().any(|t| t == "public.png")
    });
    let own = types
        .iter()
        .find(|t| t.starts_with("dyn."))
        .expect("own type");
    assert_eq!(other.paste(own), b"1\x002");
    let html = other.paste("public.html");
    assert!(
        String::from_utf8(html)
            .unwrap()
            .ends_with("utf-8\"><b>Größe</b> 语")
    );
    assert_eq!(other.paste("public.utf8-plain-text"), "Größe 语".as_bytes());
    let files = "const all = board.pasteboardItems, lines = []; \
        for (let i = 0; i < all.count; i++) { \
            const item = all.objectAtIndex(i); \
            lines.push(ObjC.deepUnwrap(item.types).join() + ' ' + ObjC.unwrap(item.stringForType('public.file-url'))); \
        } \
        lines.join('\\n')";
    let files = output(&mut other.run(files));
    let address = |path: &dyn std::fmt::Display| format!(" file://{path}").replace("a b", "a%20b");
    let mut lines = files.lines();
    assert!(
        lines.next().is_some_and(|l| l.ends_with(&address(&file)))
            && lines
                .next()
                .is_some_and(|l| l.trim_end_matches('/').ends_with(&address(&folder))),
        "{files}"
    );
    // Nobody wanted the picture yet, so nobody has made it.
    let lines = probe.lines().join("\n");
    assert!(!lines.contains("makes"), "{lines}");
    let png = other.paste("public.png");
    println!("{}", probe.wait_for(&["makes png on"]));
    assert!(png.starts_with(b"\x89PNG") && png.ends_with(b"IEND\xae\x42\x60\x82"));
    // What we have copied ourselves.
    for (form, content) in [
        ("html", r#"Some(Html("<b>Größe</b> 语"))"#),
        ("text", r#"Some(Text("Größe 语"))"#),
        ("files", &format!("Some(Files([\"{file}\", \"{folder}\"]))")),
        ("application/x-own", &sum(b"1\x002")),
        ("png", &sum(&png)),
        ("image/jpeg", "None"),
    ] {
        probe.tell(&format!("read {form}"));
        probe.wait_for(&["ontent", content]);
    }
    // Text alone goes the same way from now on.
    probe.tell("copy alone");
    until("the text", || {
        other.paste("public.utf8-plain-text") == b"alone"
    });

    // What others have copied.
    other.copy("public.html", "<i>é</i>".as_bytes());
    for (what, answer) in [
        ("forms", "[Html]"),
        ("read html", r#"Html("<i>é</i>")"#),
        ("read png", "None"),
        ("read files", "None"),
        ("read text", "None"),
    ] {
        probe.tell(what);
        let notice = if what == "forms" { "Forms" } else { "ontent" };
        probe.wait_for(&[notice, answer]);
    }
    for (kind, form, bytes, content) in [
        ("public.png", "png", &png[..], &*sum(&png)),
        // Not what its name says.
        ("public.png", "png", b"nonsense", "None"),
        ("public.tiff", "png", b"nonsense", "None"),
        ("public.jpeg", "image/jpeg", b"\xff\xd8", &sum(b"\xff\xd8")),
        (own, "application/x-own", b"own", &sum(b"own")),
    ] {
        other.copy(kind, bytes);
        probe.tell(&format!("read {form}"));
        probe.wait_for(&["ontent", content]);
    }
    // As the programs of the system copy pictures and files.
    std::fs::write(other.0.join("a.png"), &png).unwrap();
    output(&mut other.run(
        "const picture = $.NSImage.alloc.initWithContentsOfFile('a.png'); board.clearContents; \
         board.setDataForType(picture.TIFFRepresentation, 'public.tiff')",
    ));
    probe.tell("forms");
    probe.wait_for(&["ClipboardForms", "[Png]"]);
    probe.tell("read png");
    probe.wait_for(&["ClipboardContent", "Some(Png("]);
    // The system gets all but the first of them when somebody asks, so the other program has to be there.
    let mut command = other.run(
        "board.clearContents; board.writeObjects($([$.NSURL.fileURLWithPath('/usr/bin'), $.NSURL.fileURLWithPath('/etc')])); \
         $.NSFileManager.defaultManager.createFileAtPathContentsAttributes('ready', $(), $()); \
         $.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(60))",
    );
    let copies = Running::start(&mut command);
    until("the files are copied", || other.0.join("ready").exists());
    probe.tell("read files");
    probe.wait_for(&[r#"Files(["/usr/bin", "/etc"])"#]);
    drop(copies);

    // What was still to be made when the program ended.
    probe.tell("offer later:1200:png=64x48");
    probe.wait_for(&["done offer"]);
    probe.tell("q");
    probe.finish();
    assert!(other.paste("public.png") == png);
}

/// Another program that has copied something, and doesn't give it.
#[test]
fn nobody_can_hold_the_program_up() {
    let _alone = alone();
    let other = Board(Folder::new("board"));
    let mut probe = probe(&[("PROBE_TOLD", "1")]);
    let mut command = other.run(
        "ObjC.registerSubclass({name: 'Owner', methods: {'pasteboard:provideDataForType:': \
         {types: ['void', ['id', 'id']], implementation: () => {}}}}); \
         const owner = $.Owner.alloc.init; board.declareTypesOwner($(['public.png']), owner); \
         $.NSFileManager.defaultManager.createFileAtPathContentsAttributes('ready', $(), $()); \
         $.NSThread.sleepForTimeInterval(300)",
    );
    let owner = Running::start(&mut command);
    until("it has copied something", || other.0.join("ready").exists());
    let start = std::time::Instant::now();
    probe.tell("forms");
    probe.wait_for(&["ClipboardForms", "[Png]"]);
    probe.tell("read png");
    probe.wait_for(&["done read"]);
    probe.tell("title still there");
    probe.wait_for(&["done title"]);
    assert!(start.elapsed() < Duration::from_secs(3));
    // The system would wait longer.
    let answer = probe.wait(&["ClipboardContent", "None"], Duration::from_secs(30));
    assert!(answer.is_some());
    println!("the answer has come after {:?}", start.elapsed());
    probe.tell("copy after all");
    until("it can still copy", || {
        other.paste("public.utf8-plain-text") == b"after all"
    });
    drop(owner);
}

/// The probe in the usual place, with the focus. None when nobody may type and click.
fn used(variables: &[(&str, &str)]) -> Option<Probe> {
    if !mac::allowed() {
        return None;
    }
    // Out of the way.
    mac::move_to(X - 100.0, Y - 60.0);
    let at = format!("{LEFT},{TOP}");
    let mut all = vec![("PROBE_AT", at.as_str())];
    all.extend(variables);
    let mut probe = probe(&all);
    probe.read = 0;
    probe.wait_for(&["Focus(true)"]);
    std::thread::sleep(Duration::from_millis(500));
    Some(probe)
}

/// Whether a picture shows the content of this size at this place, both in pixels. The round corners of the window don't count.
fn shows(image: &Image, place: Place, scale: usize) -> Result<(), String> {
    let round = 32 * scale;
    let Place(left, top, width, height) = place;
    let mut most = 0;
    for y in 0..height {
        for x in 0..width {
            let corner = |a: usize, all: usize| a < round || a + round >= all;
            if corner(x, width) && corner(y, height) {
                continue;
            }
            let (is, wanted) = (image.at(left + x, top + y), color(x, y, width, height));
            let off = is.iter().zip(wanted).map(|(a, b)| a.abs_diff(b)).max();
            most = most.max(off.unwrap());
            if most > 48 {
                return Err(format!("{is:?} instead of {wanted:?} at {x}, {y}"));
            }
        }
    }
    eprintln!("{place:?} is off by {most} at most");
    Ok(())
}

/// Waits until the screen shows it.
fn until_shown(place: Place, scale: usize) {
    let folder = Folder::new("mac");
    let mut last = Ok(());
    for _ in 0..10 {
        let Some(image) = screenshot(&folder) else {
            return;
        };
        last = shows(&image, place, scale);
        if last.is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(300));
        if std::env::var_os("MOSAIC_SCREEN").is_some() {
            image.keep("wrong");
        }
    }
    panic!("{last:?}");
}

#[test]
fn mouse_buttons_and_wheels() {
    let _alone = alone();
    let Some(mut probe) = used(&[]) else { return };
    let at = (X + 50.0, Y + 60.0);
    mac::move_to(at.0, at.1);
    probe.wait_for(&["Pointer", "phase: Move", "x: 50.0, y: 60.0"]);
    for (button, name) in [
        (mac::LEFT, "Primary"),
        (mac::RIGHT, "Secondary"),
        (mac::MIDDLE, "Middle"),
    ] {
        mac::press(button, at.0, at.1);
        probe.wait_for(&["Pointer", "phase: Down", name]);
        mac::release(button, at.0, at.1);
        probe.wait_for(&["Pointer", "phase: Up", name]);
    }
    mac::scroll(false, 0, -3);
    let line = probe.wait_for(&["Wheel"]);
    assert!(
        line.contains("unit: Lines") && line.contains("phase: Single"),
        "{line}"
    );
    // Turned towards the user, the content goes up, and the numbers do, too.
    assert!(!line.contains("y: -"), "{line}");
    mac::scroll(true, 7, -20);
    let line = probe.wait_for(&["Wheel", "unit: Pixels"]);
    assert!(line.contains("x: -7.0, y: 20.0"), "{line}");
    // Held outside, and let go there.
    mac::press(mac::LEFT, at.0, at.1);
    mac::drag_to(X - 40.0, Y + 60.0);
    probe.wait_for(&["Pointer", "phase: Move", "x: -40.0, y: 60.0"]);
    mac::release(mac::LEFT, X - 40.0, Y + 60.0);
    probe.wait_for(&["Pointer", "phase: Up", "x: -40.0"]);
    probe.wait_for(&["Pointer", "phase: Leave"]);
}

#[test]
fn keys_accents_and_repetition() {
    let _alone = alone();
    let Some(mut probe) = used(&[("PROBE_TEXT", "1")]) else {
        return;
    };
    mac::tap(code('a'));
    probe.wait_for(&["Key", "pressed: true", "text: \"a\"", "KeyA"]);
    probe.wait_for(&["Key", "pressed: false", "KeyA"]);
    mac::with(SHIFT, code('b'));
    probe.wait_for(&["Modifiers", "shift: true"]);
    probe.wait_for(&["Key", "pressed: true, named: Shift", "ShiftLeft"]);
    probe.wait_for(&["text \"aB\""]);
    probe.wait_for(&["Key", "pressed: false, named: Shift", "ShiftLeft"]);
    // An accent, and the letter for it.
    mac::with(OPTION, code('e'));
    mac::tap(code('e'));
    probe.wait_for(&["text \"aBé\""]);
    const ARROW_LEFT: u16 = 123;
    mac::tap(ARROW_LEFT);
    probe.wait_for(&["Key", "named: Left"]);
    // Shortcuts come as keys, with their release.
    mac::with(COMMAND, code('c'));
    probe.wait_for(&[
        "Key",
        "pressed: true",
        "character: \"c\", base: \"c\", text: \"\"",
        "shortcut: true",
    ]);
    probe.wait_for(&["Key", "pressed: false", "character: \"c\""]);
    until("the text is on the clipboard", || {
        output(Command::new("pbpaste").env("LC_CTYPE", "UTF-8")) == "copied aBé"
    });
}

/// Types Japanese with the input method of macOS.
#[test]
fn an_input_method_composes() {
    let _alone = alone();
    if !mac::allowed() {
        return;
    }
    // First, because programs that already have the focus don't notice a change that comes from another program, although the menu bar does.
    let method = "com.apple.inputmethod.Kotoeri.RomajiTyping";
    let Some(_source) = mac::InputSource::new(&[method, &format!("{method}.Japanese")]) else {
        return;
    };
    let Some(mut probe) = used(&[("PROBE_TEXT", "1")]) else {
        return;
    };
    // It is another program, and has to start.
    std::thread::sleep(Duration::from_secs(3));
    probe.forget();
    for key in "nihonn".chars() {
        mac::tap(code(key));
        std::thread::sleep(Duration::from_millis(100));
    }
    let look = |name: &str| {
        if let Some(image) = screenshot(&Folder::new("mac-input")) {
            image.keep(name);
        }
    };
    if probe
        .wait(&["Preedit", "にほ"], Duration::from_secs(10))
        .is_none()
    {
        look("nothing");
        panic!("no composition: {:#?}", probe.lines());
    }
    // It converts words while they are typed. This shows what else there is.
    probe.wait_for(&["Preedit", "日本"]);
    mac::tap(code(' '));
    mac::tap(code(' '));
    std::thread::sleep(Duration::from_secs(1));
    look("candidates");
    // Once for the list, and once for the text.
    let mut line = None;
    for _ in 0..3 {
        mac::tap(code('\r'));
        line = probe.wait(&["Commit"], Duration::from_secs(2));
        if line.is_some() {
            break;
        }
    }
    let line = line.expect("the composition doesn't end");
    let text = line.split('"').nth(1).unwrap().to_owned();
    assert!(!text.is_empty(), "{line}");
    probe.wait_for(&[&format!("text \"{text}\"")]);
    // The keys belonged to it: no letter came as text, and the return key didn't, either.
    let lines = probe.lines();
    let leaked: Vec<_> = lines
        .iter()
        .filter(|l| l.contains("Key(") && l.contains("pressed: true"))
        .filter(|l| !l.contains("text: \"\"") || l.contains("named: Enter"))
        .collect();
    assert!(leaked.is_empty(), "{leaked:#?}");
}

#[test]
fn the_user_moves_and_resizes_the_window() {
    let _alone = alone();
    let Some(mut probe) = used(&[]) else { return };
    let scale = scale(&probe);
    // By the title bar.
    let bar = (X + 200.0, Y - 12.0);
    mac::press(mac::LEFT, bar.0, bar.1);
    for step in 1..=10 {
        mac::drag_to(bar.0 + f64::from(step) * 6.0, bar.1 + f64::from(step) * 4.0);
    }
    mac::release(mac::LEFT, bar.0 + 60.0, bar.1 + 40.0);
    probe.wait_for(&["Moved(Point { x: 260.0, y: 190.0 })"]);
    // By its corner. Each picture on the way has to be whole: the frame of one size around the content of another would show here.
    let corner = (X + 60.0 + 479.0, Y + 40.0 + 319.0);
    mac::press(mac::LEFT, corner.0, corner.1);
    let folder = Folder::new("mac-resizing");
    for step in 1..=5 {
        let (dx, dy) = (step * 24, step * 16);
        for part in 1..=8 {
            let part = f64::from(part) / 8.0 - 1.0;
            mac::drag_to(
                corner.0 + f64::from(dx) + 24.0 * part,
                corner.1 + f64::from(dy) + 16.0 * part,
            );
        }
        let (width, height) = (480 + dx as usize, 320 + dy as usize);
        probe.wait_for(&["Resized", &format!("width: {width}.0, height: {height}.0")]);
        std::thread::sleep(Duration::from_millis(100));
        if let Some(image) = screenshot(&folder) {
            image.keep(&format!("resizing-{step}"));
            let place = Place(
                (LEFT + 60) * scale,
                (TOP + 40) * scale,
                width * scale,
                height * scale,
            );
            shows(&image, place, scale).unwrap();
        }
    }
    mac::release(mac::LEFT, corner.0 + 120.0, corner.1 + 80.0);
    until_shown(
        Place(260 * scale, 190 * scale, 600 * scale, 400 * scale),
        scale,
    );
}

/// Pixels in a point, from the line about the first frame.
fn scale(probe: &Probe) -> usize {
    let lines = probe.lines().join("\n");
    let scale = lines.split("scale: ").nth(1).unwrap();
    let scale = scale.split(',').next().unwrap();
    scale.parse::<f32>().unwrap() as usize
}

#[test]
fn windows_change_their_state() {
    let _alone = alone();
    let Some(mut probe) = used(&[]) else { return };
    let scale = scale(&probe);
    let normal = Place(LEFT * scale, TOP * scale, 480 * scale, 320 * scale);
    let look = |name: &str| {
        std::thread::sleep(Duration::from_secs(2));
        if let Some(image) = screenshot(&Folder::new("mac-state")) {
            image.keep(name);
        }
    };
    mac::with(COMMAND, code('f'));
    probe.wait_for(&["State", "fullscreen: true"]);
    look("fullscreen");
    mac::with(COMMAND, code('f'));
    probe.wait_for(&["State", "fullscreen: false"]);
    until_shown(normal, scale);
    // The title bar does this, and the window can grow from there.
    mac::double_click(X + 200.0, Y - 12.0);
    probe.wait_for(&["State", "maximized: true"]);
    look("maximized");
    // The menu bar is above it now.
    let (place, _) = mac::Element::program(probe.child.id()).list("AXWindows")[0].place();
    mac::double_click(place.x + 200.0, place.y + 12.0);
    probe.wait_for(&["State", "maximized: false"]);
    until_shown(normal, scale);
    // The menu has a shortcut for this.
    mac::with(COMMAND, code('m'));
    probe.wait_for(&["State", "hidden: true"]);
    let window = &mac::Element::program(probe.child.id()).list("AXWindows")[0];
    assert!(window.set_flag("AXMinimized", false));
    probe.wait_for(&["State", "hidden: false"]);
    until_shown(normal, scale);
}

#[test]
fn covered_windows_draw_nothing() {
    let _alone = alone();
    let Some(mut probe) = used(&[
        ("PROBE_WINDOWS", "2"),
        ("PROBE_ANIMATE", "1"),
        ("PROBE_LOG_FRAMES", "1"),
    ]) else {
        return;
    };
    probe.wait_for(&["frame 2 "]);
    // The one in front becomes larger. In the same place its round corners let something of the other one be seen.
    let windows = mac::Element::program(probe.child.id()).list("AXWindows");
    let front = windows.iter().find(|w| w.text("AXTitle") == "Probe 2");
    assert!(front.unwrap().set_place(X - 80.0, Y - 80.0, 700.0, 500.0));
    probe.read = 0;
    probe.wait_for(&["event 1 State", "hidden: true"]);
    std::thread::sleep(Duration::from_millis(500));
    probe.forget();
    std::thread::sleep(Duration::from_secs(1));
    let lines = probe.lines().split_off(probe.read);
    let count = |name: &str| lines.iter().filter(|l| l.starts_with(name)).count();
    assert_eq!(count("frame 1 "), 0);
    assert!(count("frame 2 ") > 10, "{lines:?}");
    // The other one goes away.
    mac::with(COMMAND, code('w'));
    probe.wait_for(&["closed 2"]);
    probe.wait_for(&["event 1 State", "hidden: false"]);
    probe.wait_for(&["frame 1 "]);
}

#[test]
fn screen_readers_see_and_act() {
    let _alone = alone();
    let Some(mut probe) = used(&[]) else { return };
    let program = mac::Element::program(probe.child.id());
    let window = &program.list("AXWindows")[0];
    until("the tree is there", || window.find("Press me").is_some());
    let all = window.describe(0);
    eprintln!("{all}");
    let button = window.find("Press me").unwrap();
    assert_eq!(button.text("AXRole"), "AXButton");
    let (place, size) = button.place();
    // The probe says places in pixels.
    let scale = scale(&probe) as f64;
    assert_eq!(
        (
            (place.x - X) * scale,
            (place.y - Y) * scale,
            size.x * scale,
            size.y * scale
        ),
        (10.0, 10.0, 100.0, 30.0),
        "{all}"
    );
    assert!(button.act("AXPress"));
    probe.wait_for(&["Accessibility", "Click", "#2"]);
    let check = window.find("Check me").unwrap();
    assert_eq!(
        (check.text("AXRole"), check.text("AXValue")),
        ("AXCheckBox".into(), "0".into())
    );
    assert!(check.act("AXPress"));
    until("it is checked", || check.text("AXValue") == "1");
    let field = window.find("Text").unwrap();
    assert_eq!(field.text("AXRole"), "AXTextField");
    assert!(field.set_text("AXValue", "Größe"));
    until("the text is there", || field.text("AXValue") == "Größe");
}

#[test]
fn files_are_chosen_in_dialogs() {
    let _alone = alone();
    let folder = Folder::new("mac-dialog");
    let place = std::fs::canonicalize(&folder.0).unwrap();
    let file = place.join("probe.png");
    std::fs::write(&file, "").unwrap();
    // Otherwise it starts with the user's documents, which takes long the first time.
    let Some(mut probe) = used(&[("PROBE_FOLDER", place.to_str().unwrap())]) else {
        return;
    };
    mac::with(COMMAND, code('o'));
    probe.wait_for(&["dialog RequestId"]);
    std::thread::sleep(Duration::from_secs(2));
    let look = |name: &str| {
        if let Some(image) = screenshot(&folder) {
            image.keep(name);
        }
    };
    let mut line = None;
    for i in 0..12 {
        if i % 4 == 0 {
            // This opens a field for a path. What is typed until it is there may get lost, so then all of it again.
            mac::type_text("/");
            std::thread::sleep(Duration::from_secs(2));
            mac::select_line();
            mac::type_text(file.to_str().unwrap());
            std::thread::sleep(Duration::from_secs(1));
            look("path");
        }
        // Once for the field and once for the dialog, but it takes no notice while it still looks for the file.
        mac::tap(code('\r'));
        line = probe.wait(&["notice Dialog"], Duration::from_secs(2));
        if line.is_some() {
            break;
        }
        look("chosen");
    }
    let line = line.expect("nothing was chosen");
    assert!(line.contains(&format!("[{file:?}]")), "{line}");
    mac::with(COMMAND, code('s'));
    probe.wait_for(&["dialog RequestId"]);
    std::thread::sleep(Duration::from_secs(2));
    mac::tap(code('\u{1b}'));
    let line = probe.wait_for(&["notice Dialog"]);
    assert!(line.contains("[]"), "{line}");
}

#[test]
fn the_appearance_changes() {
    let _alone = alone();
    let mut probe = probe(&[]);
    let now = if probe.lines()[0].contains("dark: true") {
        "false"
    } else {
        "true"
    };
    let Some(dark) = mac::Dark::new() else {
        left_out("the appearance can't be changed");
        return;
    };
    probe.wait_for(&["appearance", &format!("dark: {now}")]);
    std::thread::sleep(Duration::from_secs(1));
    if let Some(image) = screenshot(&Folder::new("mac-dark")) {
        image.keep("other");
    }
    drop(dark);
    probe.wait_for(&["appearance", "dark: "]);
}

/// The accent color in the settings, which is the one of before again at the end.
struct Accent(Option<String>);

impl Accent {
    /// Does what the settings do: they write the number of the color and tell all programs.
    fn set(number: Option<&str>) {
        let mut defaults = Command::new("defaults");
        match number {
            Some(number) => defaults.args(["write", "-g", "AppleAccentColor", "-int", number]),
            None => defaults.args(["delete", "-g", "AppleAccentColor"]),
        };
        assert!(defaults.status().unwrap().success());
        let tell = "ObjC.import('Foundation');
            for (const name of ['AppleColorPreferencesChangedNotification', 'AppleAquaColorVariantChanged'])
              $.NSDistributedNotificationCenter.defaultCenter
                .postNotificationNameObjectUserInfoDeliverImmediately(name, $(), $(), true)";
        let status = Command::new("osascript")
            .args(["-l", "JavaScript", "-e", tell])
            .status();
        assert!(status.unwrap().success());
    }

    fn new(number: &str) -> Self {
        let output = Command::new("defaults")
            .args(["read", "-g", "AppleAccentColor"])
            .output()
            .unwrap();
        let before = output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned());
        let this = Self(before);
        Self::set(Some(number));
        this
    }
}

impl Drop for Accent {
    fn drop(&mut self) {
        Self::set(self.0.as_deref());
    }
}

#[test]
fn the_accent_color_changes() {
    let _alone = alone();
    let mut probe = probe(&[]);
    let start = probe.lines()[0].clone();
    assert!(start.contains("accent: Some(["), "{start}");
    assert!(start.contains("text_scale: 1.0"), "{start}");
    // Green, or red for somebody who has green.
    let now = start.split("accent: Some([").nth(1).unwrap();
    let parts: Vec<u8> = now[..now.find(']').unwrap()]
        .split(", ")
        .map(|part| part.parse().unwrap())
        .collect();
    let is_green = parts[1] > parts[0] && parts[1] > parts[2];
    let accent = Accent::new(if is_green { "0" } else { "3" });
    let line = probe.wait_for(&["appearance", "accent: Some(["]);
    assert!(
        !line.contains(&now[..now.find(']').unwrap()]),
        "{start}\n{line}"
    );
    drop(accent);
    probe.wait_for(&["appearance", &now[..now.find(']').unwrap()]]);
}

#[test]
fn displays_with_many_pixels() {
    let _alone = alone();
    let Some(display) = mac::Display::new(1280, 800, 120.0) else {
        left_out("no other display is possible");
        return;
    };
    std::thread::sleep(Duration::from_secs(3));
    let (place, size) = display.bounds();
    eprintln!("display {} at {place:?}, {size:?}", display.number);
    let (x, y) = (place.x + 100.0, place.y + 90.0);
    let mut probe = probe(&[("PROBE_AT", &format!("{x},{y}"))]);
    probe.read = 0;
    probe.wait_for(&["open 1", "width: 960, height: 640, scale: 2.0"]);
    let folder = Folder::new("mac-display");
    let png = folder.join("shot.png");
    // As in `until_shown`: the system shows a window a little after its first frame.
    for i in 1.. {
        output(
            Command::new("screencapture")
                .args(["-x", "-D", "2"])
                .arg(&png),
        );
        let Some(image) = convert(&folder, &png) else {
            break;
        };
        let shown = shows(&image, Place(200, 180, 960, 640), 2);
        if shown.is_ok() || i == 10 {
            image.keep("second");
            shown.unwrap();
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    if mac::allowed() {
        // The user takes the window to the other display and back.
        let window = &mac::Element::program(probe.child.id()).list("AXWindows")[0];
        let (outer, _) = window.place();
        let title = y - outer.y;
        assert!(window.set_place(X, Y - title, 480.0, 320.0 + title));
        probe.wait_for(&["Resized", "width: 480, height: 320, scale: 1.0"]);
        until_shown(Place(LEFT, TOP, 480, 320), 1);
        assert!(window.set_place(x, y - title, 480.0, 320.0 + title));
        probe.wait_for(&["Resized", "width: 960, height: 640, scale: 2.0"]);
    }
    drop(probe);
    let probe = self::probe(&[
        ("PROBE_AT", &format!("{x},{y}")),
        ("PROBE_ANIMATE", "1"),
        ("PROBE_LOG_FRAMES", "1"),
        ("PROBE_SECONDS", "3"),
    ]);
    let rate = rate(&probe.finish());
    eprintln!(
        "{rate:.1} frames per second on a display with {}",
        display.rate()
    );
    assert!((20.0..125.0).contains(&rate), "{rate} frames per second");
}

#[test]
fn the_program_ends_from_its_menu() {
    let _alone = alone();
    let Some(mut probe) = used(&[]) else { return };
    mac::with(COMMAND, code('q'));
    probe.wait_for(&["event 1 CloseRequested"]);
    probe.wait_for(&["end frames="]);
    until("it has ended", || probe.child.try_wait().unwrap().is_some());
}

#[test]
fn the_menu_for_editing_does_what_its_keys_do() {
    let _alone = alone();
    let Some(mut probe) = used(&[("PROBE_TOLD", "1")]) else {
        return;
    };
    let pid = probe.child.id();
    let choose = |item: &str| {
        let bar = format!("menu bar 1 of (first process whose unix id is {pid})");
        mac::script(&format!(
            r#"tell application "System Events" to click menu item "{item}" of menu "Edit" of menu bar item "Edit" of {bar}"#
        ))
    };
    for (item, letter) in [("Select All", "a"), ("Copy", "c"), ("Undo", "z")] {
        choose(item);
        let base = format!("base: \"{letter}\"");
        let line = probe.wait_for(&["Key(", "pressed: true", &base]);
        assert!(line.contains("shortcut: true"), "{line}");
    }
    // Those of the program besides, whose keys it hears itself.
    probe.tell("menus");
    let choose = |item: &str, menu: &str| {
        let bar = format!("menu bar 1 of (first process whose unix id is {pid})");
        mac::script(&format!(
            r#"tell application "System Events" to click menu item "{item}" of menu "{menu}" of menu bar item "{menu}" of {bar}"#
        ))
    };
    choose("New note", "File");
    probe.wait_for(&["notice Menu(0)"]);
    choose("Sort", "Notes");
    probe.wait_for(&["notice Menu(2)"]);
    // The keys themselves are heard once, by the program and not by the menu.
    mac::with(COMMAND, code('c'));
    probe.wait_for(&["Key(", "pressed: true", "base: \"c\""]);
    let again = ["Key(", "pressed: true", "base: \"c\""];
    assert_eq!(probe.wait(&again, Duration::from_millis(400)), None);
    mac::with(COMMAND, code('j'));
    probe.wait_for(&["Key(", "pressed: true", "base: \"j\""]);
    // The bar takes those of another window's menus, but not those for editing.
    probe.tell("menus elsewhere");
    mac::with(COMMAND, code('j'));
    probe.wait_for(&["notice Menu(0)"]);
    let heard = ["Key(", "pressed: true", "base: \"j\""];
    assert_eq!(probe.wait(&heard, Duration::from_millis(400)), None);
    mac::with(COMMAND, code('c'));
    probe.wait_for(&["Key(", "pressed: true", "base: \"c\""]);
    // Behind a dialog they are grey, and those of the system stay.
    let is_on = |item: &str, menu: &str| {
        let bar = format!("menu bar 1 of (first process whose unix id is {pid})");
        mac::script(&format!(
            r#"tell application "System Events" to get enabled of menu item "{item}" of menu "{menu}" of menu bar item "{menu}" of {bar}"#
        ))
        .trim()
            == "true"
    };
    assert!(is_on("New note", "File") && is_on("Sort", "Notes"));
    probe.tell("menus behind");
    until("they are grey", || !is_on("New note", "File"));
    assert!(!is_on("Sort", "Notes"));
    assert!(is_on("Select All", "Edit"));
}

#[test]
fn sleep_and_the_end_of_the_session() {
    let _alone = alone();
    // Without being asked, nothing listens.
    let mut unwatched = probe(&[("PROBE_TOLD", "1")]);
    unwatched.tell("play sleep");
    let soon = Duration::from_millis(700);
    assert_eq!(unwatched.wait(&["notice Sleep"], soon), None);
    drop(unwatched);
    let mut probe = probe(&[("PROBE_TOLD", "1"), ("PROBE_SESSION", "300")]);
    probe.tell("play sleep");
    probe.wait_for(&["notice Sleep"]);
    probe.wait_for(&["saved"]);
    probe.tell("play wake");
    probe.wait_for(&["notice Wake"]);
    probe.tell("play logout");
    probe.wait_for(&["notice Ending"]);
    probe.wait_for(&["saved"]);
    until("it has ended", || probe.child.try_wait().unwrap().is_some());
    let lines = probe.lines();
    assert_eq!(lines.iter().filter(|l| *l == "notice Ending").count(), 1);
    assert!(!lines.iter().any(|l| l.contains("CloseRequested")));
}

/// The probe as a program that is installed, started as from the Finder. The system refuses to show notifications of one that is in a temporary folder.
struct Installed {
    probe: Probe,
    app: PathBuf,
}

impl Installed {
    fn new(folder: &Folder) -> Self {
        // A name of its own for each run, so that the system asks every time.
        let name = format!("Probe{}", std::process::id());
        let app = PathBuf::from(format!("/Applications/{name}.app"));
        let programs = app.join("Contents/MacOS");
        std::fs::create_dir_all(&programs).unwrap();
        std::fs::copy(probe_path(""), programs.join("probe")).unwrap();
        let list = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>org.mosaic.{name}</string>
  <key>CFBundleExecutable</key><string>probe</string>
  <key>CFBundleName</key><string>{name}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>1</string>
</dict></plist>"#
        );
        std::fs::write(app.join("Contents/Info.plist"), list).unwrap();
        let mut sign = Command::new("codesign");
        output(sign.args(["--force", "--sign", "-"]).arg(&app));
        // `open` connects it with two pipes that have names.
        const SCRIPT: &str = r#"cd "$1" && mkfifo in out || exit 1
cat out &
open -n -W --env PROBE_TOLD=1 --stdin "$1/in" --stdout "$1/out" "$2" &
exec cat > in"#;
        let mut command = Command::new("sh");
        command
            .args(["-c", SCRIPT, "sh"])
            .arg(folder.join(""))
            .arg(&app);
        Self {
            probe: Probe::run(command),
            app,
        }
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        // It isn't a child of ours, but nobody else has one in this folder.
        let program = self.app.join("Contents/MacOS/probe");
        let found = Command::new("pgrep").arg("-f").arg(program).output();
        let numbers = String::from_utf8_lossy(&found.unwrap().stdout).into_owned();
        let _ = Command::new("kill")
            .args(numbers.split_whitespace())
            .status();
        let _ = std::fs::remove_dir_all(&self.app);
    }
}

/// The notification center. The machines of GitHub run without it, and there it ends with the test, because it covers the windows of others.
struct Center {
    element: mac::Element,
    ours: bool,
}

impl Center {
    const JOB: &str = "com.apple.notificationcenterui.agent";

    fn process() -> Option<u32> {
        let mut command = Command::new("pgrep");
        let found = command.args(["-x", "NotificationCenter"]).output().unwrap();
        String::from_utf8_lossy(&found.stdout).trim().parse().ok()
    }

    fn launchctl(arguments: &[&str]) {
        let _ = Command::new("launchctl").args(arguments).status();
    }

    fn new() -> Self {
        let ours = Self::process().is_none();
        if ours {
            let list = "/System/Library/LaunchAgents/com.apple.notificationcenterui.plist";
            let user = output(Command::new("id").arg("-u"));
            let user = format!("gui/{}", user.trim());
            Self::launchctl(&["enable", &format!("{user}/{}", Self::JOB)]);
            Self::launchctl(&["bootstrap", &user, list]);
            Self::launchctl(&["kickstart", &format!("{user}/{}", Self::JOB)]);
            until("the notification center runs", || Self::process().is_some());
        }
        let element = mac::Element::program(Self::process().unwrap());
        Self { element, ours }
    }

    fn text(&self) -> String {
        let windows = self.element.list("AXWindows");
        windows.iter().map(|w| w.describe(0)).collect()
    }

    /// Opens or closes the list: somebody clicks the clock.
    fn click_the_clock(&self) {
        let windows = self.element.list("AXWindows");
        let width = windows.iter().map(|w| w.place().1.x).fold(0.0, f64::max);
        mac::move_to(width - 60.0, 12.0);
        mac::press(0, width - 60.0, 12.0);
        mac::release(0, width - 60.0, 12.0);
        std::thread::sleep(Duration::from_secs(2));
    }

    /// What is in the list.
    fn list(&self) -> String {
        self.click_the_clock();
        let text = self.text();
        if let Some(image) = screenshot(&Folder::new("mac-list")) {
            image.keep("list");
        }
        self.click_the_clock();
        text
    }

    /// Does that with the notification that has this text.
    #[track_caller]
    fn act(&self, text: &str, action: &str) {
        self.find(text, || {
            let windows = self.element.list("AXWindows");
            windows.iter().any(|w| w.act_on(text, action))
        });
    }

    /// Waits until it is found. The system doesn't put each notification on the screen that comes soon after another one, although its log says so,
    /// and may cover it with its own. Then it is in the list, at least.
    #[track_caller]
    fn find(&self, text: &str, is_found: impl Fn() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while !is_found() {
            if std::time::Instant::now() > end {
                eprintln!("{text} isn't on the screen");
                self.click_the_clock();
                until(&format!("{text} is in the list"), &is_found);
                self.click_the_clock();
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Center {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("the notification center shows:\n{}", self.text());
        }
        if self.ours {
            let user = output(Command::new("id").arg("-u"));
            Self::launchctl(&["bootout", &format!("gui/{}/{}", user.trim(), Self::JOB)]);
        }
    }
}

#[test]
fn notifications_have_numbers() {
    let _alone = alone();
    // One that isn't installed: a tool of the system shows them.
    let mut loose = probe(&[("PROBE_TOLD", "1")]);
    loose.tell("notify -e|--help \"<b>");
    loose.wait_for(&["notice Notification(RequestId(1), Shown)"]);
    drop(loose);
    if !mac::allowed() {
        return;
    }
    let center = Center::new();
    let folder = Folder::new("mac-notes");
    let mut installed = Installed::new(&folder);
    let probe = &mut installed.probe;
    probe.wait_for(&["frame 1 "]);
    assert!(!center.text().contains("Notifications may include"));
    probe.tell("notify Hello|<b>bold</b> & &lt;more|Yes|No");
    center.act("Notifications may include", "Allow");
    probe.wait_for(&["notice Notification(RequestId(1), Shown)"]);
    let given = "Hello, <b>bold</b> & &lt;more";
    center.find(given, || center.text().contains(given));
    if let Some(image) = screenshot(&folder) {
        image.keep("shown");
    }
    center.act("Hello, ", "No");
    probe.wait_for(&["notice Notification(RequestId(1), Action(1))"]);
    probe.tell("notify Second|text");
    center.act("Second, ", "AXPress");
    probe.wait_for(&["notice Notification(RequestId(2), Clicked)"]);
    probe.tell("notify Third|text");
    center.act("Third, ", "Close");
    probe.wait_for(&["notice Notification(RequestId(3), Closed)"]);
    // The same number, again.
    probe.tell("renotify 3 Fourth|text");
    probe.wait_for(&["notice Notification(RequestId(3), Shown)"]);
    assert!(center.list().contains("Fourth, "));
    probe.tell("renotify 3 Fifth|text");
    probe.wait_for(&["notice Notification(RequestId(3), Shown)"]);
    let list = center.list();
    let replaced = list.contains("Fifth, ") && !list.contains("Fourth, ");
    assert!(replaced, "{list}");
    probe.tell("withdraw 3");
    probe.wait_for(&["done withdraw"]);
    std::thread::sleep(Duration::from_secs(1));
    let list = center.list();
    assert!(!list.contains("Fifth, "), "{list}");
    // Nobody waits for one that was planned, so its place is told.
    probe.tell("place /chats/7?a=b c");
    probe.tell("plan soon 2000 Soon|text");
    probe.wait_for(&["notice Notification(RequestId(4), Planned)"]);
    center.act("Soon, ", "AXPress");
    probe.wait_for(&["notice Place(\"/chats/7?a=b c\")"]);
    probe.tell("notify Sixth|text");
    center.act("Sixth, ", "AXPress");
    probe.wait_for(&["notice Notification(RequestId(5), Clicked)"]);
    let more = probe.wait(&["notice Notification"], Duration::from_secs(1));
    assert_eq!(more, None);
}

/// The main display, or nothing when that isn't allowed.
fn screenshot(folder: &Folder) -> Option<Image> {
    let png = folder.join("shot.png");
    let mut command = Command::new("screencapture");
    let taken = command.arg("-x").arg(&png).status();
    if !taken.is_ok_and(|s| s.success()) || !png.exists() {
        left_out("screenshots aren't allowed");
        return None;
    }
    convert(folder, &png)
}

fn convert(folder: &Folder, png: &Path) -> Option<Image> {
    let bmp = folder.join("shot.bmp");
    let mut convert = Command::new("sips");
    convert.args(["-s", "format", "bmp"]).arg(png);
    output(convert.arg("--out").arg(&bmp));
    Some(Image::read_bmp(&bmp))
}
