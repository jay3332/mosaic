//! Pictures: as they are where the terminal can show them, otherwise two colors per cell, one above the other.

use mosaic_paint::{IRect, Painter, Pixmap, Rect, Renderer};
use mosaic_scene::CellsPicture;

use super::{Drawer, common};
use crate::caps::Graphics;
use crate::color::{OWN, mix};
use crate::grid::{Cell, Grid, attr, text};

/// Rows and columns that Kitty can number.
const MOST: i32 = 297;

/// What a cell with a part of a picture refers to.
pub(crate) struct Shown {
    /// The picture, and where all of it goes relative to its first cell, in 1/8 px.
    key: (u64, [i32; 4]),
    pub columns: i32,
    pub rows: i32,
    /// Its pixels on the screen.
    pub pixels: Pixmap,
    /// The terminal has it.
    pub sent: bool,
}

/// Pictures by their numbers.
pub(crate) struct Pictures {
    pub kind: Graphics,
    /// Pixels of a cell on the screen.
    pub cell: (i32, i32),
    pub shown: Vec<Shown>,
    /// Numbers that stand for something else now.
    pub changed: Vec<u8>,
    renderer: Option<Renderer>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self {
            kind: Graphics::None,
            cell: (8, 16),
            shown: Vec::new(),
            changed: Vec::new(),
            renderer: None,
        }
    }
}

impl Pictures {
    /// The number of a picture that fills some cells, which it gets now if it is new.
    fn number(&mut self, grid: &Grid, picture: &CellsPicture<'_>) -> Option<u8> {
        let area = picture.area;
        let (columns, rows) = (area.right - area.left, area.bottom - area.top);
        let (width, height) = self.cell;
        if columns > MOST || rows > MOST || width <= 0 || height <= 0 {
            return None;
        }
        let place = picture.place((width as f32, height as f32));
        let origin = (area.left * width, area.top * height);
        let place = Rect::new(
            place.left - origin.0 as f32,
            place.top - origin.1 as f32,
            place.width(),
            place.height(),
        );
        let near = [place.left, place.top, place.width(), place.height()];
        let key = (picture.picture.image.id(), near.map(|v| (v * 8.0).round() as i32));
        let is_same = |s: &Shown| s.key == key && s.columns == columns && s.rows == rows;
        if let Some(at) = self.shown.iter().position(is_same) {
            return Some(at as u8);
        }
        let mut pixels = Pixmap::new((columns * width) as u32, (rows * height) as u32);
        let bounds = pixels.bounds();
        let renderer = self.renderer.get_or_insert_default();
        renderer
            .paint(&mut pixels, bounds)
            .image(&picture.picture.image, place, 1.0);
        let shown = Shown {
            key,
            columns,
            rows,
            pixels,
            sent: false,
        };
        if self.shown.len() < 255 {
            self.shown.push(shown);
            return Some(self.shown.len() as u8 - 1);
        }
        let mut used = [false; 256];
        for cell in &grid.cells {
            if text::is_picture(cell.text) {
                used[usize::from(text::picture_parts(cell.text).0)] = true;
            }
        }
        let free = used[..255].iter().position(|used| !used)?;
        self.shown[free] = shown;
        self.changed.push(free as u8);
        Some(free as u8)
    }
}

/// `0xAABBGGRR`, premultiplied, as a color and its opacity.
pub(super) fn straight(pixel: u32) -> (u32, u32) {
    let a = pixel >> 24;
    if a == 0 {
        return (0, 0);
    }
    let channel = |shift: u32| ((pixel >> shift & 0xff) * 255 / a).min(255);
    (channel(0) << 24 | channel(8) << 16 | channel(16) << 8 | 0xff, a)
}

impl Drawer<'_> {
    pub(super) fn draw_picture(&mut self, picture: &CellsPicture<'_>) {
        let part = common(&picture.area, &picture.clip, self.grid.bounds());
        if part.is_empty() {
            return;
        }
        let is_plain = picture.opacity > 0.995 && self.groups.is_empty();
        if self.pictures.kind != Graphics::None
            && is_plain
            && let Some(number) = self.pictures.number(self.grid, picture)
        {
            for y in part.top..part.bottom {
                self.grid.cut(y, part.left, part.right);
                let row = self.grid.row_mut(y, part.left, part.right);
                for (x, cell) in (part.left..).zip(row) {
                    let (row, column) = (y - picture.area.top, x - picture.area.left);
                    *cell = Cell {
                        text: text::picture(number, row as u32, column as u32),
                        ..Cell::blank(cell.bg)
                    };
                }
            }
            return;
        }
        // Half a cell is as high as it is wide.
        let place = picture.place((1.0, 2.0));
        let (left, top) = (part.left as f32, (part.top * 2) as f32);
        let place = Rect::new(place.left - left, place.top - top, place.width(), place.height());
        let (width, height) = (part.right - part.left, part.bottom - part.top);
        let mut pixels = Pixmap::new(width as u32, height as u32 * 2);
        let bounds = pixels.bounds();
        let renderer = self.pictures.renderer.get_or_insert_default();
        renderer
            .paint(&mut pixels, bounds)
            .image(&picture.picture.image, place, picture.opacity);
        self.put_halves(part, &pixels);
    }

    /// Paints a picture with two pixels per cell.
    fn put_halves(&mut self, part: IRect, pixels: &Pixmap) {
        let own = self.look.bg;
        for y in part.top..part.bottom {
            self.grid.cut(y, part.left, part.right);
            for x in part.left..part.right {
                let at = |half: i32| {
                    straight(pixels.get(x - part.left, (y - part.top) * 2 + half))
                };
                let ((above, a), (below, b)) = (at(0), at(1));
                if a == 0 && b == 0 {
                    continue;
                }
                let Some(cell) = self.grid.get_mut(x, y) else {
                    continue;
                };
                let behind = if cell.bg == OWN { own } else { cell.bg };
                let (above, below) = (mix(behind, above, a), mix(behind, below, b));
                *cell = if above == below {
                    Cell::blank(above)
                } else {
                    Cell {
                        text: '▀' as u32,
                        fg: above,
                        bg: below,
                        attrs: cell.attrs & attr::MARK,
                        link: 0,
                    }
                };
            }
        }
    }
}
