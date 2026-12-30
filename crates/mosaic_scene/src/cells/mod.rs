//! Terminals: lengths in whole cells, and painting there.
//!
//! A terminal has no pixels, so [`Scene::paint`] is of no use to it. [`Scene::paint_cells`] goes through the same nodes
//! in the same order, and hands out what they mean instead of what they look like: a box with a border, letters, an icon
//! with a name. Whoever implements [`CellPainter`] decides which characters show that.
//!
//! Positions are the same everywhere else: every box is rounded to cells the way it is to pixels in a window, with
//! [`Grid`]. So are `Frame::damage` and `Frame::moves`, which are in px and end between cells at most where nothing is.

mod painter;

use std::rc::Rc;

use mosaic_abi::{Axis, Blend, Extent, Fit, NodeKind, Overflow, PropId};
use mosaic_layout::{Cell, LayoutStyle};
use mosaic_paint::IRect;
use mosaic_text::FontDb;

use crate::fill::{Filler, on_screen};
use crate::geometry::{Geometry, When, grown};
use crate::glyphs::QuickMap;
use crate::look::{Fill, Look};
use crate::node::{Content, Flags, NIL, Node};
use crate::picture::MIDDLE;
use crate::place::{Grid, Place, overlap};
use crate::sheet::Group;
use crate::text::{Block, TextNode};
use crate::{ImageRef, Paint, Scene, Str, Value, edit, input};

pub use painter::{
    CellPainter, CellsBar, CellsBox, CellsDrawing, CellsIcon, CellsLetter, CellsLines,
    CellsPicture, CellsText, CellsTint, Underline,
};

/// What rounding to cells takes away from a style, in px.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Meant {
    size: [f32; 2],
    /// Top, end, bottom, start.
    border: [f32; 4],
}

/// More rounded styles than this are only kept while they are used.
const MOST_STYLES: usize = 2048;

/// Layout styles in whole cells.
#[derive(Default)]
pub(crate) struct CellStyles {
    /// Rounded ones by the address of the one they are made of, with 1 added for columns, which round gaps differently,
    /// and 2 for text.
    fitted: QuickMap<usize, (Rc<LayoutStyle>, Rc<LayoutStyle>)>,
    /// Of nodes that lost something.
    meant: QuickMap<u32, Meant>,
}

impl CellStyles {
    /// The border of a node, which may have no room in its layout: top, end, bottom, start.
    pub fn lines(&self, ix: u32) -> [f32; 4] {
        self.meant.get(&ix).map_or([0.0; 4], |meant| meant.border)
    }
}

/// What positions are rounded to with these fonts.
pub(crate) fn grid(fonts: &FontDb) -> Grid {
    fonts.as_cells().map_or(Grid::default(), |cells| Grid {
        x: cells.width.clamp(1.0, 255.0) as u8,
        y: cells.height.clamp(1.0, 255.0) as u8,
    })
}

/// A style in whole cells. The lines above and below a box that is only as high as they are don't leave room for anything
/// in it, so they get none; the same for those at the sides. Words with a border of their own are a part of a line, too.
fn fitted(style: &LayoutStyle, kind: NodeKind, cell: Cell) -> LayoutStyle {
    let mut style = style.quantized(kind, cell);
    let full = |size: Extent, a: f32, b: f32| matches!(size, Extent::Px(v) if v <= a + b);
    let border = &mut style.border;
    if kind == NodeKind::Text || full(style.height, border.top, border.bottom) {
        (border.top, border.bottom) = (0.0, 0.0);
    }
    if full(style.width, border.start, border.end) {
        (border.start, border.end) = (0.0, 0.0);
    }
    style
}

fn meant(style: &LayoutStyle, cell: Cell) -> Meant {
    let size = |size: Extent, cell: f32| match size {
        Extent::Px(v) if v > 0.0 && v < cell => v,
        _ => 0.0,
    };
    let b = &style.border;
    Meant {
        size: [
            size(style.width, cell.width),
            size(style.height, cell.height),
        ],
        border: [b.top, b.end, b.bottom, b.start].map(|v| v.max(0.0)),
    }
}

fn row(grid: Grid, place: Place, top: f32) -> i32 {
    place.y.saturating_add(grid.round_y(place.rest_y + top)) / i32::from(grid.y)
}

/// The cells that a rectangle in px touches.
fn touched(r: IRect, grid: Grid) -> IRect {
    let (x, y) = (i32::from(grid.x), i32::from(grid.y));
    IRect {
        left: r.left.div_euclid(x),
        top: r.top.div_euclid(y),
        right: r.right.saturating_add(x - 1).div_euclid(x),
        bottom: r.bottom.saturating_add(y - 1).div_euclid(y),
    }
}

impl Scene {
    /// Whether the scene is that of a terminal.
    pub(crate) fn in_cells(&self) -> bool {
        self.grid.is_cells()
    }

    /// A layout style in whole cells, if that is how this scene is shown.
    pub(crate) fn fit_cells(&mut self, ix: u32, style: Rc<LayoutStyle>) -> Rc<LayoutStyle> {
        if !self.in_cells() {
            return style;
        }
        let cell = Cell {
            width: f32::from(self.grid.x),
            height: f32::from(self.grid.y),
        };
        let kind = self.nodes[ix].kind;
        let lost = meant(&style, cell);
        let before = match lost == Meant::default() {
            true => self.cells.meant.remove(&ix),
            false => self.cells.meant.insert(ix, lost),
        };
        let before = before.unwrap_or_default();
        let node = &self.nodes[ix];
        let own = node.base_layout();
        let is_in_thin = (self.cells.meant.get(&node.parent)).is_some_and(|m| m.size != [0.0; 2]);
        let is_new = (own.width, own.height) != (style.width, style.height);
        if before != lost || is_in_thin && is_new {
            self.mark_paint(ix, Flags::REPAINT);
        }
        if before.size != lost.size {
            // What fills it is as thin as it.
            for at in 0..self.nodes.children(ix).len() {
                self.mark_paint(self.nodes.children(ix)[at], Flags::REPAINT);
            }
        }
        let down =
            kind == NodeKind::Column || kind == NodeKind::Scroll && style.axis != Axis::Horizontal;
        let key = match kind {
            NodeKind::Text => 2,
            _ => usize::from(down),
        };
        let key = Rc::as_ptr(&style) as usize + key;
        let known = &mut self.cells.fitted;
        if let Some((_, fitted)) = known.get(&key) {
            return fitted.clone();
        }
        if known.len() >= MOST_STYLES {
            known.retain(|_, (from, _)| Rc::strong_count(from) > 1);
        }
        let fitted = Rc::new(fitted(&style, kind, cell));
        if known.len() < MOST_STYLES {
            known.insert(key, (style, fitted.clone()));
        }
        fitted
    }

    /// Goes through everything that can be seen in a part of the window of a terminal, back to front. The part is in
    /// px, as in [`Frame::damage`](crate::Frame::damage), and grows to whole cells. For a scene with
    /// [`FontDb::cells`]; otherwise nothing is painted.
    ///
    /// What the painter gets for a part is the same as for the whole window, apart from its clip.
    pub fn paint_cells(&self, out: &mut dyn CellPainter, area: IRect) {
        if !self.in_cells() {
            return;
        }
        let grid = self.grid;
        let window = self.window.pixels();
        let area = touched(area.intersect(&window), grid);
        let clip = IRect {
            left: area.left * i32::from(grid.x),
            top: area.top * i32::from(grid.y),
            right: area.right * i32::from(grid.x),
            bottom: area.bottom * i32::from(grid.y),
        };
        if clip.is_empty() {
            return;
        }
        let mut walk = CellWalk {
            scene: self,
            geometry: self.geometry(),
            out,
            clip,
            opacity: 1.0,
            at: self.root,
            pictured: input::pictured(self).unwrap_or(NIL),
            work: Vec::new(),
            sorted: Vec::new(),
        };
        walk.tree(self.root);
        let lifted = input::lifted(self);
        let layers = self.layers_in_order().filter(|&ix| Some(ix) != lifted);
        // What is carried is in front of all others.
        for ix in layers.chain(lifted) {
            walk.layer(ix, window);
        }
    }
}

/// Something left to do. The last one is next. See `paint::Step`.
enum Step {
    Children { list: Kids, inner: Place },
    End(End),
}

/// Children in a range, or some that were sorted by `z`, in `CellWalk::sorted`.
enum Kids {
    Of { parent: u32, from: u32, to: u32 },
    Sorted { from: u32, to: u32 },
}

/// How to get back to how things were before a node.
struct End {
    node: u32,
    around: Option<(CellsBox, Option<CellsLines>)>,
    edges: IRect,
    clip: IRect,
    opacity: f32,
    group: bool,
}

/// Hands out the nodes of a scene.
pub(crate) struct CellWalk<'a> {
    pub scene: &'a Scene,
    pub geometry: Geometry<'a>,
    pub out: &'a mut dyn CellPainter,
    /// What can be seen, in px.
    pub clip: IRect,
    pub opacity: f32,
    /// The node that is painted.
    at: u32,
    /// The view that is carried, if a picture of it stays in its old place, or [`NIL`].
    pictured: u32,
    work: Vec<Step>,
    sorted: Vec<u32>,
}

/// How letters look.
#[derive(Clone, Copy)]
pub(crate) struct Letters<'a> {
    pub color: u32,
    pub weight: u16,
    pub italic: bool,
    pub underline: Underline,
    pub strikethrough: bool,
    pub link: Option<&'a str>,
}

impl<'a> CellWalk<'a> {
    fn tree(&mut self, ix: u32) {
        self.node(ix, Place::corner(self.geometry.grid));
        while let Some(step) = self.work.pop() {
            match step {
                Step::Children { list, inner } => self.next(list, inner),
                Step::End(end) => self.end(&end),
            }
        }
    }

    /// Paints the first of some children, and leaves the others for later.
    fn next(&mut self, list: Kids, inner: Place) {
        let nodes = self.geometry.nodes;
        let (child, rest) = match list {
            Kids::Of { parent, from, to } => {
                let from = from + 1;
                let child = nodes.children(parent)[from as usize - 1];
                (child, (from < to).then_some(Kids::Of { parent, from, to }))
            }
            Kids::Sorted { from, to } => {
                let child = self.sorted[from as usize];
                let rest = (from + 1 < to).then_some(Kids::Sorted { from: from + 1, to });
                if rest.is_none() {
                    self.sorted.truncate(from as usize);
                }
                (child, rest)
            }
        };
        if let Some(list) = rest {
            self.work.push(Step::Children { list, inner });
        }
        if child == self.pictured {
            self.geometry.still = child;
            self.node(child, inner);
            self.geometry.still = NIL;
        } else if !nodes[child].is_apart() {
            self.node(child, inner);
        }
    }

    fn layer(&mut self, ix: u32, window: IRect) {
        if !self.geometry.is_shown(ix, When::Now) {
            return;
        }
        let node = &self.geometry.nodes[ix];
        self.at = ix;
        self.out.layer(ix.wrapping_add(1));
        if !node.look.scrim.is_clear() && node.layer().is_some_and(|l| l.modal) {
            let own = node.extra().map_or(1.0, |extra| extra.opacity);
            let area = CellsBox {
                opacity: own.clamp(0.0, 1.0),
                ..self.plain(window)
            };
            self.fill(&area, &node.look.scrim);
        }
        self.tree(ix);
    }

    /// Px that are at the edges of cells, as cells.
    pub fn cells(&self, r: IRect) -> IRect {
        let (x, y) = (
            i32::from(self.geometry.grid.x),
            i32::from(self.geometry.grid.y),
        );
        IRect {
            left: r.left.div_euclid(x),
            top: r.top.div_euclid(y),
            right: r.right.div_euclid(x),
            bottom: r.bottom.div_euclid(y),
        }
    }

    /// The cells that a rectangle in px touches.
    pub fn around(&self, r: IRect) -> IRect {
        touched(r, self.geometry.grid)
    }

    /// A box with nothing special about it.
    fn plain(&self, r: IRect) -> CellsBox {
        let edges = self.around(r);
        CellsBox {
            edges,
            exact: [edges.left, edges.top, edges.right, edges.bottom].map(|v| v as f32),
            meant: [0.0; 2],
            radii: [0.0; 4],
            blurs: false,
            leaf: false,
            lines: None,
            clip: self.cells(self.clip),
            opacity: self.opacity,
        }
    }

    fn fill(&mut self, area: &CellsBox, fill: &Fill) {
        match fill {
            Fill::Color(c) if c & 0xff == 0 => {}
            Fill::Color(c) => self.out.fill(area, &Paint::Solid(*c)),
            Fill::Paint(paint) => self.paint(area, paint),
        }
    }

    fn paint(&mut self, area: &CellsBox, paint: &Paint) {
        match paint {
            Paint::Layers(all) => all.iter().rev().for_each(|p| self.paint(area, p)),
            Paint::Picture(image) => {
                self.picture(*image, Fit::Cover, MIDDLE, area.radii, area.edges)
            }
            paint => self.out.fill(area, paint),
        }
    }

    fn picture(&mut self, image: ImageRef, fit: Fit, at: (f32, f32), radii: [f32; 4], area: IRect) {
        if let Some((image, picture)) = self.scene.pictures.shown(self.at, image)
            && !area.is_empty()
        {
            self.out.picture(&CellsPicture {
                image,
                picture,
                fit,
                at,
                radii,
                area,
                clip: self.cells(self.clip),
                opacity: self.opacity,
            });
        }
    }

    /// Paints a node, except for its children, for which it leaves steps to do.
    fn node(&mut self, ix: u32, from: Place) {
        let geometry = self.geometry;
        let node = &geometry.nodes[ix];
        if !geometry.is_shown(ix, When::Now) || node.kind == NodeKind::Span {
            return;
        }
        self.at = ix;
        let look: &Look = geometry.look(ix, When::Now);
        let pose = geometry.pose(ix, When::Now);
        let rect = node.rect();
        let (place, edges) = geometry.step(from, rect, pose.offset);
        let ink = grown(edges, node.over, geometry.scale);
        if !overlap(&ink, &self.clip) || pose.opacity <= 0.0 {
            return;
        }
        let mut end = End {
            node: ix,
            around: None,
            edges,
            clip: self.clip,
            opacity: self.opacity,
            group: false,
        };
        if pose.opacity < 1.0 || look.blend != Blend::Normal {
            let is_one = node.children.as_slice().is_empty() || node.kind == NodeKind::Text;
            if is_one && look.blend == Blend::Normal {
                self.opacity *= pose.opacity;
            } else {
                let area = self.around(ink).intersect(&self.cells(self.clip));
                let opacity = pose.opacity * self.opacity;
                self.out.open(area, opacity, look.blend);
                self.opacity = 1.0;
                end.group = true;
            }
        }
        let has_ring = node.has_ring();
        let has_line = look.border_colors.iter().any(|color| color & 0xff != 0);
        let has_look = has_ring || !look.background.is_clear() || has_line;
        if has_look && !edges.is_empty() {
            let meant = self.meant(ix, node);
            let lines = self.lines(node, &meant);
            let (left, top) = (
                (place.x as f32 + place.rest_x) / f32::from(geometry.grid.x),
                (place.y as f32 + place.rest_y) / f32::from(geometry.grid.y),
            );
            let area = CellsBox {
                exact: [
                    left,
                    top,
                    left + rect.width / f32::from(geometry.grid.x),
                    top + rect.height / f32::from(geometry.grid.y),
                ],
                meant: meant.size,
                radii: self.corners(look, node.is_rtl()),
                blurs: look.backdrop_blur > 0.0,
                leaf: geometry.nodes.is_bar(ix),
                lines: lines.filter(CellsLines::is_seen),
                ..self.plain(edges)
            };
            self.fill(&area, &look.background);
            if let Some(lines) = &area.lines {
                self.out.border(&area, lines);
            }
            if has_ring {
                end.around = Some((area, lines));
            }
        }
        if node.clips() {
            let inside = geometry.inside(node, edges);
            self.clip = self.clip.intersect(&inside);
        }
        if !self.clip.is_empty() {
            self.content(ix, node, place, edges);
        }
        self.children(ix, node, place, end);
    }

    /// What the sizes and the border of a node mean. What fills something thin is as thin, such as the part of a bar that is
    /// done.
    fn meant(&self, ix: u32, node: &Node) -> Meant {
        let of = |ix: u32| {
            let known = self.scene.cells.meant.get(&ix).copied();
            let mut known = known.unwrap_or_default();
            // A least size can make it larger than it says.
            let (rect, grid) = (self.geometry.nodes[ix].rect(), self.geometry.grid);
            for (size, (is, cell)) in known
                .size
                .iter_mut()
                .zip([(rect.width, grid.x), (rect.height, grid.y)])
            {
                if is > f32::from(cell) {
                    *size = 0.0;
                }
            }
            known
        };
        let mut meant = of(ix);
        if node.parent != NIL && !node.kind.is_laid_out_alone() {
            let around = of(node.parent).size;
            let sizes = [node.layout.width, node.layout.height];
            for ((size, around), own) in meant.size.iter_mut().zip(around).zip(sizes) {
                match own {
                    Extent::Ratio(part) if *size == 0.0 => *size = around * part.clamp(0.0, 1.0),
                    Extent::Fill(_) if *size == 0.0 => *size = around,
                    _ => {}
                }
            }
        }
        meant
    }

    fn corners(&self, look: &Look, rtl: bool) -> [f32; 4] {
        let [ts, te, be, bs] = look.radii;
        if rtl {
            [te, ts, bs, be]
        } else {
            [ts, te, be, bs]
        }
    }

    fn lines(&self, node: &Node, meant: &Meant) -> Option<CellsLines> {
        if meant.border == [0.0; 4] {
            return None;
        }
        let rtl = node.is_rtl();
        Some(CellsLines {
            widths: on_screen(meant.border, rtl),
            room: self.geometry.borders(node).map(|v| v > 0.0),
            colors: on_screen(node.look.border_colors, rtl),
            styles: on_screen(node.look.border_styles, rtl),
        })
    }

    /// Paints what only some kinds of nodes have.
    fn content(&mut self, ix: u32, node: &'a Node, place: Place, edges: IRect) {
        match &node.content {
            Content::Text(text) => self.text(ix, node, text, place),
            Content::Input(input) => edit::paint_cells(self, node, input, place, edges),
            Content::Image(image) => {
                let (_, area) = self.content_box(node, place);
                // Something very small still has a cell, unless there is none for the node.
                let area = area.intersect(&edges);
                self.picture(
                    image.source,
                    image.fit,
                    node.picture_at(),
                    self.corners(&node.look, node.is_rtl()),
                    self.cells(area),
                );
            }
            Content::Icon(icon) => {
                let (at, area) = self.content_box(node, place);
                let [_, right, _, left] = self.geometry.insets(node);
                let width = (node.full_rect().width - left - right).max(0.0);
                let area = self.cells(area.intersect(&edges));
                if area.is_empty() {
                    return;
                }
                let start = at.x as f32 + at.rest_x;
                self.out.icon(&CellsIcon {
                    name: &icon.icon.name,
                    mirrored: icon.mirrored,
                    area,
                    exact: [start, start + width].map(|x| x / f32::from(self.geometry.grid.x)),
                    clip: self.cells(self.clip),
                    opacity: self.opacity,
                    color: node.inherited.color,
                    turn: node.look.rotate + node.extra().map_or(0.0, |extra| extra.rotate),
                });
            }
            Content::Canvas(drawing) => {
                let (at, area) = self.content_box(node, place);
                let fonts = self.scene.fonts.borrow();
                self.out.drawing(&mut CellsDrawing {
                    drawing,
                    at,
                    filler: Filler {
                        pictures: &self.scene.pictures,
                        node: self.at,
                        scale: 1.0,
                        opacity: self.opacity,
                    },
                    fonts: &fonts,
                    grid: self.geometry.grid,
                    area: touched(area, self.geometry.grid),
                    clip: touched(self.clip, self.geometry.grid),
                });
            }
            _ => {}
        }
    }

    /// Where the content of a node starts, and its box without padding and border.
    pub fn content_box(&self, node: &Node, place: Place) -> (Place, IRect) {
        let [top, right, bottom, mut left] = self.geometry.insets(node);
        let rect = node.full_rect();
        let (width, height) = (
            (rect.width - left - right).max(0.0),
            (rect.height - top - bottom).max(0.0),
        );
        left += rect.x - node.rect().x;
        (
            place.step(left, top),
            place.edges(left, top, left + width, top + height),
        )
    }

    fn text(&mut self, ix: u32, node: &'a Node, text: &'a TextNode, place: Place) {
        let nodes = self.geometry.nodes;
        let (at, inside) = self.content_box(node, place);
        let link = self.link(ix);
        let line = |on| match on {
            true => Underline::Single,
            false => Underline::None,
        };
        let own = Letters {
            color: node.inherited.color,
            weight: node.inherited.text.weight,
            italic: node.inherited.text.italic,
            underline: line(text.underline),
            strikethrough: text.strikethrough,
            link: link.as_deref(),
        };
        let mut looks = Vec::new();
        for &child in node.children.for_layout() {
            let inner = &nodes[child];
            if let Content::Span(span) = &inner.content {
                looks.push((
                    self.link(child),
                    Letters {
                        color: inner.inherited.color,
                        weight: inner.inherited.text.weight,
                        italic: inner.inherited.text.italic,
                        underline: line(text.underline || span.underline),
                        strikethrough: text.strikethrough || span.strikethrough,
                        link: None,
                    },
                ));
            }
        }
        let before = self.clip;
        if text.overflow == Overflow::Clip {
            self.clip = self.clip.intersect(&inside);
        }
        self.settle(&text.block, node);
        self.behind_spans(node, text, at);
        if text.selected.0 < text.selected.1 {
            let range = text.selected.0 as usize..text.selected.1 as usize;
            // Spaces at the end of a line can go on beyond what the text covers.
            let [left, top, right, bottom] = text.block.extent();
            let clip = self.clip;
            self.clip = clip.intersect(&at.edges(left, top, right, bottom));
            self.select(&text.block, range, at, edit::selected_color(node));
            self.clip = clip;
        }
        self.block(&text.block, at, |span| match looks.get(span) {
            Some((link, look)) => Letters {
                link: link.as_deref().or(own.link),
                ..*look
            },
            None => own,
        });
        self.clip = before;
    }

    /// Fills what is behind the letters of the spans of a text, for each line by itself.
    fn behind_spans(&mut self, node: &'a Node, text: &TextNode, at: Place) {
        let nodes = self.geometry.nodes;
        let spans = node.children.for_layout().iter().map(|&ix| &nodes[ix]);
        let spans: Vec<&Node> = spans.filter(|n| n.kind == NodeKind::Span).collect();
        if spans.iter().all(|n| n.look.background.is_clear()) {
            return;
        }
        let paragraph = text.block.paragraph.borrow();
        for (n, line) in paragraph.lines().iter().enumerate() {
            for (span, x, width, _) in paragraph.stretches(n) {
                let Some(span) = spans.get(span).filter(|_| width > 0.0) else {
                    continue;
                };
                let area = at.edges(x, line.top(), x + width, line.top() + line.height());
                if overlap(&area, &self.clip) {
                    let edges = self.cells(area);
                    let area = CellsBox {
                        edges,
                        exact: [edges.left, edges.top, edges.right, edges.bottom].map(|v| v as f32),
                        ..self.plain(area)
                    };
                    self.fill(&area, &span.look.background);
                }
            }
        }
    }

    /// Where a text leads.
    fn link(&self, ix: u32) -> Option<Str> {
        let stack = self.scene.sheets.stack(self.geometry.nodes[ix].stack);
        let mut entries = stack.entries(Group::of(PropId::Href)).iter();
        if !entries.any(|e| e.prop == PropId::Href) {
            return None;
        }
        match self.scene.value(ix, PropId::Href) {
            Value::Str(to) if !to.is_empty() => Some(to),
            _ => None,
        }
    }

    /// Makes sure that the lines of a paragraph are those for its node.
    pub fn settle(&self, block: &Block, node: &Node) {
        let [_, right, _, left] = self.geometry.insets(node);
        let width = node.full_rect().width;
        block.settle(&mut self.scene.fonts.borrow_mut(), width - left - right);
    }

    /// Marks a part of a paragraph.
    pub fn select(&mut self, block: &Block, range: std::ops::Range<usize>, at: Place, color: u32) {
        for r in block.paragraph.borrow().selection(range) {
            let area = at.edges(r.x, r.y, r.right(), r.bottom());
            if overlap(&area, &self.clip) {
                self.out.tint(&CellsTint {
                    area: self.cells(area),
                    clip: self.cells(self.clip),
                    color,
                    opacity: self.opacity,
                });
            }
        }
    }

    /// Writes a paragraph whose lines start at a place.
    pub fn block<'b>(&mut self, block: &Block, at: Place, look: impl Fn(usize) -> Letters<'b>) {
        let grid = self.geometry.grid;
        let paragraph = block.paragraph.borrow();
        let lines = paragraph.lines();
        let y = |v: f32| v + at.rest_y + at.y as f32;
        let height = f32::from(grid.y);
        let above =
            |l: &mosaic_text::Line| y(l.top() + l.height()) + height <= self.clip.top as f32;
        let not_below = |l: &mosaic_text::Line| y(l.top()) - height < self.clip.bottom as f32;
        let visible = lines.partition_point(above)..lines.partition_point(not_below);
        let clip = self.cells(self.clip);
        for n in visible {
            let row = row(grid, at, lines[n].top());
            if row < clip.top || row >= clip.bottom {
                continue;
            }
            for run in paragraph.runs(n) {
                let look = look(run.span);
                if look.color & 0xff == 0 {
                    continue;
                }
                self.out.text(&CellsText {
                    run: &run,
                    left: (at.x.div_euclid(i32::from(grid.x)), at.rest_x),
                    cell: f32::from(grid.x),
                    row,
                    clip,
                    opacity: self.opacity,
                    color: look.color,
                    weight: look.weight,
                    italic: look.italic,
                    underline: look.underline,
                    strikethrough: look.strikethrough,
                    link: look.link,
                });
            }
        }
    }

    /// Leaves steps for the children and for what comes after them.
    fn children(&mut self, ix: u32, node: &Node, place: Place, end: End) {
        let list = node.children.as_slice();
        let inside = !list.is_empty() && node.kind != NodeKind::Text;
        let busy = end.group
            || end.around.is_some()
            || end.clip != self.clip
            || end.opacity != self.opacity
            || node.kind == NodeKind::Scroll;
        if busy {
            self.work.push(Step::End(end));
        }
        if !inside || self.clip.is_empty() {
            return;
        }
        let inner = self.geometry.inner(ix, place, When::Now);
        let list = if node.has(Flags::HAS_Z) {
            let from = self.sorted.len();
            let (nodes, pictured) = (self.geometry.nodes, self.pictured);
            self.sorted
                .extend((list.iter()).filter(|&&ix| !nodes[ix].is_apart() || ix == pictured));
            nodes.sort_by_z(&mut self.sorted[from..]);
            let to = self.sorted.len();
            (from < to).then_some(Kids::Sorted {
                from: from as u32,
                to: to as u32,
            })
        } else {
            let (from, to) = self.geometry.visible(node, inner, &self.clip);
            (from < to).then_some(Kids::Of {
                parent: ix,
                from,
                to,
            })
        };
        if let Some(list) = list {
            self.work.push(Step::Children { list, inner });
        }
    }

    /// What comes after the children of a node.
    fn end(&mut self, end: &End) {
        let node = &self.geometry.nodes[end.node];
        if node.kind == NodeKind::Scroll && !self.clip.is_empty() {
            input::bars_in_cells(self, node, end.edges);
        }
        self.clip = end.clip;
        if let Some((area, lines)) = &end.around {
            let area = CellsBox {
                clip: self.cells(end.clip),
                ..*area
            };
            self.out
                .focus(&area, lines.as_ref(), node.inherited.focus_ring);
        }
        if end.group {
            self.out.close();
        }
        self.opacity = end.opacity;
    }
}
