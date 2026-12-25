//! Turns what a scene shows into cells.

mod border;
mod dots;
mod drawing;
mod fill;
mod focus;
mod group;
pub(crate) mod icons;
mod letters;
mod lines;
mod picture;

use mosaic_abi::Blend;
use mosaic_paint::IRect;
use mosaic_scene::{
    CellPainter, CellsBar, CellsBox, CellsDrawing, CellsIcon, CellsLines, CellsPicture, CellsText,
    CellsTint, Paint,
};

use crate::color::{Depth, OWN, alpha, is_dark, mix};
use crate::grid::{Cell, Grid, Names, attr};
use crate::screen::is_same_behind;

use group::Group;
pub(crate) use picture::Pictures;

/// What the terminal looks like.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    /// The color of its letters.
    pub fg: u32,
    /// What is behind them.
    pub bg: u32,
    /// What the program made its colors for.
    pub surface: u32,
    pub depth: Depth,
    /// It takes what a person sees as one character as one.
    pub joins: bool,
}

/// The number of the layer that the window itself is.
const WINDOW: u8 = 1;

/// Paints into cells.
pub(crate) struct Drawer<'a> {
    pub grid: &'a mut Grid,
    pub clusters: &'a mut Names,
    pub links: &'a mut Names,
    pub pictures: &'a mut Pictures,
    pub look: Look,
    /// What is behind everything: the last color that filled the window.
    pub page: &'a mut u32,
    /// The same with what lies over all of the window, such as the shade behind a dialog.
    around: u32,
    /// The cells of what has the focus, and those around it.
    pub focus: &'a mut IRect,
    /// Tells lines of one layer from others: [`WINDOW`], or more. Never 0.
    layer: u8,
    /// Nothing of the layer has been filled, so what is behind it belongs to others.
    is_new: bool,
    /// The box that was filled last.
    filled: IRect,
    groups: Vec<Group>,
    letters: String,
}

impl<'a> Drawer<'a> {
    pub fn new(
        grid: &'a mut Grid,
        [clusters, links]: [&'a mut Names; 2],
        pictures: &'a mut Pictures,
        look: Look,
        page: &'a mut u32,
        focus: &'a mut IRect,
    ) -> Self {
        let around = *page;
        Self {
            grid,
            clusters,
            links,
            pictures,
            look,
            page,
            around,
            focus,
            layer: WINDOW,
            is_new: false,
            filled: IRect::default(),
            groups: Vec::new(),
            letters: String::new(),
        }
    }

    /// The color behind a cell.
    fn behind(&self, cell: &Cell) -> u32 {
        if cell.bg == OWN {
            self.look.bg
        } else {
            cell.bg
        }
    }

    /// Puts a character that takes one cell somewhere, in front of what is behind the one that was there.
    fn put(&mut self, x: i32, y: i32, letter: u32, color: u32, opacity: f32) {
        let a = alpha(color, opacity);
        if a == 0 {
            return;
        }
        self.grid.cut(y, x, x + 1);
        let own = self.look.bg;
        if let Some(cell) = self.grid.get_mut(x, y) {
            let behind = if cell.bg == OWN { own } else { cell.bg };
            *cell = Cell {
                text: letter,
                fg: mix(behind, color, a),
                bg: cell.bg,
                attrs: cell.attrs & attr::MARK,
                link: 0,
            };
        }
    }
}

/// What the parts of two rectangles have in common.
fn common(a: &IRect, b: &IRect, bounds: IRect) -> IRect {
    a.intersect(b).intersect(&bounds)
}

fn contains(area: &IRect, x: i32, y: i32) -> bool {
    x >= area.left && x < area.right && y >= area.top && y < area.bottom
}

impl CellPainter for Drawer<'_> {
    fn layer(&mut self, number: u32) {
        self.layer = (number % 126) as u8 + 2;
        self.is_new = true;
    }

    fn open(&mut self, area: IRect, opacity: f32, blend: Blend) {
        self.open_group(area, opacity, blend);
    }

    fn close(&mut self) {
        self.close_group();
    }

    fn fill(&mut self, area: &CellsBox, paint: &Paint) {
        self.fill_box(area, paint);
    }

    fn border(&mut self, area: &CellsBox, lines: &CellsLines) {
        self.draw_border(area, lines);
    }

    fn focus(&mut self, area: &CellsBox, lines: Option<&CellsLines>, color: u32) {
        self.draw_focus(area, lines, color);
    }

    fn tint(&mut self, tint: &CellsTint) {
        let area = common(&tint.area, &tint.clip, self.grid.bounds());
        let a = alpha(tint.color, tint.opacity);
        if a == 0 || area.is_empty() {
            return;
        }
        let own = self.look.bg;
        for y in area.top..area.bottom {
            for cell in self.grid.row_mut(y, area.left, area.right) {
                let behind = if cell.bg == OWN { own } else { cell.bg };
                let before = *cell;
                cell.bg = mix(behind, tint.color, a);
                cell.attrs |= attr::MARK;
                let look = &self.look;
                if look.depth == Depth::True || !is_same_behind(&before, cell, look, *self.page) {
                    continue;
                }
                // It would be the same one of the few colors, as in a field that has a color already.
                match look.depth {
                    Depth::Indexed => cell.bg = mix(behind, tint.color, a.midpoint(255)),
                    Depth::Ansi if is_dark(behind) => cell.bg = 0xffff_ffff,
                    Depth::Ansi => cell.bg = 0x0000_00ff,
                    // It is inverse, so what is chosen in it isn't.
                    _ => {
                        cell.bg = own;
                        cell.attrs &= !attr::MARK;
                    }
                }
            }
        }
    }

    fn text(&mut self, line: &CellsText<'_>) {
        self.is_new = false;
        self.draw_text(line);
    }

    fn icon(&mut self, icon: &CellsIcon<'_>) {
        self.is_new = false;
        self.draw_icon(icon);
    }

    fn picture(&mut self, picture: &CellsPicture<'_>) {
        self.is_new = false;
        self.draw_picture(picture);
    }

    fn drawing(&mut self, drawing: &mut CellsDrawing<'_>) {
        self.is_new = false;
        self.draw_drawing(drawing);
    }

    fn bar(&mut self, bar: &CellsBar) {
        self.draw_bar(bar);
    }
}

impl Drawer<'_> {
    fn draw_icon(&mut self, icon: &CellsIcon<'_>) {
        let area = icon.area;
        let letters = icons::symbol(icon.name, icon.mirrored, icon.turn);
        let count = letters.chars().count() as i32;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if width <= 0 || height <= 0 {
            return;
        }
        // In the middle, and else nearer to the start. In two cells that is the left one, as for letters after it.
        let left = (icon.exact[0] + icon.exact[1] - count as f32) / 2.0;
        let left = ((left - 0.5 - 1.0 / 64.0).ceil() as i32).max(area.left);
        let y = area.top + (height - 1) / 2;
        for (n, letter) in letters.chars().enumerate() {
            let x = left + n as i32;
            if x < area.right && contains(&icon.clip, x, y) {
                self.put(x, y, letter as u32, icon.color, icon.opacity);
            }
        }
    }

    /// A thin bar in the last column or row, over what is there. It can start and end in the middle of a cell.
    fn draw_bar(&mut self, bar: &CellsBar) {
        let area = bar.area;
        let clip = common(&area, &bar.clip, self.grid.bounds());
        // Halves of cells.
        let from = (bar.from * 2.0).round() as i32;
        let to = ((bar.to * 2.0).round() as i32).max(from + 1);
        for half in (from.div_euclid(2)..=(to - 1).div_euclid(2)).map(|n| n * 2) {
            let (first, second) = (from <= half, to >= half + 2);
            let (x, y) = match (bar.sideways, bar.rtl) {
                (true, _) => (half / 2, area.bottom - 1),
                (false, false) => (area.right - 1, half / 2),
                (false, true) => (area.left, half / 2),
            };
            if !contains(&clip, x, y) {
                continue;
            }
            let letter = match (bar.sideways, bar.rtl, first, second) {
                (true, _, true, true) => '▄',
                (true, _, true, false) => '▖',
                (true, _, false, _) => '▗',
                (false, false, true, true) => '▐',
                (false, false, true, false) => '▝',
                (false, false, false, _) => '▗',
                (false, true, true, true) => '▌',
                (false, true, true, false) => '▘',
                (false, true, false, _) => '▖',
            };
            let opacity = bar.opacity * if bar.wide { 0.7 } else { 0.4 };
            self.put(x, y, letter as u32, bar.color, opacity);
        }
    }
}
