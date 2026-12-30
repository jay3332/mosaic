//! Plays a person with the events of a window, without one, and looks at the pixels that a window would have.

mod live;

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use mosaic_abi::Role;
use mosaic_live::Places;
use mosaic_paint::{Pixmap, Renderer};
use mosaic_scene::Ask;
use mosaic_shell::accesskit::{Action, ActionRequest, Node, NodeId, TreeUpdate};
use mosaic_shell::{Button, Key, Metrics, NamedKey, Point, Pointer, Size, Wheel, WheelUnit};
use mosaic_text::FontDb;
use mosaic_tools::Workspace;
use mosaic_tools::run::watchdog::Watchdog;
use mosaic_tools::stage::{self, Surroundings};

use super::*;
use crate::access::Told;
use crate::preview::PATIENCE;
use crate::source::{self, Bell, Source, load};
use crate::world::Place;

/// Longer than anything here takes, also on a computer with much to do.
const LONG: Duration = Duration::from_secs(120);

/// A package in a folder that is removed again.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, text: &str) -> Self {
        let folder = format!("mosaic-preview-{}-{name}", std::process::id());
        let folder = Self(std::env::temp_dir().join(folder));
        fs::create_dir_all(folder.0.join("src")).unwrap();
        folder.file("mosaic.toml", "name = \"tried\"\nversion = \"0.1.0\"\n");
        folder.write(text);
        folder
    }

    /// All at once: whoever looks in between would read half of it, and there would be news about that too.
    fn file(&self, name: &str, text: &str) {
        let new = self.0.with_extension("new");
        fs::write(&new, text).unwrap();
        fs::rename(&new, self.0.join(name)).unwrap();
    }

    fn write(&self, text: &str) {
        self.file("src/main.mos", text);
    }

    fn text(&self) -> String {
        fs::read_to_string(self.0.join("src/main.mos")).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// In place of a window.
struct Screen {
    shown: Shown,
    news: Receiver<News>,
    /// Rings when something is there that nobody has done yet.
    bell: Bell,
    pixels: Pixmap,
    now: f64,
    /// Where the program keeps its things.
    data: PathBuf,
}

impl Screen {
    fn new(path: &Path, data: &Path) -> Self {
        Self::open(path, data, None)
    }

    /// The same with a door for tools, which find it in these places.
    fn open(path: &Path, data: &Path, places: Option<&Places>) -> Self {
        let (workspace, subject): (Workspace, _) = stage::open(path.to_str()).unwrap();
        let source = Source {
            workspace,
            what: path.to_str().map(str::to_owned),
            subject,
            around: Surroundings::default(),
        };
        let hello = source::hello(&source.workspace, &source.subject);
        let (news, orders, bell) = load(source, true);
        let live = places.map(|places| {
            let live = Live::open_in(places, hello, &bell, false);
            live.expect("nobody else can open the folder")
        });
        let around = Around {
            look: Look::default(),
            fonts: Rc::new(FontDb::new),
            props: Vec::new(),
            size: None,
            place: Place {
                name: "linux",
                language: "en-US".to_owned(),
                files_in: None,
                is_silent: true,
                shows_messages: true,
                bell: Bell::default(),
            },
            dog: Watchdog::new(PATIENCE).ok().map(Rc::new),
            stack: 1 << 20,
            trace: Trace::default(),
        };
        let mut screen = Self {
            shown: Shown::new(around, orders, false, live),
            news,
            bell,
            pixels: Pixmap::new(1200, 800),
            // The clocks of systems don't start at 0.
            now: 5_000_000.0,
            data: data.to_owned(),
        };
        screen.resize(600, 400);
        // The program, and what shows problems.
        screen.read();
        screen.read();
        screen
    }

    /// Shows what has come of the files until now.
    fn hear(&mut self) {
        while let Ok(mut news) = self.news.try_recv() {
            if let News::Program(loaded) = &mut news {
                loaded.data.clone_from(&self.data);
            }
            self.shown.news(news, self.now).unwrap();
        }
    }

    /// Gives the window this size, with two pixels for each px.
    fn resize(&mut self, width: u32, height: u32) {
        self.pixels = Pixmap::new(width * 2, height * 2);
        self.event(Event::Resized(Metrics {
            size: Size::new(width as f32, height as f32),
            scale: 2.0,
            width: width * 2,
            height: height * 2,
            ..Metrics::default()
        }));
    }

    /// Waits until something has come of the files, and shows it.
    fn read(&mut self) {
        let mut news = loop {
            // Somebody only wanted to know whether there is something.
            match self.news.recv_timeout(LONG).unwrap() {
                News::Looked => self.shown.news(News::Looked, self.now).unwrap(),
                news => break news,
            }
        };
        if let News::Program(loaded) = &mut news {
            loaded.data.clone_from(&self.data);
        }
        self.shown.news(news, self.now).unwrap();
        self.frame();
    }

    /// What a window does after an event.
    fn event(&mut self, event: Event) {
        self.shown.pass(self.now);
        self.shown.event(event, self.now);
        self.frame();
    }

    /// Paints only what a frame has changed, and compares it with a picture of everything.
    fn frame(&mut self) {
        let number = self.shown.pane().number;
        let frame = self.shown.frame(self.now);
        if self.shown.pane().number != number {
            // A tool has closed it.
            return;
        }
        for part in &frame.moves {
            part.apply(&mut self.pixels);
        }
        let mut renderer = Renderer::new();
        for area in frame.damage {
            self.shown
                .paint(&mut renderer.paint(&mut self.pixels, area), area);
        }
        let mut whole = Pixmap::new(self.pixels.width(), self.pixels.height());
        let all = whole.bounds();
        self.shown.paint(&mut renderer.paint(&mut whole, all), all);
        assert!(whole == self.pixels, "a part of the picture is old");
    }

    fn pass(&mut self, ms: f64) {
        let end = self.now + ms;
        while let Some(due) = self.shown.next() {
            // What moves asks for each picture of the display, and not for a time.
            let next = due.max(self.now + 1000.0 / 60.0);
            if next > end {
                break;
            }
            self.now = next;
            self.frame();
        }
        self.now = end;
    }

    fn place(&mut self, role: Role, label: &str) -> Point {
        let session = &mut self.shown.top().unwrap().session;
        let items = session.items();
        let item = items.iter().find(|i| i.role == role && i.label == label);
        let node = item
            .unwrap_or_else(|| panic!("{label} is in {items:?}"))
            .node;
        let (at, size) = session.scene().rect(node).unwrap();
        Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0)
    }

    fn click(&mut self, role: Role, label: &str) {
        self.press(role, label);
        self.pass(500.0);
    }

    /// The same without letting any time pass.
    fn press(&mut self, role: Role, label: &str) {
        let position = self.place(role, label);
        for (phase, button) in [
            (PointerPhase::Move, None),
            (PointerPhase::Down, Some(Button::Primary)),
            (PointerPhase::Up, Some(Button::Primary)),
        ] {
            self.event(Event::Pointer(Pointer {
                phase,
                button,
                position,
                time: self.now,
                ..Pointer::default()
            }));
        }
    }

    fn key(&mut self, named: NamedKey, text: &str) {
        self.event(Event::Key(Key {
            pressed: true,
            named,
            character: text.to_owned(),
            text: text.to_owned(),
            time: self.now,
            ..Key::default()
        }));
        self.pass(20.0);
    }

    /// Whether what is on top has a text with this in it.
    fn has(&mut self, label: &str) -> bool {
        let Some(top) = self.shown.top() else {
            return false;
        };
        let items = top.session.items();
        items.iter().any(|item| item.label.contains(label))
    }

    fn is_covered(&self) -> bool {
        self.shown.pane().over.is_some()
    }
}

const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");

#[test]
fn somebody_uses_a_program() {
    let data = Folder::new("todo", "");
    let path = Path::new(EXAMPLES).join("todo.mos");
    let mut screen = Screen::new(&path, &data.0);
    screen.click(Role::TextField, "New item");
    let asks = screen.shown.asks();
    assert!(
        asks.iter()
            .any(|ask| matches!(ask, Ask::TextInput(Some(_))))
    );
    for letter in "Buy milk".chars() {
        let named = match letter {
            ' ' => NamedKey::Space,
            _ => NamedKey::Character,
        };
        screen.key(named, &letter.to_string());
    }
    screen.key(NamedKey::Enter, "\r");
    screen.pass(1000.0);
    assert!(screen.has("1 left"));
    screen.click(Role::Checkbox, "Buy milk");
    assert!(screen.has("All done"));
    // It is still there the next time.
    assert!(Screen::new(&path, &data.0).has("Buy milk"));
    assert!(!Screen::new(&path, &data.0.join("other")).has("Buy milk"));
}

const LIST: &str = "export component App {
  state count = 0
  Column(width: .fill, height: .fill) {
    Button(on click => count += 1) { \"Add\" }
    Text(\"It is $count\")
    Scroll(height: 200px) {
      Column {
        for i in 0..<100 key i { Text(\"Line $i\") }
      }
    }
  }
}
import std.ui.{Button}
";

#[test]
fn a_changed_program_goes_on() {
    let folder = Folder::new("changed", LIST);
    let mut screen = Screen::new(&folder.0, &folder.0);
    screen.click(Role::Button, "Add");
    screen.click(Role::Button, "Add");
    assert!(screen.has("It is 2"));
    // Where nothing moves, nothing is done.
    assert_eq!(screen.shown.next(), None);
    let position = screen.place(Role::Text, "Line 3");
    for _ in 0..5 {
        screen.event(Event::Wheel(Wheel {
            delta: Point::new(0.0, 30.0),
            unit: WheelUnit::Pixels,
            phase: Default::default(),
            position,
            modifiers: Default::default(),
            time: screen.now,
        }));
        screen.pass(100.0);
    }
    assert!(screen.place(Role::Text, "Line 3").y < position.y - 100.0);

    folder.write(&LIST.replace("It is", "Now it is"));
    screen.read();
    assert!(screen.has("Now it is 2"));
    screen.click(Role::Button, "Add");
    assert!(screen.has("Now it is 3"));
}

const NOTES: &str = "struct Note { title: string }
enum Kind { case plain, case big(size: int) }
export component App {
  state notes: List<Note> = []
  state kind = Kind.plain
  Column {
    Button(on click => { notes.push(Note(title: \"n${notes.count}\")); kind = .big(4) }) { \"Add\" }
    for note in notes key note.title { Text(\"It is ${note.title}\") }
    match kind {
      case .plain => Text(\"plain\")
      case .big(size) => Text(\"big $size\")
    }
  }
}
import std.ui.{Button}
";

#[test]
fn what_is_new_in_a_type_has_its_default() {
    let folder = Folder::new("defaults", NOTES);
    let mut screen = Screen::new(&folder.0, &folder.0);
    screen.click(Role::Button, "Add");
    screen.click(Role::Button, "Add");
    assert!(screen.has("It is n1") && screen.has("big 4"));
    let more = NOTES
        .replace("title: string }", "title: string  stars: int = 5 }")
        .replace("size: int)", "size: int, more: int = 6)")
        .replace(
            ".big(size) => Text(\"big $size\")",
            ".big(size, more) => Text(\"big $size $more\")",
        )
        .replace(
            "Text(\"It is ${note.title}\")",
            "Text(\"It is ${note.title} with ${note.stars}\")",
        );
    folder.write(&more);
    screen.read();
    assert!(screen.has("It is n1 with 5"));
    assert!(screen.has("big 4 6"));
    // Without a default nobody knows what it is, so this state starts again, and the other one stays.
    folder.write(
        &more
            .replace("stars: int = 5", "stars: int = 5  size: int")
            .replace("title: \"n", "size: 1, title: \"n"),
    );
    screen.read();
    assert!(!screen.has("It is n1 with 5"));
    assert!(screen.has("big 4 6"));
}

#[test]
fn mistakes_lie_over_the_program_until_they_are_corrected() {
    let folder = Folder::new("mistakes", LIST);
    let mut screen = Screen::new(&folder.0, &folder.0);
    screen.click(Role::Button, "Add");
    folder.write(&LIST.replace("height: 200px", "hight: 200px"));
    screen.read();
    assert!(screen.has("There is a mistake"));
    assert!(screen.has("Scroll has no property hight"));
    assert!(screen.has("src/main.mos:6:12"));
    assert!(!screen.has("It is 1"), "the program is behind it");
    screen.pass(1000.0);
    // What is behind it doesn't get the keys and the pointer.
    screen.key(NamedKey::Tab, "\t");
    // Tab shows the tooltip of the cross, and the first Escape puts that away.
    screen.key(NamedKey::Escape, "");
    assert!(screen.is_covered());
    screen.key(NamedKey::Escape, "");
    assert!(!screen.is_covered());
    assert!(screen.has("It is 1"));
    screen.click(Role::Button, "Add");
    assert!(screen.has("It is 2"));

    // Others show, also after the first was put away.
    folder.write(&LIST.replace("Text(", "Txt("));
    screen.read();
    assert!(screen.has("There is no name Txt here"));
    folder.write(LIST);
    screen.read();
    assert!(!screen.is_covered());
    assert!(screen.has("It is 2"));
}

/// The names that a screen reader hears of, with a new title only where the tree begins.
fn names(update: &TreeUpdate) -> Vec<String> {
    let label = |(_, node): &(NodeId, Node)| node.label().or(node.value()).map(str::to_owned);
    update.nodes.iter().filter_map(label).collect()
}

#[test]
fn screen_readers_hear_of_what_lies_on_top() {
    let folder = Folder::new("access", LIST);
    let mut screen = Screen::new(&folder.0, &folder.0);
    let mut told = Told::default();
    let all = told.all(&mut screen.shown, "Tried").unwrap();
    assert!(
        names(&all).contains(&"Tried".to_owned()),
        "the window has a name"
    );
    assert!(names(&all).contains(&"Add".to_owned()));
    let add = all
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Add"));
    let press = ActionRequest {
        action: Action::Click,
        target_tree: all.tree_id,
        target_node: add.unwrap().0,
        data: None,
    };
    screen.event(Event::Accessibility(Box::new(press)));
    assert!(screen.has("It is 1"));
    // After that, only what is new.
    let new = told.changes(&mut screen.shown, "Tried").unwrap();
    assert!(names(&new).contains(&"It is 1".to_owned()));
    assert!(new.nodes.len() < all.nodes.len() / 2);
    assert!(told.changes(&mut screen.shown, "Tried").is_none());

    folder.write(&LIST.replace("height: 200px", "hight: 200px"));
    screen.read();
    let wrong = names(&told.changes(&mut screen.shown, "Tried").unwrap());
    assert!(
        wrong.contains(&"There is a mistake".to_owned()),
        "{wrong:?}"
    );
    assert!(
        !wrong.contains(&"Add".to_owned()),
        "the program is behind it"
    );
    screen.key(NamedKey::Escape, "");
    screen.pass(1000.0);
    let again = names(&told.changes(&mut screen.shown, "Tried").unwrap());
    assert!(again.contains(&"Add".to_owned()) && again.contains(&"It is 1".to_owned()));
}

#[test]
fn what_nobody_has_named_can_become_something_else() {
    let app = "app Hello { window Main(title: \"Hello\") { First() } }\ncomponent First { Text(\"first\") }\n";
    let folder = Folder::new("else", app);
    let mut screen = Screen::new(&folder.0, &folder.0);
    assert!(screen.has("first"));
    // Without the `app`, as in the first chapter of the guide.
    folder.write("export component App { Text(\"second\") }\n");
    screen.read();
    assert!(!screen.is_covered() && screen.has("second"));
    folder.write("export component Other { Text(\"third\") }\n");
    screen.read();
    assert!(!screen.is_covered() && screen.has("third"));
    // There is nothing to show because of a mistake, and that is what somebody wants to know.
    folder.write("component { Text(\"fourth\") }\n");
    screen.read();
    assert!(screen.is_covered() && !screen.has("nothing to show"));
    folder.write(app);
    screen.read();
    assert!(!screen.is_covered() && screen.has("first"));
}

#[test]
fn a_program_can_begin_with_a_mistake_and_fix_it() {
    let wrong =
        "export component App {\n  let list = [1, 2]\n  Text(\"${list.length} of them\")\n}\n";
    let folder = Folder::new("begins", wrong);
    let mut screen = Screen::new(&folder.0, &folder.0);
    assert!(screen.shown.program.is_none());
    assert!(screen.has("There is a mistake"));
    assert!(screen.has("The program starts when you save the corrected file."));
    screen.click(Role::Button, "Fix it");
    screen.read();
    assert!(!folder.text().contains("length"), "{}", folder.text());
    assert!(!screen.is_covered());
    assert!(screen.has("2 of them"));
}

#[test]
fn a_program_that_has_stopped_can_start_again() {
    let wrong = LIST.replace("count += 1", "count = 1 / count");
    let folder = Folder::new("stopped", &wrong);
    let mut screen = Screen::new(&folder.0, &folder.0);
    screen.click(Role::Button, "Add");
    assert!(screen.has("The program has stopped"));
    assert!(screen.has("src/main.mos:4:32"));
    screen.click(Role::Button, "Start again");
    assert!(!screen.is_covered());
    assert!(screen.has("It is 0"));
    screen.click(Role::Button, "Add");
    screen.key(NamedKey::Escape, "");
    assert!(!screen.is_covered());
    // Nothing happens there any more, and nothing is waited for. Who tries it is told why.
    screen.pass(1000.0);
    assert_eq!(screen.shown.next(), None);
    screen.click(Role::Button, "Add");
    assert!(screen.has("The program has stopped"));

    folder.write(LIST);
    screen.read();
    screen.click(Role::Button, "Add");
    assert!(screen.has("It is 1"));
}

#[test]
fn a_correction_after_a_stop_goes_on_with_the_state() {
    let wrong = LIST.replace(
        "count += 1",
        "count += if count == 2 { 1 / (count - 2) } else { 1 }",
    );
    let folder = Folder::new("state", &wrong);
    let mut screen = Screen::new(&folder.0, &folder.0);
    screen.click(Role::Button, "Add");
    screen.click(Role::Button, "Add");
    screen.click(Role::Button, "Add");
    assert!(screen.has("The program has stopped"));
    folder.write(LIST);
    screen.read();
    assert!(!screen.is_covered());
    assert!(screen.has("It is 2"));

    // Here it is the state that stops the program, whatever else is changed.
    let wrong = LIST.replace("It is $count", "It is ${6 / (3 - count)}");
    folder.write(&wrong);
    screen.read();
    assert!(screen.has("It is 6"));
    screen.click(Role::Button, "Add");
    assert!(screen.has("The program has stopped"));
    folder.write(&wrong.replace("It is", "Now it is"));
    screen.read();
    assert!(!screen.is_covered());
    assert!(screen.has("Now it is 2"));
}

#[test]
fn all_files_of_a_program_are_watched() {
    let main = "import parts.{Part}\n\nexport component App {\n  Column { Part() }\n}\n";
    let folder = Folder::new("files", main);
    let mut screen = Screen::new(&folder.0, &folder.0);
    assert!(screen.has("mistake"), "there is no such file yet");
    folder.file(
        "src/parts.mos",
        "export component Part {\n  Text(\"First\")\n}\n",
    );
    screen.read();
    assert!(screen.has("First"));
    // Many editors write another file and put it in the place of the old one.
    folder.file(
        "src/parts.mos~",
        "export component Part {\n  Text(\"Second\")\n}\n",
    );
    fs::rename(
        folder.0.join("src/parts.mos~"),
        folder.0.join("src/parts.mos"),
    )
    .unwrap();
    screen.read();
    assert!(screen.has("Second"));
    fs::remove_file(folder.0.join("src/parts.mos")).unwrap();
    screen.read();
    assert!(screen.has("mistake"));
}

/// Nothing in the code changes, only what its words look like.
#[test]
fn a_font_is_there_as_soon_as_its_file_is() {
    let main = "export component App {\n  Text(\"Wide\", font: Font(family: \"Source Sans 3\", size: 40px, line: 48px))\n}\n";
    let folder = Folder::new("fonts", main);
    let mut screen = Screen::new(&folder.0, &folder.0);
    let before = screen.pixels.clone();
    let own = folder.0.join("fonts/any name.ttf");
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../spec/assets/fonts/SourceSans3-Black.ttf"
    );
    fs::copy(font, &own).unwrap();
    screen.read();
    assert!(
        before != screen.pixels,
        "the font of the package isn't used"
    );
    fs::remove_file(own).unwrap();
    screen.read();
    assert!(before == screen.pixels, "a font stays without its file");
}

#[test]
fn a_picture_that_was_missing_corrects_the_program() {
    let main = "export component App {\n  Column {\n    Text(\"Covers\")\n    Image(asset(\"covers/one.png\"), label: \"One\")\n  }\n}\n";
    let folder = Folder::new("covers", main);
    let mut screen = Screen::new(&folder.0, &folder.0);
    assert!(screen.has("There is a mistake"));
    fs::create_dir_all(folder.0.join("covers")).unwrap();
    folder.file("covers/one.png", "not really a picture");
    screen.read();
    assert!(!screen.is_covered());
    assert!(screen.has("Covers"));
    // What is in it doesn't matter to the checker, but everybody wants to see it.
    folder.file("covers/one.png", "a picture that was painted again");
    screen.read();
    fs::remove_file(folder.0.join("covers/one.png")).unwrap();
    screen.read();
    assert!(screen.has("There is a mistake"));
}

/// They aren't modules, but what is in them is part of the program.
#[test]
fn files_that_are_read_while_compiling_are_watched() {
    let main = "struct Dish { name: string }\n\nconst dishes: List<Dish> = asset.value(\"dishes.json\")\nconst notes = asset.names(\"notes\")\n\nexport component App {\n  Column {\n    for dish in dishes key dish.name { Text(dish.name) }\n    Text(\"${notes.count} of them\")\n  }\n}\n";
    let folder = Folder::new("dishes", main);
    folder.file("dishes.json", "[{ \"name\": \"Rice\" }]");
    fs::create_dir_all(folder.0.join("notes")).unwrap();
    folder.file("notes/one.md", "One");
    let mut screen = Screen::new(&folder.0, &folder.0);
    assert!(screen.has("Rice") && screen.has("1 of them"));
    folder.file("dishes.json", "[{ \"nome\": \"Bread\" }]");
    screen.read();
    assert!(screen.has("There is a mistake"));
    folder.file("dishes.json", "[{ \"name\": \"Bread\" }]");
    screen.read();
    assert!(!screen.is_covered());
    assert!(screen.has("Bread") && !screen.has("Rice"));
    folder.file("notes/two.md", "Two");
    screen.read();
    assert!(screen.has("2 of them"));
}

mod windows;
