//! Somebody uses a program with several windows.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Instant;

use mosaic_live::Connection;
use mosaic_tools::stage::{Attempt, Seen, Steps};
use mosaic_tools::{Answer, Style};

use super::*;

/// The windows of a program. Each has a picture of its own, and gets a frame only when it asks for one.
struct Desk {
    screen: Screen,
    /// The window that `screen` is about. The first has no name.
    at: String,
    /// The pictures of the others.
    pictures: BTreeMap<String, Pixmap>,
    /// Which titles the program has given to its windows.
    titles: Vec<(u32, String)>,
    /// Which windows it has opened, or wanted in front.
    fronts: Vec<u32>,
    /// Which addresses it has opened.
    addresses: Vec<String>,
}

impl Desk {
    fn new(folder: &Folder) -> Self {
        Self::open_with(folder, None)
    }

    /// The same with a door for tools.
    fn open_with(folder: &Folder, places: Option<&Places>) -> Self {
        let mut desk = Self {
            screen: Screen::open(&folder.0, &folder.0, places),
            at: String::new(),
            pictures: BTreeMap::new(),
            titles: Vec::new(),
            fronts: Vec::new(),
            addresses: Vec::new(),
        };
        desk.after();
        assert_eq!(desk.open(), [""], "the others open when they are asked for");
        desk.click("", Role::Button, "Open");
        desk
    }

    /// The names of the open windows.
    fn open(&self) -> Vec<String> {
        let windows = self.screen.shown.windows().into_iter();
        windows.map(|(_, name)| name).collect()
    }

    /// Goes to a window.
    fn to(&mut self, name: &str) -> &mut Screen {
        let windows = self.screen.shown.windows();
        let window = windows.iter().find(|(_, other)| other == name);
        let (number, _) = window.unwrap_or_else(|| panic!("{name:?} is in {windows:?}"));
        assert!(self.screen.shown.use_window(*number));
        if self.at != name {
            let picture = self.pictures.remove(name).expect("it was opened");
            let before = std::mem::replace(&mut self.screen.pixels, picture);
            let before_at = std::mem::replace(&mut self.at, name.to_owned());
            self.pictures.insert(before_at, before);
        }
        &mut self.screen
    }

    /// Does what whoever has the windows does after each event: opens and closes them, and paints those that need it.
    fn after(&mut self) {
        for wish in self.screen.shown.wishes() {
            match wish {
                Wish::Close(number) => {
                    // A tool that closes one has closed it already.
                    if self.screen.shown.use_window(number) {
                        self.screen.shown.close();
                    }
                }
                Wish::Title(number, title) => self.titles.push((number, title)),
                Wish::Window(number) => self.fronts.push(number),
                Wish::Open(address) => self.addresses.push(address),
                _ => {}
            }
        }
        if self.screen.shown.has_other_windows() {
            let open = self.open();
            if !open.contains(&self.at) {
                self.to("");
            }
            self.pictures.retain(|name, _| open.contains(name));
            for name in open {
                if self.at != name && !self.pictures.contains_key(&name) {
                    let (width, height) = (self.screen.pixels.width(), self.screen.pixels.height());
                    self.pictures
                        .insert(name.clone(), Pixmap::new(width, height));
                    self.to(&name).event(Event::Resized(Metrics {
                        size: Size::new(600.0, 400.0),
                        scale: 2.0,
                        width,
                        height,
                        ..Metrics::default()
                    }));
                }
            }
        }
        if let Some((number, size)) = self.screen.shown.wanted_size() {
            let windows = self.screen.shown.windows();
            let window = windows.iter().find(|(other, _)| *other == number);
            let (_, name) = window.expect("it is open");
            self.to(name).resize(size.width as u32, size.height as u32);
        }
        // Until nothing moves in any of them.
        while self.paint_due() {
            self.screen.now += 1000.0 / 60.0;
        }
        for name in self.open() {
            let screen = self.to(&name);
            let mut whole = Pixmap::new(screen.pixels.width(), screen.pixels.height());
            let all = whole.bounds();
            let mut renderer = Renderer::new();
            screen
                .shown
                .paint(&mut renderer.paint(&mut whole, all), all);
            assert!(whole == screen.pixels, "{name:?} has an old picture");
        }
    }

    /// Makes a frame of each window that is due, and says whether there was one.
    fn paint_due(&mut self) -> bool {
        let mut is_due = false;
        for name in self.open() {
            if !self.open().contains(&name) {
                // A tool has closed it while another one was painted.
                continue;
            }
            let screen = self.to(&name);
            if screen.shown.next().is_some_and(|next| next <= screen.now) {
                screen.frame();
                is_due = true;
            }
        }
        is_due
    }

    fn click(&mut self, name: &str, role: Role, label: &str) {
        self.to(name).click(role, label);
        self.after();
    }

    fn escape(&mut self, name: &str) {
        self.to(name).key(NamedKey::Escape, "");
        self.after();
    }

    fn change(&mut self, folder: &Folder, text: &str) {
        folder.write(text);
        self.to("").read();
        self.after();
    }

    fn close(&mut self, name: &str) {
        self.to(name).shown.close();
        self.after();
    }

    /// Whether each window has a text with this in it.
    fn has(&mut self, label: &str) -> Vec<bool> {
        let open = self.open().into_iter();
        open.map(|name| self.to(&name).has(label)).collect()
    }

    /// Lets time pass until a window has a text with this in it.
    fn wait_for(&mut self, label: &str) {
        let since = Instant::now();
        while !self.has(label).contains(&true) {
            assert!(since.elapsed() < LONG, "nothing says {label:?}");
            thread::sleep(Duration::from_millis(2));
            self.screen.now += 1000.0 / 60.0;
            self.screen.shown.pass(self.screen.now);
            self.after();
        }
        // The last frame can have been the turn that said it.
        self.after();
    }

    fn covered(&mut self) -> Vec<bool> {
        let open = self.open().into_iter();
        open.map(|name| self.to(&name).is_covered()).collect()
    }
}

const TWO: &str = "service shared {
  state count: int = 0
  func add() { count += 1 }
}

app Two {
  title = \"Two\"
  window Main(width: 500px) { Part(name: \"main\") }
  window Side(title: \"Beside\", width: 300px, height: 200px, min_width: 200px) { Part(name: \"side\") }
}

component Part {
  property name: string
  consume shared, window
  state own = 0
  state is_named = false
  state text = \"\"
  Column(gap: space.sm) {
    Text(\"$name $own of ${shared.count}\")
    Button(on click => own += 1) { \"Own\" }
    Button(on click => shared.add()) { \"Shared\" }
    Button(on click => is_named = true) { \"Name it\" }
    Button(on click => window.open(.side)) { \"Open\" }
    Button(on click => window.close()) { \"Close\" }
    TextField(label: \"Name\", value: bind text)
    if is_named { Named(name) }
  }
}

component Named {
  property name: string
  page(title: name)
  Box(width: 1px, height: 1px)
}
import std.ui.{Button, TextField}
";

#[test]
fn each_window_has_its_state_and_all_share_the_services() {
    let folder = Folder::new("two", TWO);
    let mut desk = Desk::new(&folder);
    assert_eq!(desk.open(), ["", "Side"]);
    let main = desk.to("").shown.window("");
    assert_eq!((main.title.as_str(), main.size.width), ("Two", 500.0));
    let side = desk.to("Side").shown.window("");
    assert_eq!((side.title.as_str(), side.size.width), ("Beside", 300.0));
    assert_eq!(
        (side.size.height, side.min_size.unwrap().width),
        (200.0, 200.0)
    );
    desk.click("", Role::Button, "Own");
    desk.click("Side", Role::Button, "Shared");
    // The first one was painted again too, though nobody was there.
    assert_eq!(desk.has("main 1 of 1"), [true, false]);
    assert_eq!(desk.has("side 0 of 1"), [false, true]);

    // A field in one of them has the keyboard there only.
    desk.click("Side", Role::TextField, "Name");
    let is_field = |ask: &Ask| matches!(ask, Ask::TextInput(Some(_)));
    assert!(!desk.to("").shown.asks().iter().any(is_field));
    assert!(desk.to("Side").shown.asks().iter().any(is_field));

    desk.change(&folder, &TWO.replace("$own of", "$own and"));
    assert_eq!(desk.has("main 1 and 1"), [true, false]);
    assert_eq!(desk.has("side 0 and 1"), [false, true]);
    assert!(desk.to("Side").shown.asks().iter().any(is_field));

    // Its caret blinks only while the keyboard is there, also in a changed program.
    let blinks = |desk: &mut Desk| desk.to("Side").shown.next().is_some();
    assert!(blinks(&mut desk));
    desk.to("Side").event(Event::Focus(false));
    desk.after();
    assert!(!blinks(&mut desk));
    desk.change(&folder, TWO);
    assert!(!blinks(&mut desk));
    desk.to("Side").event(Event::Focus(true));
    assert!(blinks(&mut desk));
}

#[test]
fn a_closed_window_stays_closed_and_the_others_go_on() {
    let folder = Folder::new("closed", TWO);
    let mut desk = Desk::new(&folder);
    desk.click("Side", Role::Button, "Shared");
    desk.close("Side");
    assert_eq!(desk.open(), [""]);
    desk.click("", Role::Button, "Shared");
    assert_eq!(desk.has("main 0 of 2"), [true]);
    desk.change(&folder, &TWO.replace("$own of", "$own and"));
    assert_eq!(desk.open(), [""]);
    assert_eq!(desk.has("main 0 and 2"), [true]);

    // It can close itself too, also after a mistake was shown.
    let mut desk = Desk::new(&folder);
    desk.change(&folder, &TWO.replace("own += 1", "owm += 1"));
    desk.change(&folder, TWO);
    desk.click("Side", Role::Button, "Name it");
    desk.click("", Role::Button, "Name it");
    assert_eq!(desk.titles, [(1, "side".into()), (0, "main".into())]);
    desk.click("Side", Role::Button, "Close");
    assert_eq!(desk.open(), [""]);
    assert!(!desk.screen.shown.has_stopped());

    // When it opens again, it begins anew. Asking twice opens it once.
    desk.click("", Role::Button, "Open");
    desk.click("", Role::Button, "Open");
    assert_eq!(desk.open(), ["", "Side"]);
    assert_eq!(desk.has("side 0 of 0"), [false, true]);
    assert_eq!(desk.to("Side").shown.window("").title, "Beside");
}

#[test]
fn what_is_wrong_lies_over_all_windows() {
    let folder = Folder::new("wrong", TWO);
    let mut desk = Desk::new(&folder);
    desk.change(&folder, &TWO.replace("own += 1", "owm += 1"));
    assert_eq!(desk.covered(), [true, true]);
    assert_eq!(desk.has("There is a mistake"), [true, true]);
    // Whoever has seen it in one window knows it in all of them.
    desk.escape("Side");
    assert_eq!(desk.covered(), [false, false]);
    desk.click("", Role::Button, "Own");
    assert_eq!(desk.has("main 1 of 0"), [true, false]);

    let stops = TWO.replace("own += 1", "own = 1 / min(own, 0)");
    desk.change(&folder, &stops);
    assert_eq!(desk.covered(), [false, false]);
    desk.click("Side", Role::Button, "Own");
    assert_eq!(desk.has("The program has stopped"), [true, true]);
    desk.escape("");
    assert_eq!(desk.covered(), [false, false]);
    desk.click("", Role::Button, "Shared");
    assert_eq!(
        desk.covered(),
        [true, true],
        "nothing goes on in this one either"
    );
    // A window can be closed all the same, and opens again when the program has begun anew.
    desk.close("Side");
    assert_eq!(desk.open(), [""]);
    desk.click("", Role::Button, "Start again");
    assert_eq!(desk.open(), [""]);
    desk.click("", Role::Button, "Open");
    assert_eq!(desk.has("0 of 0"), [true, true]);
}

#[test]
fn windows_come_and_go_with_the_changes_of_a_program() {
    let folder = Folder::new("more", TWO);
    let mut desk = Desk::new(&folder);
    desk.click("Side", Role::Button, "Own");
    let more = TWO.replace(
        "  window Side",
        "  window More { Part(name: \"more\") }\n  window Side",
    );
    let more = more.replace(
        "{ \"Name it\" }",
        "{ \"Name it\" }\n    Button(on click => window.open(.more)) { \"More\" }",
    );
    desk.change(&folder, &more.replace("window Main", "window First"));
    assert_eq!(desk.open(), ["", "Side"]);
    desk.click("Side", Role::Button, "More");
    assert_eq!(desk.open(), ["", "Side", "More"]);
    assert_eq!(desk.has("side 1 of 0"), [false, true, false]);
    assert_eq!(desk.has("more 0 of 0"), [false, false, true]);
    desk.close("Side");
    assert_eq!(desk.open(), ["", "More"]);

    // A title that a component gives goes with the line that says it.
    desk.titles.clear();
    let titled = more.replace("  state own", "  page(title: \"The $name\")\n  state own");
    desk.change(&folder, &titled);
    assert_eq!(
        desk.titles,
        [(0, "The main".into()), (1, "The more".into())]
    );
    desk.titles.clear();
    desk.change(&folder, &more);
    assert_eq!(desk.titles, [(0, "Two".into()), (1, "Two".into())]);

    // One that stops as soon as it starts closes none, and it doesn't matter how far it came.
    let wrong = "state own = 0\n  state wrong = 1 / min(shared.count, 0)";
    let stops = more.replace("state own = 0", wrong);
    desk.change(&folder, &stops);
    assert_eq!(desk.open(), ["", "More"]);
    assert_eq!(desk.has("The program has stopped"), [true, true]);
    desk.change(&folder, TWO);
    assert_eq!(desk.open(), [""], "somebody has closed the other one");
    assert_eq!(desk.covered(), [false]);

    // Without the `app`, it is one component in one window.
    let (service, rest) = TWO.split_once("app Two").unwrap();
    let part = &rest[rest.find("component").unwrap()..];
    let part = part.replace("property name: string", "property name: string = \"alone\"");
    let part = part.replace("window.open(.side)", "shared.add()");
    desk.change(&folder, &format!("{service}export {part}"));
    assert_eq!(desk.open(), [""]);
    assert_eq!(desk.has("alone 0 of 0"), [true]);
}

/// What a tool does in one window can be seen in the others, and each picture is as if a person had done it.
#[test]
fn a_tool_uses_every_window() {
    let folder = Folder::new("tool-windows", TWO);
    let doors = Folder::new("tool-windows-door", "");
    let places = Places::only(doors.0.join("live")).patient(LONG);
    let mut desk = Desk::open_with(&folder, Some(&places));
    desk.click("Side", Role::Button, "Own");
    let number = desk.screen.shown.number().expect("there is a door");
    let use_it = || {
        let open = || Connection::open(&places, number).expect("the program is there");
        let text = |answer: &dyn Answer| answer.text(Style::default());
        let tree = |window| text(&Seen::running(&mut open(), window).expect("it answers"));
        let mut said = vec![tree(None)];
        for actions in [
            "click button \"Shared\"; resize 420x300",
            "click button \"Close\"",
        ] {
            let steps = Steps::read(actions).expect("they are actions");
            let mut attempt = Attempt::running(open(), Some(1)).expect("it answers");
            attempt.act_all(&steps, true);
            said.push(text(&attempt.end()));
            said.push(tree(None));
        }
        said
    };
    let said = thread::scope(|scope| {
        let tool = scope.spawn(use_it);
        while !tool.is_finished() {
            thread::sleep(Duration::from_millis(2));
            let screen = &mut desk.screen;
            screen.now += 1000.0 / 60.0;
            screen.shown.pass(screen.now);
            desk.after();
        }
        tool.join().expect("the tool is content")
    });
    let parts = [
        &["main 0 of 0", "side 1 of 0", "Beside"][..],
        &["side 1 of 1"],
        &["main 0 of 1", "side 1 of 1", "420x300"],
        &["closed the window"],
        &["main 0 of 1"],
    ];
    for (said, parts) in said.iter().zip(parts) {
        for part in parts {
            assert!(said.contains(part), "{part} in {said}");
        }
        assert!(!said.contains("can't be done"), "{said}");
    }
    assert!(!said[4].contains("side 1"), "{}", said[4]);
    assert_eq!(desk.open(), [""]);
    assert_eq!(desk.has("main 0 of 1"), [true]);
}

/// Both windows have a command with ⌘, or Ctrl and a comma, and only the first one has one with S, in its menus.
const SETTINGS: &str = "import std.input.{Command, Shortcut}
import std.ui.{BarMenu, MenuBar, Button, TextField}

app Two {
  window Main { Home() }
  window Side { Side() }
}

component Home {
  consume window
  state saved = 0
  state opened = 0
  let save = Command(\"Save\", keys: Shortcut(\"s\"), run: () => saved += 1)
  let choose = Command(\"Settings\", keys: Shortcut(\",\"), run: () => opened += 1)
  Column(commands: [Command(\"Find\", keys: Shortcut(\"f\"), run: () => saved += 100)]) {
    MenuBar(menus: [BarMenu(\"File\", [save])], settings: choose)
    Text(\"saved $saved, opened $opened\")
    Button(on click => window.open(.side)) { \"Open\" }
  }
}

component Side {
  state heard = 0
  state text = \"\"
  Column(commands: [Command(\"Mine\", keys: Shortcut(\",\"), run: () => heard += 1)]) {
    Text(\"heard $heard\")
    TextField(label: \"Name\", value: bind text)
  }
}
";

/// The window in front hears a key first, and what it doesn't use is for the menus of the first one.
#[test]
fn keys_go_from_the_settings_to_the_menus() {
    let folder = Folder::new("settings", SETTINGS);
    let mut desk = Desk::new(&folder);
    desk.to("").event(Event::Focus(false));
    desk.to("Side").event(Event::Focus(true));
    let mut press = |letter: &str| {
        let key = Key {
            pressed: true,
            named: NamedKey::Character,
            character: letter.to_owned(),
            base: letter.to_owned(),
            shortcut: true,
            time: desk.screen.now,
            modifiers: mosaic_shell::Modifiers {
                meta: cfg!(target_vendor = "apple"),
                control: !cfg!(target_vendor = "apple"),
                ..Default::default()
            },
            ..Key::default()
        };
        desk.to("Side").event(Event::Key(key));
        desk.after();
        let texts = ["saved 0", "saved 1", "opened 0", "heard 0", "heard 1"];
        texts.map(|text| desk.has(text).contains(&true))
    };
    assert_eq!(press(","), [true, false, true, false, true]);
    assert_eq!(press("s"), [false, true, true, false, true]);
    // Commands that aren't in the menus belong to their window.
    assert_eq!(press("f"), [false, true, true, false, true]);
}

const SIGNS_IN: &str = "import std.app.{arrivals}
import std.ui.{Button}

app Signs {
  window Main() { Home() }
  window Side() { SignIn() }
}

component Home {
  consume window
  Button(on click => window.open(.side)) { \"Open\" }
}

component SignIn {
  consume arrivals, window
  state said = \"\"
  Column {
    Text(said)
    Button(on click => sign_in()) { \"Sign in\" }
  }
  async func sign_in() {
    said = \"asks\"
    let answer = await arrivals.listen(\"/back\", async address => {
      window.open_url(address)
      while true {
        let place = await arrivals.place(\"/back\")
        if place.ends_with(\"right\") { return place }
        said = \"goes on\"
      }
    })
    said = answer ?? \"none\"
  }
}
";

/// The browser has the front while somebody signs in there. The window that began it wants to come back, once and only with the right answer.
#[test]
fn the_window_comes_back_when_the_answer_is_there() {
    let folder = Folder::new("signs-in", SIGNS_IN);
    let mut desk = Desk::new(&folder);
    let begin = |desk: &mut Desk| {
        desk.to("Side").event(Event::Focus(true));
        desk.after();
        desk.click("Side", Role::Button, "Sign in");
        desk.fronts.clear();
        desk.addresses.pop().expect("it opens the browser")
    };
    let visit = |address: &str, state: &str| {
        let host = address.strip_prefix("http://").expect("an address");
        let host = host.strip_suffix("/back").expect("its path");
        let mut browser = TcpStream::connect(host).expect("somebody listens");
        write!(
            browser,
            "GET /back?state={state} HTTP/1.1\r\nHost: {host}\r\n\r\n"
        )
        .expect("it listens");
        let mut page = String::new();
        browser.read_to_string(&mut page).expect("it answers");
    };

    let address = begin(&mut desk);
    desk.to("Side").event(Event::Focus(false));
    desk.after();
    visit(&address, "wrong");
    desk.wait_for("goes on");
    assert!(desk.fronts.is_empty(), "it isn't the answer");
    visit(&address, "right");
    desk.wait_for("state=right");
    assert_eq!(desk.fronts, [1]);

    let address = begin(&mut desk);
    visit(&address, "right");
    desk.wait_for("state=right");
    assert!(desk.fronts.is_empty(), "it is in front already");
}
