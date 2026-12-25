//! The `test` blocks of the standard library and of the examples that render something, acted out: the checker doesn't compile `test` yet.
//! Each function here does the same as the block that it names.

use std::rc::Rc;

use mosaic_check::Project;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Given, Session, Setup, show_items};
use mosaic_ir::Program;
use mosaic_scene::Size;

struct Acted {
    session: Session,
}

/// Shows a component of a file.
fn start(file: &str, source: &str, component: &str, props: &[(&str, &str)]) -> Acted {
    let project = Project::single(file, source);
    let program: Rc<Program> = super::compile(&project);
    let json = |text: &str| mosaic_base::json::Json::parse(text).expect("this is JSON");
    let setup = Setup {
        component: Some(component.to_owned()),
        props: props
            .iter()
            .map(|(name, value)| ((*name).to_owned(), Given::Json(json(value))))
            .collect(),
        size: Size::new(800.0, 600.0),
        tokens: super::theme::tokens(&program, false),
        services: super::services(&program),
        ..Setup::default()
    };
    let platform = Box::new(Memory::default());
    let mut session =
        Session::start(program, platform, setup, super::options()).expect("the setup is right");
    session.trace();
    let mut acted = Acted { session };
    acted.goes_on();
    acted
}

macro_rules! example {
    ($name:literal) => {
        include_str!(concat!("../../../../examples/", $name, ".mos"))
    };
}

impl Acted {
    #[track_caller]
    fn goes_on(&mut self) {
        if let Some(trap) = self.session.stopped() {
            panic!("it stops: {trap}\n{}", self.session.tree());
        }
    }

    #[track_caller]
    fn act(&mut self, actions: &str) {
        for action in Action::parse_all(actions).expect("these are actions") {
            if let Err(trap) = self.session.act(&action) {
                panic!("{action}: {trap}\n{}", self.session.tree());
            }
        }
    }

    fn text(&mut self) -> String {
        show_items(&self.session.items())
    }

    #[track_caller]
    fn shows(&mut self, text: &str) {
        let shown = self.text();
        assert!(shown.contains(text), "there is no {text:?} in\n{shown}");
    }

    #[track_caller]
    fn hides(&mut self, text: &str) {
        let shown = self.text();
        assert!(!shown.contains(text), "there is {text:?} in\n{shown}");
    }

    /// The events that the component itself sent.
    fn events(&mut self) -> Vec<String> {
        let turns = self.session.take_turns();
        let sent = turns.into_iter().flat_map(|turn| turn.sent);
        sent.filter(|sent| !sent.path.contains('/'))
            .map(|sent| sent.event)
            .collect()
    }
}

#[test]
fn counts_up_and_tells_the_parent() {
    let mut view = start(
        "counter.mos",
        example!("counter"),
        "Counter",
        &[("step", "2")],
    );
    view.act("click button \"More\"\nclick button \"More\"");
    view.shows("4");
    assert_eq!(view.events(), ["change(2)", "change(4)"]);
}

#[test]
fn never_goes_below_zero() {
    let mut view = start("counter.mos", example!("counter"), "Counter", &[]);
    view.shows("button \"Less\" disabled");
}

#[test]
fn adds_finishes_and_filters() {
    let mut view = start("todo.mos", example!("todo"), "App", &[]);
    view.act("type text_field \"New item\" \"Buy milk\"\npress enter");
    view.act("type text_field \"New item\" \"Call Ana\"\npress enter");
    view.act("click checkbox \"Buy milk\"");
    view.shows("1 left");
    view.act("click radio \"Open\"");
    view.shows("checkbox \"Call Ana\"");
    view.hides("checkbox \"Buy milk\"");
}

#[test]
fn draws_a_line_and_takes_it_back() {
    let mut view = start("sketch.mos", example!("sketch"), "App", &[]);
    view.act("drag image \"Drawing with 0 lines\" 200,120");
    view.shows("Drawing with 1 lines");
    view.act("drag image \"Drawing with 1 lines\" 100,-80");
    view.shows("Drawing with 2 lines");
    view.act("click button \"Undo\"");
    view.shows("Drawing with 1 lines");
}

#[test]
fn explains_what_is_wrong_with_the_email() {
    let mut view = start("settings.mos", example!("settings"), "App", &[]);
    view.act("type text_field \"Email\" \"ana\"\nclick button \"Save\"");
    view.shows("doesn't look like an email address");
    view.act("type text_field \"Email\" \"ana@example.com\"\nclick button \"Save\"");
    view.shows("Settings saved");
    view.shows("button \"Save\" disabled");
}

#[test]
fn can_try_again_after_a_failure() {
    let source = example!("checkout").replace("= .ok(Order(\"A-17\"))", "= .error(.declined)");
    let mut view = start("checkout.mos", &source, "Checkout", &[("cents", "1999")]);
    view.act("click button \"Pay\"");
    view.shows("Talking to your bank");
    view.act("wait 1s");
    view.shows("declined");
    view.act("click button \"Try again\"");
    view.shows("Talking to your bank");
}

#[test]
fn shows_tracks_and_filters_them() {
    let mut view = start(
        "album.mos",
        example!("album"),
        "TrackList",
        &[("album", "1")],
    );
    view.shows("3:34");
    view.act("type search_field \"Search\" \"har\"");
    view.hides("Intro");
    view.act("click button \"Play Harbor\"");
    assert_eq!(view.events().len(), 1);
}

#[test]
fn explains_a_failure() {
    let mut view = start(
        "album.mos",
        example!("album"),
        "TrackList",
        &[("album", "2")],
    );
    view.shows("alert");
    view.shows("No internet connection");
}

#[test]
fn counts_down_and_moves_on_to_a_break() {
    let mut view = start("pomodoro.mos", example!("pomodoro"), "App", &[]);
    view.act("click button \"Start\"\nwait 1min");
    view.shows("24:00");
    view.act("wait 24min");
    view.shows("Break");
    view.shows("1 round finished");
}

#[test]
fn shows_the_answer_as_it_arrives() {
    let mut view = start("chat.mos", example!("chat"), "App", &[]);
    view.act("type text_field \"Message\" \"hello\"\npress enter\nwait 80ms");
    view.shows("You said:");
    view.hides("hello. I can");
    view.act("wait 2s");
    view.shows("this is a demo.");
}

#[test]
fn keys_and_buttons_move_through_the_calendar() {
    let source = "component App {
      state log: List<string> = []
      Column {
        Calendar(value: Date(2026, 1, 31), on change(day) => log.push(\"$day\"))
        Text(\"picked ${log.join(\" \")}\")
      }
    }";
    let mut view = start("calendar.mos", source, "App", &[]);
    view.shows("January 2026");
    view.act("click button \"Next month\"");
    view.shows("February 2026");
    view.act("click button \"28 February 2026\"");
    view.shows("picked 2026-02-28");
}

#[test]
fn the_arrow_keys_and_enter_run_a_command() {
    let source = "component App {
      state ran: List<string> = []
      state is_open = true
      func close() {
        ran.push(\"close\")
        is_open = false
      }
      Column {
        Text(\"ran ${ran.join(\" \")}\")
        if is_open {
          CommandPalette(
            commands: [
              Command(\"Open\", run: () => ran.push(\"open\")),
              Command(\"Save\", run: () => ran.push(\"save\")),
            ],
            on close => close(),
          )
        }
      }
    }";
    let mut view = start("palette.mos", source, "App", &[]);
    view.act("press down\npress enter");
    view.shows("ran close save");
}

#[test]
fn a_shader_is_painted_without_a_graphics_card() {
    let source = "draw Halves(left: Color, right: Color) {
      func pixel(at: Point, size: Size) -> Color = if at.x < size.width / 2 { left } else { right }
    }
    draw Moved(by: px) {
      func pixel(at: Point, size: Size, behind: Layer) -> Color = behind.at(Point(at.x + by, at.y))
    }
    component App {
      Box {
        Halves(left: #ff0000, right: #0000ff, width: 40px, height: 20px)
        Moved(by: 4px, width: 40px, height: 20px)
      }
    }";
    let mut view = start("shader.mos", source, "App", &[]);
    let picture = view.session.picture();
    let scale = picture.width() as i32 / 800;
    let at = |x: i32| picture.get(x * scale, 10 * scale);
    assert_eq!(at(18), at(1));
    assert_eq!(at(22), at(38));
    assert_ne!(at(18), at(22));
}
