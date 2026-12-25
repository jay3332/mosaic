//! What a browser should show, from `mosaic_layout`. The same as in the example `css_pages` of that crate, which tests the document that the style sheet
//! comes from.

use std::fmt::Write;

use mosaic_abi::{Align, Extent, NodeKind, Sticky};
use mosaic_layout::{Layout, Point, Size, content_size, sticky_shift};

use super::trees::{Arena, Rng};

/// Everything in a window as it is seen, with some scrolls scrolled.
struct Seen<'a> {
    arena: &'a Arena,
    rtl: bool,
    /// How far each scroll is scrolled.
    scrolled: Vec<Point>,
    /// Boxes of all views in document order, relative to the window or, for a layer, to itself.
    boxes: String,
    /// How far the scrolls are scrolled, in document order.
    scrolls: String,
}

impl Seen<'_> {
    /// `around` is the nearest scroll.
    fn add(&mut self, id: u32, x: f32, y: f32, around: Option<u32>) {
        let node = &self.arena.nodes[id as usize];
        let rect = self.arena.rect(id);
        let (mut x, mut y) = (x + rect.x, y + rect.y);
        if let Some(scroll) = around {
            let shift = sticky_shift(self.arena, id, self.scrolled[scroll as usize], self.rtl);
            x += shift.x;
            y += shift.y;
        }
        let _ = write!(self.boxes, "{x},{y},{},{},", rect.width, rect.height);
        let mut around = around;
        if node.kind == Some(NodeKind::Scroll) {
            let at = self.scrolled[id as usize];
            let _ = write!(self.scrolls, "{},{},", at.x, at.y);
            x -= at.x;
            y -= at.y;
            around = Some(id);
        }
        for &child in &node.children {
            self.add(child, x, y, around);
        }
    }
}

/// Whole pixels, because Chromium scrolls by those, and a tenth of a pixel away from the end, which its steps of 1/64 px can put a little earlier.
fn random_scroll(arena: &Arena, id: u32, rng: &mut Rng, rtl: bool) -> Point {
    let (rect, border) = (arena.rect(id), arena.nodes[id as usize].style.border);
    let content = content_size(arena, id);
    let width = (content.width - (rect.width - border.start - border.end) - 0.1).max(0.0);
    let height = (content.height - (rect.height - border.top - border.bottom) - 0.1).max(0.0);
    let part = rng.pick(&[0.0, 0.25, 0.5, 1.0]);
    let x = (width * part).floor();
    Point::new(if rtl { -x } else { x }, (height * part).floor())
}

/// Whether a scroll is as small as its padding, across and down. A browser keeps room for the padding however small the scroll is.
fn is_cramped(arena: &Arena, id: u32) -> [bool; 2] {
    let (rect, style) = (arena.rect(id), &arena.nodes[id as usize].style);
    let (pad, border) = (style.pad, style.border);
    [
        rect.width <= pad.start + pad.end + border.start + border.end,
        rect.height <= pad.top + pad.bottom + border.top + border.bottom,
    ]
}

/// Whether something around a view lines up baselines. In a browser that of a scroll is never below its lower edge.
fn lines_up(arena: &Arena, mut id: u32) -> bool {
    loop {
        let node = &arena.nodes[id as usize];
        if node.style.align_self == Some(Align::Baseline) {
            return true;
        }
        let Some(parent) = node.parent else {
            return false;
        };
        if arena.nodes[parent as usize].style.align == Some(Align::Baseline) {
            return true;
        }
        id = parent;
    }
}

/// How far a view and everything that sticks out of it reach: to the left, to the right and down.
fn reach(arena: &Arena, id: u32, x: f32, y: f32) -> [f32; 3] {
    let node = &arena.nodes[id as usize];
    let rect = arena.rect(id);
    let (x, y) = (x + rect.x, y + rect.y);
    let mut far = [x, x + rect.width, y + rect.height];
    let mut add = |to: [f32; 3]| far = [far[0].min(to[0]), far[1].max(to[1]), far[2].max(to[2])];
    match node.kind {
        Some(NodeKind::Scroll | NodeKind::TextInput | NodeKind::Image | NodeKind::Icon) => {}
        Some(NodeKind::Text) => {
            let (pad, border) = (node.style.pad, node.style.border);
            let lead = pad.start + border.start;
            let width = (rect.width - lead - pad.end - border.end).max(0.0);
            let lines = node.words.lines(width);
            let wide = lead + node.words.widths().least;
            let right = x + rect.width;
            add([
                right - wide,
                x + wide,
                y + pad.top + border.top + lines.height,
            ]);
        }
        _ => node
            .children
            .iter()
            .for_each(|&child| add(reach(arena, child, x, y))),
    }
    far
}

/// A browser also scrolls to what sticks out of the views in a scroll. That never happens in a program without layout errors.
fn has_more(arena: &Arena, id: u32) -> bool {
    arena.nodes[id as usize].children.iter().any(|&child| {
        let rect = arena.rect(child);
        let far = reach(arena, child, 0.0, 0.0);
        far[0] < rect.x - 0.5 || far[1] > rect.right() + 0.5 || far[2] > rect.bottom() + 0.5
    })
}

/// Whether a text with a `max_width` sticks out of its place, because a word is longer. CSS can't say that without changing how wide the text is by
/// nature.
fn word_sticks_out(arena: &Arena) -> bool {
    arena.nodes.iter().enumerate().any(|(id, node)| {
        let style = &node.style;
        let frame = style.pad.start + style.pad.end + style.border.start + style.border.end;
        let in_row = node.parent.is_some_and(|parent| {
            let parent = arena.nodes[parent as usize].kind;
            matches!(parent, Some(NodeKind::Row | NodeKind::Flow))
        });
        node.kind == Some(NodeKind::Text)
            && !style.max_width.is_nan()
            && matches!(style.width, Extent::Auto | Extent::Hug)
            && !in_row
            && node.words.widths().least + frame > arena.rect(id as u32).width + 0.5
    })
}

/// Lays out a tree in one window after the other, and gives everything that has to be there as JSON. `gaps` is what a layer leaves free.
pub fn windows(arena: &Arena, sizes: &[Size], gaps: Size, rtl: bool, rng: &mut Rng) -> String {
    let mut out = String::from("[");
    let mut layout = Layout::new();
    for (i, window) in sizes.iter().enumerate() {
        // All but the first go through the incremental path.
        let room = Size::new(window.width - gaps.width, window.height - gaps.height);
        layout.update(arena, &[0], room, rtl);
        let mut seen = Seen {
            arena,
            rtl,
            scrolled: vec![Point::default(); arena.nodes.len()],
            boxes: String::new(),
            scrolls: String::new(),
        };
        let (mut skip, mut lower) = (false, false);
        for id in 0..arena.nodes.len() as u32 {
            if arena.nodes[id as usize].kind == Some(NodeKind::Scroll) {
                seen.scrolled[id as usize] = random_scroll(arena, id, rng, rtl);
                let [narrow, low] = is_cramped(arena, id);
                skip |= narrow || low || has_more(arena, id);
                lower |= low && lines_up(arena, id);
            }
        }
        if skip {
            seen.scrolled.fill(Point::default());
        }
        // A view that sticks may move even where nothing is scrolled.
        skip &= arena.nodes.iter().any(|n| n.style.sticky != Sticky::Off);
        skip |= lower || word_sticks_out(arena);
        seen.add(0, 0.0, 0.0, None);
        let _ = write!(
            out,
            "{}{{\"skip\":{skip},\"width\":{},\"height\":{},\"boxes\":[{}],\"scrolls\":[{}]}}",
            if i > 0 { "," } else { "" },
            window.width,
            window.height,
            seen.boxes.trim_end_matches(','),
            seen.scrolls.trim_end_matches(',')
        );
    }
    out.push(']');
    out
}
