//! A small arena tree, and random trees of every kind, shared by the tests and the examples.
#![allow(dead_code)]

use std::cell::RefCell;

use mosaic_abi::{Align, Axis, Extent, Justify, NodeKind};
use mosaic_layout::{
    Children, Edges, Layout, LayoutStyle, Limit, Lines, NodeCache, Rect, SLACK, Size, Tracks, Tree,
    UNLIMITED, Widths,
};

/// SplitMix64: small, and the same everywhere.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// A number below `n`.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    /// A number from `low` to `high`.
    pub fn from(&mut self, low: i32, high: i32) -> f32 {
        (low + self.below((high - low + 1) as usize) as i32) as f32
    }
    /// True `percent` times in 100.
    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// Text made of words that are boxes, with a space between them.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Words {
    pub widths: Vec<f32>,
    pub height: f32,
    /// Distance from the top of a line to its baseline.
    pub ascent: f32,
    /// Cut on one line instead of wrapped.
    pub cut: bool,
}

pub const SPACE: f32 = 4.0;

impl Words {
    pub fn widths(&self) -> Widths {
        let sum: f32 = self.widths.iter().sum();
        let natural = sum + SPACE * self.widths.len().saturating_sub(1) as f32;
        let longest = self.widths.iter().copied().fold(0.0, f32::max);
        Widths {
            natural,
            least: if self.cut { 0.0 } else { longest },
        }
    }
    pub fn lines(&self, width: f32) -> Lines {
        let mut count = usize::from(!self.widths.is_empty());
        let mut used = 0.0;
        for (i, &word) in self.widths.iter().enumerate() {
            let with = if i == 0 { word } else { used + SPACE + word };
            if !self.cut && i > 0 && with > width + SLACK {
                count += 1;
                used = word;
            } else {
                used = with;
            }
        }
        Lines {
            height: count as f32 * self.height,
            baseline: (count > 0).then_some(self.ascent),
        }
    }
}

/// What a `Custom` node does with its children.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Program {
    /// Columns of equal width, each child into the lowest one.
    #[default]
    Masonry,
    /// Side by side, each covering a quarter of the one before it.
    Overlap,
    /// Every second child, on a diagonal.
    Skips,
    /// Below each other, as wide as there is space.
    Stack,
    /// Below each other, and at the bottom where the height is known.
    Bottom,
    /// Side by side, each as wide as it is high, so that the width depends on heights.
    Turned,
    /// Below each other. Asks for other widths before and after it places something.
    Asks,
    /// Only the first child, as large as possible, and says that it is that large itself.
    Whole,
}

/// Those that look at more than a width. Not in random trees, whose numbers are in reports and in other tests.
pub const CURIOUS: [Program; 5] = [
    Program::Bottom,
    Program::Turned,
    Program::Asks,
    Program::Stack,
    Program::Whole,
];

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub kind: Option<NodeKind>,
    pub style: LayoutStyle,
    pub children: Vec<u32>,
    pub parent: Option<u32>,
    pub cache: NodeCache,
    pub words: Words,
    pub picture: Size,
    pub program: Program,
    /// See [`Tree::room`]. All of it if there is none.
    pub room: Option<f32>,
    /// See [`Tree::apart`].
    pub apart: Option<f32>,
    /// See [`Tree::one_line`].
    pub one_line: Option<f32>,
    /// See [`Tree::uses_width`].
    pub uses_width: bool,
    /// See [`Tree::uses_height`].
    pub uses_height: bool,
    /// The direction in it, if it isn't that of its parent. See [`Tree::is_rtl`].
    pub rtl: Option<bool>,
    /// The limits of each run of the program.
    pub runs: RefCell<Vec<Size>>,
}

#[derive(Clone, Debug, Default)]
pub struct Arena {
    pub nodes: Vec<Node>,
    /// Some node has `rtl`. Without it nobody has to look for one, which takes long in deep trees.
    pub turns: bool,
}

impl Arena {
    pub fn add(&mut self, parent: Option<u32>, kind: NodeKind, style: LayoutStyle) -> u32 {
        let id = self.nodes.len() as u32;
        self.nodes.push(Node {
            kind: Some(kind),
            style,
            parent,
            ..Node::default()
        });
        if let Some(parent) = parent {
            self.nodes[parent as usize].children.push(id);
        }
        id
    }
    pub fn text(&mut self, parent: u32, widths: &[f32]) -> u32 {
        let id = self.add(Some(parent), NodeKind::Text, LayoutStyle::default());
        self.nodes[id as usize].words = Words {
            widths: widths.to_vec(),
            height: 16.0,
            ascent: 12.0,
            cut: false,
        };
        id
    }
    pub fn rect(&self, id: u32) -> Rect {
        self.nodes[id as usize].cache.rect()
    }
    pub fn style_mut(&mut self, id: u32) -> &mut LayoutStyle {
        &mut self.nodes[id as usize].style
    }
    /// The same tree without anything layout remembers.
    pub fn fresh(&self) -> Self {
        let mut copy = self.clone();
        for node in &mut copy.nodes {
            node.cache = NodeCache::default();
            node.runs.take();
        }
        copy
    }
    /// The nodes that are in the tree under `top`, and not hidden by a `layout`, parents first.
    pub fn shown(&self, top: u32) -> Vec<u32> {
        let mut found = vec![top];
        let mut i = 0;
        while i < found.len() {
            let node = &self.nodes[found[i] as usize];
            found.extend(
                node.children
                    .iter()
                    .filter(|&&c| !self.nodes[c as usize].cache.is_hidden()),
            );
            i += 1;
        }
        found
    }
    /// Every `Layer` under `top`, and `top` itself.
    pub fn roots(&self, top: u32) -> Vec<u32> {
        let mut roots = vec![top];
        let mut stack = vec![top];
        while let Some(id) = stack.pop() {
            for &child in &self.nodes[id as usize].children {
                if self.nodes[child as usize].kind == Some(NodeKind::Layer) {
                    roots.push(child);
                }
                stack.push(child);
            }
        }
        roots
    }
    pub fn layout(&self, top: u32, window: Size, rtl: bool) {
        Layout::new().update(self, &self.roots(top), window, rtl);
    }
}

impl Tree for Arena {
    type Id = u32;
    fn kind(&self, id: u32) -> NodeKind {
        self.nodes[id as usize].kind.unwrap_or(NodeKind::Box)
    }
    fn style(&self, id: u32) -> &LayoutStyle {
        &self.nodes[id as usize].style
    }
    fn parent(&self, id: u32) -> Option<u32> {
        self.nodes[id as usize].parent
    }
    fn children(&self, id: u32) -> &[u32] {
        &self.nodes[id as usize].children
    }
    fn cache(&self, id: u32) -> &NodeCache {
        &self.nodes[id as usize].cache
    }
    fn content_widths(&self, id: u32) -> Widths {
        self.nodes[id as usize].words.widths()
    }
    fn content_lines(&self, id: u32, width: f32) -> Lines {
        self.nodes[id as usize].words.lines(width)
    }
    fn picture_size(&self, id: u32) -> Size {
        self.nodes[id as usize].picture
    }
    fn room(&self, id: u32) -> f32 {
        self.nodes[id as usize].room.unwrap_or(1.0)
    }
    fn apart(&self, id: u32) -> Option<f32> {
        self.nodes[id as usize].apart
    }
    fn is_rtl(&self, id: u32, window: bool) -> bool {
        let mut at = self.turns.then_some(id);
        while let Some(node) = at.map(|id| &self.nodes[id as usize]) {
            if let Some(rtl) = node.rtl {
                return rtl;
            }
            at = node.parent;
        }
        window
    }
    fn one_line(&self, id: u32) -> Option<f32> {
        self.nodes[id as usize].one_line
    }
    fn uses_width(&self, id: u32) -> bool {
        self.nodes[id as usize].uses_width
    }
    fn uses_height(&self, id: u32) -> bool {
        self.nodes[id as usize].uses_height
    }
    fn arrange(&self, id: u32, children: &mut Children<'_, Self>, limits: Size) -> Size {
        let node = &self.nodes[id as usize];
        node.runs.borrow_mut().push(limits);
        match node.program {
            Program::Masonry => {
                let column = (limits.width - 2.0 * 6.0) / 3.0;
                let mut heights = [0.0f32; 3];
                for i in 0..children.len() {
                    let lowest = (0..3).fold(0, |a, b| if heights[b] < heights[a] { b } else { a });
                    let x = (column + 6.0) * lowest as f32;
                    let size = children.place(i, x, heights[lowest], Some(column), None);
                    heights[lowest] += size.height + 6.0;
                }
                let most = heights.iter().copied().fold(0.0, f32::max);
                Size::new(limits.width, (most - 6.0).max(0.0))
            }
            Program::Overlap => {
                let (mut x, mut end, mut height) = (0.0f32, 0.0f32, 0.0f32);
                for i in 0..children.len() {
                    let size = children.place(i, x, 0.0, None, None);
                    end = x + size.width;
                    x += size.width * 0.75;
                    height = height.max(size.height);
                }
                Size::new(end, height)
            }
            Program::Stack => {
                let mut size = Size::default();
                for i in 0..children.len() {
                    let width = limits.width.min(children.natural_width(i) + 7.0);
                    let placed = children.place(i, 0.0, size.height, Some(width), None);
                    size.width = size.width.max(placed.width);
                    size.height += placed.height;
                }
                size
            }
            Program::Bottom => {
                let mut heights = 0.0;
                for i in 0..children.len() {
                    heights += children.measure(i, None).height;
                }
                let known = limits.height < UNLIMITED;
                let mut y = if known { limits.height - heights } else { 0.0 };
                let mut width = 0.0f32;
                for i in 0..children.len() {
                    let size = children.place(i, 0.0, y, None, None);
                    y += size.height;
                    width = width.max(size.width);
                }
                Size::new(width, heights)
            }
            Program::Turned => {
                let mut size = Size::default();
                for i in 0..children.len() {
                    let placed = children.place(i, size.width, 0.0, None, None);
                    size.width += placed.height;
                    size.height = size.height.max(placed.width);
                }
                size
            }
            Program::Asks => {
                let mut size = Size::default();
                for i in 0..children.len() {
                    let natural = children.measure(i, None);
                    let width = natural.width.min(limits.width) - 1.0;
                    let placed = children.place(i, 0.0, size.height, Some(width), None);
                    children.measure(i, Some(20.0));
                    size.width = size.width.max(placed.width);
                    size.height += placed.height;
                }
                size
            }
            Program::Whole => {
                children.place(0, 0.0, 0.0, Some(limits.width), Some(limits.height));
                limits
            }
            Program::Skips => {
                let mut at = 0.0;
                for i in (0..children.len()).step_by(2) {
                    let width = children.natural_width(i).min(limits.width);
                    let size = children.measure(i, Some(width));
                    children.place(i, at, at, Some(width), Some(size.height + 3.0));
                    at += 5.0;
                }
                Size::new(limits.width.min(200.0), at + 40.0)
            }
        }
    }
}

/// What a random tree may contain.
#[derive(Clone, Copy, Debug)]
pub struct Choices {
    pub depth: usize,
    pub nodes: usize,
    /// `Custom` nodes, which only a runtime can place in a browser.
    pub programs: bool,
    /// `Layer`s anywhere in the tree.
    pub layers: bool,
    /// Half of the containers are a `Grid`.
    pub grids: bool,
}

pub const ALIGNS: [Align; 11] = [
    Align::Start,
    Align::Center,
    Align::End,
    Align::Stretch,
    Align::Baseline,
    Align::TopStart,
    Align::Top,
    Align::TopEnd,
    Align::BottomStart,
    Align::Bottom,
    Align::BottomEnd,
];

pub fn random_extent(rng: &mut Rng, vertical: bool) -> Extent {
    match rng.below(100) {
        0..56 => Extent::Auto,
        56..64 => Extent::Hug,
        64..76 => Extent::Fill(rng.pick(&[1.0, 1.0, 1.0, 2.0, 0.5, 0.25])),
        76..92 => Extent::Px(if vertical {
            rng.from(0, 160)
        } else {
            rng.from(0, 260)
        }),
        _ => Extent::Ratio(rng.pick(&[0.25, 0.5, 0.75, 1.0])),
    }
}

fn random_edges(rng: &mut Rng, most: i32) -> Edges {
    match rng.below(4) {
        0 => Edges::all(rng.from(0, most)),
        1 => Edges::xy(rng.from(0, most), rng.from(0, most)),
        _ => Edges {
            top: rng.from(0, most),
            end: rng.from(0, most),
            bottom: rng.from(0, most),
            start: rng.from(0, most),
        },
    }
}

/// `.fit(min: least)`
pub fn fit(least: f32) -> Tracks {
    Tracks::Fit {
        least,
        most: Tracks::NO_LIMIT,
        fills: false,
    }
}

fn random_list(rng: &mut Rng) -> Vec<Extent> {
    (0..1 + rng.below(4))
        .map(|_| match rng.below(6) {
            0 | 1 => Extent::Hug,
            2 => Extent::Px(rng.from(0, 90)),
            3 => Extent::Fill(rng.pick(&[2.0, 0.5, 0.25])),
            _ => Extent::Fill(1.0),
        })
        .collect()
}

pub fn random_tracks(rng: &mut Rng) -> Tracks {
    match rng.below(10) {
        0..3 => Tracks::Count(1 + rng.below(4) as u16),
        3..5 => fit(rng.from(30, 160)),
        _ => Tracks::List(random_list(rng).into()),
    }
}

/// What came later than the others. It has numbers of its own, so that a tree keeps everything else that it had in older reports.
fn random_later(rng: &mut Rng, kind: NodeKind, style: &mut LayoutStyle) {
    if style.column_span > 1 && rng.chance(25) {
        style.column_span = u16::MAX;
    }
    if kind != NodeKind::Grid {
        return;
    }
    if rng.chance(45) {
        style.rows = Some(random_list(rng).into());
    }
    if let Tracks::Fit { most, fills, .. } = &mut style.columns {
        *fills = rng.chance(50);
        if rng.chance(50) {
            *most = 1 + rng.below(5) as u16;
        }
    }
}

/// A style that uses few features at a time, so that failures are small, but every feature sometimes.
pub fn random_style(rng: &mut Rng, kind: NodeKind) -> LayoutStyle {
    let mut style = LayoutStyle {
        width: random_extent(rng, false),
        height: random_extent(rng, true),
        ..LayoutStyle::default()
    };
    if rng.chance(12) {
        style.fill = rng.pick(&[1.0, 1.0, 2.0, 0.5]);
    }
    if rng.chance(8) {
        style.min_width = Limit::px(rng.from(0, 150));
    }
    if rng.chance(8) {
        style.max_width = Limit::px(rng.from(10, 250));
    }
    if rng.chance(8) {
        style.min_height = Limit::px(rng.from(0, 100));
    }
    if rng.chance(8) {
        style.max_height = Limit::px(rng.from(10, 150));
    }
    if rng.chance(6) {
        style.aspect = rng.pick(&[1.0, 2.0, 0.5, 1.5]);
    }
    if rng.chance(20) {
        style.pad = random_edges(rng, 14);
    }
    if rng.chance(12) {
        style.border = random_edges(rng, 3);
    }
    if rng.chance(14) {
        style.align_self = Some(rng.pick(&ALIGNS));
    }
    if rng.chance(15) {
        style.column_span = 1 + rng.below(4) as u16;
    }
    if rng.chance(15) {
        style.row_span = 1 + rng.below(3) as u16;
    }
    let container = matches!(
        kind,
        NodeKind::Row | NodeKind::Column | NodeKind::Box | NodeKind::Grid | NodeKind::Flow
    );
    if container {
        if rng.chance(40) {
            style.gap = rng.from(0, 16);
        }
        if rng.chance(50) {
            style.align = Some(rng.pick(&ALIGNS));
        }
        if rng.chance(40) {
            style.justify = rng.pick(Justify::ALL);
        }
    }
    if matches!(kind, NodeKind::Grid | NodeKind::Flow) && rng.chance(30) {
        style.line_gap = rng.from(0, 12);
    }
    if kind == NodeKind::Grid {
        style.columns = random_tracks(rng);
    }
    if kind == NodeKind::Scroll {
        style.axis = rng.pick(&[Axis::Vertical, Axis::Vertical, Axis::Horizontal, Axis::Both]);
    }
    random_later(&mut Rng(!rng.0), kind, &mut style);
    style
}

pub fn random_words(rng: &mut Rng) -> Words {
    let height = rng.pick(&[12.0, 16.0, 20.0, 28.0]);
    if rng.chance(5) {
        // An empty text still has a line.
        return Words {
            widths: vec![0.0],
            height,
            ascent: height * 0.75,
            cut: rng.chance(25),
        };
    }
    let most = if rng.chance(20) { 14 } else { 5 };
    Words {
        widths: (0..1 + rng.below(most)).map(|_| rng.from(4, 60)).collect(),
        height,
        ascent: height * 0.75,
        cut: rng.chance(25),
    }
}

/// Adds a random node with random content inside.
pub fn random_node(
    arena: &mut Arena,
    rng: &mut Rng,
    parent: Option<u32>,
    depth: usize,
    choices: Choices,
) -> u32 {
    let deep = depth < choices.depth && arena.nodes.len() < choices.nodes;
    let inner = parent.is_none() || rng.chance(62);
    let kind = if deep && inner {
        match rng.below(100) {
            0..28 => NodeKind::Row,
            28..56 => NodeKind::Column,
            56..68 => NodeKind::Box,
            68..78 => NodeKind::Grid,
            78..86 => NodeKind::Flow,
            86..96 => NodeKind::Scroll,
            _ if choices.programs => NodeKind::Custom,
            _ if choices.layers && parent.is_some() => NodeKind::Layer,
            _ => NodeKind::Column,
        }
    } else {
        match rng.below(100) {
            0..60 => NodeKind::Text,
            60..68 => NodeKind::Image,
            68..76 => NodeKind::Icon,
            76..82 => NodeKind::TextInput,
            82..90 => NodeKind::Canvas,
            _ => NodeKind::Box,
        }
    };
    let kind = if choices.grids && deep && inner && Rng(!rng.0).chance(50) {
        NodeKind::Grid
    } else {
        kind
    };
    let style = random_style(rng, kind);
    let id = arena.add(parent, kind, style);
    let node = &mut arena.nodes[id as usize];
    match kind {
        NodeKind::Text => node.words = random_words(rng),
        NodeKind::TextInput => {
            node.words = Words {
                widths: vec![10.0],
                height: 20.0,
                ascent: 10.0,
                cut: true,
            }
        }
        NodeKind::Image => {
            node.picture = Size::new(rng.from(1, 16) * 20.0, rng.from(1, 10) * 20.0);
        }
        NodeKind::Icon => {
            let side = rng.pick(&[16.0, 20.0, 24.0]);
            node.picture = Size::new(side, side);
        }
        NodeKind::Custom => {
            node.program = rng.pick(&[
                Program::Masonry,
                Program::Overlap,
                Program::Skips,
                Program::Stack,
            ]);
        }
        _ => {}
    }
    if deep && inner {
        for _ in 0..rng.below(5) + usize::from(parent.is_none()) {
            random_node(arena, rng, Some(id), depth + 1, choices);
        }
    }
    id
}

/// A random tree; node 0 is the root.
pub fn random_tree(seed: u64, choices: Choices) -> Arena {
    let mut rng = Rng(seed);
    let mut arena = Arena::default();
    // Half of the trees start small, so that failures are easy to read.
    let choices = if rng.chance(50) {
        Choices {
            depth: choices.depth.min(3),
            nodes: choices.nodes.min(8),
            ..choices
        }
    } else {
        choices
    };
    random_node(&mut arena, &mut rng, None, 0, choices);
    // From other numbers, so that the trees of a seed that was looked at before are still nearly the same.
    let mut rng = Rng(seed ^ 0xC1_1B);
    for node in &mut arena.nodes {
        node.style.clip = rng.chance(8);
        if node.kind == Some(NodeKind::TextInput) && rng.chance(50) {
            node.words = random_words(&mut rng);
            node.words.cut = false;
            node.one_line = Some(node.words.height);
        }
        if node.kind == Some(NodeKind::Custom) && rng.chance(20) {
            node.program = Program::Whole;
        }
    }
    arena
}

/// A limit that isn't a length.
pub fn random_part(rng: &mut Rng) -> Limit {
    match rng.below(5) {
        0 | 1 => Limit::HUG,
        _ => Limit::part(rng.pick(&[0.0, 0.25, 0.5, 0.8, 1.0, 1.0, 1.5])),
    }
}

/// Gives some views of a tree limits that aren't lengths.
pub fn add_parts(arena: &mut Arena, seed: u64) {
    let mut rng = Rng(seed ^ 0x9A_27);
    for node in &mut arena.nodes {
        let style = &mut node.style;
        for limit in [
            &mut style.min_width,
            &mut style.max_width,
            &mut style.min_height,
            &mut style.max_height,
        ] {
            if rng.chance(9) {
                *limit = random_part(&mut rng);
            }
        }
    }
}

/// The same tree, but some of its views go by their own size, and some pictures aren't there yet.
pub fn random_tree_by_size(seed: u64, choices: Choices) -> Arena {
    let mut arena = random_tree(seed, choices);
    let mut rng = Rng(seed ^ 0x51_2E);
    for node in &mut arena.nodes {
        node.uses_width = rng.chance(6);
        node.uses_height = rng.chance(6);
    }
    let mut rng = Rng(seed ^ 0x1_4AD);
    for node in &mut arena.nodes {
        if node.kind == Some(NodeKind::Image) && rng.chance(15) {
            node.picture = Size::default();
        }
    }
    arena
}
