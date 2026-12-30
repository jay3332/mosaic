//! Measures layout of a tree of 100,000 nodes: `cargo run --release -p mosaic_layout --example speed`.
//!
//! The tree looks like a program: a sidebar, and a scrolling list of cards with rows, wrapping text, icons and grids. Measuring text is not
//! part of layout, so here it is a division.

use std::{cell::RefCell, hint::black_box, mem::size_of, time::Instant};

use mosaic_abi::{Align, Extent, Justify, NodeKind};
use mosaic_layout::{
    Children, Edges, Layout, LayoutStyle, Limit, Lines, NodeCache, Size, Tracks, Tree, Widths,
};

#[derive(Default)]
struct Nodes {
    kinds: Vec<NodeKind>,
    styles: Vec<LayoutStyle>,
    parents: Vec<Option<u32>>,
    children: Vec<Vec<u32>>,
    /// Natural width of a text, or the side of an icon.
    widths: Vec<f32>,
    caches: Vec<NodeCache>,
}

impl Nodes {
    fn add(&mut self, parent: Option<u32>, kind: NodeKind, style: LayoutStyle, width: f32) -> u32 {
        let id = self.kinds.len() as u32;
        self.kinds.push(kind);
        self.styles.push(style);
        self.parents.push(parent);
        self.children.push(Vec::new());
        self.widths.push(width);
        self.caches.push(NodeCache::default());
        if let Some(parent) = parent {
            self.children[parent as usize].push(id);
        }
        id
    }
    fn text(&mut self, parent: u32, width: f32) -> u32 {
        self.add(Some(parent), NodeKind::Text, LayoutStyle::default(), width)
    }
}

impl Tree for Nodes {
    type Id = u32;
    fn kind(&self, id: u32) -> NodeKind {
        self.kinds[id as usize]
    }
    fn style(&self, id: u32) -> &LayoutStyle {
        &self.styles[id as usize]
    }
    fn parent(&self, id: u32) -> Option<u32> {
        self.parents[id as usize]
    }
    fn children(&self, id: u32) -> &[u32] {
        &self.children[id as usize]
    }
    fn cache(&self, id: u32) -> &NodeCache {
        &self.caches[id as usize]
    }
    fn content_widths(&self, id: u32) -> Widths {
        let natural = self.widths[id as usize];
        Widths {
            natural,
            least: natural.min(60.0),
        }
    }
    fn content_lines(&self, id: u32, width: f32) -> Lines {
        let lines = (self.widths[id as usize] / width.max(1.0)).ceil().max(1.0);
        Lines {
            height: lines * 20.0,
            baseline: Some(15.0),
        }
    }
    fn picture_size(&self, id: u32) -> Size {
        Size::new(self.widths[id as usize], self.widths[id as usize])
    }
    fn arrange(&self, _: u32, _: &mut Children<'_, Self>, _: Size) -> Size {
        Size::default()
    }
}

/// Builds the tree and returns it with a text in the sidebar and one in the middle card.
fn program(count: usize) -> (Nodes, [u32; 2]) {
    let auto = LayoutStyle::default;
    let fill = |weight| LayoutStyle {
        fill: weight,
        ..auto()
    };
    let mut nodes = Nodes::default();
    let root = nodes.add(None, NodeKind::Row, auto(), 0.0);
    let sidebar = LayoutStyle {
        width: Extent::Px(240.0),
        pad: Edges::all(12.0),
        gap: 4.0,
        ..auto()
    };
    let sidebar = nodes.add(Some(root), NodeKind::Column, sidebar, 0.0);
    let links = nodes.kinds.len() as u32;
    for i in 0..20 {
        nodes.text(sidebar, 60.0 + i as f32 * 5.0);
    }
    let scroll = nodes.add(Some(root), NodeKind::Scroll, fill(1.0), 0.0);
    let list = LayoutStyle {
        gap: 12.0,
        pad: Edges::all(16.0),
        ..auto()
    };
    let list = nodes.add(Some(scroll), NodeKind::Column, list, 0.0);
    let mut middle = 0;
    let mut card_number = 0;
    while nodes.kinds.len() < count {
        let look = LayoutStyle {
            pad: Edges::all(16.0),
            border: Edges::all(1.0),
            gap: 8.0,
            ..auto()
        };
        let card = nodes.add(Some(list), NodeKind::Column, look, 0.0);
        let row = LayoutStyle { gap: 8.0, ..auto() };
        let header = nodes.add(Some(card), NodeKind::Row, row.clone(), 0.0);
        nodes.add(Some(header), NodeKind::Icon, auto(), 24.0);
        let titles = nodes.add(Some(header), NodeKind::Column, fill(1.0), 0.0);
        nodes.text(titles, 180.0);
        let subtitle = nodes.text(titles, 90.0);
        nodes.add(Some(header), NodeKind::Icon, auto(), 16.0);
        let body = nodes.text(card, 300.0 + (card_number % 7) as f32 * 250.0);
        nodes.styles[body as usize].max_width = Limit::px(640.0);
        if card_number % 3 == 0 {
            let grid = LayoutStyle {
                columns: Tracks::Count(3),
                gap: 8.0,
                ..auto()
            };
            let grid = nodes.add(Some(card), NodeKind::Grid, grid, 0.0);
            for i in 0..6 {
                let cell = nodes.add(Some(grid), NodeKind::Box, auto(), 0.0);
                nodes.text(cell, 70.0 + 30.0 * i as f32);
            }
        }
        let buttons = LayoutStyle {
            justify: Justify::End,
            align: Some(Align::Baseline),
            ..row
        };
        let buttons = nodes.add(Some(card), NodeKind::Row, buttons, 0.0);
        for width in [48.0, 64.0] {
            let button = LayoutStyle {
                pad: Edges::xy(12.0, 6.0),
                ..auto()
            };
            let button = nodes.add(Some(buttons), NodeKind::Row, button, 0.0);
            nodes.text(button, width);
        }
        if nodes.kinds.len() < count / 2 {
            middle = subtitle;
        }
        card_number += 1;
    }
    (nodes, [links + 10, middle])
}

/// Processor time used so far in ns, which other programs on the machine don't change as much as the time on the clock.
fn now(start: Instant) -> f64 {
    // Linux brings the number up to date when a thread offers to wait.
    std::thread::yield_now();
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|text| text.split(' ').next()?.parse().ok())
        .unwrap_or_else(|| start.elapsed().as_nanos() as f64)
}

/// The fastest of several rounds, in µs per run.
fn time(rounds: usize, runs: usize, mut prepare: impl FnMut(), mut run: impl FnMut()) -> f64 {
    let start = Instant::now();
    let mut best = f64::INFINITY;
    for _ in 0..rounds {
        prepare();
        let from = now(start);
        for _ in 0..runs {
            run();
        }
        best = best.min(now(start) - from);
    }
    best / runs as f64 / 1e3
}

#[inline(never)]
fn run(layout: &mut Layout<u32>, nodes: &Nodes, window: Size) -> usize {
    layout.update(nodes, &[0], window, false).len()
}

fn main() {
    let (mut nodes, [link, text]) = program(100_000);
    let count = nodes.kinds.len();
    let window = Size::new(1280.0, 800.0);
    println!(
        "{count} nodes; LayoutStyle {} bytes, NodeCache {} bytes",
        size_of::<LayoutStyle>(),
        size_of::<NodeCache>()
    );

    let layout = RefCell::new(Layout::new());
    let update = |nodes: &Nodes, window: Size| run(&mut layout.borrow_mut(), nodes, window);
    let shared = RefCell::new(&mut nodes);
    // `--once` runs one full layout, for profilers.
    let once = std::env::args().any(|a| a == "--once");
    let full = time(
        if once { 1 } else { 40 },
        1,
        || shared.borrow_mut().caches.fill(NodeCache::default()),
        || {
            black_box(update(&shared.borrow(), window));
        },
    );
    println!("full layout            {full:9.1} µs");
    if once {
        return;
    }

    let mut width = 900.0;
    let resize = time(
        20,
        2,
        || {},
        || {
            width = 2180.0 - width;
            black_box(update(&nodes, Size::new(width, 800.0)));
        },
    );
    println!("other window width     {resize:9.1} µs");
    update(&nodes, window);

    let mut change = |name: &str, text: u32, widths: [f32; 2]| {
        let (mut step, mut moved) = (0, 0);
        let time = time(
            20,
            100,
            || {},
            || {
                step += 1;
                nodes.widths[text as usize] = widths[step % 2];
                layout.borrow_mut().changed_content(text);
                moved = update(&nodes, window);
            },
        );
        println!("{name}{time:9.1} µs, {moved} boxes changed");
    };
    change("text of same height    ", text, [90.0, 100.0]);
    change("one more line, sidebar ", link, [90.0, 300.0]);
    change("one more line, in list ", text, [90.0, 1500.0]);
}
