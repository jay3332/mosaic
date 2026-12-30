//! What native programs play, sample by sample. Nothing of it comes out of this computer: the sound goes into a file.

use std::path::{Path, PathBuf};

use crate::native::{Kind, Native};
use crate::root;
use crate::source::Case;

const RATE: usize = 48_000;

/// A recording in which every sample is the same.
fn level(folder: &Path, name: &str, ms: usize, level: f32) {
    let count = (RATE * ms / 1000) as u32;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + count * 2).to_le_bytes());
    file.extend(b"WAVEfmt ");
    let rate = RATE as u32;
    for number in [16, 1 | 1 << 16, rate, rate * 2, 2 | 16 << 16] {
        file.extend(u32::to_le_bytes(number));
    }
    file.extend(b"data");
    file.extend((count * 2).to_le_bytes());
    let sample = (level * 32768.0) as i16;
    (0..count).for_each(|_| file.extend(sample.to_le_bytes()));
    std::fs::write(folder.join(name), file).expect("a file");
}

/// The samples of a file that the library wrote.
fn heard(path: &Path, text: &str) -> Vec<[f32; 2]> {
    let file = std::fs::read(path).unwrap_or_else(|why| panic!("{why}\n{text}"));
    let number = |at: usize| f32::from_le_bytes(file[at..at + 4].try_into().expect("four"));
    let frames = (44..file.len()).step_by(8);
    frames.map(|at| [number(at), number(at + 4)]).collect()
}

#[test]
fn a_program_is_heard() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sounds");
    std::fs::create_dir_all(&folder).expect("a folder");
    level(&folder, "quarter.wav", 1000, 0.25);
    level(&folder, "half.wav", 500, 0.5);
    level(&folder, "beep.wav", 100, 0.125);
    let case = Case {
        assets: ["quarter.wav", "half.wav", "beep.wav"]
            .map(|name| (name, folder.clone()))
            .into(),
        ..Case::new(&root().join("crates/mosaic_c/tests/programs/sounds.mos"))
    };
    let source = case.read().expect("it is right");
    let made = Native::new(&root()).build_with(&source, Kind::Checked);
    let made = made.expect("it can be built");
    // Nothing shows a picture, so what makes them isn't in the program.
    assert!(!made.has_code("mos_tape_films"));

    let (text, frames) = made.hear(
        "click Start
wait 400
tree
click Toggle
wait 200
tree
click Toggle
click Left
wait 200
click Near the end
wait 200
tree
click Quiet
wait 1000
tree
click Nothing
wait 100
tree",
    );
    let frames = heard_at(&frames, &text);
    // The first plays for 400 ms, and then it waits.
    assert_eq!(frames(200), [0.25, 0.25], "{text}");
    assert_eq!(frames(500), [0.0, 0.0], "{text}");
    // It goes on where it was, and a short sound is on the left.
    assert_eq!(frames(650), [0.375, 0.25], "{text}");
    assert_eq!(frames(750), [0.25, 0.25], "{text}");
    // 100 ms are left of it, and the next follows.
    assert_eq!(frames(850), [0.25, 0.25], "{text}");
    assert_eq!(frames(950), [0.5, 0.5], "{text}");
    assert_eq!(frames(1100), [0.25, 0.25], "{text}");
    assert_eq!(frames(1600), [0.0, 0.0], "{text}");
    let said: Vec<&str> = (text.lines())
        .filter_map(|line| line.split_once("Text text=\"")?.1.split_once('"'))
        .map(|(text, _)| text)
        .filter(|text| text.contains("ms of") || text.contains("isn't there"))
        .collect();
    let wanted = [
        "0 at 328ms of 1000ms, plays",
        "0 at 400ms of 1000ms, waits",
        "1 at 0ms of 500ms, plays",
        "1 at 500ms of 500ms, waits",
        "0 at 0ms of 0ms, waits",
        "The recording isn't there any more",
    ];
    assert_eq!(said, wanted, "{text}");
}

/// The microphone is a file, too: what it hears is played back.
#[test]
fn a_program_records() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("records");
    std::fs::create_dir_all(&folder).expect("a folder");
    // It has twice as many samples in a second as a microphone gives, so this lasts for a second there.
    level(&folder, "voice.wav", 500, 0.5);
    let case = Case::new(&root().join("crates/mosaic_c/tests/programs/records.mos"));
    let source = case.read().expect("it is right");
    let made = Native::new(&root()).build_with(&source, Kind::Checked);
    let made = made.expect("it can be built");
    let script = "click Record
finish
wait 100
tree
click Play
wait 400
click Record briefly
finish
wait 100
tree";
    let (text, frames) = made.hear_and_say(script, Some(&folder.join("voice.wav")));
    assert!(text.contains("1000ms, 48044 bytes, 89.96"), "{text}");
    assert!(text.contains("250ms, 12044 bytes, 89.96"), "{text}");
    // The device for sound opens when something plays, so that is the beginning.
    let frames = heard_at(&frames, &text);
    assert_eq!(frames(50), [0.5, 0.5], "{text}");
    assert_eq!(frames(300), [0.5, 0.5], "{text}");
    // Who plays is quiet when somebody speaks.
    assert_eq!(frames(480), [0.0, 0.0], "{text}");
    // Without a microphone, the person hears why.
    let (text, _) = made.hear_and_say(
        "click Record\nfinish\nwait 100\ntree",
        Some(Path::new("/none.wav")),
    );
    assert!(text.contains("There is no microphone"), "{text}");
}

/// What phones have to know of a program before it runs.
#[test]
fn what_a_program_plays() {
    let own = "Button(\"A\", on click => player.play(asset(\"a.wav\")))";
    let facts = |views: &str| {
        let text = format!(
            "import std.media.{{Media, PlayerBar, player, sounds, Player, Sounds}}\napp A {{ window W {{ Page() }} }}\ncomponent Page {{\n  consume player\n  {views}\n}}\ncomponent Inner {{\n  consume player\n  {own}\n}}"
        );
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("plays");
        std::fs::create_dir_all(&folder).expect("a folder");
        level(&folder, "a.wav", 100, 0.5);
        let path = folder.join("a.mos");
        std::fs::write(&path, text).expect("a file");
        let case = Case {
            assets: vec![("a.wav", folder)],
            ..Case::new(&path)
        };
        let source = case.read().expect("it is right");
        let only = mosaic_ir::mono::MonoOptions::app();
        let program = mosaic_ir::mono::mono_with(source.program, &only).expect("a program");
        let elsewhere = mosaic_c::whole::plays_from_elsewhere(&program);
        (elsewhere, mosaic_c::whole::plays_in_background(&program))
    };
    assert_eq!(facts(own), (false, false));
    let web = "Button(\"A\", on click => player.play(Media.url(\"https://a.org/a.mp3\")))";
    assert_eq!(facts(web), (true, false));
    let data = "Button(\"A\", on click => player.play(Media.bytes([1, 2])))";
    assert_eq!(facts(data), (false, false));
    let in_background = "provide player = Player(background: true) { Inner() }";
    assert_eq!(facts(in_background), (false, true));
    let not = "provide player = Player(background: false) { Inner() }";
    assert_eq!(facts(not), (false, false));
}

/// The frame at a time in ms, rounded, because decoding and mixing count with floats.
fn heard_at(path: &Path, text: &str) -> impl Fn(usize) -> [f32; 2] {
    let frames = heard(path, text);
    move |ms| {
        let frame = frames.get(ms * RATE / 1000);
        let frame = frame.unwrap_or_else(|| panic!("{ms} ms: only {}\n{text}", frames.len()));
        frame.map(|x| (x * 1000.0).round() / 1000.0)
    }
}
