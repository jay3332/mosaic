//! How a program looks in a terminal: everything in cells of 8 by 16 px, with the letters of JetBrains Mono.
//!
//! The scene goes through the same code that writes to real terminals, and what that sends is read by the terminal of its tests. So what can't be
//! shown in cells can't be seen here either.

use mosaic_paint::{
    Affine, Color as Paint, FillRule, Painter, Path, Pixmap, Point, Rect, Renderer,
};
use mosaic_scene::{Frame, Scene};
use mosaic_text::{Family, FontDb, OutlineSink, TextStyle};
use mosaic_tui::{CELL_HEIGHT, CELL_WIDTH, Capabilities, Screen};

use emulator::{Color, Emulator};

#[path = "../../../../crates/mosaic_tui/tests/terminal/emulator.rs"]
#[allow(dead_code)]
mod emulator;
#[path = "../../../../crates/mosaic_tui/tests/terminal/widths.rs"]
mod widths;

/// At this size, letters are as wide as a cell.
const SIZE: f32 = CELL_WIDTH / 0.6;
/// From the top of a cell to the line that letters stand on.
const BASELINE: f32 = 12.0;

/// Fonts for characters that JetBrains Mono lacks, if this computer has them.
const OTHERS: [&str; 5] = [
    "DejaVu Sans Mono",
    "DejaVu Sans",
    "FreeMono",
    "WenQuanYi Zen Hei",
    "Inter",
];

/// The colors of letters and of what is behind them, in terminals that are dark or light.
fn colors(is_dark: bool) -> (u32, u32) {
    if is_dark {
        (0xe4e4_e7ff, 0x1315_18ff)
    } else {
        (0x2425_2aff, 0xfbfb_fcff)
    }
}

/// What a terminal measures text with.
pub fn fonts() -> FontDb {
    Screen::new(Capabilities::default(), false).fonts()
}

struct Sink(Path);

impl OutlineSink for Sink {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(Point::new(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(Point::new(x, y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(Point::new(cx, cy), Point::new(x, y));
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0
            .cubic_to(Point::new(ax, ay), Point::new(bx, by), Point::new(x, y));
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// What is left of a window when parts of cells at the right and the bottom are taken off.
pub fn whole_cells(width: f32, height: f32) -> (f32, f32) {
    let cells = |length: f32, cell: f32| (length / cell).floor().max(1.0) * cell;
    (cells(width, CELL_WIDTH), cells(height, CELL_HEIGHT))
}

/// The picture of a terminal with a scene in it. `caret` is where text goes, in px.
pub fn picture(
    scene: &Scene,
    scale: f32,
    is_dark: bool,
    caret: Option<mosaic_scene::Point>,
) -> Pixmap {
    let size = scene.window_size();
    let (columns, rows) = (
        (size.width / CELL_WIDTH) as usize,
        (size.height / CELL_HEIGHT) as usize,
    );
    let (foreground, background) = colors(is_dark);
    let mut screen = Screen::new(
        Capabilities {
            foreground,
            background,
            ..Capabilities::default()
        },
        false,
    );
    screen.resize(columns as i32, rows as i32);
    // Nothing was shown before, so all of the scene is painted.
    screen.show(scene, &Frame::default());
    screen.set_cursor(caret.map(|at| ((at.x / CELL_WIDTH) as i32, (at.y / CELL_HEIGHT) as i32)));
    let mut bytes = Vec::new();
    screen.flush(&mut bytes);
    let mut terminal = Emulator::new(columns, rows);
    terminal.feed(&bytes);
    paint(&terminal, scale, foreground, background)
}

fn paint(terminal: &Emulator, scale: f32, foreground: u32, background: u32) -> Pixmap {
    let of = |color: Color, own: u32| match color {
        Color::Own | Color::Number(_) => own,
        Color::Rgb(rgb) => rgb << 8 | 0xff,
    };
    let mut fonts = FontDb::system();
    fonts.add_bundled();
    let families: Vec<Family> = std::iter::once(Family::MONO)
        .chain(OTHERS.map(|name| fonts.family(name)))
        .collect();
    let (width, height) = (
        terminal.width as f32 * CELL_WIDTH,
        terminal.height as f32 * CELL_HEIGHT,
    );
    let mut pixels = Pixmap::new(
        (width * scale).round() as u32,
        (height * scale).round() as u32,
    );
    let whole = pixels.bounds();
    let mut renderer = Renderer::new();
    let mut painter = renderer.paint(&mut pixels, whole);
    painter.transform(&Affine {
        a: scale,
        b: 0.0,
        c: 0.0,
        d: scale,
        e: 0.0,
        f: 0.0,
    });
    painter.fill_rect(Rect::new(0.0, 0.0, width, height), Paint::hex(background));
    let look = |x: usize, y: usize| {
        let pen = &terminal.cell(x, y).pen;
        let (mut fg, mut bg) = (of(pen.fg, foreground), of(pen.bg, background));
        if pen.reverse {
            (fg, bg) = (bg, fg);
        }
        if pen.dim {
            let part =
                |shift: u32| (((fg >> shift & 0xff) * 6 + (bg >> shift & 0xff) * 4) / 10) << shift;
            fg = part(24) | part(16) | part(8) | 0xff;
        }
        (fg, bg)
    };
    // Letters can be higher than their cell, so everything behind them comes first.
    let cells = || (0..terminal.height).flat_map(|y| (0..terminal.width).map(move |x| (x, y)));
    for (x, y) in cells() {
        let place = Rect::new(
            x as f32 * CELL_WIDTH,
            y as f32 * CELL_HEIGHT,
            CELL_WIDTH,
            CELL_HEIGHT,
        );
        painter.fill_rect(place, Paint::hex(look(x, y).1));
    }
    for (x, y) in cells() {
        let cell = terminal.cell(x, y);
        let (left, top) = (x as f32 * CELL_WIDTH, y as f32 * CELL_HEIGHT);
        let color = Paint::hex(look(x, y).0);
        if cell.pen.underline || cell.pen.link.is_some() {
            painter.fill_rect(
                Rect::new(left, top + BASELINE + 2.0, CELL_WIDTH, 1.0),
                color,
            );
        }
        if cell.pen.strike {
            painter.fill_rect(
                Rect::new(left, top + CELL_HEIGHT / 2.0, CELL_WIDTH, 1.0),
                color,
            );
        }
        let Some(letter) = cell.text.chars().next().filter(|letter| *letter != ' ') else {
            continue;
        };
        if block(&mut painter, letter, left, top, color) {
            continue;
        }
        let mut style = TextStyle {
            size: SIZE,
            weight: if cell.pen.bold { 700 } else { 400 },
            ..TextStyle::default()
        };
        let found = families.iter().find_map(|family| {
            style.family = *family;
            let id = fonts.find(&style);
            Some((id, fonts.font(id).glyph(letter)?))
        });
        let Some((id, glyph)) = found else { continue };
        let font = fonts.font(id);
        // Letters of other fonts are made to fit.
        let room = if cell.wide { 2.0 } else { 1.0 } * CELL_WIDTH;
        let size = SIZE * (room / font.advance(glyph, SIZE).max(1.0)).min(1.0);
        let mut outline = Sink(Path::new());
        font.outline(glyph, size, &mut outline);
        painter.save();
        if matches!(letter, '\u{2500}'..='\u{257F}') {
            // Lines are longer than a cell, so that they meet. Where both ends lie on each other they would be darker.
            painter.clip_rrect(&Rect::new(left, top, CELL_WIDTH, CELL_HEIGHT).into());
        }
        painter.transform(&Affine {
            a: 1.0,
            b: 0.0,
            c: if cell.pen.italic { -0.2 } else { 0.0 },
            d: 1.0,
            e: left + (room - font.advance(glyph, size)) / 2.0,
            f: top + BASELINE,
        });
        painter.fill_path(&outline.0, FillRule::NonZero, &color.into());
        painter.restore();
    }
    if let Some((x, y)) = terminal.cursor() {
        let place = Rect::new(
            x as f32 * CELL_WIDTH,
            y as f32 * CELL_HEIGHT,
            2.0,
            CELL_HEIGHT,
        );
        painter.fill_rect(place, Paint::hex(foreground));
    }
    drop(painter);
    pixels
}

/// Blocks, which terminals draw themselves so that they meet.
fn block(painter: &mut impl Painter, letter: char, x: f32, y: f32, color: Paint) -> bool {
    let mut part = |left: f32, top: f32, right: f32, bottom: f32| {
        let place = Rect::new(
            x + left * CELL_WIDTH,
            y + top * CELL_HEIGHT,
            (right - left) * CELL_WIDTH,
            (bottom - top) * CELL_HEIGHT,
        );
        painter.fill_rect(place, color);
    };
    let n = letter as u32;
    match n {
        0x2580 => part(0.0, 0.0, 1.0, 0.5),
        0x2581..=0x2588 => part(0.0, 1.0 - (n - 0x2580) as f32 / 8.0, 1.0, 1.0),
        0x2589..=0x258F => part(0.0, 0.0, (0x2590 - n) as f32 / 8.0, 1.0),
        0x2590 => part(0.5, 0.0, 1.0, 1.0),
        0x2594 => part(0.0, 0.0, 1.0, 0.125),
        0x2595 => part(0.875, 0.0, 1.0, 1.0),
        _ => return false,
    }
    true
}
