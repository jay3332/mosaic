//! The clipboard in several forms at once, with the programs `xclip` and `wl-clipboard` on the other side, and with one that behaves badly.
#![cfg(target_os = "linux")]

mod support;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use support::*;

/// Another program that uses the clipboard.
struct Other<'a> {
    folder: &'a Folder,
    /// Whether it only gives the types that it has.
    is_exact: bool,
    /// Writes what is there in this type.
    paste: Box<dyn Fn(&str) -> Command + 'a>,
    /// The names of all types, a line each.
    types: Box<dyn Fn() -> Command + 'a>,
    /// Copies a file in this type.
    copy: Box<Copy<'a>>,
}

type Copy<'a> = dyn Fn(&str, &Path) -> Command + 'a;

impl Other<'_> {
    fn paste(&self, kind: &str) -> Vec<u8> {
        (self.paste)(kind).output().unwrap().stdout
    }

    fn types(&self) -> Vec<String> {
        let result = (self.types)().output().unwrap();
        let text = String::from_utf8(result.stdout).unwrap();
        text.lines().map(str::to_owned).collect()
    }

    fn copy(&self, kind: &str, bytes: &[u8]) {
        let file = self.folder.join("copied");
        std::fs::write(&file, bytes).unwrap();
        let mut command = (self.copy)(kind, &file);
        let command = command.stdout(Stdio::null()).stderr(Stdio::null());
        assert!(command.status().unwrap().success());
    }
}

/// The number that the probe says for these bytes.
fn sum(bytes: &[u8]) -> String {
    let add = |sum: u32, &b: &u8| sum.wrapping_mul(31).wrapping_add(b as i8 as u32);
    let sum = bytes.iter().fold(1, add);
    format!("content {} bytes, sum {sum}", bytes.len())
}

const META: &str = r#"<meta http-equiv="content-type" content="text/html; charset=utf-8">"#;

/// Copies in the probe and pastes elsewhere, and the other way round. The probe needs `PROBE_TOLD`. `touch` does something in its window, because
/// Wayland lets nobody copy otherwise.
fn goes_both_ways(probe: &mut Probe, other: &Other<'_>, mut touch: impl FnMut(&mut Probe)) {
    touch(probe);
    probe.tell("offer html=<b>Größe</b> 语|later:700:png=64x48|text=Größe 语|files=/tmp/a b;/c|application/x-own=1\\02");
    probe.wait_for(&["done offer"]);
    let mut there = Vec::new();
    until("the others see all types", || {
        there = other.types();
        there.len() > 8
    });
    let has = |name: &str| there.iter().any(|t| t == name);
    for name in ["text/html", "image/png", "UTF8_STRING", "text/uri-list"] {
        assert!(has(name), "{there:?}");
    }
    assert!(has("text/plain;charset=utf-8") && has("application/x-own"));
    let html = format!("{META}<b>Größe</b> 语").into_bytes();
    assert_eq!(other.paste("text/html"), html);
    assert_eq!(other.paste("UTF8_STRING"), "Größe 语".as_bytes());
    let files = b"file:///tmp/a%20b\r\nfile:///c\r\n";
    assert_eq!(other.paste("text/uri-list"), files);
    let files = b"copy\nfile:///tmp/a%20b\nfile:///c";
    assert_eq!(other.paste("x-special/gnome-copied-files"), files);
    assert_eq!(other.paste("application/x-own"), b"1\x002");
    // Nobody wanted the picture yet, so nobody has made it.
    let lines = probe.lines().join("\n");
    assert!(!lines.contains("makes"), "{lines}");
    // The window goes on while it is made, and hears of it.
    let mut paste = (other.paste)("image/png");
    let paste = paste.stdout(Stdio::piped()).spawn().unwrap();
    probe.wait_for(&["makes png on another thread"]);
    let start = Instant::now();
    probe.tell("forms");
    let own = r#"[Html, Png, Text, Files, Other("application/x-own")]"#;
    probe.wait_for(&["ClipboardForms", own]);
    assert!(start.elapsed() < Duration::from_millis(500));
    let png = paste.wait_with_output().unwrap().stdout;
    assert!(is_picture(&png, 64, 48), "{} bytes", png.len());
    // What we have copied ourselves.
    for (form, content) in [
        ("html", r#"Some(Html("<b>Größe</b> 语"))"#),
        ("text", r#"Some(Text("Größe 语"))"#),
        ("files", r#"Some(Files(["/tmp/a b", "/c"]))"#),
        ("application/x-own", &sum(b"1\x002")),
        ("png", &sum(&png)),
        ("image/jpeg", "None"),
    ] {
        probe.tell(&format!("read {form}"));
        probe.wait_for(&["ontent", content]);
    }

    // What others have copied.
    other.copy("text/html", "<i>é</i>".as_bytes());
    probe.forget();
    until("it is there", || {
        probe.tell("forms");
        !probe.wait_for(&["ClipboardForms"]).contains("Png")
    });
    probe.tell("read html");
    probe.wait_for(&["ClipboardContent", r#"Some(Html("<i>é</i>"))"#]);
    // `xclip` gives what it has as any type.
    for form in ["png", "files"].into_iter().filter(|_| other.is_exact) {
        probe.tell(&format!("read {form}"));
        probe.wait_for(&["ClipboardContent", "None"]);
    }
    for (kind, form, bytes, content) in [
        (
            "text/uri-list",
            "files",
            &b"file:///x%C3%A4\r\nhttp://a.b/\r\n"[..],
            r#"Files(["/xä"])"#,
        ),
        ("image/png", "png", &png, &sum(&png)),
        // Not what its name says.
        ("image/png", "png", b"nonsense", "None"),
        ("image/bmp", "image/bmp", b"BM\0\0", &sum(b"BM\0\0")),
    ] {
        other.copy(kind, bytes);
        until("it is there", || other.paste(kind) == bytes);
        probe.tell(&format!("read {form}"));
        probe.wait_for(&["ontent", content]);
    }

    // Large pictures go in parts, in both directions.
    touch(probe);
    probe.tell("offer later:0:png=1600x1000");
    probe.wait_for(&["done offer"]);
    let mut large = Vec::new();
    until("the large one arrives", || {
        large = other.paste("image/png");
        is_picture(&large, 1600, 1000)
    });
    assert!(large.len() > 4_000_000);
    other.copy("image/png", &large);
    std::thread::sleep(Duration::from_millis(300));
    let made = |probe: &Probe| probe.lines().iter().filter(|l| l.contains("makes")).count();
    let before = made(probe);
    probe.tell("read png");
    probe.wait_for(&[&sum(&large)]);
    assert_eq!(made(probe), before, "that was our own");
}

/// Whether it is a PNG of the probe with this size.
fn is_picture(png: &[u8], width: u32, height: u32) -> bool {
    let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    png.starts_with(b"\x89PNG\r\n\x1a\n")
        && (number(16), number(20)) == (width, height)
        && png.ends_with(b"IEND\xae\x42\x60\x82")
}

#[test]
#[cfg(feature = "x11")]
fn forms_go_both_ways_in_x11() {
    let _alone = alone();
    let Some(x) = x11::Desktop::start("x-forms", false).filter(|_| installed(&["xclip"])) else {
        return;
    };
    let xclip = |words: &[&str]| {
        let mut command = x.command("xclip");
        command.args(["-selection", "clipboard"]).args(words);
        command
    };
    let other = Other {
        folder: &x.folder,
        is_exact: false,
        paste: Box::new(|kind| xclip(&["-o", "-t", kind])),
        types: Box::new(|| xclip(&["-o", "-t", "TARGETS"])),
        copy: Box::new(|kind, file| xclip(&["-i", "-t", kind, file.to_str().unwrap()])),
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1")]);
    goes_both_ways(&mut probe, &other, |_| {});
}

/// `wl-copy` and `wl-paste` on this desktop.
#[cfg(feature = "wayland")]
fn wl<'a>(folder: &'a Folder, command: &'a dyn Fn(&str) -> Command) -> Other<'a> {
    let paste = move |words: &[&str]| {
        let mut command = command("wl-paste");
        command.args(words);
        command
    };
    Other {
        folder,
        is_exact: true,
        paste: Box::new(move |kind| paste(&["-n", "-t", kind])),
        types: Box::new(move || paste(&["-l"])),
        copy: Box::new(move |kind, file| {
            let mut command = command("sh");
            command.args(["-c", "exec wl-copy -t \"$0\" < \"$1\"", kind]);
            command.arg(file);
            command
        }),
    }
}

#[test]
#[cfg(feature = "wayland")]
fn forms_go_both_ways_in_sway() {
    let _alone = alone();
    let Some(sway) =
        wayland::Desktop::sway("forms", "").filter(|_| installed(&["wl-copy", "wl-paste"]))
    else {
        return;
    };
    let command = |program: &str| sway.command(program);
    let mut probe = sway.probe(&[("PROBE_TOLD", "1")]);
    let mut user = wayland::User::new(&sway.socket(), false);
    let other = wl(&sway.folder, &command);
    goes_both_ways(&mut probe, &other, |probe| wayland::focus(&mut user, probe));
}

/// The same on a whole desktop.
#[cfg(feature = "wayland")]
fn goes_both_ways_on(desk: desk::Desk, keeps_pictures: bool) {
    const A: u32 = 30;
    let mut probe = desk.probe(&[("PROBE_TOLD", "1")]);
    probe.wait_for(&["Focus(true)"]);
    let folder = Folder::new("forms-files");
    let desk = std::cell::RefCell::new(desk);
    let command = |program: &str| desk.borrow().command(program);
    let other = wl(&folder, &command);
    goes_both_ways(&mut probe, &other, |probe| {
        // `wl-paste` has had the keyboard for a moment.
        std::thread::sleep(Duration::from_millis(300));
        desk.borrow_mut().tap(A);
        probe.wait_for(&["pressed: false", "KeyA"]);
    });
    // What was still to be made when the program ended.
    probe.tell("offer later:300:png=64x48");
    probe.wait_for(&["done offer"]);
    probe.tell("q");
    probe.finish();
    if keeps_pictures {
        until("somebody has kept the picture", || {
            is_picture(&other.paste("image/png"), 64, 48)
        });
    }
}

#[test]
#[cfg(feature = "wayland")]
fn forms_go_both_ways_in_gnome() {
    let _alone = alone();
    if installed(&["wl-copy", "wl-paste"])
        && let Some(desk) = desk::Desk::gnome("gnome-forms", &[1.0])
    {
        goes_both_ways_on(desk, true);
    }
}

#[test]
#[cfg(feature = "wayland")]
fn forms_go_both_ways_in_kde() {
    let _alone = alone();
    if installed(&["wl-copy", "wl-paste"])
        && let Some(desk) = desk::Desk::kde("kde-forms", &[1.0])
    {
        goes_both_ways_on(desk, false);
    }
}

/// A program of ours that does with the clipboard what others don't.
#[cfg(feature = "x11")]
fn odd(x: &x11::Desktop, words: &[&str]) -> Command {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/clipboard.py");
    let mut command = x.command("python3");
    command.arg(script).args(words);
    command
}

#[test]
#[cfg(feature = "x11")]
fn several_forms_are_given_at_once() {
    let _alone = alone();
    let Some(x) = x11::Desktop::start("x-multiple", false).filter(|_| installed(&["python3"]))
    else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1")]);
    // One that is there, one that is made, a large one that is made, and one that can't be.
    probe.tell("offer text=abc|later:300:html=<b>|later:100:png=600x400|later:0:application/x-no=@/missing");
    probe.wait_for(&["done offer"]);
    let types = [
        "UTF8_STRING",
        "text/html",
        "image/png",
        "image/gif",
        "application/x-no",
    ];
    let all = output(odd(&x, &["multiple"]).args(types));
    let html = META.len() + 3;
    let sizes: Vec<_> = all.lines().map(|l| l.split(' ').nth(1).unwrap()).collect();
    assert_eq!(sizes[..2], ["3", &html.to_string()]);
    assert!(sizes[2].parse::<usize>().unwrap() > 720_000, "{all}");
    assert_eq!(sizes[3..], ["-1", "-1"]);
}

#[test]
#[cfg(feature = "x11")]
fn nobody_can_hold_the_program_up_in_x11() {
    let _alone = alone();
    let Some(x) = x11::Desktop::start("x-odd", false).filter(|_| installed(&["python3"])) else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1")]);
    let own = |how| {
        let mut command = odd(&x, &["own", how]);
        let mut other = Running::start(command.stdout(Stdio::piped()));
        assert_eq!(other.first_line(), "ready");
        other
    };
    let other = own("nonsense");
    for (what, answer) in [
        ("forms", "[Png]"),
        ("read png", "None"),
        ("read html", r#"Some(Html(""))"#),
    ] {
        probe.tell(what);
        probe.wait_for(&["notice", answer]);
    }
    drop(other);
    // More than anybody may send.
    let other = own("endless");
    probe.tell("read png");
    probe.wait_for(&["done read"]);
    probe.tell("title still there");
    probe.wait_for(&["done title"]);
    probe.wait_for(&["ClipboardContent", "None"]);
    drop(other);
    for how in ["silent", "stuck"] {
        let _other = own(how);
        probe.tell("forms");
        probe.wait_for(&["done forms"]);
        probe.tell("title still there");
        probe.wait_for(&["done title"]);
        probe.wait_for(&["ClipboardForms", "[]"]);
    }
    // What others can't have doesn't disturb either.
    probe.tell("offer text=after all");
    probe.wait_for(&["done offer"]);
    let own = output(odd(&x, &["multiple"]).arg("UTF8_STRING"));
    assert_eq!(own, "UTF8_STRING 9\n");
}
