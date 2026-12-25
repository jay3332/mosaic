//! What a terminal gets to paint.

use mosaic_abi::{Blend, Fit, LineStyle};
use mosaic_paint::{IRect, Painter};
use mosaic_text::{FontDb, GlyphRun};

use super::row;
use crate::canvas::{Drawing, Replay};
use crate::fill::Filler;
use crate::glyphs::Glyphs;
use crate::place::{Grid, Place, round_cells};
use crate::{ImageRef, Paint, Picture};

/// What a terminal is given to paint, back to front. Rectangles are in cells, from the top left corner of the window.
/// Nothing outside of a `clip` may be painted.
pub trait CellPainter {
    /// A layer begins, which has nothing to do with what is behind it. The number tells it from others.
    fn layer(&mut self, number: u32);
    /// What follows is put together first, until [`close`](Self::close). Then it is shown with an opacity, and combined with
    /// what is behind it as `blend` says.
    fn open(&mut self, area: IRect, opacity: f32, blend: Blend);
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
    /// Its width and height in px as the program wants them, where that is less than a cell. 0 otherwise. What fills
    /// something thin is as thin as that.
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
    /// `0xRRGGBBAA` for each of them.
    pub colors: [u32; 4],
    /// Dashes of each of them.
    pub styles: [LineStyle; 4],
}

impl CellsLines {
    /// Whether any of them has a color.
    pub fn is_seen(&self) -> bool {
        let sides = self.widths.iter().zip(self.colors);
        sides.into_iter().any(|(w, c)| *w > 0.0 && c & 0xff != 0)
    }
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
    pub(super) run: &'a GlyphRun<'a>,
    /// Where its paragraph starts: a cell, and the rest in px.
    pub(super) left: (i32, f32),
    pub(super) cell: f32,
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
    /// The characters from left to right, spaces too, except for those that hang past the end of the line.
    pub fn letters(&self) -> impl Iterator<Item = CellsLetter> + '_ {
        let mut glyphs = self.run.glyphs();
        let mut ahead = glyphs.next();
        let mut last: Option<CellsLetter> = None;
        let mut at = f32::NAN;
        let half = self.cell * 0.5;
        let (from, width) = self.run.ink;
        let line = from - half..from + width - half;
        std::iter::from_fn(move || {
            let (glyph, letter) = loop {
                let glyph = ahead?;
                ahead = glyphs.next();
                let letter = char::from_u32(glyph.id).unwrap_or('\u{FFFD}');
                if line.contains(&glyph.x) || !letter.is_whitespace() {
                    break (glyph, letter);
                }
            };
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
        left.saturating_add(round_cells((rest + x) / self.cell))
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
    /// It is shown the other way round.
    pub mirrored: bool,
    /// The cells it has.
    pub area: IRect,
    /// Where it starts and ends from the left, in cells. It can be between them, where something as wide as the icon isn't
    /// in the middle of something else, but a single character is.
    pub exact: [f32; 2],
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
    /// Which point of it lies on the same point of its cells, as parts of the width and height from the left and top.
    pub at: (f32, f32),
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
        crate::picture::fitted(self.fit, self.at, self.picture.size, &area, 1.0)
    }
}

/// What a `draw` has painted.
pub struct CellsDrawing<'a> {
    pub(super) drawing: &'a Drawing,
    pub(super) at: Place,
    pub(super) filler: Filler<'a>,
    pub(super) fonts: &'a FontDb,
    pub(super) grid: Grid,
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
