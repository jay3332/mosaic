//! Terminals: lengths in whole cells, and painting there.
//!
//! A terminal has no pixels, so [`Scene::paint`] is of no use to it. [`Scene::paint_cells`] goes through the same nodes
//! in the same order, and hands out what they mean instead of what they look like: a box with a border, letters, an icon
//! with a name. Whoever implements [`CellPainter`] decides which characters show that.
//!
//! Positions are the same everywhere else: every box is rounded to cells the way it is to pixels in a window, with
//! [`Grid`]. So are `Frame::damage` and `Frame::moves`, which are in px and end between cells at most where nothing is.

use std::rc::Rc;

use mosaic_abi::{Axis, Extent, Fit, LineStyle, NodeKind, Overflow, PropId};
use mosaic_layout::{Cell, LayoutStyle};
use mosaic_paint::{IRect, Painter};
use mosaic_text::{FontDb, GlyphRun};

use crate::canvas::{Drawing, Replay};
use crate::fill::Filler;
use crate::geometry::{Geometry, When, grown};
use crate::glyphs::{Glyphs, QuickMap};
use crate::look::{Fill, Look};
use crate::node::{Content, Flags, Node};
use crate::place::{Grid, Place, overlap};
use crate::sheet::Group;
use crate::text::{Block, TextNode};
use crate::{ImageRef, Paint, Picture, Scene, Str, Value, edit, input};

/// What a terminal is given to paint, back to front. Rectangles are in cells, from the top left corner of the window.
/// Nothing outside of a `clip` may be painted.
pub trait CellPainter {
    /// A layer begins, which has nothing to do with what is behind it. The number tells it from others.
    fn layer(&mut self, number: u32);
    /// What follows is put together first and then shown with an opacity, until [`close`](Self::close).
    fn open(&mut self, area: IRect, opacity: f32);
    /// Ends what the last [`open`](Self::open) began.
    fn close(&mut self);
    /// Fills a box. Never with a picture or several layers.
    fn fill(&mut self, area: &CellsBox, paint: &Paint);
    /// Draws the lines around a box.
    fn border(&mut self, area: &CellsBox, lines: &CellsLines);
    /// Shows that a box has the keyboard focus, after everything in it was painted. `lines` is its border.
    fn focus(&mut self, area: &CellsBox, lines: Option<&CellsLines>, color: u32);
    /// Marks letters that are painted next, as selected ones.
    fn tint(&mut self, tint: &CellsTint);
    /// Writes letters.
    fn text(&mut self, text: &CellsText<'_>);
    /// Shows an icon.
    fn icon(&mut self, icon: &CellsIcon<'_>);
    /// Shows a picture.
    fn picture(&mut self, picture: &CellsPicture<'_>);
    /// Shows a drawing.
    fn drawing(&mut self, drawing: &mut CellsDrawing<'_>);
    /// Shows where a scroll is, over its content.
    fn bar(&mut self, bar: &CellsBar);
}

/// A box in cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellsBox {
    /// Its cells.
    pub edges: IRect,
    /// Its edges without rounding: left, top, right, bottom. They are between cells where a size is a part of another.
    pub exact: [f32; 4],
    /// Its width and height in px as the program wants them, where that is less than a cell. 0 otherwise.
    pub meant: [f32; 2],
    /// How round its corners are, in px: top left, top right, bottom right, bottom left.
    pub radii: [f32; 4],
    /// What is behind it can't be read, only its color seen.
    pub blurs: bool,
    /// Nothing is inside, so it can be shown with parts of cells: a bar of a chart, say.
    pub leaf: bool,
    /// Its border, if that can be seen. [`CellPainter::border`] gets it next.
    pub lines: Option<CellsLines>,
    /// The cells that can be painted.
    pub clip: IRect,
    /// Times every color's opacity.
    pub opacity: f32,
}

/// The border of a box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellsLines {
    /// Thickness in px as the program wants it: top, right, bottom, left.
    pub widths: [f32; 4],
    /// Which of them have cells of their own. A box that is one line high has no room for those above and below it.
    pub room: [bool; 4],
    /// `0xRRGGBBAA`
    pub color: u32,
    /// Dashes.
    pub style: LineStyle,
}

/// A color over some cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellsTint {
    /// Which.
    pub area: IRect,
    /// The cells that can be painted.
    pub clip: IRect,
    /// `0xRRGGBBAA`
    pub color: u32,
    /// Times that of the color.
    pub opacity: f32,
}

/// A line under letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Underline {
    /// None.
    #[default]
    None,
    /// One.
    Single,
    /// Marks the part of what an input method composes that it is at.
    Strong,
}

/// Letters of one look next to each other on a line.
#[derive(Debug)]
pub struct CellsText<'a> {
    run: &'a GlyphRun<'a>,
    /// Where its paragraph starts: a cell, and the rest in px.
    left: (i32, f32),
    cell: f32,
    /// The line it is on.
    pub row: i32,
    /// The cells that can be painted.
    pub clip: IRect,
    /// Times that of the color.
    pub opacity: f32,
    /// `0xRRGGBBAA`
    pub color: u32,
    /// 100 to 900.
    pub weight: u16,
    /// Slanted.
    pub italic: bool,
    /// A line under it.
    pub underline: Underline,
    /// A line through it.
    pub strikethrough: bool,
    /// Where it leads.
    pub link: Option<&'a str>,
}

/// A character in a cell of a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellsLetter {
    /// The cell, or the first of two.
    pub column: i32,
    /// The character.
    pub letter: char,
    /// It goes into the same place as the one before it: an accent, or a part of an emoji.
    pub joined: bool,
    /// It takes two cells. The same for all that are joined.
    pub wide: bool,
}

impl CellsText<'_> {
    /// The characters from left to right, spaces too.
    pub fn letters(&self) -> impl Iterator<Item = CellsLetter> + '_ {
        let mut glyphs = self.run.glyphs();
        let mut ahead = glyphs.next();
        let mut last: Option<CellsLetter> = None;
        let mut at = f32::NAN;
        std::iter::from_fn(move || {
            let glyph = ahead?;
            ahead = glyphs.next();
            let letter = char::from_u32(glyph.id).unwrap_or('\u{FFFD}');
            let next = match last {
                // Those of one cluster have the same position, without any rounding.
                Some(last) if glyph.x == at => CellsLetter {
                    letter,
                    joined: true,
                    ..last
                },
                _ => CellsLetter {
                    column: self.column(glyph.x),
                    letter,
                    joined: false,
                    // Spaces of justified text can have any width.
                    wide: !letter.is_whitespace()
                        && self.end_after(glyph.x, &glyphs, ahead) - glyph.x > 1.5 * self.cell,
                },
            };
            at = glyph.x;
            last = Some(next);
            last
        })
    }

    fn column(&self, x: f32) -> i32 {
        let (left, rest) = self.left;
        // Halves go to the right, like everywhere, also after a little rounding.
        let column = ((rest + x) / self.cell + 0.5 + 1.0 / 64.0).floor();
        left.saturating_add(column as i32)
    }

    /// Where the cluster at a position ends: where the next one starts, or the run ends.
    fn end_after(
        &self,
        x: f32,
        glyphs: &mosaic_text::Glyphs<'_>,
        ahead: Option<mosaic_text::PlacedGlyph>,
    ) -> f32 {
        match ahead {
            Some(next) if next.x != x => next.x,
            Some(_) => {
                let next = glyphs.clone().find(|next| next.x != x);
                next.map_or(self.run.x + self.run.width, |next| next.x)
            }
            None => self.run.x + self.run.width,
        }
    }
}

/// An icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellsIcon<'a> {
    /// The name it has in the source.
    pub name: &'a str,
    /// The cells it has.
    pub area: IRect,
    /// The cells that can be painted.
    pub clip: IRect,
    /// Times that of the color.
    pub opacity: f32,
    /// `0xRRGGBBAA`
    pub color: u32,
    /// How far it is turned, in degrees.
    pub turn: f32,
}

/// A picture.
#[derive(Clone, Copy, Debug)]
pub struct CellsPicture<'a> {
    /// Its number.
    pub image: ImageRef,
    /// Its pixels.
    pub picture: &'a Picture,
    /// How it fills its cells.
    pub fit: Fit,
    /// How round the corners of its cells are, in px: top left, top right, bottom right, bottom left.
    pub radii: [f32; 4],
    /// The cells it has.
    pub area: IRect,
    /// The cells that can be painted.
    pub clip: IRect,
    /// Of all of it.
    pub opacity: f32,
}

impl CellsPicture<'_> {
    /// Where all of the picture goes, in the unit in which the size of a cell is given, from the corner of the window.
    /// What is outside of `area` is cut off.
    pub fn place(&self, cell: (f32, f32)) -> mosaic_paint::Rect {
        let area = mosaic_paint::Rect::new(
            self.area.left as f32 * cell.0,
            self.area.top as f32 * cell.1,
            (self.area.right - self.area.left) as f32 * cell.0,
            (self.area.bottom - self.area.top) as f32 * cell.1,
        );
        crate::picture::fitted(self.fit, self.picture.size, &area, 1.0)
    }
}

/// What a `draw` has painted.
pub struct CellsDrawing<'a> {
    drawing: &'a Drawing,
    at: Place,
    filler: Filler<'a>,
    fonts: &'a FontDb,
    grid: Grid,
    /// The cells it has. It may paint outside of them.
    pub area: IRect,
    /// The cells that can be painted.
    pub clip: IRect,
}

impl CellsDrawing<'_> {
    /// Repeats it: shapes on a painter whose coordinates are px of the window, and letters one line at a time.
    pub fn paint(&mut self, painter: &mut dyn Painter, letters: &mut dyn FnMut(&CellsText<'_>)) {
        let mut replay = Replay {
            painter,
            db: self.fonts,
            glyphs: &mut Glyphs::default(),
            filler: self.filler,
            turned: false,
            letters: Some(&mut |paragraph, place, color| {
                for (n, line) in paragraph.lines().iter().enumerate() {
                    for run in paragraph.runs(n) {
                        letters(&CellsText {
                            run: &run,
                            left: (place.x / i32::from(self.grid.x), place.rest_x),
                            cell: f32::from(self.grid.x),
                            row: row(self.grid, place, line.top()),
                            clip: self.clip,
                            opacity: self.filler.opacity,
                            color,
                            weight: 400,
                            italic: false,
                            underline: Underline::None,
                            strikethrough: false,
                            link: None,
                        });
                    }
                }
            }),
        };
        replay.draw(self.drawing, self.at);
    }
}

/// Where a scroll is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellsBar {
    /// Everything that is visible of the content.
    pub area: IRect,
    /// Where the bar starts and ends along its edge, in cells from the corner of the window.
    pub from: f32,
    /// See `from`.
    pub to: f32,
    /// At the bottom instead of at the end.
    pub sideways: bool,
    /// Lines start at the right, so the bar is at the left.
    pub rtl: bool,
    /// The pointer is there.
    pub wide: bool,
    /// The cells that can be painted.
    pub clip: IRect,
    /// How much of it can be seen, from 0 to 1.
    pub opacity: f32,
    /// `0xRRGGBBAA`
    pub color: u32,
}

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
        self.grid != Grid::default()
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
        if before.unwrap_or_default() != lost {
            self.mark_paint(ix, Flags::REPAINT);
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
            work: Vec::new(),
            sorted: Vec::new(),
        };
        walk.tree(self.root);
        for ix in self.layers_in_order() {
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
        if !nodes[child].is_layer() {
            self.node(child, inner);
        }
    }

    fn layer(&mut self, ix: u32, window: IRect) {
        if !self.geometry.is_shown(ix, When::Now) {
            return;
        }
        let node = &self.geometry.nodes[ix];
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
            Paint::Picture(image) => self.picture(*image, Fit::Cover, area.radii, area.edges),
            paint => self.out.fill(area, paint),
        }
    }

    fn picture(&mut self, image: ImageRef, fit: Fit, radii: [f32; 4], area: IRect) {
        if let Some(picture) = self.scene.pictures.get(image) {
            self.out.picture(&CellsPicture {
                image,
                picture,
                fit,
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
        let look: &Look = &node.look;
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
        if pose.opacity < 1.0 {
            if node.children.as_slice().is_empty() || node.kind == NodeKind::Text {
                self.opacity *= pose.opacity;
            } else {
                let area = self.around(ink).intersect(&self.cells(self.clip));
                self.out.open(area, pose.opacity * self.opacity);
                self.opacity = 1.0;
                end.group = true;
            }
        }
        let has_ring = node.has_ring();
        let has_look = has_ring || !look.background.is_clear() || look.border_color & 0xff != 0;
        if has_look && !edges.is_empty() {
            let meant = self.scene.cells.meant.get(&ix).copied();
            let meant = meant.unwrap_or_default();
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
                radii: self.corners(look),
                blurs: look.backdrop_blur > 0.0,
                leaf: node.is_bar(),
                lines: lines.filter(|lines| lines.color & 0xff != 0),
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
            let inside = geometry.inside(&node.layout, edges);
            self.clip = self.clip.intersect(&inside);
        }
        if !self.clip.is_empty() {
            self.content(ix, node, place, edges, pose.rotate);
        }
        self.children(ix, node, place, end);
    }

    fn corners(&self, look: &Look) -> [f32; 4] {
        let [ts, te, be, bs] = look.radii;
        if self.geometry.rtl {
            [te, ts, bs, be]
        } else {
            [ts, te, be, bs]
        }
    }

    fn lines(&self, node: &Node, meant: &Meant) -> Option<CellsLines> {
        let [top, end, bottom, start] = meant.border;
        if meant.border == [0.0; 4] {
            return None;
        }
        let (left, right) = if self.geometry.rtl {
            (end, start)
        } else {
            (start, end)
        };
        Some(CellsLines {
            widths: [top, right, bottom, left],
            room: self.geometry.borders(&node.layout).map(|v| v > 0.0),
            color: node.look.border_color,
            style: node.look.border_style,
        })
    }

    /// Paints what only some kinds of nodes have.
    fn content(&mut self, ix: u32, node: &'a Node, place: Place, edges: IRect, turn: f32) {
        match &node.content {
            Content::Text(text) => self.text(ix, node, text, place),
            Content::Input(input) => edit::paint_cells(self, node, input, place, edges),
            Content::Image(image) => {
                let (_, area) = self.content_box(node, place);
                self.picture(
                    image.source,
                    image.fit,
                    self.corners(&node.look),
                    self.cells(area),
                );
            }
            Content::Icon(icon) => {
                let (_, area) = self.content_box(node, place);
                self.out.icon(&CellsIcon {
                    name: &icon.icon.name,
                    area: self.cells(area),
                    clip: self.cells(self.clip),
                    opacity: self.opacity,
                    color: node.inherited.color,
                    turn,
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
        let [top, right, bottom, mut left] = self.geometry.insets(&node.layout);
        let rect = node.full_rect(self.geometry.rtl);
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
        if text.selected.0 < text.selected.1 {
            let range = text.selected.0 as usize..text.selected.1 as usize;
            self.select(&text.block, range, at, edit::selected_color(node));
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

    /// Where a text leads.
    fn link(&self, ix: u32) -> Option<Str> {
        let stack = &self.scene.sheets.stacks[self.geometry.nodes[ix].stack as usize];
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
        let [_, right, _, left] = self.geometry.insets(&node.layout);
        let width = node.full_rect(self.geometry.rtl).width;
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
            let nodes = self.geometry.nodes;
            self.sorted
                .extend(list.iter().filter(|&&ix| !nodes[ix].is_layer()));
            self.sorted[from..].sort_by_key(|&ix| nodes[ix].look.z);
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
