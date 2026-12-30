//! A tool looks at a program and uses it, while a person does.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Instant;

use mosaic_live::{Act, Connection, Look, Lost, Named, Program, Question};
use mosaic_shell::Modifiers;
use mosaic_tools::stage::{Attempt, Extent, Play, Seen, Shots, Stage, States, Steps};
use mosaic_tools::{Answer, Style};

use super::*;

mod log;
mod secrets;
mod wait;

/// A screen with a door, and what wakes it.
struct Open {
    screen: Screen,
    wakes: Receiver<()>,
    places: Places,
    hears: Hears,
    _doors: Folder,
}

/// When a window hears what a tool asks.
#[derive(Clone, Copy, PartialEq)]
enum Hears {
    /// Between two frames, and some pass until it asks again.
    Now,
    /// The same, but it asks again before another frame has passed. No time passes but for a tool that waits.
    AtOnce,
    /// While a frame is made.
    InFrame,
}

impl Open {
    fn new(folder: &Folder) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let doors = Folder::new(
            &format!("door-{}", NEXT.fetch_add(1, Ordering::Relaxed)),
            "",
        );
        let places = Places::only(doors.0.join("live")).patient(LONG);
        let screen = Screen::open(&folder.0, &folder.0, Some(&places));
        let (sender, wakes) = channel();
        let ring = move || {
            let _ = sender.send(());
        };
        assert!(screen.bell.set(Box::new(ring)).is_ok());
        Self {
            screen,
            wakes,
            places,
            hears: Hears::Now,
            _doors: doors,
        }
    }

    /// Does something as a tool, while the window goes on as always.
    fn with_tool<T: Send>(&mut self, tool: impl FnOnce(Connection) -> T + Send) -> T {
        let places = self.places.clone();
        let number = self.screen.shown.number().expect("there is a door");
        let had_tool = self.has_door_open();
        thread::scope(|scope| {
            let tool = scope.spawn(move || {
                tool(Connection::open(&places, number).expect("the program is there"))
            });
            while !tool.is_finished() {
                // It doesn't matter how long this is: the clock of the window is another one.
                let wake = self.wakes.recv_timeout(Duration::from_millis(2));
                self.screen.hear();
                match self.hears {
                    Hears::AtOnce if wake.is_err() && !self.is_awaited() => {}
                    Hears::Now | Hears::AtOnce => self.go_on(),
                    Hears::InFrame => {
                        self.screen.now += 1000.0 / 60.0;
                        self.screen.frame();
                    }
                }
            }
            let answer = tool.join().expect("the tool is content");
            // The program has to hear that the tool is gone. A thread of the door notices that, which can take a while on a busy computer.
            let end = Instant::now() + Duration::from_secs(2);
            while !had_tool && self.has_door_open() && Instant::now() < end {
                thread::sleep(Duration::from_millis(1));
            }
            self.go_on();
            answer
        })
    }

    /// The same, but nobody compares any pixels, so it takes only as long as in a real window.
    fn with_eager_tool<T: Send>(&mut self, tool: impl FnOnce(Connection) -> T + Send) -> T {
        let places = self.places.clone();
        let number = self.screen.shown.number().expect("there is a door");
        let shown = &mut self.screen.shown;
        let start = Instant::now();
        let mut renderer = Renderer::new();
        thread::scope(|scope| {
            let tool = scope.spawn(move || {
                tool(Connection::open(&places, number).expect("the program is there"))
            });
            while !tool.is_finished() {
                let _ = self.wakes.recv_timeout(Duration::from_millis(2));
                while let Ok(news) = self.screen.news.try_recv() {
                    shown
                        .news(news, 6_000_000.0)
                        .expect("it is the same program");
                }
                let now = || 6_000_000.0 + start.elapsed().as_secs_f64() * 1000.0;
                shown.pass(now());
                if shown.next().is_some_and(|next| next <= now()) {
                    for area in shown.frame(now()).damage {
                        shown.paint(&mut renderer.paint(&mut self.screen.pixels, area), area);
                    }
                }
            }
            tool.join().expect("the tool is content")
        })
    }

    /// Whether a tool is connected, also if the program hasn't heard of it.
    fn has_door_open(&self) -> bool {
        let live = self.screen.shown.live.as_ref();
        live.is_some_and(|live| live.door.is_used())
    }

    /// Whether a tool waits for something that needs time.
    fn is_awaited(&self) -> bool {
        self.screen.shown.next_for_tools().is_some()
    }

    /// What a window does when it wakes.
    fn go_on(&mut self) {
        let screen = &mut self.screen;
        screen.now += 1000.0 / 60.0;
        screen.shown.pass(screen.now);
        if let Some((_, size)) = screen.shown.wanted_size() {
            screen.resize(size.width as u32, size.height as u32);
        }
        if screen.shown.next().is_some_and(|next| next <= screen.now) {
            screen.frame();
        }
    }

    fn tree(&mut self) -> String {
        self.with_tool(|mut program| Seen::running(&mut program, None).map(|seen| text(&seen)))
            .expect("it answers")
    }

    /// What `mosaic try` says about these actions.
    fn tried(&mut self, actions: &str) -> String {
        self.with_tool(|program| tried(program, actions))
    }
}

fn tried(program: impl Program, actions: &str) -> String {
    let steps = Steps::read(actions).expect("they are actions");
    let mut attempt = Attempt::running(program, None).expect("it answers");
    attempt.act_all(&steps, true);
    text(&attempt.end())
}

fn text(answer: &dyn Answer) -> String {
    answer.text(Style::default())
}

/// Where a picture is another one than that of a window with the same size.
fn difference(picture: &Pixmap, window: &Pixmap) -> Option<String> {
    assert_eq!(picture.bounds(), window.bounds());
    let all = picture.pixels().iter().zip(window.pixels()).enumerate();
    let others: Vec<_> = all.filter(|(_, (a, b))| a != b).collect();
    let (first, last) = others.first().zip(others.last())?;
    let width = window.width() as usize;
    let place = |at: usize| (at % width, at / width);
    Some(format!(
        "{} pixels are others, from {:?} ({:x?}) to {:?} ({:x?})",
        others.len(),
        place(first.0),
        first.1,
        place(last.0),
        last.1,
    ))
}

const NAMES: &str = "export component App {
  state count = 0
  state name = \"\"
  Column(gap: 8px, pad: 8px) {
    Button(\"Add\", on click => count += 1)
    Text(\"It is $count\")
    TextField(label: \"Name\", value: bind name)
    if name != \"\" { Text(\"Hello $name\") }
    Row { for i in 0..<count key i { Text(\"$i\") } }
  }
}
import std.ui.{Button, TextField}
";

#[test]
fn a_tool_sees_and_does_what_a_person_does() {
    let folder = Folder::new("tool", NAMES);
    let mut open = Open::new(&folder);
    open.screen.click(Role::Button, "Add");
    let tree = open.tree();
    assert!(tree.starts_with("App 600x400"), "{tree}");
    assert!(tree.contains("Text \"It is 1\""), "{tree}");
    let tried = open.tried("click button \"Add\"; type \"Name\" \"Ada\"; click button \"Remove\"");
    for expected in [
        "> click button \"Add\"\n  App.count: 1 -> 2\n",
        "App.name: \"\" -> \"Ada\"\n",
        "+ Text \"Hello Ada\"",
        "can't be done: there is no button \"Remove\"",
    ] {
        assert!(tried.contains(expected), "{expected} in {tried}");
    }
    // The person goes on with what the tool has left, and the other way around.
    assert!(open.screen.has("Hello Ada"));
    open.screen.click(Role::Button, "Add");
    assert!(open.screen.has("It is 3"));
    assert!(open.tree().contains("It is 3"));
}

/// Each frame of a screen is compared with a picture of everything, so this fails if a tool leaves something old behind.
#[test]
fn the_window_shows_what_a_tool_did() {
    let folder = Folder::new("painted", NAMES);
    let mut open = Open::new(&folder);
    for _ in 0..3 {
        open.tried("click button \"Add\"; hover button \"Add\"; type \"Name\" \"a\"");
        open.tree();
        open.screen.click(Role::Button, "Add");
        open.screen.pass(300.0);
    }
    assert!(open.screen.has("It is 6"));
    let picture = open.with_tool(|mut program| {
        let mut shots = Shots::running(&mut program, None).expect("it answers");
        shots.sheet(Some(2.0)).pixels
    });
    assert_eq!(difference(&picture, &open.screen.pixels), None);
}

/// Where people touch the screen, controls have to be larger, and a tool hears of that.
#[test]
fn a_window_that_is_touched_is_judged_for_fingers() {
    let folder = Folder::new("fingers", NAMES);
    let mut open = Open::new(&folder);
    let for_mouse = open.tree();
    assert!(
        !for_mouse.contains("touch") && !for_mouse.contains("44px"),
        "{for_mouse}"
    );
    open.screen.shown.set_look(mosaic_interp::Look {
        can_hover: false,
        ..mosaic_interp::Look::default()
    });
    let for_finger = open.tree();
    let heading = for_finger.lines().next().unwrap_or_default();
    assert!(heading.ends_with(", touch"), "{for_finger}");
    assert!(
        for_finger.contains("at least 44px in both directions"),
        "{for_finger}"
    );
}

const MOVES: &str = "export component App {
  state is_open = false
  state count = 0
  Column(gap: 8px, pad: 8px) {
    Button(\"Open\", on click => is_open = true)
    Button(\"Add\", on click => count += 1)
    Button(\"Take away\", disabled: count == 0, on click => count -= 1)
    for i in 0..<count key i {
      Box(
        width: 40px, height: if count == 1 { 10px } else { 30px }, background: color.accent,
        animate: motion.settle, enter: .slide_up, exit: .fade,
      )
    }
    if is_open {
      Dialog(\"Really?\", on close => is_open = false) { Button(\"Yes\", on click => is_open = false) }
    }
  }
}
import std.ui.{Button, Dialog}
";

/// On a stage nothing moves, so an answer that has something of a motion in it is another one than there.
#[test]
fn what_moves_is_told_where_it_comes_to_rest() {
    let folder = Folder::new("moves", MOVES);
    let actions = "click button \"Add\"; click button \"Add\"; click button \"Open\"; click button \"Yes\"; \
                   click button \"Take away\"; click button \"Take away\"";
    let (workspace, subject) = stage::open(folder.0.to_str()).unwrap();
    let around = Surroundings {
        size: Some(Extent {
            width: 600.0,
            height: Some(400.0),
        }),
        ..Surroundings::default()
    };
    let play = Play::new(&workspace, &subject, &around).expect("it can be shown");
    let mut stage = Stage::of(play).expect("it starts");
    stage.session().trace();
    let expected = tried(stage, actions);
    for hears in [Hears::Now, Hears::AtOnce, Hears::InFrame] {
        let mut open = Open {
            hears,
            ..Open::new(&folder)
        };
        assert_eq!(open.tried(actions), expected);
        // A picture shows it, too.
        let picture = open.with_tool(|mut program| {
            let act = Steps::read("click button \"Open\"").expect("it is an action");
            let mut attempt = Attempt::running(&mut program, None).expect("it answers");
            attempt.act_all(&act, false);
            attempt.picture(Some(2.0)).expect("it answers").pixels
        });
        open.screen.pass(1000.0);
        assert_eq!(difference(&picture, &open.screen.pixels), None);
    }
}

/// Whenever somebody asks for a picture, it is the one that the window comes to, and it still comes there after that.
#[test]
fn a_picture_doesnt_depend_on_when_it_is_asked_for() {
    let folder = Folder::new("whenever", MOVES);
    let mut screen = Screen::new(&folder.0, &folder.0);
    screen.resize(300, 300);
    let mut wrong = String::new();
    // The last of some comes while what the one before it has closed or taken away can still be seen.
    let presses = [
        &["Add"][..],
        &["Add"],
        &["Take away", "Add"],
        &["Open"],
        &["Yes", "Open"],
        &["Yes"],
        &["Take away"],
        &["Take away"],
    ];
    for frames in [0, 1, 2, 4, 8, 16] {
        for labels in presses {
            for label in labels {
                screen.press(Role::Button, label);
                screen.pass(f64::from(frames) * 1000.0 / 60.0);
            }
            let moving = screen.pixels.clone();
            let program = screen.shown.program.as_mut().expect("it runs");
            let picture = program.session.picture_down_to(300.0);
            screen.pass(3000.0);
            if let Some(others) = difference(&picture, &screen.pixels) {
                wrong += &format!("{frames} frames after {labels:?}: {others}\n");
            }
            // At first, what goes is still as it was, and it can look the same as what comes in its place.
            if (1..=4).contains(&frames) && difference(&moving, &screen.pixels).is_none() {
                wrong += &format!("nothing moves {frames} frames after {labels:?}\n");
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

#[test]
fn a_window_that_nobody_looks_at_does_nothing_for_tools() {
    let folder = Folder::new("rest", NAMES);
    let mut open = Open::new(&folder);
    open.screen.click(Role::Button, "Add");
    open.screen.pass(1000.0);
    assert_eq!(open.screen.shown.next(), None);
    let live = |open: &Open| open.screen.shown.live.as_ref().is_some_and(Live::is_used);
    assert!(!live(&open));
    open.tree();
    // The tool is gone, and its thread says so.
    while live(&open) {
        open.wakes.recv().expect("the door is there");
        open.go_on();
    }
    // The title says for some seconds more that there was one.
    assert!(open.screen.shown.has_tool());
    open.screen.pass(10_000.0);
    assert!(!open.screen.shown.has_tool());
    assert_eq!(open.screen.shown.next(), None);
}

/// Shift+Escape is the program's until a tool is there. Then it closes the door, and the program goes on.
#[test]
fn a_person_can_end_it() {
    let folder = Folder::new("ends", NAMES);
    let mut open = Open::new(&folder);
    let escape = |open: &mut Open| {
        open.screen.event(Event::Key(Key {
            pressed: true,
            named: NamedKey::Escape,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
            ..Key::default()
        }));
    };
    escape(&mut open);
    open.tree();
    assert!(open.screen.shown.has_tool());
    escape(&mut open);
    assert!(!open.screen.shown.has_tool());
    let asked = open.with_tool(|mut program| program.ask(&Question::default()));
    assert_eq!(asked, Err(Lost::ByPerson));
    open.screen.click(Role::Button, "Add");
    assert!(open.screen.has("It is 1"));
}

/// Whoever writes a file and asks right after that hears of the new program.
#[test]
fn a_tool_waits_for_an_edit() {
    let folder = Folder::new("edit", NAMES);
    let mut open = Open::new(&folder);
    open.screen.click(Role::Button, "Add");
    for word in ["Now", "Here", "There"] {
        folder.write(&NAMES.replace("It is $count", &format!("{word} $count")));
        let tree = open.tree();
        assert!(tree.contains(&format!("Text \"{word} 1\"")), "{tree}");
    }
    folder.write(&NAMES.replace("It is $count", "It is $cuont"));
    let tree = open.tree();
    assert!(
        tree.contains("Text \"There 1\"") && tree.contains("mistakes"),
        "{tree}"
    );
}

#[test]
fn a_tool_can_change_the_size_of_a_window() {
    let folder = Folder::new("size", NAMES);
    let mut open = Open::new(&folder);
    let tried = open.tried("resize 480x300");
    assert!(!tried.contains("can't be done"), "{tried}");
    assert!(open.tree().starts_with("App 480x300"));
}

#[test]
fn states_are_read_and_set() {
    let folder = Folder::new("states", NAMES);
    let mut open = Open::new(&folder);
    let states = open.with_tool(|mut program| {
        let set = States::set(&mut program, Some("App"), "count = 5").expect("it can be set");
        let mut attempt = Attempt::running(program, None).expect("it answers");
        attempt.act_all(&set, false);
        text(&attempt.end())
    });
    assert!(states.contains("App.count: 0 -> 5\n"), "{states}");
    assert!(open.screen.has("It is 5"));
    let states =
        open.with_tool(|mut program| text(&States::of(&mut program, "").expect("it answers")));
    assert_eq!(states, "App\nApp\n  count = 5\n  name = \"\"\n");
}

#[test]
fn a_tool_hears_where_an_app_is() {
    let folder = Folder::new(
        "places",
        "app Mail {
  route \"/\" => Column { Text(\"Inbox\"); Link(\"First\", href: \"/message/1\") }
  route \"/message/:id\" => Message(id: route.id)
  window Main { Router() }
}
component Message {
  property id: string
  Text(\"Message $id\")
}
import std.ui.{Link}
",
    );
    let mut open = Open::new(&folder);
    assert!(open.tree().starts_with("Mail 600x400"));
    let tried = open.tried("click link \"First\"");
    assert!(tried.contains("  went to /message/1\n"), "{tried}");
    let tree = open.tree();
    assert!(tree.starts_with("Mail /message/1 600x400"), "{tree}");
    assert!(tree.contains("Message \"Message 1\""), "{tree}");
}

#[test]
fn a_changed_program_has_the_same_door() {
    let folder = Folder::new("edited", NAMES);
    let mut open = Open::new(&folder);
    open.tried("click button \"Add\"");
    folder.write(&NAMES.replace("It is", "Now it is"));
    open.screen.read();
    let tree = open.tree();
    assert!(
        tree.contains("Now it is 1") && !tree.contains("have mistakes"),
        "{tree}"
    );
    folder.write(&NAMES.replace("$count", "$cuont"));
    open.screen.read();
    // The one before goes on under what is wrong.
    let tried = open.tried("click button \"Add\"");
    assert!(tried.contains("The files have mistakes since"), "{tried}");
    assert!(tried.contains("App.count: 1 -> 2"), "{tried}");
}

#[test]
fn a_program_with_mistakes_answers_too() {
    let folder = Folder::new("wrong", &NAMES.replace("$count", "$cuont"));
    let mut open = Open::new(&folder);
    let lost = open.with_tool(|mut program| program.ask(&Question::default()));
    assert!(
        matches!(&lost, Err(Lost::Mistakes(why)) if why.contains("cuont")),
        "{lost:?}"
    );
}

#[test]
fn a_program_that_stops_says_why() {
    let folder = Folder::new("stops", &NAMES.replace("count += 1", "count = 1 / count"));
    let mut open = Open::new(&folder);
    let tried = open.tried("click button \"Add\"; click button \"Add\"");
    assert!(tried.contains("src/main.mos:5:"), "{tried}");
    let tree = open.tree();
    assert!(tree.contains("src/main.mos:5:"), "{tree}");
    // It begins anew with the corrected files.
    folder.write(NAMES);
    open.screen.read();
    assert!(
        open.tried("click button \"Add\"")
            .contains("App.count: 0 -> 1")
    );
}

/// How long a tool waits for its answers from a window with about 1,000 views:
/// `cargo test --release -p mosaic_preview -- --ignored --nocapture how_long_answers_take`
#[test]
#[ignore = "measures time"]
fn how_long_answers_take() {
    let text = "export component App {
  state count = 0
  Column {
    Button(\"Add\", on click => count += 1)
    Text(\"It is $count\")
    Scroll(fill: true) {
      Column(gap: 4px) {
        for i in 0..<332 key i {
          Row(gap: 8px) { Text(\"Line $i\"); Button(\"Open\", on click {}) }
        }
      }
    }
  }
}
import std.ui.{Button}
";
    let folder = Folder::new("time", text);
    let mut open = Open::new(&folder);
    // `tree` asks for problems, and `try` for how names find the views.
    let look = |notes: bool| Question {
        look: Some(Look {
            named: !notes,
            ..Look::default()
        }),
        notes,
        ..Question::default()
    };
    let mut views = 0;
    let mut measure = |name: &str, question: &(dyn Fn(u64) -> Question + Sync)| {
        let (times, count) = open.with_eager_tool(|mut program| {
            let find = vec![Named::Role(Role::Button, "Add".to_owned())];
            let first = program
                .ask(&Question {
                    find,
                    ..look(false)
                })
                .unwrap();
            let button = first.found[0][0];
            let ask = |_| {
                let start = Instant::now();
                program.ask(&question(button)).unwrap();
                start.elapsed().as_secs_f64() * 1000.0
            };
            let mut times: Vec<f64> = (0..200).map(ask).collect();
            times.sort_by(f64::total_cmp);
            (times, first.views.len())
        });
        views = count;
        println!("{name}: {:.2} ms, at most {:.2} ms", times[100], times[199]);
    };
    measure("nothing but the state of the window", &|_| {
        Question::default()
    });
    measure("all views, as `try` asks for them", &|_| look(false));
    measure("all views with problems, as `tree` asks for them", &|_| {
        look(true)
    });
    measure("a click, and all views after it", &|view| Question {
        act: Some(Act::Click { view, times: 1 }),
        ..look(false)
    });
    println!("{views} views");
}
