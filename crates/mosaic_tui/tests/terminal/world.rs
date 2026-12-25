//! A scene, a screen, and a terminal that shows it.

use std::ops::Range;

use mosaic_abi::EventId;
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Frame, Heard, Host, ImageRef, Input, NodeId, Picture, Point,
    Scene, Size, Value,
};
use mosaic_tui::{CELL_HEIGHT, CELL_WIDTH, Capabilities, Depth, Screen};

use super::emulator::{Abilities, Emulator};
use super::kit::{Names, View};
use super::picture::{self, Palette};

type OnDraw = Box<dyn FnMut(NodeId, &mut Canvas<'_>, Size)>;
type OnItems = Box<dyn FnMut(&mut Scene, NodeId, &[Range<u32>])>;

/// A program that takes what is typed.
#[derive(Default)]
pub struct Fake {
    pub events: Vec<(NodeId, EventId)>,
    pub draw: Option<OnDraw>,
    pub items: Option<OnItems>,
    pub image: Option<Picture>,
}

impl Host for Fake {
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool {
        self.events.push((node, event));
        if let (EventId::Change, EventData::Text(text)) = (event, data) {
            scene.set(node, 0, 0, Value::Str(text.clone()));
        }
        false
    }
    fn arrange(&mut self, _: &mut ArrangeCx<'_>, _: NodeId, _: Size) -> Size {
        Size::default()
    }
    fn draw(&mut self, node: NodeId, canvas: &mut Canvas<'_>, size: Size) {
        if let Some(draw) = &mut self.draw {
            draw(node, canvas, size);
        }
    }
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: Size, again: bool) -> Heard {
        Heard::once(again)
    }
    fn items(&mut self, scene: &mut Scene, node: NodeId, ranges: &[Range<u32>]) {
        if let Some(mut items) = self.items.take() {
            items(scene, node, ranges);
            self.items = Some(items);
        }
    }
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
    fn image_wanted(&mut self, scene: &mut Scene, image: ImageRef) {
        scene.set_image(image, self.image.clone());
    }
}

pub struct World {
    pub scene: Scene,
    pub host: Fake,
    pub screen: Screen,
    pub terminal: Emulator,
    pub names: Names,
    pub now: f64,
    /// Bytes of the last frame.
    pub sent: Vec<u8>,
    /// Those of all frames.
    pub all: Vec<u8>,
    /// The window keeps its size.
    pub is_fixed: bool,
    cursor: Option<(i32, i32)>,
    /// Not on the whole screen, but below what was there.
    surface: Option<u32>,
    pub in_lines: bool,
}

/// Capabilities that go with what an emulated terminal can do.
pub fn capabilities(can: Abilities) -> Capabilities {
    Capabilities {
        synchronizes: true,
        joins: can.joins,
        erases_in_color: can.erases_in_color,
        margins: can.margins,
        repeats: can.repeats,
        ..Capabilities::default()
    }
}

impl World {
    pub fn new(columns: i32, rows: i32) -> Self {
        Self::with(columns, rows, Abilities::default(), |c| c)
    }

    pub fn with(
        columns: i32,
        rows: i32,
        can: Abilities,
        change: impl FnOnce(Capabilities) -> Capabilities,
    ) -> Self {
        Self::make(columns, rows, can, change(capabilities(can)), false)
    }

    pub fn make(
        columns: i32,
        rows: i32,
        can: Abilities,
        capabilities: Capabilities,
        in_lines: bool,
    ) -> Self {
        let screen = Screen::new(capabilities, in_lines);
        let mut terminal = Emulator::with(columns as usize, rows as usize, can);
        terminal.modes.remove(&7);
        let mut world = Self {
            scene: Scene::new(screen.fonts()),
            host: Fake::default(),
            screen,
            terminal,
            names: Names::default(),
            now: 0.0,
            sent: Vec::new(),
            all: Vec::new(),
            is_fixed: in_lines,
            cursor: None,
            surface: None,
            in_lines,
        };
        world.scene.set_reduced_motion(true);
        world.tell_size(columns, rows);
        world
    }

    fn tell_size(&mut self, columns: i32, rows: i32) {
        self.screen.resize(columns, rows);
        self.input(Input::Resize {
            size: Size::new(columns as f32 * CELL_WIDTH, rows as f32 * CELL_HEIGHT),
            scale: 1.0,
            insets: [0.0; 4],
        });
    }

    pub fn resize(&mut self, columns: i32, rows: i32) {
        self.terminal.resize(columns as usize, rows as usize);
        self.tell_size(columns, rows);
    }

    pub fn show(columns: i32, rows: i32, view: &View) -> Self {
        let mut world = Self::new(columns, rows);
        world.add(view);
        world.check();
        world
    }

    pub fn input(&mut self, input: Input) -> bool {
        self.scene.input(input, &mut self.host)
    }

    pub fn key(&mut self, named: mosaic_scene::NamedKey) {
        let key = mosaic_scene::Key {
            named,
            ..Default::default()
        };
        self.input(Input::Key {
            time: self.now,
            key,
        });
    }

    pub fn point_at(&mut self, column: i32, row: i32) {
        self.input(Input::Pointer {
            time: self.now,
            action: mosaic_scene::PointerAction::Move,
            position: Point::new(
                (column as f32 + 0.4) * CELL_WIDTH,
                (row as f32 + 0.5) * CELL_HEIGHT,
            ),
            kind: mosaic_scene::PointerKind::Mouse,
            id: 0,
            button: mosaic_scene::Button::Primary,
            pressure: 0.0,
            modifiers: Default::default(),
        });
    }

    /// The color that the program wants behind everything.
    pub fn put_surface(&mut self, color: Option<u32>) {
        self.surface = color;
        self.screen.set_surface(color);
    }

    pub fn put_cursor(&mut self, column: i32, row: i32) {
        self.cursor = Some((column, row));
        self.screen.set_cursor(self.cursor);
    }

    /// Adds views to the end of the window.
    pub fn add(&mut self, view: &View) -> NodeId {
        let root = self.scene.root();
        let (node, names) = view.add_to(&mut self.scene, root);
        self.names.0.extend(names.0);
        node
    }

    pub fn frame(&mut self) -> Frame {
        self.now += 16.0;
        let frame = self.scene.frame(self.now, &mut self.host);
        self.screen.show(&self.scene, &frame);
        self.sent.clear();
        self.screen.flush(&mut self.sent);
        self.terminal.feed(&self.sent);
        self.all.extend_from_slice(&self.sent);
        assert!(self.terminal.is_done());
        assert!(
            !self.terminal.modes.contains(&2026),
            "an update that doesn't end"
        );
        frame
    }

    /// What a terminal shows that never saw anything before.
    pub fn afresh(&mut self) -> Emulator {
        let (columns, rows) = self.screen.size();
        let mut screen = Screen::new(self.screen.capabilities().clone(), self.in_lines);
        screen.resize(columns, rows);
        screen.set_surface(self.surface);
        screen.show(&self.scene, &Frame::default());
        screen.set_cursor(self.cursor);
        let mut bytes = Vec::new();
        screen.flush(&mut bytes);
        let mut terminal = Emulator::with(columns as usize, rows as usize, self.terminal.can);
        terminal.modes.remove(&7);
        terminal.feed(&bytes);
        terminal
    }

    /// A frame after which the terminal has to look exactly as if everything had been sent.
    pub fn check(&mut self) -> Frame {
        let frame = self.frame();
        let whole = self.afresh();
        if let Some(what) = self.terminal.difference(&whole) {
            picture::save("wrong", &self.terminal, &picture::DARK);
            picture::save("right", &whole, &picture::DARK);
            let sent = String::from_utf8_lossy(&self.sent).replace('\x1b', "\u{241B}");
            panic!(
                "{what}\nafter {frame:?}\nand {sent}\n{}",
                self.scene.dump(self.scene.root())
            );
        }
        frame
    }

    pub fn save(&self, name: &str) {
        picture::save(name, &self.terminal, &picture::DARK);
    }

    pub fn save_with(&self, name: &str, palette: &Palette) {
        picture::save(name, &self.terminal, palette);
    }

    #[allow(dead_code)]
    pub fn depth(&self) -> Depth {
        self.screen.capabilities().colors
    }
}
