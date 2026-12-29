//! Plays a person with the events of a window, without one, and looks at the pixels that a window would have.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use mosaic_shell::{Point, Pointer};

use super::*;

/// Longer than anything here takes, also on a computer with much to do.
const LONG: Duration = Duration::from_secs(120);

/// Half of the display gets another color with each press.
const LAMP: &str = r##"app Lamp { window Main { Home() } }
component Home {
  state on = false
  Box(background: if on { #00ff00 } else { #ff0000 }, label: "Lamp", width: 40px, height: 30px, on click => on = !on)
}
"##;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("mosaic-device-{}-{name}", std::process::id());
        let folder = Self(std::env::temp_dir().join(folder));
        fs::create_dir_all(folder.0.join("src")).unwrap();
        fs::write(
            folder.0.join("mosaic.toml"),
            "name = \"lamp\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        folder.write(LAMP);
        folder
    }

    /// All at once: whoever looks in between would read half of it.
    fn write(&self, text: &str) {
        let new = self.0.join("new");
        fs::write(&new, text).unwrap();
        fs::rename(&new, self.0.join("src/main.mos")).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A window with the same size as the display, and one that has more room.
fn metrics(width: u32, height: u32, scale: f32) -> Metrics {
    Metrics {
        size: Size::new(width as f32 / scale, height as f32 / scale),
        width,
        height,
        scale,
        ..Metrics::default()
    }
}

fn pointer(phase: PointerPhase, x: f32, y: f32) -> Event {
    let is_button = matches!(phase, PointerPhase::Down | PointerPhase::Up);
    Event::Pointer(Pointer {
        phase,
        position: Point::new(x, y),
        button: is_button.then_some(Button::Primary),
        ..Pointer::default()
    })
}

/// Waits until a pixel of a picture as large as the display has this color.
#[track_caller]
fn shows(board: &mut Board, at: (u32, u32), color: u32) {
    let begun = Instant::now();
    let (width, height) = (board.width, board.height);
    loop {
        board.pass(0.0);
        let mut pixels = vec![0; (width * height) as usize];
        board.paint(&mut pixels, (width, height), width, PixelFormat::Bgra);
        let seen = pixels[(at.1 * width + at.0) as usize];
        if seen == color {
            return;
        }
        assert!(begun.elapsed() < LONG, "{seen:x}, and not {color:x}");
        thread::sleep(Duration::from_millis(2));
    }
}

const RED: u32 = 0xffff_0000;
const GREEN: u32 = 0xff00_ff00;
const BLUE: u32 = 0xff00_00ff;

#[test]
fn a_device_follows_its_files_and_its_person() {
    let folder = Folder::new("follows");
    let workspace = Workspace::open(&folder.0).unwrap();
    let (news, bell) = load(workspace, Style::default());
    let next = || news.recv_timeout(LONG).expect("there are news");
    let mut board = Board::new((80, 40), bell);
    let window = metrics(80, 40, 1.0);
    let News::Program(first) = next() else {
        panic!("it has no mistakes");
    };
    board.load(first.clone(), 0.0).unwrap();
    shows(&mut board, (5, 5), RED);
    for color in [GREEN, RED, GREEN] {
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            board
                .event(&pointer(phase, 5.0, 5.0), &window, 0.0)
                .unwrap();
        }
        shows(&mut board, (5, 5), color);
    }
    // Nothing happens beside it, nor when a finger leaves it before it goes up.
    for (phase, x) in [
        (PointerPhase::Down, 60.0),
        (PointerPhase::Up, 60.0),
        (PointerPhase::Down, 5.0),
        (PointerPhase::Move, 60.0),
        (PointerPhase::Up, 200.0),
    ] {
        board.event(&pointer(phase, x, 5.0), &window, 0.0).unwrap();
    }
    shows(&mut board, (5, 5), GREEN);
    // Keys do the same.
    let key = |named| {
        Event::Key(Key {
            pressed: true,
            named,
            ..Key::default()
        })
    };
    board.event(&key(NamedKey::Tab), &window, 0.0).unwrap();
    board.event(&key(NamedKey::Enter), &window, 0.0).unwrap();
    shows(&mut board, (5, 5), RED);

    // With a mistake, the one before goes on as it is.
    folder.write(&LAMP.replace("state on", "state off"));
    assert!(matches!(next(), News::Trouble));
    shows(&mut board, (5, 5), RED);
    // A comment changes nothing on the device, so it isn't started anew.
    folder.write(&format!("{LAMP}// A lamp\n"));
    let News::Program(same) = next() else {
        panic!("it has no mistakes");
    };
    assert!(same == first);
    board.event(&key(NamedKey::Enter), &window, 0.0).unwrap();
    shows(&mut board, (5, 5), GREEN);
    board.load(same, 0.0).unwrap();
    shows(&mut board, (5, 5), GREEN);
    // Another program begins from its start.
    folder.write(&LAMP.replace("#ff0000", "#0000ff"));
    let News::Program(other) = next() else {
        panic!("it has no mistakes");
    };
    board.load(other, 0.0).unwrap();
    shows(&mut board, (5, 5), BLUE);
}

#[test]
fn a_press_starts_a_program_again_that_has_ended() {
    let folder = Folder::new("ends");
    folder.write(&LAMP.replace("on = !on", "{ on = true; expect_no(3) }").replace(
        "component Home",
        "func expect_no(at: int) {\n  let all = [1, 2]\n  print(\"${all[at]}\")\n}\ncomponent Home",
    ));
    let Ok(Ok(program)) = device::play(&folder.0) else {
        panic!("it has no mistakes");
    };
    let mut board = Board::new((80, 40), Bell::default());
    let window = metrics(80, 40, 1.0);
    board.load(program, 0.0).unwrap();
    shows(&mut board, (5, 5), RED);
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        board
            .event(&pointer(phase, 5.0, 5.0), &window, 0.0)
            .unwrap();
    }
    let begun = Instant::now();
    let why = loop {
        board.pass(0.0);
        if let Some(why) = board.end() {
            break why;
        }
        assert!(begun.elapsed() < LONG);
        thread::sleep(Duration::from_millis(2));
    };
    assert!(why.message.contains("the program stops"), "{why:?}");
    assert!(board.end().is_none() && board.has_ended);
    board
        .event(&pointer(PointerPhase::Down, 5.0, 5.0), &window, 0.0)
        .unwrap();
    assert!(!board.has_ended);
    shows(&mut board, (5, 5), RED);
}

#[test]
fn a_larger_window_shows_whole_pixels() {
    let board = Board::new((80, 40), Bell::default());
    let fit = |width, height| board.fit(width, height);
    let is = |left, top, factor| Fit { left, top, factor };
    assert_eq!(fit(80, 40), is(0, 0, 1));
    assert_eq!(fit(159, 200), is(39, 80, 1));
    assert_eq!(fit(170, 200), is(5, 60, 2));
    assert_eq!(fit(20, 20), is(0, 0, 1));
    let window = metrics(170, 200, 2.0);
    // The window counts in px, of which each has two pixels.
    assert_eq!(board.pixel_at(2.5, 30.0, &window), (0, 0, true));
    assert_eq!(board.pixel_at(82.0, 69.5, &window), (79, 39, true));
    assert_eq!(board.pixel_at(0.0, 99.0, &window), (0, 39, false));
}

#[test]
fn keys_that_a_board_knows() {
    let key = |named, text: &str| Key {
        pressed: true,
        named,
        text: text.to_owned(),
        ..Key::default()
    };
    assert_eq!(key_of(&key(NamedKey::Character, "ä")), Some(0xe4));
    assert_eq!(key_of(&key(NamedKey::Tab, "")), Some(key::NEXT));
    let mut back = key(NamedKey::Tab, "");
    back.modifiers.shift = true;
    assert_eq!(key_of(&back), Some(key::BEFORE));
    assert_eq!(key_of(&key(NamedKey::F1, "")), None);
    let mut save = key(NamedKey::Character, "");
    (save.shortcut, save.character) = (true, "s".to_owned());
    assert_eq!(key_of(&save), None);
}
