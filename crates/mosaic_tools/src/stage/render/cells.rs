//! What a terminal shows of a program, as a picture.

use mosaic_interp::data::Data;
use mosaic_interp::tools::Session;
use mosaic_paint::{Color, Painter, Pixmap, Rect, Renderer};
use mosaic_scene::Frame;
use mosaic_text::{Family, FontDb, Paragraph, TextStyle};
use mosaic_tui::{CELL_HEIGHT, CELL_WIDTH, Capabilities, Screen, Shown, block};

use super::pen::Pen;

/// How large letters are that are as wide as a cell, in px: those of the font for code are 0.6 of their size.
const LETTERS: f32 = CELL_WIDTH / 0.6;

/// The colors of a terminal that is dark, and of one that is light: of its letters, and behind them.
const COLORS: [(u32, u32); 2] = [(0xd6d6_dcff, 0x1313_16ff), (0x2425_2aff, 0xfbfb_fcff)];

/// How the terminals of today measure letters, for a scene in one.
pub(in crate::stage) fn fonts() -> FontDb {
    screen(false).fonts()
}

fn screen(is_dark: bool) -> Screen {
    let (foreground, background) = COLORS[usize::from(!is_dark)];
    let capabilities = Capabilities {
        foreground,
        background,
        joins: true,
        ..Capabilities::default()
    };
    Screen::new(capabilities, false)
}

/// The window of a session with those [`fonts`], down to a height in px.
pub(in crate::stage) fn in_cells(session: &mut Session, height: f32, scale: f32) -> Pixmap {
    let mut screen = screen(session.is_dark());
    if let Some(Data::Color(surface)) = session.token("color.surface") {
        screen.set_surface(Some(surface));
    }
    let size = session.at_rest(|scene| {
        let size = scene.window_size();
        let count = |side: f32, of: f32| (side / of).ceil().max(1.0) as i32;
        screen.resize(
            count(size.width, CELL_WIDTH),
            count(size.height, CELL_HEIGHT),
        );
        screen.show(scene, &Frame::default());
        size
    });
    let side = |side: f32| (side * scale).round().max(0.0) as u32;
    let mut picture = Pixmap::new(side(size.width), side(height.min(size.height)));
    let area = picture.bounds();
    let mut renderer = Renderer::new();
    let mut painter = renderer.paint(&mut picture, area);
    let all: Vec<Shown> = screen.shown().collect();
    // Letters can reach a little into the next cell, so what is behind them comes first.
    for cell in &all {
        painter.fill_rect(
            part(cell, [0.0, 0.0, 1.0, 1.0], scale),
            Color::hex(cell.behind),
        );
    }
    let mut pen = Pen::new();
    for cell in &all {
        letter(&mut painter, &mut pen, cell, scale);
    }
    drop(painter);
    picture
}

/// A part of a cell in whole pixels, so that it meets the next one.
fn part(cell: &Shown, [left, top, right, bottom]: [f32; 4], scale: f32) -> Rect {
    let x = |at: f32| {
        let at = cell.column as f32 + at * cell.columns as f32;
        (at * CELL_WIDTH * scale).round()
    };
    let y = |at: f32| ((cell.row as f32 + at) * CELL_HEIGHT * scale).round();
    Rect {
        left: x(left),
        top: y(top),
        right: x(right),
        bottom: y(bottom),
    }
}

fn letter(painter: &mut dyn Painter, pen: &mut Pen, cell: &Shown, scale: f32) {
    let color = Color::hex(cell.color);
    let mut letters = cell.text.chars();
    if let (Some(only), None) = (letters.next(), letters.next())
        && let Some(parts) = block(only)
    {
        for one in parts {
            painter.fill_rect(part(cell, one, scale), color);
        }
    } else if !cell.text.is_empty() {
        let style = TextStyle {
            family: Family::MONO,
            size: LETTERS * scale,
            line: CELL_HEIGHT * scale,
            weight: if cell.bold { 700 } else { 400 },
            italic: cell.italic,
            ..TextStyle::default()
        };
        let mut text = Paragraph::plain(&cell.text, style);
        let place = part(cell, [0.0, 0.0, 1.0, 1.0], scale);
        // What another font has isn't as wide as the cell.
        let left = (place.left + place.right - pen.measure(&mut text)) / 2.0;
        let at = (left.round() as i32, place.top as i32);
        pen.write(painter, &text, at, [color; 2]);
    }
    for (has_line, at) in [(cell.underline, 0.88), (cell.strike, 0.5)] {
        if has_line {
            painter.fill_rect(part(cell, [0.0, at, 1.0, at + 0.0625], scale), color);
        }
    }
}
