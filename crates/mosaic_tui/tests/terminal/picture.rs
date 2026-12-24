//! A screen as a picture, to look at.

use std::path::Path as File;

use mosaic_paint::{
    Affine, Color as Paint, FillRule, Painter, Path, Pixmap, Point, Rect, Renderer,
};
use mosaic_text::{Family, FontDb, OutlineSink, TextStyle};

use super::emulator::{Color, Emulator};

const WIDTH: f32 = 10.0;
const HEIGHT: f32 = 22.0;
/// At this size letters of the font are as wide as a cell.
const SIZE: f32 = 16.667;

/// Colors of a terminal: letters, what is behind them, and the first 16.
#[derive(Clone, Copy)]
pub struct Palette {
    pub fg: u32,
    pub bg: u32,
    pub ansi: [u32; 16],
}

pub const DARK: Palette = Palette {
    fg: 0xd6d6dc,
    bg: 0x131316,
    ansi: [
        0x1d1f24, 0xd9534f, 0x5fb35f, 0xd6a546, 0x4d86d9, 0xa86bd0, 0x45a8b3, 0xc9ccd1, 0x6a6e78,
        0xf07a76, 0x86d186, 0xf0c674, 0x7fb0f5, 0xc793ea, 0x73cfd9, 0xf5f6f8,
    ],
};

pub const LIGHT: Palette = Palette {
    fg: 0x24252a,
    bg: 0xfbfbfc,
    ansi: [
        0x24252a, 0xc0322d, 0x2f8a3c, 0xa56a00, 0x215dc4, 0x8b3fb8, 0x0b7a86, 0xd5d6da, 0x7b7e87,
        0xd9534f, 0x44a552, 0xc28a1c, 0x4680e0, 0xa65fd0, 0x2a9ba8, 0xffffff,
    ],
};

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

fn fonts() -> (FontDb, Vec<Family>) {
    let mut fonts = FontDb::new();
    let own = File::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/JetBrainsMono.ttf");
    let others = [
        "dejavu/DejaVuSansMono.ttf",
        "dejavu/DejaVuSans.ttf",
        "wqy/wqy-zenhei.ttc",
        "droid/DroidSansFallbackFull.ttf",
        "freefont/FreeMono.ttf",
    ];
    let others = others
        .iter()
        .map(|name| File::new("/usr/share/fonts/truetype").join(name));
    let mut families = Vec::new();
    for file in std::iter::once(own).chain(others) {
        if let Ok(data) = std::fs::read(file) {
            families.extend(fonts.register(data).ok());
        }
    }
    (fonts, families)
}

/// Paints a screen.
pub fn draw(screen: &Emulator, palette: &Palette) -> Pixmap {
    let rgb = |c: u32| Paint::hex(c << 8 | 0xff);
    let number = |n: u8| match n {
        0..16 => palette.ansi[usize::from(n)],
        16..232 => {
            let n = u32::from(n) - 16;
            let part = |v: u32| if v == 0 { 0 } else { 55 + v * 40 };
            part(n / 36) << 16 | part(n / 6 % 6) << 8 | part(n % 6)
        }
        n => (u32::from(n) - 232).wrapping_mul(10).wrapping_add(8) * 0x01_0101,
    };
    let color = |c: Color, own: u32| match c {
        Color::Own => own,
        Color::Number(n) => number(n),
        Color::Rgb(c) => c,
    };
    let (mut fonts, families) = fonts();
    let (width, height) = (screen.width as f32 * WIDTH, screen.height as f32 * HEIGHT);
    let mut pixels = Pixmap::new(width as u32, height as u32);
    let mut renderer = Renderer::new();
    let whole = pixels.bounds();
    let mut painter = renderer.paint(&mut pixels, whole);
    painter.fill_rect(Rect::new(0.0, 0.0, width, height), rgb(palette.bg));
    let colors = |x: usize, y: usize| {
        let pen = &screen.cell(x, y).pen;
        let (mut fg, mut bg) = (color(pen.fg, palette.fg), color(pen.bg, palette.bg));
        if pen.reverse {
            (fg, bg) = (bg, fg);
        }
        if pen.dim {
            let half =
                |shift: u32| (((fg >> shift & 0xff) * 6 + (bg >> shift & 0xff) * 4) / 10) << shift;
            fg = half(16) | half(8) | half(0);
        }
        (fg, bg)
    };
    for y in 0..screen.height {
        for x in 0..screen.width {
            let (at, top) = (x as f32 * WIDTH, y as f32 * HEIGHT);
            painter.fill_rect(Rect::new(at, top, WIDTH, HEIGHT), rgb(colors(x, y).1));
        }
    }
    for y in 0..screen.height {
        for x in 0..screen.width {
            let cell = screen.cell(x, y);
            let (at, top) = (x as f32 * WIDTH, y as f32 * HEIGHT);
            let (fg, _) = colors(x, y);
            let fg = rgb(fg);
            let columns = if cell.wide { 2.0 } else { 1.0 };
            if cell.pen.underline || cell.pen.link.is_some() {
                painter.fill_rect(Rect::new(at, top + 19.0, WIDTH, 1.0), fg);
            }
            if cell.pen.strike {
                painter.fill_rect(Rect::new(at, top + 11.0, WIDTH, 1.0), fg);
            }
            let Some(c) = cell.text.chars().next().filter(|c| *c != ' ') else {
                continue;
            };
            if draw_block(&mut painter, c, at, top, fg) {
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
                let glyph = fonts.font(id).glyph(c)?;
                Some((id, glyph, *family == families[0]))
            });
            let Some((id, glyph, is_own)) = found else {
                painter.fill_rect(
                    Rect::new(at + 1.0, top + 4.0, columns * WIDTH - 2.0, HEIGHT - 8.0),
                    fg,
                );
                continue;
            };
            let font = fonts.font(id);
            // Other fonts are fitted into the cells.
            let advance = font.advance(glyph, SIZE);
            let fits = (columns * WIDTH / advance.max(1.0)).min(1.0);
            let size = if is_own { SIZE } else { SIZE * fits };
            let left = (columns * WIDTH - font.advance(glyph, size)) / 2.0;
            let mut sink = Sink(Path::new());
            font.outline(glyph, size, &mut sink);
            let slant = if cell.pen.italic { -0.2 } else { 0.0 };
            painter.save();
            painter.transform(&Affine {
                a: 1.0,
                b: 0.0,
                c: slant,
                d: 1.0,
                e: at + left,
                f: top + 17.0,
            });
            painter.fill_path(&sink.0, FillRule::NonZero, &fg.into());
            painter.restore();
        }
    }
    if let Some((x, y)) = screen.cursor() {
        let width = if screen.cursor_style == 5 { 2.0 } else { WIDTH };
        let place = Rect::new(x as f32 * WIDTH, y as f32 * HEIGHT, width, HEIGHT);
        painter.fill_rect(place, Paint::hex(0xffff_ff99));
    }
    drop(painter);
    pixels
}

/// Blocks and dots, which terminals draw themselves so that they meet.
fn draw_block(painter: &mut impl Painter, c: char, x: f32, y: f32, color: Paint) -> bool {
    let mut part = |left: f32, top: f32, right: f32, bottom: f32| {
        painter.fill_rect(
            Rect::new(
                x + left * WIDTH,
                y + top * HEIGHT,
                (right - left) * WIDTH,
                (bottom - top) * HEIGHT,
            ),
            color,
        );
    };
    let n = c as u32;
    match n {
        0x2580 => part(0.0, 0.0, 1.0, 0.5),
        0x2581..=0x2588 => part(0.0, 1.0 - (n - 0x2580) as f32 / 8.0, 1.0, 1.0),
        0x2589..=0x258F => part(0.0, 0.0, (0x2590 - n) as f32 / 8.0, 1.0),
        0x2590 => part(0.5, 0.0, 1.0, 1.0),
        0x2594 => part(0.0, 0.0, 1.0, 0.125),
        0x2595 => part(0.875, 0.0, 1.0, 1.0),
        0x2596..=0x259F => {
            // Top left, top right, bottom left, bottom right.
            const PARTS: [u8; 10] = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14];
            let bits = PARTS[(n - 0x2596) as usize];
            for k in (0..4).filter(|k| bits >> k & 1 != 0) {
                let (left, top) = ((k % 2) as f32 / 2.0, (k / 2) as f32 / 2.0);
                part(left, top, left + 0.5, top + 0.5);
            }
        }
        0x2800..=0x28FF => {
            const DOTS: [(f32, f32); 8] = [
                (0.0, 0.0),
                (0.0, 1.0),
                (0.0, 2.0),
                (1.0, 0.0),
                (1.0, 1.0),
                (1.0, 2.0),
                (0.0, 3.0),
                (1.0, 3.0),
            ];
            for (k, (left, top)) in DOTS.iter().enumerate() {
                if (n - 0x2800) >> k & 1 != 0 {
                    let (left, top) = (0.15 + left * 0.5, 0.06 + top * 0.25);
                    part(left, top, left + 0.22, top + 0.1);
                }
            }
        }
        _ => return false,
    }
    true
}

/// Writes a picture to look at, if `MOSAIC_PICTURES` names a folder.
pub fn save(name: &str, screen: &Emulator, palette: &Palette) {
    if let Some(folder) = std::env::var_os("MOSAIC_PICTURES") {
        assert!(
            cfg!(feature = "pictures"),
            "pictures have no letters without `--features pictures`"
        );
        let file = File::new(&folder).join(format!("{name}.png"));
        let picture = mosaic_paint::png::encode(&draw(screen, palette));
        std::fs::write(file, picture).expect("can't write");
    }
}
