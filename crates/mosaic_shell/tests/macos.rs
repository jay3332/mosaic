//! The probe on macOS, on the desktop of whoever runs the tests. It ends by itself, so machines without a person can run it.
//!
//! Nothing is typed or clicked here, because macOS only lets programs do that which the user has allowed to control the computer.
#![cfg(target_os = "macos")]

mod support;

use std::process::{Command, Stdio};
use std::time::Duration;

use support::*;

/// Where the content of the window goes, in points.
const LEFT: usize = 200;
const TOP: usize = 150;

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

#[test]
fn animation_follows_the_display() {
    let _alone = alone();
    let probe = probe(&[
        ("PROBE_ANIMATE", "1"),
        ("PROBE_LOG_FRAMES", "1"),
        ("PROBE_SECONDS", "3"),
    ]);
    let lines = probe.finish();
    let times: Vec<f64> = lines
        .iter()
        .filter(|l| l.starts_with("frame 1 "))
        .map(|l| l.split("time=").nth(1).unwrap().parse().unwrap())
        .collect();
    let rate = (times.len() - 1) as f64 / (times[times.len() - 1] - times[0]) * 1000.0;
    // Displays have 60 to 120 pictures a second. Virtual machines may be slower.
    assert!((20.0..125.0).contains(&rate), "{rate} frames per second");
    assert!(times.windows(2).all(|t| t[1] > t[0]), "{times:?}");
    let last = lines.iter().rfind(|l| l.starts_with("frame 1 ")).unwrap();
    assert!(!last.contains("age=0"), "{last}");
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

/// The main display, or nothing when that isn't allowed.
fn screenshot(folder: &Folder) -> Option<Image> {
    let (png, bmp) = (folder.join("shot.png"), folder.join("shot.bmp"));
    let mut command = Command::new("screencapture");
    let taken = command.arg("-x").arg(&png).status();
    if !taken.is_ok_and(|s| s.success()) || !png.exists() {
        eprintln!("skipped: screenshots aren't allowed");
        return None;
    }
    let mut convert = Command::new("sips");
    convert.args(["-s", "format", "bmp"]).arg(&png);
    output(convert.arg("--out").arg(&bmp));
    Some(Image::read_bmp(&bmp))
}
