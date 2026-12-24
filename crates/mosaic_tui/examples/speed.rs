//! How long a screen takes, and how many bytes. `cargo run --release -p mosaic_tui --example speed`

use std::time::Instant;

use mosaic_abi::{NodeKind, PropId, TextAlign};
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Frame, Host, ImageRef, Input, NodeId, Point, Scene, Size, Value,
};
use mosaic_tui::{CELL_HEIGHT, CELL_WIDTH, Capabilities, Screen};

mod kit;

use kit::{DARK, Names, View, column, icon, row, string, text, view};

struct Nobody;

impl Host for Nobody {
    fn event(&mut self, _: &mut Scene, _: NodeId, _: mosaic_abi::EventId, _: &EventData) -> bool {
        false
    }
    fn arrange(&mut self, _: &mut ArrangeCx<'_>, _: NodeId, _: Size) -> Size {
        Size::default()
    }
    fn draw(&mut self, _: NodeId, _: &mut Canvas<'_>, _: Size) {}
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: Size) {}
    fn items(&mut self, _: &mut Scene, _: NodeId, _: std::ops::Range<u32>) {}
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
    fn image_wanted(&mut self, _: &mut Scene, _: ImageRef) {}
}

const COLUMNS: i32 = 200;
const ROWS: i32 = 60;

/// A side panel, a long table and lines at the edges: words or lines in nearly every row.
fn page() -> View {
    let look = DARK;
    let side = (0..40).map(|n| {
        row().pad(8.0, 0.0).gap(8.0).with([
            icon("star", 16.0),
            text(["Home", "Inbox", "Favorites", "Trash"][n % 4]).grow(),
            text("12").color(look.muted),
        ])
    });
    let rows = (0..300).map(|n| {
        let end = |view: View| view.p(PropId::TextAlign, Value::Enum(TextAlign::End as u8));
        look.option(n == 3).with([
            icon("file-text", 16.0).color(look.muted),
            text(&format!("crates/mosaic_tui/src/screen/file_{n}.rs"))
                .grow()
                .short(),
            text("changed by somebody a while ago").color(look.muted),
            end(text(&format!("{n} KB"))).width(72.0),
            text("Yesterday").color(look.muted).width(96.0),
        ])
    });
    let list = view(NodeKind::Scroll).grow().full_width().named("list");
    look.window().with([
        text("mosaic").font(700).pad(8.0, 0.0),
        look.divider(),
        row().grow().full_width().with([
            column()
                .width(224.0)
                .full_height()
                .fill(look.sunken)
                .with(side),
            column()
                .grow()
                .full_height()
                .with([list.with([column().with(rows)])]),
        ]),
        look.divider(),
        text("").set(PropId::Text, 1, string("Ready")).named("line"),
    ])
}

struct Program {
    scene: Scene,
    screen: Screen,
    names: Names,
    now: f64,
    bytes: Vec<u8>,
}

impl Program {
    fn new() -> Self {
        let capabilities = Capabilities {
            synchronizes: true,
            margins: true,
            repeats: true,
            erases_in_color: true,
            ..Capabilities::default()
        };
        let mut screen = Screen::new(capabilities, false);
        screen.resize(COLUMNS, ROWS);
        let mut scene = Scene::new(screen.fonts());
        scene.input(
            Input::Resize {
                size: Size::new(COLUMNS as f32 * CELL_WIDTH, ROWS as f32 * CELL_HEIGHT),
                scale: 1.0,
                insets: [0.0; 4],
            },
            &mut Nobody,
        );
        let root = scene.root();
        let (_, names) = page().add_to(&mut scene, root);
        Self {
            scene,
            screen,
            names,
            now: 0.0,
            bytes: Vec::new(),
        }
    }

    /// Microseconds for the scene and for the screen.
    fn frame(&mut self) -> (f64, f64) {
        self.now += 16.0;
        let start = Instant::now();
        let frame = self.scene.frame(self.now, &mut Nobody);
        let middle = Instant::now();
        self.show(&frame);
        (
            (middle - start).as_secs_f64() * 1e6,
            middle.elapsed().as_secs_f64() * 1e6,
        )
    }

    fn show(&mut self, frame: &Frame) {
        self.bytes.clear();
        self.screen.show(&self.scene, frame);
        self.screen.flush(&mut self.bytes);
    }
}

/// The middle one of many, because other programs use the same processor.
fn report(what: &str, count: usize, mut run: impl FnMut(usize) -> (f64, f64, usize)) {
    let mut all: Vec<_> = (0..count).map(&mut run).collect();
    let mut middle = |key: fn(&(f64, f64, usize)) -> f64| {
        all.sort_by(|a, b| key(a).total_cmp(&key(b)));
        (key(&all[0]), key(&all[count / 2]))
    };
    let (scene, screen) = (middle(|v| v.0), middle(|v| v.1));
    let bytes = middle(|v| v.2 as f64).1;
    println!(
        "{what:34} scene {:8.1} µs (best {:8.1})   screen {:8.1} µs (best {:8.1})   {bytes:7.0} bytes",
        scene.1, scene.0, screen.1, screen.0
    );
}

fn main() {
    report("A new program", 20, |_| {
        let mut program = Program::new();
        let (scene, screen) = program.frame();
        (scene, screen, program.bytes.len())
    });
    let mut program = Program::new();
    program.frame();
    report("Everything painted and sent", 300, |_| {
        program.screen.forget();
        let (scene, screen) = program.frame();
        (scene, screen, program.bytes.len())
    });
    let line = program.names["line"];
    report("A changed line", 1000, |n| {
        let words = format!(
            "Saved file number {n} of a thousand, and that is a line of nearly a hundred letters or so."
        );
        program.scene.set(line, 0, 1, string(&words));
        let (scene, screen) = program.frame();
        (scene, screen, program.bytes.len())
    });
    let list = program.names["list"];
    report("Three lines further down", 60, |n| {
        program
            .scene
            .scroll_to(list, Point::new(0.0, (n + 1) as f32 * 48.0));
        let (scene, screen) = program.frame();
        (scene, screen, program.bytes.len())
    });
    report("Nothing changed", 1000, |_| {
        let (scene, screen) = program.frame();
        (scene, screen, program.bytes.len())
    });
}
