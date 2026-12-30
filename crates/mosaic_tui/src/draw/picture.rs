//! Pictures: as they are where the terminal can show them, otherwise two colors per cell, one above the other.

use mosaic_paint::{IRect, Painter, Pixmap, Rect, Renderer};
use mosaic_scene::CellsPicture;

use super::{Drawer, common};
use crate::caps::Graphics;
use crate::color::{Depth, OWN, ansi, mix, unless_pale};
use crate::grid::{Cell, Grid, attr, text};
use crate::{CELL_HEIGHT, CELL_WIDTH};

/// Rows and columns that Kitty can number.
const MOST: i32 = 297;

/// What a cell with a part of a picture refers to.
pub(crate) struct Shown {
    /// The picture, and where all of it goes relative to its first cell and how round it is, in 1/8 px.
    key: (u64, [i32; 8]),
    /// The number of [`Image::live`](mosaic_paint::Image::live). The next one takes the place of this one.
    live: Option<u64>,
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
        let [a, b, c, d] = picture.radii;
        let near = [
            place.left,
            place.top,
            place.width(),
            place.height(),
            a,
            b,
            c,
            d,
        ];
        let key = (
            picture.picture.image.id(),
            near.map(|v| (v * 8.0).round() as i32),
        );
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
        let unit = (CELL_WIDTH / width as f32, CELL_HEIGHT / height as f32);
        round_off(
            &mut pixels,
            (0, 0),
            (columns * width, rows * height),
            picture.radii,
            unit,
        );
        let shown = Shown {
            key,
            live: picture.picture.image.live_number(),
            columns,
            rows,
            pixels,
            sent: false,
        };
        let is_before = |s: &Shown| {
            let is_there = s.key.1 == key.1 && s.columns == columns && s.rows == rows;
            s.live.is_some() && s.live == shown.live && is_there
        };
        if let Some(at) = self.shown.iter().position(is_before) {
            self.shown[at] = shown;
            self.changed.push(at as u8);
            return Some(at as u8);
        }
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
    (
        channel(0) << 24 | channel(8) << 16 | channel(16) << 8 | 0xff,
        a,
    )
}

/// Cuts off the corners of a picture of which `pixels` have the part that starts at `from`. Pixels are `unit` px large.
fn round_off(
    pixels: &mut Pixmap,
    from: (i32, i32),
    size: (i32, i32),
    radii: [f32; 4],
    unit: (f32, f32),
) {
    let (width, height) = (size.0 as f32 * unit.0, size.1 as f32 * unit.1);
    let most = (width / 2.0).min(height / 2.0);
    let radii = radii.map(|r| r.min(most));
    if radii.iter().all(|r| *r < 1.0) {
        return;
    }
    let is_inside = |x: f32, y: f32| {
        let (right, bottom) = (x > width / 2.0, y > height / 2.0);
        let r = radii[match (right, bottom) {
            (false, false) => 0,
            (true, false) => 1,
            (true, true) => 2,
            (false, true) => 3,
        }];
        let dx = r - if right { width - x } else { x };
        let dy = r - if bottom { height - y } else { y };
        dx <= 0.0 || dy <= 0.0 || dx * dx + dy * dy <= r * r
    };
    /// Points in each direction that are looked at in every pixel.
    const POINTS: i32 = 4;
    let columns = pixels.width().max(1) as usize;
    for (y, row) in (from.1..).zip(pixels.pixels_mut().chunks_mut(columns)) {
        for (x, pixel) in (from.0..).zip(row) {
            let point = |n: i32| (n as f32 + 0.5) / POINTS as f32;
            let seen = (0..POINTS * POINTS)
                .filter(|n| {
                    let (dx, dy) = (point(n % POINTS), point(n / POINTS));
                    is_inside((x as f32 + dx) * unit.0, (y as f32 + dy) * unit.1)
                })
                .count() as u32;
            if seen < (POINTS * POINTS) as u32 {
                let part = |shift: u32| (*pixel >> shift & 0xff) * seen / (POINTS * POINTS) as u32;
                *pixel = part(0) | part(8) << 8 | part(16) << 16 | part(24) << 24;
            }
        }
    }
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
        let place = Rect::new(
            place.left - left,
            place.top - top,
            place.width(),
            place.height(),
        );
        let (width, height) = (part.right - part.left, part.bottom - part.top);
        let mut pixels = Pixmap::new(width as u32, height as u32 * 2);
        let bounds = pixels.bounds();
        let renderer = self.pictures.renderer.get_or_insert_default();
        renderer
            .paint(&mut pixels, bounds)
            .image(&picture.picture.image, place, picture.opacity);
        let area = picture.area;
        let from = (part.left - area.left, (part.top - area.top) * 2);
        let size = (area.right - area.left, (area.bottom - area.top) * 2);
        round_off(
            &mut pixels,
            from,
            size,
            picture.radii,
            (CELL_WIDTH, CELL_HEIGHT / 2.0),
        );
        self.put_halves(part, &pixels);
    }

    /// Paints a picture with two pixels per cell.
    fn put_halves(&mut self, part: IRect, pixels: &Pixmap) {
        let own = self.look.bg;
        let has_few = self.look.depth == Depth::Ansi;
        for y in part.top..part.bottom {
            for x in part.left..part.right {
                let at = |half: i32| {
                    let (color, a) = straight(pixels.get(x - part.left, (y - part.top) * 2 + half));
                    (if has_few { unless_pale(color) } else { color }, a)
                };
                let ((above, a), (below, b)) = (at(0), at(1));
                if a == 0 && b == 0 {
                    continue;
                }
                self.grid.cut(y, x, x + 1);
                let Some(cell) = self.grid.get_mut(x, y) else {
                    continue;
                };
                let behind = if cell.bg == OWN { own } else { cell.bg };
                let (above, mut below) = (mix(behind, above, a), mix(behind, below, b));
                if has_few && ansi(above) == ansi(below) {
                    // Two that become the same aren't a line that has to be told from what is behind it.
                    below = above;
                }
                // With 16 colors, what is behind letters gets a darker one, so that they can be read.
                *cell = if above == below && !has_few {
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
