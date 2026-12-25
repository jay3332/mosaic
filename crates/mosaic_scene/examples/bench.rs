//! How long common changes take, from the call that makes them to finished pixels.
//!
//! Run with `cargo run --release -p mosaic_scene --example bench`. A word after `--` runs only what has it in its name,
//! and a number after that sets how often.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use mosaic_abi::{Anchor, EventId, Extent, Interaction, NodeKind, PropId};
use mosaic_paint::{Pixmap, Renderer};
use mosaic_scene::{
    ArrangeCx, Canvas, Checks, Cond, EventData, Font, Heard, Host, Input, Key, Modifiers, Motion,
    NamedKey, NodeId, Point, PointerAction, Room, Scene, Size, StyleDef, StyleId, StyleRule,
    StyleValue, Value,
};
use mosaic_text::FontDb;

/// Counts what is allocated.
struct Counting;

static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: passes everything on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// A program without any code. Its lazy containers show rows.
struct Program {
    styles: Option<Styles>,
}

impl Host for Program {
    fn event(&mut self, scene: &mut Scene, node: NodeId, _: EventId, data: &EventData) -> bool {
        if let EventData::Text(text) = data {
            scene.set(node, 0, 0, Value::Str(text.clone()));
        }
        false
    }
    fn arrange(&mut self, _: &mut ArrangeCx<'_>, _: NodeId, _: Size) -> Size {
        Size::default()
    }
    fn draw(&mut self, _: NodeId, _: &mut Canvas<'_>, _: Size) {}
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: Size, again: bool) -> Heard {
        Heard::once(again)
    }
    fn items(&mut self, scene: &mut Scene, node: NodeId, range: Range<u32>) {
        let Some(styles) = self.styles else { return };
        let old: Vec<NodeId> = scene.children(node).collect();
        old.into_iter().for_each(|child| scene.remove(child));
        for n in range {
            let row = styles.row(scene, n);
            scene.insert(node, row, None);
        }
    }
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
}

/// The styles of a list like those in mail programs.
#[derive(Clone, Copy)]
struct Styles {
    row: StyleId,
    badge: StyleId,
    lines: StyleId,
    title: StyleId,
    note: StyleId,
}

impl Styles {
    fn new(scene: &mut Scene) -> Self {
        let slot = StyleValue::Slot(0);
        let token = StyleValue::Token;
        let c = StyleValue::Const;
        let px = |v: f32| c(Value::Extent(Extent::Px(v)));
        let mut define = |mut base: Vec<(PropId, StyleValue)>, rules: Vec<StyleRule>| {
            base.sort_by_key(|(p, _)| *p);
            scene.define_style(StyleDef { base, rules })
        };
        let hovered = StyleRule {
            cond: Cond::Interaction(Interaction::Hovered),
            values: vec![(PropId::Background, token(2))],
        };
        Self {
            row: define(
                vec![
                    (PropId::Width, c(Value::Extent(Extent::Fill(1.0)))),
                    (PropId::Gap, c(Value::F32(12.0))),
                    (PropId::PadTop, c(Value::F32(8.0))),
                    (PropId::PadBottom, c(Value::F32(8.0))),
                    (PropId::PadStart, c(Value::F32(16.0))),
                    (PropId::PadEnd, c(Value::F32(16.0))),
                    (PropId::Background, token(0)),
                    (PropId::BorderBottom, c(Value::F32(1.0))),
                    (PropId::BorderColor, token(3)),
                ],
                vec![hovered],
            ),
            badge: define(
                vec![
                    (PropId::Width, px(24.0)),
                    (PropId::Height, px(24.0)),
                    (PropId::RadiusTopStart, c(Value::F32(12.0))),
                    (PropId::RadiusTopEnd, c(Value::F32(12.0))),
                    (PropId::RadiusBottomEnd, c(Value::F32(12.0))),
                    (PropId::RadiusBottomStart, c(Value::F32(12.0))),
                    (PropId::Background, slot.clone()),
                ],
                vec![],
            ),
            lines: define(vec![(PropId::Fill, c(Value::F32(1.0)))], vec![]),
            title: define(
                vec![(PropId::Text, slot.clone()), (PropId::Color, token(1))],
                vec![],
            ),
            note: define(
                vec![
                    (PropId::Text, slot),
                    (PropId::Color, token(1)),
                    (PropId::Opacity, c(Value::F32(0.6))),
                ],
                vec![],
            ),
        }
    }

    /// Five nodes: the row, a badge, a column, and two lines of text.
    fn row(&self, scene: &mut Scene, n: u32) -> NodeId {
        const WORDS: [&str; 5] = ["Invoice", "Meeting notes", "Trip", "Release plan", "Photos"];
        let row = scene.create(NodeKind::Row, self.row);
        scene.listen(row, EventId::Click);
        let badge = scene.create(NodeKind::Box, self.badge);
        scene.set(
            badge,
            0,
            0,
            Value::Color(n.wrapping_mul(0x9e37_79b9) | 0xff),
        );
        scene.insert(row, badge, None);
        let lines = scene.create(NodeKind::Column, self.lines);
        for (style, text) in [
            (self.title, format!("{} {n}", WORDS[n as usize % 5])),
            (self.note, format!("Changed {} minutes ago", n % 60)),
        ] {
            let node = scene.create(NodeKind::Text, style);
            scene.set(node, 0, 0, Value::Str(text.as_str().into()));
            scene.insert(lines, node, None);
        }
        scene.insert(row, lines, None);
        row
    }
}

fn theme(dark: bool) -> Vec<Value> {
    let colors = if dark {
        [0x1010_12ff, 0xeeee_eeff, 0x2a2a_30ff, 0x3333_38ff]
    } else {
        [0xffff_ffff, 0x1010_12ff, 0xf0f0_f4ff, 0xe4e4_e8ff]
    };
    colors.map(Value::Color).to_vec()
}

struct Window {
    scene: Scene,
    program: Program,
    pixels: Pixmap,
    renderer: Renderer,
    now: f64,
}

impl Window {
    fn new(scale: f32) -> Self {
        let mut scene = Scene::new(FontDb::bundled());
        let mut program = Program { styles: None };
        let size = Size::new(1200.0, 800.0);
        let input = Input::Resize {
            size,
            scale,
            insets: [0.0; 4],
        };
        scene.input(input, &mut program);
        scene.set_theme(theme(false), false);
        let side = |v: f32| (v * scale) as u32;
        let mut window = Self {
            scene,
            program,
            pixels: Pixmap::new(side(size.width), side(size.height)),
            renderer: Renderer::new(),
            now: 0.0,
        };
        window.frame();
        window
    }

    fn frame(&mut self) {
        self.now += 16.0;
        let frame = self.scene.frame(self.now, &mut self.program);
        for step in &frame.moves {
            step.apply(&mut self.pixels);
        }
        for &area in &frame.damage {
            let mut painter = self.renderer.paint(&mut self.pixels, area);
            self.scene.paint(&mut painter, area);
        }
    }

    fn scroll(&mut self, lazy: bool) -> (NodeId, NodeId) {
        let fill = |lazy| StyleDef {
            base: vec![
                (
                    PropId::Width,
                    StyleValue::Const(Value::Extent(Extent::Fill(1.0))),
                ),
                (
                    PropId::Fill,
                    StyleValue::Const(Value::F32(if lazy { 0.0 } else { 1.0 })),
                ),
                (PropId::Lazy, StyleValue::Const(Value::Bool(lazy))),
            ],
            rules: vec![],
        };
        let outer = self.scene.define_style(fill(false));
        let scroll = self.scene.create(NodeKind::Scroll, outer);
        let inner = self.scene.define_style(fill(lazy));
        let list = self.scene.create(NodeKind::Column, inner);
        self.scene.insert(scroll, list, None);
        self.scene.insert(self.scene.root(), scroll, None);
        (scroll, list)
    }

    /// A list with this many rows, and all rows.
    fn list(&mut self, count: u32) -> (NodeId, NodeId, Vec<NodeId>) {
        let (scroll, list) = self.scroll(false);
        let styles = Styles::new(&mut self.scene);
        let rows = (0..count)
            .map(|n| {
                let row = styles.row(&mut self.scene, n);
                self.scene.insert(list, row, None);
                row
            })
            .collect();
        (scroll, list, rows)
    }

    fn point_at(&mut self, x: f32, y: f32) {
        self.point(PointerAction::Move, x, y);
    }

    fn point(&mut self, action: PointerAction, x: f32, y: f32) {
        let input = Input::Pointer {
            time: self.now,
            action,
            position: Point::new(x, y),
            kind: mosaic_scene::PointerKind::Mouse,
            id: 0,
            button: mosaic_scene::Button::Primary,
            pressure: 0.0,
            modifiers: Modifiers::default(),
        };
        self.scene.input(input, &mut self.program);
    }
}

/// What is measured, for profilers that only look at a function: `valgrind --tool=callgrind --toggle-collect='*once*'`.
#[inline(never)]
fn once(run: &mut dyn FnMut(usize), n: usize) {
    run(n);
}

/// Runs something many times and prints the middle time, the best, and allocations.
fn measure(name: &str, times: usize, mut run: impl FnMut(usize)) {
    let mut words = std::env::args().skip(1);
    if words.next().is_some_and(|word| !name.contains(&word)) {
        return;
    }
    let times = words.next().and_then(|n| n.parse().ok()).unwrap_or(times);
    let calls = CALLS.load(Ordering::Relaxed);
    let mut all: Vec<f64> = (0..times)
        .map(|n| {
            let start = Instant::now();
            once(&mut run, n);
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let calls = (CALLS.load(Ordering::Relaxed) - calls) / times;
    all.sort_by(f64::total_cmp);
    println!(
        "{name:<44} {:>9.3} ms  best {:>9.3}  {calls:>7} allocations",
        all[times / 2],
        all[0]
    );
}

fn main() {
    for scale in [1.0, 2.0] {
        println!("1200x800 px at scale {scale}");
        measure("create 1,000 rows (5,000 nodes)", 15, |_| {
            let mut w = Window::new(scale);
            w.list(1000);
            w.frame();
        });
        measure("the empty window of that", 15, |_| {
            Window::new(scale);
        });

        let mut w = Window::new(scale);
        let before = BYTES.load(Ordering::Relaxed);
        let (scroll, list, rows) = w.list(2000);
        w.frame();
        let used = BYTES.load(Ordering::Relaxed) - before;
        println!(
            "memory of 10,000 nodes: {} KB, {} bytes each",
            used / 1024,
            used / w.scene.node_count()
        );
        let lines = w.scene.children(rows[5]).nth(1).expect("lines");
        let title = w.scene.children(lines).next().expect("a title");
        measure("nothing changed", 1000, |_| w.frame());
        measure("change one text of 10,000 nodes", 300, |n| {
            let text = format!("Title number {n}");
            w.scene.set(title, 0, 0, Value::Str(text.as_str().into()));
            w.frame();
        });
        w.scene.access_update();
        measure("the same, for assistive technology too", 300, |n| {
            let text = format!("Title number {n}");
            w.scene.set(title, 0, 0, Value::Str(text.as_str().into()));
            w.frame();
            assert!(w.scene.access_update().is_some());
        });
        w.scene.end_access();
        measure("hover the next row", 300, |n| {
            w.point_at(300.0, 20.0 + (n % 12) as f32 * 60.0);
            w.frame();
        });
        measure("scroll by 40 px", 300, |n| {
            w.scene.scroll_to(scroll, Point::new(0.0, 40.0 * n as f32));
            w.frame();
        });
        measure("scroll by 5,000 px", 100, |n| {
            let y = 5000.0 * (n % 20) as f32;
            w.scene.scroll_to(scroll, Point::new(0.0, y));
            w.frame();
        });
        measure("change the theme", 40, |n| {
            let dark = n % 2 == 0;
            w.scene.set_theme(theme(dark), dark);
            w.frame();
        });
        measure("resize the window by 10 px", 40, |n| {
            let input = Input::Resize {
                size: Size::new(1190.0 + (n % 2) as f32 * 10.0, 800.0),
                scale,
                insets: [0.0; 4],
            };
            w.scene.input(input, &mut w.program);
            w.frame();
        });
        measure("insert a row at the top", 100, |n| {
            let styles = w.program.styles.unwrap_or_else(|| {
                let styles = Styles::new(&mut w.scene);
                w.program.styles = Some(styles);
                styles
            });
            let row = styles.row(&mut w.scene, n as u32);
            let first = w.scene.children(list).next();
            w.scene.insert(list, row, first);
            w.frame();
        });
        measure("remove all rows", 1, |_| {
            let rows: Vec<NodeId> = w.scene.children(list).collect();
            rows.into_iter().for_each(|row| w.scene.remove(row));
            w.frame();
        });

        let mut w = Window::new(scale);
        let (scroll, list) = w.scroll(true);
        w.program.styles = Some(Styles::new(&mut w.scene));
        measure("show a lazy list of 1,000,000 rows", 1, |_| {
            w.scene.set_items(list, 1_000_000);
            w.frame();
        });
        measure("scroll it by 40 px", 300, |n| {
            w.scene.scroll_to(scroll, Point::new(0.0, 40.0 * n as f32));
            w.frame();
        });
        measure("scroll it by 100,000 px", 100, |n| {
            let y = 100_000.0 * n as f32;
            w.scene.scroll_to(scroll, Point::new(0.0, y));
            w.frame();
        });
    }

    let mut w = Window::new(1.0);
    w.list(200);
    w.frame();
    measure("the accessibility tree of 1,000 nodes", 100, |_| {
        w.scene.access_tree();
    });
    measure("look for problems in 1,000 nodes", 20, |_| {
        w.scene.problems(Checks::default());
    });
    measure("write 1,000 nodes as text", 40, |_| {
        w.scene.dump(w.scene.root());
    });

    let mut w = Window::new(1.0);
    let (scroll, _, rows) = w.list(2000);
    let tooltip = w.scene.define_style(StyleDef {
        base: vec![
            (
                PropId::Anchor,
                StyleValue::Const(Value::Enum(Anchor::Below as u8)),
            ),
            (PropId::HoverOnly, StyleValue::Const(Value::Bool(true))),
        ],
        rules: vec![],
    });
    let title = Styles::new(&mut w.scene).title;
    let mut words = scroll;
    for &row in &rows {
        let layer = w.scene.create(NodeKind::Layer, tooltip);
        words = w.scene.create(NodeKind::Text, title);
        w.scene
            .set(words, 0, 0, Value::Str("More about this row".into()));
        w.scene.insert(layer, words, None);
        w.scene.insert(row, layer, None);
    }
    w.frame();
    measure("with 2,000 tooltips: change a text in one", 100, |n| {
        let text = format!("More about {n}");
        w.scene.set(words, 0, 0, Value::Str(text.as_str().into()));
        w.frame();
    });
    measure("with 2,000 tooltips: scroll by 40 px", 300, |n| {
        w.scene.scroll_to(scroll, Point::new(0.0, 40.0 * n as f32));
        w.frame();
    });

    let mut w = Window::new(1.0);
    let (_, list) = w.scroll(false);
    let style = Styles::new(&mut w.scene).badge;
    let mut nodes = Vec::new();
    measure("create 100,000 views in one", 1, |_| {
        for _ in 0..100_000 {
            let node = w.scene.create(NodeKind::Box, style);
            w.scene.insert(list, node, None);
            nodes.push(node);
        }
        w.frame();
    });
    measure("remove them from the front", 1, |_| {
        nodes.iter().for_each(|&node| w.scene.remove(node));
        w.frame();
    });
    pointing();
    moving();
    typing();
    ruling();
}

/// Sizes of texts that nobody sees, as an editor or a list asks for them.
fn ruling() {
    let scene = Scene::new(FontDb::bundled());
    let font = Font::default();
    let anywhere = Room::default();
    let narrow = Room {
        width: Some(60.0),
        max_lines: 0,
    };
    let words = |run: usize| (0..10_000).map(move |n| format!("Word{run}{n}"));
    for (what, room) in [("", anywhere), (", with a width", narrow)] {
        let mut ruler = scene.ruler();
        measure(&format!("measure 10,000 words{what}"), 20, |run| {
            words(run).for_each(|word| {
                ruler.measure(&word, &font, room);
            });
        });
        measure(&format!("measure a word 10,000 times{what}"), 20, |_| {
            for _ in 0..10_000 {
                ruler.measure("Rounded words", &font, room);
            }
        });
    }
}

/// A list of 2,000 rows that can be clicked, 10,000 nodes in all.
fn pointing() {
    let mut w = Window::new(1.0);
    let (_, _, rows) = w.list(2000);
    for &row in &rows {
        w.scene.listen(row, EventId::Click);
        w.scene.listen(row, EventId::Hover);
    }
    w.frame();
    measure("move the mouse over 10,000 nodes", 1000, |n| {
        w.point_at(300.0 + (n % 2) as f32, 100.0);
        w.frame();
    });
    measure("click a row", 300, |n| {
        let y = 20.0 + (n % 12) as f32 * 60.0;
        w.point(PointerAction::Down, 300.0, y);
        w.frame();
        w.point(PointerAction::Up, 300.0, y);
        w.frame();
    });
    measure("Tab among 2,000 rows", 300, |_| {
        let key = Key {
            named: NamedKey::Tab,
            ..Key::default()
        };
        w.scene
            .input(Input::Key { time: w.now, key }, &mut w.program);
        w.frame();
    });
    measure("scroll by 20 px with a touchpad", 300, |_| {
        let wheel = Input::Wheel {
            time: w.now,
            position: Point::new(300.0, 100.0),
            delta: Point::new(0.0, 20.0),
            precise: true,
            modifiers: Modifiers::default(),
        };
        w.scene.input(wheel, &mut w.program);
        w.frame();
    });
}

/// Views that move, a long way so that they still do in the end. Each number is for one frame.
fn moving() {
    let slow = Motion::Curve {
        duration: 1e6,
        points: [0.4, 0.0, 0.6, 1.0],
        delay: 0.0,
    };
    let base = |prop, animate| {
        let mut base = vec![
            (PropId::Animate, StyleValue::Const(animate)),
            (prop, StyleValue::Slot(1)),
        ];
        base.sort_by_key(|(prop, _)| *prop);
        base
    };
    let animate = Value::Motion(Rc::new(slow));
    for (name, prop, from, to) in [
        ("fade", PropId::Opacity, 1.0, 0.0),
        ("move", PropId::OffsetX, 0.0, 300.0),
        ("get higher", PropId::PadTop, 8.0, 60.0),
    ] {
        for count in [1, 12, 2000] {
            // More than what is seen in the window.
            let mut w = Window::new(1.0);
            let (_, _, rows) = w.list(2000);
            let style = w.scene.define_style(StyleDef {
                base: base(prop, animate.clone()),
                rules: vec![],
            });
            for &row in &rows[..count] {
                let layer = w.scene.add_layer(row, style);
                w.scene.set(row, layer, 1, Value::F32(from));
            }
            w.frame();
            for &row in &rows[..count] {
                w.scene.set(row, 1, 1, Value::F32(to));
            }
            w.frame();
            w.now += 3e5;
            w.frame();
            measure(&format!("{count} of 2,000 rows {name}"), 100, |_| w.frame());
        }
    }
    // Everything below one that was added moves to its new place.
    let mut w = Window::new(1.0);
    let (_, list, rows) = w.list(2000);
    let style = w.scene.define_style(StyleDef {
        base: vec![(PropId::Animate, StyleValue::Const(animate))],
        rules: vec![],
    });
    for &row in &rows {
        w.scene.add_layer(row, style);
    }
    w.frame();
    let styles = Styles::new(&mut w.scene);
    measure("add a row, 2,000 others start to move", 20, |n| {
        let row = styles.row(&mut w.scene, n as u32);
        w.scene.insert(list, row, Some(rows[0]));
        w.frame();
    });
    w.now += 3e5;
    measure("2,000 rows go to their new places", 100, |_| w.frame());
}

/// A field that is typed into in the middle of its text.
fn typing() {
    let paragraph = "Some words that are long enough to wrap in a window, and then a few more. ";
    for (name, multiline, text) in [
        ("a field with one line", false, "someone@example.com".into()),
        (
            "50 KB of text",
            true,
            format!("{}\n", paragraph.repeat(4)).repeat(170),
        ),
    ] {
        let mut w = Window::new(1.0);
        let extent = |v| StyleValue::Const(Value::Extent(v));
        let style = w.scene.define_style(StyleDef {
            base: vec![
                (PropId::Width, extent(Extent::Px(600.0))),
                (
                    PropId::Height,
                    extent(Extent::Px(if multiline { 700.0 } else { 40.0 })),
                ),
                (PropId::Value, StyleValue::Slot(0)),
                (PropId::Multiline, StyleValue::Const(Value::Bool(multiline))),
            ],
            rules: vec![],
        });
        let field = w.scene.create(NodeKind::TextInput, style);
        let middle = text.chars().count() / 2;
        w.scene.set(field, 0, 0, Value::Str(text.as_str().into()));
        w.scene.listen(field, EventId::Change);
        w.scene.insert(w.scene.root(), field, None);
        w.frame();
        w.scene.focus(Some(field), false);
        w.scene.select(field, middle, middle);
        w.frame();
        measure(&format!("type a letter in {name}"), 200, |n| {
            let letter = if n % 6 == 5 { " " } else { "e" };
            w.scene.input(Input::Text(letter.into()), &mut w.program);
            w.frame();
        });
        // Later than that it is tired.
        measure(&format!("the caret blinks in {name}"), 40, |_| {
            w.now += 600.0;
            w.frame();
        });
    }
}
