//! What native programs show of videos and of the camera. Nobody is seen: the camera is a pattern.

use std::path::Path;

use mosaic_paint::{Pixmap, png};

use crate::native::{Kind, Made, Native};
use crate::root;
use crate::source::Case;

fn made() -> Made {
    let case = Case {
        assets: vec![("steps.webm", root().join("crates/mosaic_media/tests/files"))],
        ..Case::new(&root().join("crates/mosaic_c/tests/programs/films.mos"))
    };
    let source = case.read().expect("it is right");
    let made = Native::new(&root()).build_with(&source, Kind::Checked);
    made.expect("it can be built")
}

fn picture(path: &Path, text: &str) -> Pixmap {
    let file = std::fs::read(path).unwrap_or_else(|why| panic!("{why}\n{text}"));
    png::decode(&file).expect("a picture")
}

/// How bright it is there.
fn light(picture: &Pixmap, x: u32, y: u32) -> u32 {
    let at = (y * picture.width() + x) as usize;
    picture.pixels()[at] & 255
}

#[test]
fn a_video_is_seen() {
    let knows_vp8 = std::process::Command::new("gst-inspect-1.0")
        .arg("vp8dec")
        .output()
        .is_ok_and(|run| run.status.success());
    if !knows_vp8 {
        eprintln!("skipped: there is no GStreamer for VP8 here");
        return;
    }
    let made = made();
    assert!(made.has_code("mos_tape_films"));
    let folder = made.folder().to_owned();
    let at = |name: &str| folder.join(name);
    let script = format!(
        "click Prepare
finish
tree
picture {}
click Go on
wait 550
finish
picture {}
click Film
wait 500
finish
click Film
finish
picture {}",
        at("first.png").display(),
        at("sixth.png").display(),
        at("eleventh.png").display()
    );
    let (text, _) = made.hear(&script);
    assert!(text.contains("film of 160px by 90px"), "{text}");
    // The brightness of the first one is 20 where black is 16 and white 235, and each has 10 more than the one before.
    let step = |name: &str| {
        let light = f64::from(light(&picture(&at(name), &text), 80, 45));
        ((light * 219.0 / 255.0 + 16.0 - 20.0) / 10.0).round() as i32
    };
    let steps = ["first.png", "sixth.png", "eleventh.png"].map(step);
    assert_eq!(steps, [0, 5, 10], "{text}");
}

#[test]
fn a_camera_is_seen() {
    let made = made();
    let seen = made.folder().join("seen.png");
    let script = format!(
        "click Camera
finish
tree
picture {}
click Shoot
finish
tree
click Camera
finish
click Shoot
tree",
        seen.display()
    );
    let (text, _) = made.hear_with(&script, &[("MOSAIC_CAMERA", Path::new("320x240"))]);
    assert!(text.contains("camera of 320px by 240px, open"), "{text}");
    assert!(text.contains("photo of 320px, true, 255 216"), "{text}");
    assert!(text.contains("camera of 320px by 240px, closed"), "{text}");
    // Gray with a white bar somewhere.
    let picture = picture(&seen, &text);
    let row: Vec<u32> = (0..160).map(|x| light(&picture, 160 + x, 40)).collect();
    let gray = row.iter().filter(|x| x.abs_diff(128) < 3).count();
    assert!(
        gray > 140 && row.iter().any(|x| *x > 230),
        "{row:?}\n{text}"
    );
    // Without one, the person reads why.
    let (text, _) = made.hear_with(
        "click Camera\nfinish\ntree",
        &[("MOSAIC_CAMERA", Path::new("none"))],
    );
    assert!(text.contains("There is no camera"), "{text}");
}
