//! A tool waits for something in a program that goes on by itself.

use mosaic_interp::platform::{Answer as Answered, Request};
use mosaic_tools::run::system::Wish;

use super::*;

const PROGRAM: &str = "export component App {
  consume clock
  consume files
  state text = \"\"
  state is_open = false

  async func save() {
    text = \"Saving\"
    await clock.sleep(340ms)
    text = \"Saved\"
  }
  async func choose() {
    text = \"Choosing\"
    let chosen = await files.choose()
    text = \"${chosen.count} chosen\"
  }

  Column(gap: 8px, pad: 8px) {
    Button(\"Save\", on click => save())
    Button(\"Choose\", on click => choose())
    Button(\"Open\", on click => is_open = !is_open)
    if is_open { Box(height: 40px, background: color.accent, animate: motion.settle, enter: .slide_up, exit: .fade) }
    Text(text)
  }
}\nimport std.ui.{Button}
";

/// The lines about the last action.
fn last(answer: &str) -> Vec<&str> {
    let (_, step) = answer.rsplit_once("\n> ").expect("something was done");
    step.lines().skip(1).map(str::trim).collect()
}

/// Time passes only as long as a tool waits for something, so its answers are the same on a busy computer.
fn open(folder: &Folder) -> Open {
    Open {
        hears: Hears::AtOnce,
        ..Open::new(folder)
    }
}

/// The time in an answer like `"Saved" came after 340ms`, in ms.
fn time_in(line: &str) -> f64 {
    let time = line.rsplit(' ').next().unwrap_or_default();
    match time.strip_suffix("ms") {
        Some(ms) => ms.parse().expect("it is a number"),
        None => {
            1000.0
                * time
                    .trim_end_matches('s')
                    .parse::<f64>()
                    .expect("it is one")
        }
    }
}

#[test]
fn a_tool_waits_for_a_text() {
    let folder = Folder::new("wait-text", PROGRAM);
    let mut open = open(&folder);
    let answer = open.tried("click button \"Save\"; wait text \"Saved\"");
    let line = last(&answer)[0];
    assert!(line.starts_with("\"Saved\" came after"), "{answer}");
    let time = time_in(line);
    assert!((300.0..400.0).contains(&time), "{answer}");
    let answer = open.tried("wait text \"Saved\"");
    assert_eq!(last(&answer), ["\"Saved\" is there already"]);
    let answer = open.tried("click button \"Save\"; wait gone \"Saving\"");
    assert!(
        last(&answer)[0].starts_with("\"Saving\" is gone after"),
        "{answer}"
    );
    // Nothing goes on that could bring it, but the person can still do something, so it takes a moment.
    let answer = open.tried("wait text \"Sent\"");
    let line = last(&answer)[0];
    assert!(
        line.starts_with("can't be done: nothing says \"Sent\" after 1"),
        "{answer}"
    );
    // Whoever says how long wants to wait that long.
    let answer = open.tried("wait text \"Sent\" 3s");
    assert!(last(&answer)[0].contains(" after 3"), "{answer}");
}

#[test]
fn a_tool_waits_until_nothing_goes_on() {
    let folder = Folder::new("wait-idle", PROGRAM);
    let mut open = open(&folder);
    let answer = open.tried("click button \"Save\"; wait idle");
    assert!(last(&answer)[0].starts_with("idle after"), "{answer}");
    assert!(open.screen.has("Saved"));
    // What moves comes to rest first. The answer to the click has it there already, so nothing changes any more.
    let answer = open.tried("click button \"Open\"; wait idle");
    let line = last(&answer)[0];
    assert!(line.starts_with("idle after"), "{answer}");
    assert!(time_in(line) > 100.0, "{answer}");
    let answer = open.tried("wait idle");
    assert_eq!(last(&answer), ["idle already"]);
}

/// The person can take as long as they want to choose a file, and that is a request like others.
#[test]
fn a_tool_waits_for_an_answer() {
    let folder = Folder::new("wait-answer", PROGRAM);
    let mut open = open(&folder);
    let answer = open.tried("click button \"Choose\"; wait idle 2s");
    assert!(
        last(&answer)[0].starts_with("can't be done: the program isn't idle after 2")
            && answer.contains("What goes on is `files to open` at")
            && answer.contains("src/main.mos:14:24"),
        "{answer}"
    );
    let wishes = open.screen.shown.wishes();
    let id = wishes.iter().find_map(|wish| match wish {
        Wish::Ask(id, Request::ChooseFiles { .. }) => Some(*id),
        _ => None,
    });
    let id = id.expect("the program asks for files");
    let now = open.screen.now;
    open.screen
        .shown
        .answer(id, Answered::Files(Vec::new()), now);
    let answer = open.tried("wait idle; wait text \"0 chosen\"");
    assert_eq!(last(&answer), ["\"0 chosen\" is there already"]);
}

/// Nobody sees the window, so the system asks for no frame. What moves comes to rest all the same.
#[test]
fn a_tool_waits_for_a_window_that_nobody_sees() {
    let folder = Folder::new("wait-unseen", PROGRAM);
    let mut open = Open::new(&folder);
    open.screen.press(Role::Button, "Open");
    let places = open.places.clone();
    let number = open.screen.shown.number().expect("there is a door");
    let (shown, news) = (&mut open.screen.shown, &open.screen.news);
    let mut now = open.screen.now;
    let answer = thread::scope(|scope| {
        let tool = scope.spawn(move || {
            let program = Connection::open(&places, number).expect("the program is there");
            tried(program, "wait idle")
        });
        while !tool.is_finished() {
            let _ = open.wakes.recv_timeout(Duration::from_millis(2));
            while let Ok(news) = news.try_recv() {
                shown.news(news, now).expect("it is the same program");
            }
            // What a window does that gets no frames: it wakes when a tool wants to know something.
            if let Some(next) = shown.next_for_tools() {
                now = next.max(now);
            }
            shown.pass(now);
        }
        tool.join().expect("the tool is content")
    });
    assert!(last(&answer)[0].starts_with("idle after"), "{answer}");
}

#[test]
fn a_tool_waits_for_what_another_one_does() {
    let folder = Folder::new("wait-two", PROGRAM);
    let mut open = open(&folder);
    let places = open.places.clone();
    let number = open.screen.shown.number().expect("there is a door");
    let answer = open.with_tool(|program| {
        thread::scope(|scope| {
            let waits = scope.spawn(|| tried(program, "wait text \"Saved\" 60min"));
            let other = Connection::open(&places, number).expect("there is room");
            let other = tried(other, "click button \"Save\"; wait idle");
            assert!(last(&other)[0].starts_with("idle"), "{other}");
            waits.join().expect("it is content")
        })
    });
    assert!(last(&answer)[0].starts_with("\"Saved\" "), "{answer}");
}
