//! The probe painting with a graphics processor, which here is one that Mesa emulates: `cargo test -p mosaic_shell --features gpu`.
#![cfg(all(target_os = "linux", feature = "gpu"))]

mod support;

use support::*;

const EMULATED: [(&str, &str); 2] = [("PROBE_GPU", "1"), ("MOSAIC_RENDERER", "gpu")];
/// Windows begin with pixels.
const LATER: [(&str, &str); 2] = [("PROBE_GPU", "1"), ("MOSAIC_RENDERER", "later")];

/// Why the program doesn't paint with the driver, if it doesn't.
fn refused(probe: &mut Probe) -> Option<String> {
    // Starting it may have waited for something later.
    probe.read = 0;
    let line = probe.wait_for(&["gpu "]);
    line.contains("refused").then_some(line)
}

/// Whether there is a driver. Without one, windows have pixels, and the other tests check that.
fn works(probe: &mut Probe) -> bool {
    refused(probe).map(left_out).is_none()
}

#[cfg(feature = "x11")]
mod x11 {
    use super::*;
    use support::x11::{Desktop, LEFT, TOP};

    #[test]
    fn pictures_are_exact_and_waiting_costs_nothing() {
        let _alone = alone();
        let Some(x) = Desktop::start("x-gpu", false) else {
            return;
        };
        let mut probe = x.probe(&EMULATED);
        if !works(&mut probe) {
            return;
        }
        x.shows_probe(Place(LEFT, TOP, 480, 320), None);
        // Only a part changes, in buffers of different ages.
        for i in 0..12 {
            let (px, py) = (40 + 30 * i, 50 + 20 * i);
            x.hands(&[
                "mousemove",
                &(LEFT + px).to_string(),
                &(TOP + py).to_string(),
            ]);
            probe.wait_for(&["Pointer", &format!("x: {px}.0, y: {py}.0")]);
            if i % 4 == 3 {
                x.shows_probe(Place(LEFT, TOP, 480, 320), Some((px, py)));
            }
        }
        x.hands(&["mousemove", "900", "600"]);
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
        std::thread::sleep(std::time::Duration::from_secs(1));
        let before = probe.sleeps();
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert_eq!(probe.sleeps() - before, 0, "it woke up without a reason");
        x.hands(&["key", "ctrl+q"]);
        probe.finish();
    }

    #[test]
    fn emulation_is_refused() {
        let _alone = alone();
        let Some(x) = Desktop::start("x-refused", false) else {
            return;
        };
        let mut probe = x.probe(&[("PROBE_GPU", "2"), ("MOSAIC_RENDERER", "")]);
        assert!(refused(&mut probe).is_some());
        x.shows_probe(Place(LEFT, TOP, 480, 320), None);
        x.hands(&["key", "ctrl+q"]);
        probe.finish();
    }

    #[test]
    fn windows_change_when_it_is_ready() {
        let _alone = alone();
        let Some(x) = Desktop::start("x-gpu-later", false) else {
            return;
        };
        let mut probe = x.probe(&LATER);
        if !works(&mut probe) {
            return;
        }
        x.shows_probe(Place(LEFT, TOP, 480, 320), None);
        let window = x.window();
        x.hands(&["windowsize", &window, "640", "400"]);
        probe.wait_for(&["Resized", "width: 640, height: 400"]);
        x.shows_probe(Place(LEFT, TOP, 640, 400), None);
        x.hands(&["key", "ctrl+q"]);
        probe.finish();
    }

    #[test]
    fn a_reset_is_survived() {
        let _alone = alone();
        let Some(x) = Desktop::start("x-gpu-lost", false) else {
            return;
        };
        let mut probe = x.probe(&[EMULATED[0], EMULATED[1], ("PROBE_LOSE", "2")]);
        if !works(&mut probe) {
            return;
        }
        let (px, py) = (200, 100);
        x.hands(&[
            "mousemove",
            &(LEFT + px).to_string(),
            &(TOP + py).to_string(),
        ]);
        // The frame that fails, and the one after it.
        probe.wait_for(&["frame 1 "]);
        probe.wait_for(&["frame 1 "]);
        probe.wait_for(&["gpu "]);
        x.shows_probe(Place(LEFT, TOP, 480, 320), Some((px, py)));
        x.hands(&["key", "ctrl+q"]);
        probe.finish();
    }

    #[test]
    fn transparent_windows() {
        let _alone = alone();
        let Some(x) = Desktop::start("x-gpu-clear", false) else {
            return;
        };
        let mut probe = x.probe(&[EMULATED[0], EMULATED[1], ("PROBE_CLEAR", "1")]);
        if !works(&mut probe) {
            return;
        }
        // Whether anything is behind it is up to a compositor, which isn't there.
        x.hands(&["key", "ctrl+q"]);
        probe.finish();
    }

    #[test]
    fn frames_follow_each_other() {
        let _alone = alone();
        let Some(x) = Desktop::start("x-gpu-frames", false) else {
            return;
        };
        let frames = [
            ("PROBE_ANIMATE", "1"),
            ("PROBE_FRAMES", "120"),
            ("PROBE_WINDOWS", "2"),
            ("PROBE_LOSE", "50"),
        ];
        let variables: Vec<_> = EMULATED.into_iter().chain(frames).collect();
        let mut command = x.command(probe_path(""));
        command.envs(variables);
        let mut probe = Probe::start(command, &[]);
        if works(&mut probe) {
            probe.finish();
        }
    }
}

#[cfg(feature = "wayland")]
mod wayland {
    use super::*;
    use support::wayland::{Desktop, LEFT, SCREEN, TOP, User, at};

    #[test]
    fn pictures_are_exact() {
        let _alone = alone();
        let Some(sway) = Desktop::sway("gpu", "") else {
            return;
        };
        let mut user = User::new(&sway.socket(), false);
        user.move_to(5, 5, SCREEN);
        let mut probe = sway.probe(&EMULATED);
        if !works(&mut probe) {
            return;
        }
        sway.shows_probe(Place(LEFT, TOP, 480, 320), None);
        for i in 0..12 {
            let (px, py) = (40 + 30 * i, 50 + 20 * i);
            let (x, y) = at(px, py);
            user.move_to(x, y, SCREEN);
            probe.wait_for(&["Pointer", &format!("x: {px}.0, y: {py}.0")]);
            if i % 4 == 3 {
                let pointer = (px as usize, py as usize);
                sway.shows_probe(Place(LEFT, TOP, 480, 320), Some(pointer));
            }
        }
        user.move_to(5, 5, SCREEN);
        sway.tell(&["resize", "set", "640", "400"]);
        probe.wait_for(&["Resized", "width: 640, height: 400"]);
        // Sway keeps the middle where it was.
        sway.shows_probe(Place(LEFT - 80, TOP - 40, 640, 400), None);
        sway.tell(&["fullscreen", "enable"]);
        probe.wait_for(&["State", "fullscreen: true"]);
        let (width, height) = (SCREEN.0 as usize, SCREEN.1 as usize);
        sway.shows_probe(Place(0, 0, width, height), Some((5, 5)));
        std::thread::sleep(std::time::Duration::from_secs(1));
        let before = probe.sleeps();
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert_eq!(probe.sleeps() - before, 0, "it woke up without a reason");
        sway.tell(&["kill"]);
        probe.wait_for(&["CloseRequested"]);
        probe.finish();
    }

    #[test]
    fn windows_change_when_it_is_ready() {
        let _alone = alone();
        let Some(sway) = Desktop::sway("gpu-later", "") else {
            return;
        };
        let mut probe = sway.probe(&LATER);
        if !works(&mut probe) {
            return;
        }
        sway.shows_probe(Place(LEFT, TOP, 480, 320), None);
        sway.tell(&["resize", "set", "640", "400"]);
        probe.wait_for(&["Resized", "width: 640, height: 400"]);
        sway.shows_probe(Place(LEFT - 80, TOP - 40, 640, 400), None);
        sway.tell(&["kill"]);
        probe.wait_for(&["CloseRequested"]);
        probe.finish();
    }

    #[test]
    fn emulation_is_refused() {
        let _alone = alone();
        let Some(sway) = Desktop::sway("refused", "") else {
            return;
        };
        let mut probe = sway.probe(&[("PROBE_GPU", "2"), ("MOSAIC_RENDERER", "")]);
        assert!(refused(&mut probe).is_some());
        sway.shows_probe(Place(LEFT, TOP, 480, 320), None);
        sway.tell(&["kill"]);
        probe.finish();
    }

    #[test]
    fn frames_follow_each_other() {
        let _alone = alone();
        let Some(sway) = Desktop::sway("gpu-frames", "") else {
            return;
        };
        let frames = [
            ("PROBE_ANIMATE", "1"),
            ("PROBE_FRAMES", "120"),
            ("PROBE_WINDOWS", "2"),
            ("PROBE_LOSE", "50"),
        ];
        let variables: Vec<_> = EMULATED.into_iter().chain(frames).collect();
        let mut command = sway.command(probe_path(""));
        command.envs(variables);
        let mut probe = Probe::start(command, &[]);
        if works(&mut probe) {
            probe.finish();
        }
    }
}
