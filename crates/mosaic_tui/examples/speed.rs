//! How long a screen takes, and how many bytes. `cargo run --release -p mosaic_tui --example speed`
//!
//! With a word after it, only what has that in its name is measured. Times are those that this program had a processor for, so other
//! programs change them little.

use mosaic_abi::{NodeKind, PropId, TextAlign};
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Host, ImageRef, Input, NodeId, Point, Scene, Size, Value,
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
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: usize, _: Size) {}
    fn items(&mut self, _: &mut Scene, _: NodeId, _: &[std::ops::Range<u32>]) {}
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

    fn frame(&mut self) -> Took {
        self.now += 16.0;
        let start = busy();
        let frame = self.scene.frame(self.now, &mut Nobody);
        let middle = busy();
        self.bytes.clear();
        self.screen.show(&self.scene, &frame);
        self.screen.flush(&mut self.bytes);
        let end = busy();
        let cells = |r: &mosaic_paint::IRect| {
            let across = (r.right + 7).div_euclid(8) - r.left.div_euclid(8);
            across * ((r.bottom + 15).div_euclid(16) - r.top.div_euclid(16))
        };
        Took {
            scene: middle - start,
            screen: end - middle,
            painted: frame.damage.iter().map(cells).sum(),
            bytes: self.bytes.len(),
        }
    }
}

/// For how long this thread had a processor, in microseconds.
#[cfg(unix)]
fn busy() -> f64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the clock is there on all systems of this kind, and writes into `now`.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) };
    now.tv_sec as f64 * 1e6 + now.tv_nsec as f64 / 1e3
}

/// The time since the first call, in microseconds.
#[cfg(not(unix))]
fn busy() -> f64 {
    static START: std::sync::LazyLock<std::time::Instant> =
        std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed().as_secs_f64() * 1e6
}

/// What a frame took.
struct Took {
    /// Microseconds for the scene, and for the screen.
    scene: f64,
    screen: f64,
    /// Cells.
    painted: i32,
    bytes: usize,
}

/// The middle one of many, because other programs use the same processor.
fn report(what: &str, count: usize, run: impl FnMut(usize) -> Took) {
    if std::env::args()
        .nth(1)
        .is_some_and(|word| !what.contains(&word))
    {
        return;
    }
    let mut all: Vec<_> = (0..count).map(run).collect();
    let last = &all[count - 1];
    let (painted, bytes) = (last.painted, last.bytes);
    let mut middle = |key: fn(&Took) -> f64| {
        all.sort_by(|a, b| key(a).total_cmp(&key(b)));
        (key(&all[0]), key(&all[count / 2]))
    };
    let (scene, screen) = (middle(|v| v.scene), middle(|v| v.screen));
    println!(
        "{what:<28} scene {:>8.1} µs (best {:>7.1})   screen {:>7.1} µs (best {:>7.1})   {painted:>6} cells painted   {bytes:>6} bytes",
        scene.1, scene.0, screen.1, screen.0
    );
}

fn main() {
    println!("{COLUMNS} × {ROWS} cells");
    report("A new program", 20, |_| Program::new().frame());
    let mut program = Program::new();
    program.frame();
    report("Everything painted and sent", 300, |_| {
        program.screen.resize(COLUMNS, ROWS);
        Took {
            painted: COLUMNS * ROWS,
            ..program.frame()
        }
    });
    report("Everything sent", 300, |_| {
        program.screen.forget();
        program.frame()
    });
    let line = program.names["line"];
    report("A changed line", 1000, |n| {
        let words = format!(
            "Saved file number {n} of a thousand, and that is a line of nearly a hundred letters or so."
        );
        program.scene.set(line, 0, 1, string(&words));
        program.frame()
    });
    let list = program.names["list"];
    report("Three lines further down", 60, |n| {
        program
            .scene
            .scroll_to(list, Point::new(0.0, (n + 1) as f32 * 48.0));
        program.frame()
    });
    report("Nothing changed", 1000, |_| program.frame());
}
