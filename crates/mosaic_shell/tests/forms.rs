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
    copy: Box<dyn Fn(&str, &Path) -> Command + 'a>,
}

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
        probe.wait_for(&["ClipboardForms"]).contains("[Html")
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

#[test]
#[cfg(feature = "wayland")]
fn forms_go_both_ways_in_sway() {
    let _alone = alone();
    let Some(sway) =
        wayland::Desktop::sway("forms", "").filter(|_| installed(&["wl-copy", "wl-paste"]))
    else {
        return;
    };
    let other = Other {
        folder: &sway.folder,
        is_exact: true,
        paste: Box::new(|kind| {
            let mut command = sway.command("wl-paste");
            command.args(["-n", "-t", kind]);
            command
        }),
        types: Box::new(|| {
            let mut command = sway.command("wl-paste");
            command.arg("-l");
            command
        }),
        copy: Box::new(|kind, file| {
            let mut command = sway.command("sh");
            command.args(["-c", "exec wl-copy -t \"$0\" < \"$1\"", kind]);
            command.arg(file);
            command
        }),
    };
    let mut probe = sway.probe(&[("PROBE_TOLD", "1")]);
    let mut user = wayland::User::new(&sway.socket(), false);
    goes_both_ways(&mut probe, &other, |probe| wayland::focus(&mut user, probe));
}
