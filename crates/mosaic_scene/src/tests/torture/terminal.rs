//! A window of a terminal: instead of pixels, what was painted on every cell.

use std::collections::hash_map::DefaultHasher;
use std::fmt::Debug;
use std::hash::{Hash, Hasher};

use mosaic_abi::Blend;
use mosaic_paint::{IRect, Pixmap, Renderer};
use mosaic_text::{Cells, FontDb};

use crate::{
    CellPainter, CellsBar, CellsBox, CellsDrawing, CellsIcon, CellsLines, CellsPicture, CellsText,
    CellsTint, Move, Paint, Scene, Underline,
};

/// The size of a cell in px.
pub(super) const CELL: (i32, i32) = (8, 16);

pub(super) fn fonts() -> FontDb {
    FontDb::cells(Cells {
        width: CELL.0 as f32,
        height: CELL.1 as f32,
        joins: true,
    })
}

/// Something that was painted: what kind of thing, and a number for how it looks from this cell.
type Mark = (&'static str, u64);

/// The cells of a window, each with what was painted on it, back to front.
#[derive(Clone, Default)]
pub(super) struct Terminal {
    columns: i32,
    lines: i32,
    cells: Vec<Vec<Mark>>,
}

impl Terminal {
    /// Everything that a scene shows.
    pub fn of(scene: &Scene) -> Self {
        let mut new = Self::default();
        new.fit(scene);
        new.paint(scene, scene.window.pixels());
        new
    }

    /// Takes the size of a window. What it shows after that is undefined.
    pub fn fit(&mut self, scene: &Scene) {
        let window = scene.window.pixels();
        let (columns, lines) = (window.right / CELL.0, window.bottom / CELL.1);
        if (self.columns, self.lines) != (columns, lines) {
            let undefined = vec![("undefined", 0)];
            (self.columns, self.lines) = (columns, lines);
            self.cells = vec![undefined; (columns * lines) as usize];
        }
    }

    fn all(&self) -> IRect {
        IRect {
            left: 0,
            top: 0,
            right: self.columns,
            bottom: self.lines,
        }
    }

    fn at(&mut self, x: i32, y: i32) -> &mut Vec<Mark> {
        &mut self.cells[(y * self.columns + x) as usize]
    }

    /// Does one step of a frame. The error says why a terminal can't.
    pub fn shift(&mut self, step: &Move) -> Result<(), String> {
        let area = in_cells(step.area);
        if (step.x % CELL.0, step.y % CELL.1) != (0, 0) {
            return Err(format!("{step:?} isn't by whole cells"));
        }
        let (x, y) = (step.x / CELL.0, step.y / CELL.1);
        let before = self.clone();
        for line in area.top..area.bottom {
            for column in area.left..area.right {
                let from = (column - x, line - y);
                if (area.left..area.right).contains(&from.0)
                    && (area.top..area.bottom).contains(&from.1)
                {
                    let from = (from.1 * self.columns + from.0) as usize;
                    self.at(column, line).clone_from(&before.cells[from]);
                }
            }
        }
        Ok(())
    }

    /// Paints a part of the window again.
    pub fn paint(&mut self, scene: &Scene, area: IRect) {
        let area = in_cells(area).intersect(&self.all());
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                self.at(x, y).clear();
            }
        }
        let px = IRect {
            left: area.left * CELL.0,
            top: area.top * CELL.1,
            right: area.right * CELL.0,
            bottom: area.bottom * CELL.1,
        };
        let mut marks = Marks {
            to: self,
            area,
            groups: Vec::new(),
            tells: std::env::var_os("MOSAIC_MARKS").is_some(),
        };
        if marks.tells {
            println!("  paint {area:?}");
        }
        scene.paint_cells(&mut marks, px);
        assert!(marks.groups.is_empty(), "a group is still open");
    }

    /// The first cell that isn't the same, with what is on both.
    pub fn difference(&self, other: &Self) -> Option<String> {
        if self.all() != other.all() {
            return Some(format!("{:?} and {:?}", self.all(), other.all()));
        }
        let mut both = self.cells.iter().zip(&other.cells);
        let at = both.position(|(a, b)| a != b)?;
        let count = self.cells.iter().zip(&other.cells);
        let count = count.filter(|(a, b)| a != b).count();
        let (x, y) = (at as i32 % self.columns, at as i32 / self.columns);
        let (a, b) = (&self.cells[at], &other.cells[at]);
        Some(format!(
            "{count} cells differ, first {x},{y}:\n{a:?}\nand not\n{b:?}"
        ))
    }
}

/// The cells that a part of a window touches.
fn in_cells(r: IRect) -> IRect {
    IRect {
        left: r.left.div_euclid(CELL.0),
        top: r.top.div_euclid(CELL.1),
        right: (r.right + CELL.0 - 1).div_euclid(CELL.0),
        bottom: (r.bottom + CELL.1 - 1).div_euclid(CELL.1),
    }
}

/// Notes what is painted on which cells of a part.
struct Marks<'a> {
    to: &'a mut Terminal,
    area: IRect,
    groups: Vec<IRect>,
    /// Everything is printed too.
    tells: bool,
}

impl Marks<'_> {
    /// Marks the cells of a rectangle that can be painted. `look` is what matters besides where it is.
    fn mark(&mut self, kind: &'static str, on: IRect, clip: IRect, look: impl Hash + Debug) {
        if self.tells {
            println!("    {kind} on {on:?} in {clip:?}: {look:?}");
        }
        let clip = clip.intersect(&self.area);
        let visible = on.intersect(&clip);
        for y in visible.top..visible.bottom {
            for x in visible.left..visible.right {
                let mut hasher = DefaultHasher::new();
                look.hash(&mut hasher);
                for edge in [on.left - x, on.top - y, on.right - x, on.bottom - y] {
                    edge.hash(&mut hasher);
                }
                self.to.at(x, y).push((kind, hasher.finish()));
            }
        }
    }

    /// Marks the cells of a box that has one color, which look alike except at round corners.
    fn plain(&mut self, area: &CellsBox, color: u32) {
        self.is_clipped(area);
        if self.tells {
            println!("    plain {area:?} {color:x}");
        }
        // Nothing can be seen of what is behind it.
        let solid = color & 0xff == 0xff && area.opacity == 1.0 && !area.blurs;
        let covers = solid && area.lines.is_none() && self.groups.is_empty();
        let e = &area.edges;
        // Two corners at a side have no more room than that.
        let [a, b, c, d] = area.radii;
        let (width, height) = ((e.right - e.left) * CELL.0, (e.bottom - e.top) * CELL.1);
        let sides = [
            (a + b, width),
            (b + c, height),
            (c + d, width),
            (d + a, height),
        ];
        let fits = sides.map(|(both, room)| room as f32 / both.max(room as f32));
        let radii = area.radii.map(|r| r * fits.into_iter().fold(1.0, f32::min));
        let visible = e.intersect(&area.clip).intersect(&self.area);
        for y in visible.top..visible.bottom {
            for x in visible.left..visible.right {
                let corners = [
                    (x - e.left, y - e.top),
                    (e.right - 1 - x, y - e.top),
                    (e.right - 1 - x, e.bottom - 1 - y),
                    (x - e.left, e.bottom - 1 - y),
                ];
                let mut hasher = DefaultHasher::new();
                (color, area.opacity.to_bits(), area.blurs).hash(&mut hasher);
                let mut covers = covers;
                for ((column, line), radius) in corners.into_iter().zip(radii) {
                    let (x, y) = (column as f32 * CELL.0 as f32, line as f32 * CELL.1 as f32);
                    if x < radius && y < radius {
                        (column, line, radius.to_bits()).hash(&mut hasher);
                        covers = false;
                    }
                }
                let marks = self.to.at(x, y);
                if covers {
                    marks.clear();
                }
                marks.push(("plain", hasher.finish()));
            }
        }
    }

    fn is_clipped(&self, area: &CellsBox) {
        assert!(
            self.area.contains(&area.clip) || area.clip.is_empty(),
            "{area:?} isn't clipped to {:?}",
            self.area
        );
    }

    /// How a box looks, apart from where it is.
    fn look(&self, area: &CellsBox) -> String {
        self.is_clipped(area);
        let lines = format!("{:?}", area.lines);
        let e = &area.edges;
        // Calculated from other numbers after it was moved.
        let exact = [e.left, e.top, e.right, e.bottom].map(|edge| edge as f32);
        let exact = [0, 1, 2, 3].map(|n| ((area.exact[n] - exact[n]) * 8.0 + 0.4).floor() as i32);
        let numbers = [area.meant[0], area.meant[1], area.opacity];
        let numbers = numbers.map(f32::to_bits);
        let radii = area.radii.map(f32::to_bits);
        let look = (lines, exact, numbers, radii, area.blurs, area.leaf);
        format!("{look:?}")
    }

    fn letters(&mut self, text: &CellsText<'_>) {
        // Nothing would be seen of a space, and what is behind it stays.
        let shows = text.underline != Underline::None || text.strikethrough || text.link.is_some();
        for letter in text.letters() {
            if letter.letter.is_whitespace() && !shows {
                continue;
            }
            let on = IRect {
                left: letter.column,
                top: text.row,
                right: letter.column.saturating_add(1 + i32::from(letter.wide)),
                bottom: text.row.saturating_add(1),
            };
            let look = (
                (letter.letter, letter.joined, text.opacity.to_bits()),
                (text.color, text.weight, text.italic),
                format!("{:?}{:?}", text.underline, text.link),
                text.strikethrough,
            );
            self.mark("letter", on, text.clip, look);
        }
    }
}

impl CellPainter for Marks<'_> {
    fn layer(&mut self, _: u32) {}

    fn open(&mut self, area: IRect, opacity: f32, blend: Blend) {
        self.groups.push(area);
        let area = area.intersect(&self.area);
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                let how = u64::from(opacity.to_bits()) << 8 | blend as u64;
                self.to.at(x, y).push(("open", how));
            }
        }
    }

    fn close(&mut self) {
        let area = self.groups.pop().expect("an open group");
        let area = area.intersect(&self.area);
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                let marks = self.to.at(x, y);
                // Nothing in it is the same as no group.
                match marks.last() {
                    Some(("open", _)) => _ = marks.pop(),
                    _ => marks.push(("close", 0)),
                }
            }
        }
    }

    fn fill(&mut self, area: &CellsBox, paint: &Paint) {
        assert!(!matches!(paint, Paint::Layers(_) | Paint::Picture(_)));
        match paint {
            // Others can be shown with parts of cells, or as lines.
            Paint::Solid(color) if !area.leaf && area.meant == [0.0; 2] => self.plain(area, *color),
            _ => {
                let look = (self.look(area), format!("{paint:?}"));
                let e = area.edges;
                let is_solid = matches!(paint, Paint::Solid(_)) && !area.leaf;
                if is_solid && area.meant[1] == 0.0 && e.bottom - e.top > 1 {
                    // An upright line is the same in each row.
                    let clip = area.clip.intersect(&self.area);
                    for top in e.top.max(clip.top)..e.bottom.min(clip.bottom) {
                        let bottom = top + 1;
                        self.mark("fill", IRect { top, bottom, ..e }, area.clip, &look);
                    }
                    return;
                }
                self.mark("fill", e, area.clip, look);
            }
        }
    }

    fn border(&mut self, area: &CellsBox, lines: &CellsLines) {
        assert_eq!(area.lines.as_ref(), Some(lines));
        let look = self.look(area);
        let e = area.edges;
        let sides = [
            IRect {
                bottom: e.top.saturating_add(1),
                ..e
            },
            IRect {
                left: e.right.saturating_sub(1),
                ..e
            },
            IRect {
                top: e.bottom.saturating_sub(1),
                ..e
            },
            IRect {
                right: e.left.saturating_add(1),
                ..e
            },
        ];
        for (side, _) in sides.iter().zip(lines.widths).filter(|(_, w)| *w > 0.0) {
            self.mark("border", *side, area.clip, &look);
        }
    }

    fn focus(&mut self, area: &CellsBox, lines: Option<&CellsLines>, color: u32) {
        let look = (self.look(area), color, format!("{lines:?}"));
        self.mark("focus", area.edges, area.clip, look);
    }

    fn tint(&mut self, tint: &CellsTint) {
        let look = (tint.color, tint.opacity.to_bits());
        self.mark("tint", tint.area, tint.clip, look);
    }

    fn text(&mut self, text: &CellsText<'_>) {
        self.letters(text);
    }

    fn icon(&mut self, icon: &CellsIcon<'_>) {
        let numbers = [icon.opacity, icon.turn].map(f32::to_bits);
        self.mark(
            "icon",
            icon.area,
            icon.clip,
            (icon.name, icon.color, numbers),
        );
    }

    fn picture(&mut self, picture: &CellsPicture<'_>) {
        let numbers = (picture.fit, picture.at, picture.radii, picture.opacity);
        let numbers = format!("{numbers:?}");
        let look = (picture.image.0, numbers);
        self.mark("picture", picture.area, picture.clip, look);
    }

    fn drawing(&mut self, drawing: &mut CellsDrawing<'_>) {
        let mut renderer = Renderer::new();
        let mut pixels = Pixmap::new(1, 1);
        let nothing = IRect::default();
        let mut painter = renderer.paint(&mut pixels, nothing);
        if !drawing.drawing.bounds.is_empty() {
            self.mark("drawing", drawing.area, drawing.clip, 0);
        }
        drawing.paint(&mut painter, &mut |text| self.letters(text));
    }

    fn bar(&mut self, bar: &CellsBar) {
        // It is in the last column or line.
        let (from, to) = (bar.from.floor(), bar.to.ceil());
        let mut on = bar.area;
        match (bar.sideways, bar.rtl) {
            (true, _) => {
                (on.left, on.right, on.top) = (from as i32, to as i32, on.bottom - 1);
            }
            (false, rtl) => {
                (on.top, on.bottom) = (from as i32, to as i32);
                match rtl {
                    true => on.right = on.left + 1,
                    false => on.left = on.right - 1,
                }
            }
        }
        let ends = [bar.from - from, bar.to - from].map(|v| (v * 8.0 + 0.4).floor() as i32);
        let look = (bar.sideways, bar.rtl, bar.wide, bar.color);
        let look = (ends, look, bar.opacity.to_bits());
        self.mark("bar", on, bar.clip, look);
    }
}
