//! Where everything goes on a sheet with several pictures.

use mosaic_paint::{Color, IRect, Painter, Pixmap, Rect, Renderer};
use mosaic_scene::Size;
use mosaic_text::Paragraph;

use super::pen::{Pen, Words};

/// How large letters are if a px is one pixel or less. They grow with more pixels, but not as much as what they are about.
const LETTERS: f32 = 14.0;
/// How wide a label gets before it has a second line, if the picture under it is narrower. In sizes of its letters.
const LABEL: f32 = 13.0;
/// The most lines of a label.
const LINES: u32 = 3;

/// One picture that a sheet is to have.
#[derive(Clone)]
pub(super) struct Cell {
    /// In px.
    pub size: Size,
    /// What is different about it: the parts of the label.
    pub label: Vec<String>,
    /// From where to where in px each column goes, for one that is too high to be seen in one piece. Empty if it is.
    pub columns: Vec<(f32, f32)>,
}

/// Where a picture goes.
pub(super) struct Placed {
    /// All of it.
    pub area: IRect,
    /// From which row of the picture on what is seen where: once, or once for each column.
    pub parts: Vec<(usize, IRect)>,
    label: (Paragraph, (i32, i32)),
}

impl Placed {
    /// The place of the label.
    #[cfg(test)]
    pub fn label_area(&self) -> IRect {
        let (label, (x, y)) = &self.label;
        let size = label.size();
        IRect::new(*x, *y, size.width.ceil() as i32, size.height as i32)
    }
}

/// How large a sheet can get.
#[derive(Clone, Copy)]
pub(super) struct Room {
    /// The most pixels from side to side.
    pub width: f32,
    /// The most from top to bottom.
    pub height: f32,
    /// The most of all.
    pub pixels: f32,
}

impl Room {
    /// For pictures that are painted already.
    pub const ENDLESS: Self = Self {
        width: f32::INFINITY,
        height: f32::INFINITY,
        pixels: f32::INFINITY,
    };
}

/// Where everything goes, in pixels.
pub(super) struct Plan {
    pub width: i32,
    pub height: i32,
    /// Pixels for each px of the pictures.
    pub scale: f32,
    /// What all pictures have in common.
    title: Option<(Paragraph, (i32, i32))>,
    /// The pictures, in their order.
    pub cells: Vec<Placed>,
}

/// Everything that has to be known to make a plan.
pub(super) struct Sheet<'a> {
    pub pen: &'a mut Pen,
    /// The name of what is shown, and what is around all of it.
    pub title: &'a [Words<'a>],
    pub cells: &'a [Cell],
    /// How many pictures that follow each other belong into a row, such as all sizes in light colors. 0 if they are only one
    /// after the other.
    pub group: usize,
}

impl Sheet<'_> {
    /// The plan with this many pixels for each px, or with as many as there is room for.
    pub fn plan(&mut self, scale: f32, room: Room) -> Plan {
        let count = self.cells.len();
        let group = self.group;
        let mut best: Option<(f32, Plan)> = None;
        for columns in 1..=count.min(24) {
            // Rows that begin with something else than those above them are hard to read.
            let is_even = columns == 1
                || group == 0
                || columns == group
                || columns.is_multiple_of(group) && count.is_multiple_of(columns);
            let likes = match (is_even, count % columns) {
                (true, _) => 1.0,
                (false, 0) if group.is_multiple_of(columns) => 0.98,
                (false, 0) => 0.9,
                (false, _) => 0.75,
            };
            let plan = self.largest(columns, scale, room);
            let score = plan.scale / scale * likes;
            let is_better = best.as_ref().is_none_or(|(before, other)| {
                let sides = |plan: &Plan| plan.width.max(plan.height);
                if (score - before).abs() < 0.02 {
                    sides(&plan) < sides(other)
                } else {
                    score > *before
                }
            });
            if is_better {
                best = Some((score, plan));
            }
        }
        best.map(|(_, plan)| plan).expect("there is a picture")
    }

    fn largest(&mut self, columns: usize, scale: f32, room: Room) -> Plan {
        let fits = |plan: &Plan| {
            let (width, height) = (plan.width as f32, plan.height as f32);
            width <= room.width && height <= room.height && width * height <= room.pixels
        };
        let whole = self.arrange(columns, scale);
        if fits(&whole) {
            return whole;
        }
        let (mut low, mut high) = (0.0, scale);
        let mut found = None;
        for _ in 0..10 {
            let middle = (low + high) / 2.0;
            let plan = self.arrange(columns, middle);
            if fits(&plan) {
                low = middle;
                found = Some(plan);
            } else {
                high = middle;
            }
        }
        // With hundreds of labels nothing fits.
        found.unwrap_or_else(|| self.arrange(columns, high))
    }

    /// Puts the pictures into rows of so many.
    fn arrange(&mut self, columns: usize, scale: f32) -> Plan {
        let letters = (LETTERS * scale.max(1.0).powf(0.6)).round();
        let part = |size: f32| (letters * size).round() as i32;
        let (margin, gap, under, between) = (part(1.4), part(1.6), part(0.45), part(0.6));
        // Each picture with the upper left corner at 0.
        let pictures = self.cells.iter().map(|cell| {
            let side = |side: f32| (side * scale).round() as i32;
            let width = side(cell.size.width).max(1);
            let whole = [(0.0, cell.size.height)];
            let columns = match &cell.columns[..] {
                [] => &whole[..],
                columns => columns,
            };
            let parts = columns.iter().enumerate().map(|(at, (from, to))| {
                let (from, to) = (side(*from), side(*to));
                let left = at as i32 * (width + between);
                (
                    from as usize,
                    IRect::new(left, 0, width, (to - from).max(1)),
                )
            });
            parts.collect::<Vec<_>>()
        });
        let pictures: Vec<Vec<(usize, IRect)>> = pictures.collect();
        let sizes = pictures.iter().map(|parts| {
            let width = parts.iter().map(|(_, part)| part.right).max();
            let height = parts.iter().map(|(_, part)| part.bottom).max();
            (width.unwrap_or(1), height.unwrap_or(1))
        });
        let sizes: Vec<(i32, i32)> = sizes.collect();
        let mut widths = vec![0; columns];
        for (at, (width, _)) in sizes.iter().enumerate() {
            let column = &mut widths[at % columns];
            *column = (*column).max(*width);
        }
        let mut labels = Vec::new();
        for (at, cell) in self.cells.iter().enumerate() {
            let words = parts(&cell.label);
            let column = &mut widths[at % columns];
            let room = (*column).max(part(LABEL)) as f32;
            let label = self.pen.label(&words, letters, room, LINES);
            *column = (*column).max(label.size().width.ceil() as i32);
            labels.push(label);
        }
        let width = margin * 2 + widths.iter().sum::<i32>() + gap * (columns as i32 - 1);
        let mut y = margin;
        let mut title = None;
        if !self.title.is_empty() {
            let room = (width - margin * 2) as f32;
            let label = self.pen.label(self.title, letters, room, LINES);
            let height = label.size().height.ceil() as i32;
            title = Some((label, (margin, y)));
            y += height + part(0.9);
        }
        let mut cells = Vec::new();
        let (mut labels, mut pictures) = (labels.into_iter(), pictures.into_iter());
        for (row, sizes) in sizes.chunks(columns).enumerate() {
            if row > 0 {
                y += gap;
            }
            let labels: Vec<Paragraph> = labels.by_ref().take(columns).collect();
            let heights = labels.iter().map(|label| label.size().height.ceil() as i32);
            let above = heights.max().unwrap_or(0);
            let mut x = margin;
            let row = labels.into_iter().zip(pictures.by_ref());
            for (((label, parts), (width, height)), column) in row.zip(sizes).zip(&widths) {
                let top = y + above + under;
                // Next to its picture, also if others in the row have more lines.
                let label_top = y + above - label.size().height.ceil() as i32;
                let parts = parts.into_iter();
                cells.push(Placed {
                    area: IRect::new(x, top, *width, *height),
                    parts: parts
                        .map(|(from, part)| (from, moved(part, x, top)))
                        .collect(),
                    label: (label, (x, label_top)),
                });
                x += column + gap;
            }
            y += above + under + sizes.iter().map(|(_, height)| height).max().unwrap_or(&0);
        }
        Plan {
            width,
            height: y + margin,
            scale,
            title,
            cells,
        }
    }
}

fn moved(area: IRect, x: i32, y: i32) -> IRect {
    IRect::new(
        area.left + x,
        area.top + y,
        area.width() as i32,
        area.height() as i32,
    )
}

/// The first part of a label stands out.
fn parts(label: &[String]) -> Vec<Words<'_>> {
    let mut words = Vec::new();
    for (at, text) in label.iter().enumerate() {
        if at > 0 {
            words.push(Words {
                text: "  ",
                is_strong: false,
            });
        }
        words.push(Words {
            text,
            is_strong: at == 0,
        });
    }
    words
}

/// Colors of the sheet itself, which are neither those of a light window nor of a dark one.
struct Paper {
    sheet: Color,
    strong: Color,
    weak: Color,
    line: Color,
}

const LIGHT: Paper = Paper {
    sheet: Color::rgb(0xe9, 0xe9, 0xec),
    strong: Color::rgb(0x18, 0x18, 0x1b),
    weak: Color::rgb(0x55, 0x55, 0x5e),
    line: Color::rgb(0xcd, 0xcd, 0xd3),
};
const DARK: Paper = Paper {
    sheet: Color::rgb(0x2b, 0x2b, 0x30),
    strong: Color::rgb(0xf4, 0xf4, 0xf5),
    weak: Color::rgb(0xb4, 0xb4, 0xbd),
    line: Color::rgb(0x4a, 0x4a, 0x52),
};

impl Plan {
    /// Paints the sheet without its pictures.
    pub fn paint(&self, pen: &mut Pen, is_dark: bool) -> Pixmap {
        let paper = if is_dark { DARK } else { LIGHT };
        let mut sheet = Pixmap::new(self.width as u32, self.height as u32);
        let area = sheet.bounds();
        let mut renderer = Renderer::new();
        let mut canvas = renderer.paint(&mut sheet, area);
        let fill = |canvas: &mut dyn Painter, area: IRect, color| {
            let [left, top, right, bottom] =
                [area.left, area.top, area.right, area.bottom].map(|side| side as f32);
            canvas.fill_rect(Rect::new(left, top, right - left, bottom - top), color);
        };
        fill(&mut canvas, area, paper.sheet);
        let colors = [paper.strong, paper.weak];
        if let Some((title, at)) = &self.title {
            pen.write(&mut canvas, title, *at, colors);
        }
        for cell in &self.cells {
            for (_, part) in &cell.parts {
                fill(&mut canvas, part.grow(1), paper.line);
            }
            pen.write(&mut canvas, &cell.label.0, cell.label.1, colors);
        }
        drop(canvas);
        sheet
    }
}

/// Puts a picture on a sheet.
pub(super) fn place(sheet: &mut Pixmap, picture: &Pixmap, at: &Placed) {
    for (from, part) in &at.parts {
        place_part(sheet, picture, *from, *part);
    }
}

/// Puts the rows of a picture from one on where there is place for them.
fn place_part(sheet: &mut Pixmap, picture: &Pixmap, from: usize, at: IRect) {
    let width = sheet.width() as usize;
    let columns = (picture.width() as usize).min(at.width());
    let rows = picture
        .pixels()
        .chunks_exact(picture.width().max(1) as usize)
        .skip(from);
    let start = at.top as usize * width + at.left as usize;
    let places = sheet.pixels_mut()[start..].chunks_mut(width);
    for (to, from) in places.zip(rows).take(at.height()) {
        to[..columns].copy_from_slice(&from[..columns]);
    }
}
