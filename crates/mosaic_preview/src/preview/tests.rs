//! Plays a person with the events of a window, without one, and looks at the pixels that a window would have.

use std::fs;
use std::path::{Path, PathBuf};

use mosaic_abi::Role;
use mosaic_shell::{
    Button, Key, Metrics, Point as ShellPoint, Pointer, PointerPhase, Size as ShellSize, Wheel,
    WheelUnit,
};

use super::*;
use crate::source::{Bell, load};

/// A folder that is removed again.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("mosaic-preview-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, text: &str) -> PathBuf {
        let file = self.0.join("main.mos");
        fs::write(&file, text).unwrap();
        file
    }
}

impl std::ops::Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn loaded(path: &Path) -> Loaded {
    load(path.to_owned(), None, false).0.recv().unwrap()
}

/// In place of a window.
struct Screen {
    preview: Preview,
    pixels: Pixmap,
    now: f64,
}

impl Screen {
    fn new(path: &Path, data: Option<PathBuf>) -> Self {
        Self::with(loaded(path), Look::default(), data)
    }

    fn with(loaded: Loaded, look: Look, data: Option<PathBuf>) -> Self {
        let around = Around {
            look,
            language: "en-US".to_owned(),
            size: None,
            still: false,
        };
        let world = move || World::new("en-US".to_owned(), data.clone(), Bell::default());
        // The clocks of systems don't start at 0.
        let now = 5_000_000.0;
        let preview = Preview::start(loaded, around, Rc::new(world), now).unwrap();
        let mut screen = Self {
            preview,
            pixels: Pixmap::new(1200, 800),
            now,
        };
        let size = ShellSize::new(600.0, 400.0);
        screen.event(Event::Resized(Metrics {
            size,
            scale: 2.0,
            width: 1200,
            height: 800,
            ..Metrics::default()
        }));
        screen
    }

    /// What a window does after an event.
    fn event(&mut self, event: Event) {
        self.preview.pass(self.now);
        self.preview.event(event);
        self.frame();
    }

    /// Paints only what a frame has changed, and compares it with a picture of everything.
    fn frame(&mut self) {
        let frame = self.preview.frame(self.now);
        for part in &frame.moves {
            part.apply(&mut self.pixels);
        }
        let mut renderer = Renderer::new();
        for area in frame.damage {
            self.preview
                .paint(&mut renderer.paint(&mut self.pixels, area), area);
        }
        let mut whole = Pixmap::new(1200, 800);
        let all = whole.bounds();
        self.preview
            .paint(&mut renderer.paint(&mut whole, all), all);
        assert!(whole == self.pixels, "a part of the picture is old");
    }

    fn pass(&mut self, ms: f64) {
        let end = self.now + ms;
        while let Some(next) = self.preview.next().filter(|next| *next <= end) {
            self.now = next.max(self.now + 1000.0 / 60.0);
            self.frame();
        }
        self.now = self.now.max(end);
    }

    fn place(&mut self, role: Role, label: &str) -> ShellPoint {
        let items = self.preview.session.items();
        let item = items.iter().find(|i| i.role == role && i.label == label);
        let node = item
            .unwrap_or_else(|| panic!("{label} is in {items:?}"))
            .node;
        let (at, size) = self.preview.session.scene().rect(node).unwrap();
        ShellPoint::new(at.x + size.width / 2.0, at.y + size.height / 2.0)
    }

    fn click(&mut self, role: Role, label: &str) {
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
        self.pass(500.0);
    }

    fn key(&mut self, named: mosaic_shell::NamedKey, text: &str) {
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

    fn has(&mut self, label: &str) -> bool {
        let items = self.preview.session.items();
        items.iter().any(|item| item.label.contains(label))
    }
}

const EXAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");

#[test]
fn somebody_uses_a_program() {
    let data = Folder::new("todo");
    let path = Path::new(EXAMPLES).join("todo.mos");
    let mut screen = Screen::new(&path, Some(data.0.clone()));
    screen.click(Role::TextField, "New item");
    let asks = screen.preview.asks();
    assert!(
        asks.iter()
            .any(|ask| matches!(ask, Ask::TextInput(Some(_))))
    );
    for letter in "Buy milk".chars() {
        let named = match letter {
            ' ' => mosaic_shell::NamedKey::Space,
            _ => mosaic_shell::NamedKey::Character,
        };
        screen.key(named, &letter.to_string());
    }
    screen.key(mosaic_shell::NamedKey::Enter, "\r");
    screen.pass(1000.0);
    assert!(screen.has("1 left"));
    screen.click(Role::Checkbox, "Buy milk");
    assert!(screen.has("All done"));
    // It is still there the next time.
    assert!(Screen::new(&path, Some(data.0.clone())).has("Buy milk"));
    assert!(!Screen::new(&path, None).has("Buy milk"));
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
";

#[test]
fn a_changed_program_goes_on() {
    let folder = Folder::new("changed");
    let mut screen = Screen::new(&folder.write(LIST), None);
    screen.click(Role::Button, "Add");
    screen.click(Role::Button, "Add");
    assert!(screen.has("It is 2"));
    // Where nothing moves, nothing is done.
    assert_eq!(screen.preview.next(), None);
    let position = screen.place(Role::Text, "Line 3");
    for _ in 0..5 {
        screen.event(Event::Wheel(Wheel {
            delta: ShellPoint::new(0.0, 30.0),
            unit: WheelUnit::Pixels,
            phase: Default::default(),
            position,
            modifiers: Default::default(),
            time: screen.now,
        }));
        screen.pass(100.0);
    }
    assert!(screen.place(Role::Text, "Line 3").y < position.y - 100.0);

    let changed = folder.write(&LIST.replace("It is", "Now it is"));
    screen.preview.load(loaded(&changed), screen.now).unwrap();
    screen.frame();
    assert!(screen.has("Now it is 2"));
    screen.click(Role::Button, "Add");
    assert!(screen.has("Now it is 3"));
}

#[test]
fn a_program_that_has_stopped_starts_anew() {
    let folder = Folder::new("stopped");
    let wrong = LIST.replace("count += 1", "count = 1 / count");
    let mut screen = Screen::new(&folder.write(&wrong), None);
    screen.click(Role::Button, "Add");
    assert!(screen.preview.has_stopped());
    // Nothing happens any more, and nothing is waited for.
    screen.click(Role::Button, "Add");
    assert_eq!(screen.preview.next(), None);

    let right = folder.write(LIST);
    screen.preview.load(loaded(&right), screen.now).unwrap();
    screen.frame();
    screen.click(Role::Button, "Add");
    assert!(screen.has("It is 1"));
}

#[test]
fn a_saved_file_is_loaded_again() {
    let folder = Folder::new("saved");
    let file = folder.write(LIST);
    let (programs, _) = load(file, None, true);
    let first = programs.recv().unwrap();
    // One with a mistake is left out.
    folder.write("export component App { Nothing() }");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(programs.try_recv().is_err());
    folder.write(&LIST.replace("Add", "More"));
    let second = programs.recv().unwrap();
    assert_eq!(first.component, second.component);
}

#[test]
fn a_component_gets_themes_and_values() {
    let folder = Folder::new("values");
    let file =
        folder.write("export component Row {\n  property name: string\n  \"Hello, $name\"\n}\n");
    let mut corners = Vec::new();
    for dark in [false, true] {
        let look = Look {
            dark,
            ..Look::default()
        };
        let program = load(file.clone(), Some("Row".to_owned()), false).0;
        let mut screen = Screen::with(program.recv().unwrap(), look, None);
        assert!(screen.has("Hello, Ana"));
        corners.push(screen.pixels.get(1199, 799));
    }
    assert_ne!(corners[0], corners[1]);
}
