//! Turns what a scene shows into cells.

mod border;
mod drawing;
mod fill;
mod focus;
mod group;
pub(crate) mod icons;
mod lines;
mod picture;

use mosaic_paint::IRect;
use mosaic_scene::{
    CellPainter, CellsBar, CellsBox, CellsDrawing, CellsIcon, CellsLines, CellsPicture, CellsText,
    CellsTint, Paint, Underline,
};

use crate::color::{Depth, OWN, alpha, mix};
use crate::grid::{Cell, Grid, Names, attr, text};

use group::Group;
pub(crate) use picture::Pictures;

/// What the terminal looks like.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look {
    /// The color of its letters.
    pub fg: u32,
    /// What is behind them.
    pub bg: u32,
    pub depth: Depth,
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
    /// The cells of what has the focus, and those around it.
    pub focus: &'a mut IRect,
    /// Tells lines of one layer from others: [`WINDOW`], or more. Never 0.
    layer: u8,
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
        Self {
            grid,
            clusters,
            links,
            pictures,
            look,
            page,
            focus,
            layer: WINDOW,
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

    /// The number for several characters in one cell.
    fn cluster(clusters: &mut Names, letters: &str) -> u32 {
        text::CLUSTER | clusters.number(letters)
    }
}

/// What the parts of two rectangles have in common.
fn common(a: &IRect, b: &IRect, bounds: IRect) -> IRect {
    a.intersect(b).intersect(&bounds)
}

fn contains(area: &IRect, x: i32, y: i32) -> bool {
    x >= area.left && x < area.right && y >= area.top && y < area.bottom
}

/// Whether a terminal can be given a character without being confused by it.
fn is_harmless(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

impl CellPainter for Drawer<'_> {
    fn layer(&mut self, number: u32) {
        self.layer = (number % 254) as u8 + 2;
    }

    fn open(&mut self, area: IRect, opacity: f32) {
        self.open_group(area, opacity);
    }

    fn close(&mut self) {
        self.close_group();
    }

    fn fill(&mut self, area: &CellsBox, paint: &Paint) {
        self.fill_box(area, paint);
    }

    fn border(&mut self, area: &CellsBox, lines: &CellsLines) {
        self.draw_border(area, lines, lines.color);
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
                cell.bg = mix(behind, tint.color, a);
                cell.attrs |= attr::MARK;
            }
        }
    }

    fn text(&mut self, line: &CellsText<'_>) {
        let clip = line.clip.intersect(&self.grid.bounds());
        let a = alpha(line.color, line.opacity);
        if a == 0 || line.row < clip.top || line.row >= clip.bottom {
            return;
        }
        let mut attrs = 0;
        let mut add = |on, what| attrs |= if on { what } else { 0 };
        add(line.weight >= 600, attr::BOLD);
        add(line.italic, attr::ITALIC);
        add(line.underline != Underline::None, attr::UNDERLINE);
        add(line.underline == Underline::Strong, attr::BOLD);
        add(line.strikethrough, attr::STRIKE);
        let link = line.link.map_or(0, |to| {
            u16::try_from(self.links.number(to) + 1).unwrap_or(0)
        });
        // A space can be seen if something is under it.
        let space_shows = attrs & (attr::UNDERLINE | attr::STRIKE) != 0 || link != 0;
        let own = self.look.bg;
        let mut letters = line.letters().peekable();
        while let Some(first) = letters.next() {
            let mut letter = first.letter as u32;
            if letters.peek().is_some_and(|next| next.joined) {
                self.letters.clear();
                self.letters.push(first.letter);
                while let Some(next) = letters.next_if(|next| next.joined) {
                    self.letters.push(next.letter);
                }
                self.letters.retain(is_harmless);
                letter = Self::cluster(self.clusters, &self.letters);
            } else if !is_harmless(first.letter) {
                letter = '\u{FFFD}' as u32;
            } else if letter == ' ' as u32 || letter == 0xA0 {
                letter = text::BLANK;
            }
            let mut width = 1 + i32::from(first.wide);
            let x = first.column;
            if letter == text::BLANK
                && let Some(next) = letters.peek()
            {
                // Those in justified text can be as wide as they like.
                width = (next.column - x).max(1);
            }
            if letter == text::BLANK && !space_shows || x + width <= clip.left || x >= clip.right {
                continue;
            }
            // Half a character can't be shown.
            let whole = x >= clip.left && x + width <= clip.right;
            let (from, to) = (x.max(clip.left), (x + width).min(clip.right));
            if whole || letter != text::BLANK {
                self.grid.cut(line.row, from, to);
            }
            for (n, cell) in self.grid.row_mut(line.row, from, to).iter_mut().enumerate() {
                let behind = if cell.bg == OWN { own } else { cell.bg };
                *cell = Cell {
                    text: match (whole, n) {
                        (false, _) => text::BLANK,
                        (true, 0) => letter,
                        (true, _) if letter == text::BLANK => text::BLANK,
                        (true, _) => text::REST,
                    },
                    fg: mix(behind, line.color, a),
                    bg: cell.bg,
                    attrs: cell.attrs & attr::MARK | attrs,
                    link,
                };
            }
        }
    }

    fn icon(&mut self, icon: &CellsIcon<'_>) {
        self.draw_icon(icon);
    }

    fn picture(&mut self, picture: &CellsPicture<'_>) {
        self.draw_picture(picture);
    }

    fn drawing(&mut self, drawing: &mut CellsDrawing<'_>) {
        self.draw_drawing(drawing);
    }

    fn bar(&mut self, bar: &CellsBar) {
        self.draw_bar(bar);
    }
}

impl Drawer<'_> {
    fn draw_icon(&mut self, icon: &CellsIcon<'_>) {
        let area = icon.area;
        let letters = icons::symbol(icon.name, icon.turn);
        let count = letters.chars().count() as i32;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if width <= 0 || height <= 0 {
            return;
        }
        // In two cells it goes to the left, as letters after it do.
        let left = area.left + if width > 2 { (width - count) / 2 } else { 0 };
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
