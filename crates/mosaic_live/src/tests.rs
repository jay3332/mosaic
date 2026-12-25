//! Programs and tools that meet. No test waits for a time to be over, but for what comes.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;
use std::{fs, process};

use crate::door::{Asked, Door};
use crate::place::{self, Places};
use crate::wire;
use crate::words::{Act, Hello, Lost, Moment, Pixels, Program, Question};
use crate::{Connection, apps};

/// Longer than anything here takes, also on a computer with much to do.
const LONG: Duration = Duration::from_secs(600);

/// A folder for one test, which is gone after it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        // The names of sockets have to be short.
        let name = format!("mosaic-live-{}-{next}", process::id());
        Self(std::env::temp_dir().join(name))
    }

    fn places(&self) -> Places {
        Places::only(&self.0).patient(LONG)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hello(name: &str) -> Hello {
    Hello {
        name: name.into(),
        folder: "/code".into(),
        target: "window".into(),
        ..Hello::default()
    }
}

/// A program that hears of each wake.
fn open(places: &Places, name: &str) -> (Door, Receiver<()>) {
    let (wake, wakes) = mpsc::channel();
    let wake = move || {
        let _ = wake.send(());
    };
    let door = Door::open(places, hello(name), wake);
    (door.expect("the door opens"), wakes)
}

/// Waits until a tool asks something.
fn asked(door: &Door, wakes: &Receiver<()>) -> Asked {
    loop {
        if let Some(asked) = door.next() {
            return asked;
        }
        wakes.recv().expect("the door is there");
    }
}

/// Waits until this is so. It is looked at after each wake.
fn until(wakes: &Receiver<()>, is_so: impl Fn() -> bool) {
    while !is_so() {
        wakes.recv().expect("the door is there");
    }
}

fn click(view: u64) -> Question {
    Question {
        act: Some(Act::Click { view, times: 1 }),
        ..Question::default()
    }
}

/// A program that says which view was clicked, until its last tool goes.
fn answer_all(door: &Door, wakes: &Receiver<()>) {
    until(wakes, || door.is_used());
    while door.is_used() {
        while let Some(asked) = door.next() {
            let Some(Act::Click { view, .. }) = asked.question().act else {
                asked.answer(Err(Lost::ByPerson));
                continue;
            };
            asked.answer(Ok(Moment {
                now: view as f64,
                ..Moment::default()
            }));
        }
        wakes.recv().expect("the door is there");
    }
}

#[test]
fn a_tool_finds_a_program_and_asks_it() {
    let folder = Folder::new();
    let places = folder.places();
    assert!(apps(&places).found.is_empty(), "nobody has made the folder");
    let (door, wakes) = open(&places, "Shop");
    let tool = thread::spawn(move || {
        let mut all = apps(&places).found;
        assert_eq!(all.len(), 1);
        let mut program = all.remove(0);
        assert_eq!(program.hello().name, "Shop");
        assert_eq!(program.hello().number, 1);
        let answers = [5, 7].map(|view| program.ask(&click(view)).expect("an answer").now);
        assert_eq!(answers, [5.0, 7.0]);
        // Something that this program doesn't want to do. It goes on after that.
        assert_eq!(program.ask(&Question::default()), Err(Lost::ByPerson));
        assert_eq!(program.ask(&click(8)).map(|moment| moment.now), Ok(8.0));
    });
    answer_all(&door, &wakes);
    tool.join().expect("the tool is content");
}

#[test]
fn pictures_and_many_words_get_through() {
    let folder = Folder::new();
    let (door, wakes) = open(&folder.places(), "Shop");
    let places = folder.places();
    let text = "a \u{1f600} ".repeat(100_000);
    let pixels = Pixels {
        width: 1000,
        height: 700,
        scale: 1.0,
        data: (0..2_800_000).map(|at| (at % 251) as u8).collect(),
    };
    let moment = Moment {
        printed: vec![text],
        picture: Some(pixels),
        ..Moment::default()
    };
    let tool = thread::spawn(move || {
        let mut program = Connection::open(&places, 1).expect("it is there");
        program.ask(&Question::default())
    });
    let asked = asked(&door, &wakes);
    asked.answer(Ok(moment.clone()));
    let got = tool.join().expect("the tool is content");
    // Nobody wants to read what is different.
    assert!(got == Ok(moment));
}

#[test]
fn a_question_can_wait_for_its_answer_while_others_are_answered() {
    let folder = Folder::new();
    let (door, wakes) = open(&folder.places(), "Shop");
    let ask = |view: u64| {
        let places = folder.places();
        thread::spawn(move || {
            let mut program = Connection::open(&places, 1).expect("it is there");
            program.ask(&click(view)).map(|moment| moment.window)
        })
    };
    let slow = ask(1);
    let first = asked(&door, &wakes);
    let fast = ask(2);
    asked(&door, &wakes).answer(Ok(Moment {
        window: 2,
        ..Moment::default()
    }));
    assert_eq!(fast.join().expect("it is content"), Ok(2));
    first.answer(Ok(Moment {
        window: 1,
        ..Moment::default()
    }));
    assert_eq!(slow.join().expect("it is content"), Ok(1));
}

#[test]
fn a_program_knows_whether_somebody_is_there() {
    let folder = Folder::new();
    let (door, wakes) = open(&folder.places(), "Shop");
    assert!(!door.is_used());
    // Whoever only looks what there is doesn't count.
    let mut program = apps(&folder.places()).found.remove(0);
    assert!(!door.is_used());
    let tool = thread::spawn(move || {
        let answer = program.ask(&Question::default());
        assert_eq!(answer, Ok(Moment::default()));
        program
    });
    let question = asked(&door, &wakes);
    assert!(door.is_used());
    question.answer(Ok(Moment::default()));
    drop(tool.join().expect("the tool is content"));
    until(&wakes, || !door.is_used());
}

#[test]
fn a_program_that_ends_says_so() {
    let folder = Folder::new();
    let places = folder.places();
    let (door, wakes) = open(&places, "Shop");
    let tool = thread::spawn(move || {
        let mut program = Connection::open(&places, 1).expect("it is there");
        let answers = [program.ask(&click(1)), program.ask(&click(1))];
        assert_eq!(answers, [Err(Lost::Ended), Err(Lost::Ended)]);
        // Nothing is left behind.
        assert_eq!(
            place::waiting(&places.folders[0]).expect("the folder is there"),
            []
        );
        assert_eq!(Connection::open(&places, 1).err(), Some(Lost::Nobody));
    });
    // It ends with the question in its hands.
    let question = asked(&door, &wakes);
    drop(door);
    drop(question);
    tool.join().expect("the tool is content");
}

#[test]
fn the_same_program_gets_its_number_again() {
    let folder = Folder::new();
    let places = folder.places();
    let number = |name: &str| {
        let (door, _) = open(&places, name);
        (door.hello().number, door)
    };
    let (shop, shop_door) = number("Shop");
    let (board, board_door) = number("Board");
    assert_eq!((shop, board), (1, 2));
    // A second one of the same is another program as long as the first one runs.
    let (second, second_door) = number("Shop");
    assert_eq!(second, 3);
    drop((shop_door, second_door, board_door));
    assert_eq!(number("Board").0, 2);
    // Nobody gets the number of a program that ran a moment ago.
    assert_eq!(number("Mail").0, 4);
    let (first, _first_door) = number("Shop");
    let (second, _second_door) = number("Shop");
    assert_eq!((first, second), (1, 3));
}

#[test]
fn numbers_stay_short() {
    let folder = Folder::new();
    let places = folder.places();
    let (first, _first_wakes) = open(&places, "first");
    for at in 0..120 {
        let (door, _) = open(&places, &format!("{at}"));
        assert!(door.hello().number <= 99);
        assert_ne!(door.hello().number, first.hello().number);
    }
}

#[test]
fn a_file_with_nonsense_does_no_harm() {
    let folder = Folder::new();
    let places = folder.places();
    drop(open(&places, "Shop"));
    for text in [
        "",
        "[",
        "[{}, 1, {\"number\": 2, \"same\": [\"a\"]}]",
        "\0\0",
    ] {
        fs::write(folder.0.join("numbers"), text).expect("the folder is there");
        let (door, _) = open(&places, "Shop");
        assert_eq!(door.hello().number, 1, "{text:?}");
    }
}

/// Whatever comes from outside must not disturb a program.
#[test]
fn strange_guests_go_away() {
    let folder = Folder::new();
    let places = folder.places();
    let (door, wakes) = open(&places, "Shop");
    let line = || place::connect(&folder.0, 1).expect("it is there");
    // One that goes without a word, one that has another language, and one that asks for too much memory.
    drop(line());
    let mut other = line();
    wire::write(&mut other, r#"{"GET": "/"}"#, &[]).expect("somebody reads");
    assert!(wire::read(&mut other, wire::ANSWER, None).is_err());
    let mut greedy = line();
    std::io::Write::write_all(&mut greedy, &[0xff; 8]).expect("somebody reads");
    assert!(wire::read(&mut greedy, wire::ANSWER, None).is_err());
    // A question that isn't one is answered, and never gets to the program.
    let mut wrong = line();
    wire::write(&mut wrong, r#"{"words": 1}"#, &[]).expect("somebody reads");
    wire::read(&mut wrong, wire::ANSWER, None).expect("the hello");
    wire::write(&mut wrong, r#"{"explode": true}"#, &[]).expect("somebody reads");
    let (answer, _) = wire::read(&mut wrong, wire::ANSWER, None).expect("an answer");
    assert!(matches!(Lost::read(&answer), Some(Lost::Broken(_))));
    assert!(door.next().is_none());
    let tool = thread::spawn(move || {
        let mut program = Connection::open(&places, 1).expect("it is there");
        program.ask(&click(3)).map(|moment| moment.now)
    });
    answer_all(&door, &wakes);
    assert_eq!(tool.join().expect("the tool is content"), Ok(3.0));
}

/// A program can say why it doesn't want a tool and be gone before that one has said a word.
#[test]
fn what_was_said_before_the_end_is_heard() {
    let folder = Folder::new();
    place::prepare(&folder.0).expect("nobody else has this folder");
    let listener = place::listen(&folder.0, 1).expect("nobody else has this number");
    let mut tool = place::connect(&folder.0, 1).expect("somebody waits");
    let line = listener.accept().expect("the tool is there");
    let mut program = line.expect("nobody has ended it");
    wire::write(&mut program, &Lost::Full.text(), &[]).expect("there is room");
    drop(program);
    assert!(wire::write(&mut tool, "{}", &[]).is_err());
    let (json, _) = wire::read(&mut tool, wire::ANSWER, Some(LONG)).expect("it was said");
    assert_eq!(Lost::read(&json), Some(Lost::Full));
}

#[test]
fn there_is_an_end_to_how_many_tools_there_are() {
    let folder = Folder::new();
    let places = folder.places();
    let (door, wakes) = open(&places, "Shop");
    let mut tools: Vec<_> = (0..8)
        .map(|_| Connection::open(&places, 1).expect("there is room"))
        .collect();
    assert_eq!(Connection::open(&places, 1).err(), Some(Lost::Full));
    tools.pop();
    // Its thread says so when it has heard of it.
    wakes.recv().expect("the door is there");
    while Connection::open(&places, 1).is_err() {
        wakes.recv().expect("the door is there");
    }
    drop(door);
}

#[cfg(unix)]
mod on_unix {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::os::unix::net::UnixListener;

    use super::*;

    #[test]
    fn only_a_folder_that_nobody_else_opens_will_do() {
        let folder = Folder::new();
        let places = folder.places();
        drop(open(&places, "Shop"));
        let mode = fs::metadata(&folder.0).expect("it is there").mode();
        assert_eq!(mode & 0o777, 0o700);
        // Somebody else could have put something in here.
        let all = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&folder.0, all).expect("it is ours");
        let why = Door::open(&places, hello("Shop"), || {}).expect_err("it is open");
        assert_eq!(why.kind(), std::io::ErrorKind::PermissionDenied);
        let found = apps(&places);
        assert_eq!((found.found.len(), found.closed.len()), (0, 1));
        assert!(matches!(Connection::open(&places, 1), Err(Lost::Closed(_))));
        // A link leads anywhere.
        let link = Folder::new();
        fs::set_permissions(&folder.0, fs::Permissions::from_mode(0o700)).expect("it is ours");
        symlink(&folder.0, &link.0).expect("there is nothing yet");
        assert!(Door::open(&link.places(), hello("Shop"), || {}).is_err());
        fs::remove_file(&link.0).expect("it is there");
    }

    #[test]
    fn a_program_that_was_killed_is_no_program() {
        let folder = Folder::new();
        let places = folder.places();
        drop(open(&places, "Shop"));
        // Its socket stays, and nobody listens.
        drop(UnixListener::bind(folder.0.join("1")).expect("the folder is there"));
        assert!(folder.0.join("1").exists());
        let found = apps(&places);
        assert!(found.found.is_empty() && found.silent.is_empty());
        let (door, _) = open(&places, "Shop");
        assert_eq!(door.hello().number, 1);
        assert_eq!(apps(&places).found.len(), 1);
    }

    /// The second folder is for programs that can't use the first one, such as those in a sandbox.
    #[test]
    fn a_program_takes_the_first_folder_that_works() {
        let (first, second) = (Folder::new(), Folder::new());
        fs::write(&first.0, "").expect("there is nothing yet");
        let places = Places {
            folders: vec![first.0.clone(), second.0.clone()],
            ..first.places()
        };
        let (door, _wakes) = open(&places, "Shop");
        assert_eq!(door.hello().number, 1);
        let found = apps(&places);
        assert_eq!((found.found.len(), found.closed.len()), (1, 1));
        assert!(Connection::open(&places, 1).is_ok());
        fs::remove_file(&first.0).expect("it is ours");
        // One in the first folder doesn't take the number of one in the second.
        let (other, _wakes) = open(&places, "Shop");
        assert_eq!(other.hello().number, 2);
        assert_eq!(apps(&places).found.len(), 2);
    }
}
