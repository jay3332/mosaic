//! Signs that come as pictures from somewhere else, because no font here has them.
//!
//! A page can't read the fonts of the system, and one with all emoji has some MB. The browser has them already, and can paint each into a picture.

use std::ops::Range;

use crate::{hash::Map, paragraph::Char, shape::Glyph, style::TextStyle};

/// Paints signs that no registered font has in color. See [`FontDb::set_painter`](crate::FontDb::set_painter).
#[derive(Clone, Copy, Debug)]
pub struct SignPainter {
    /// How wide a sign is, such as an emoji of three people, as a part of the size of the text.
    pub width: fn(&str) -> f32,
    /// Paints a sign for text of a size in px. The color, `0xRRGGBBAA`, is for one that has none of its own.
    pub paint: fn(&str, f32, u32) -> Option<PaintedSign>,
}

/// The picture of a sign.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PaintedSign {
    /// Where its left edge is, in px from the sign's origin.
    pub left: i32,
    /// Where its top edge is, going down. Usually negative: above the baseline.
    pub top: i32,
    /// Width in px.
    pub width: u32,
    /// Height in px.
    pub height: u32,
    /// `width * height * 4` bytes: rows of red, green, blue and alpha, not premultiplied.
    pub pixels: Vec<u8>,
}

/// The signs of a font that has none itself. The number of a glyph is a place in `all`.
pub(super) struct Painted {
    painter: SignPainter,
    all: Vec<(Box<str>, f32)>,
    numbers: Map<Box<str>, u32>,
}

impl Painted {
    pub fn new(painter: SignPainter) -> Self {
        Self {
            painter,
            all: Vec::new(),
            numbers: Map::default(),
        }
    }

    pub fn paint(&self, glyph: u32, size: f32, color: u32) -> Option<PaintedSign> {
        let (sign, _) = self.all.get(glyph as usize)?;
        (self.painter.paint)(sign, size, color)
    }

    pub fn width(&self, glyph: u32) -> Option<f32> {
        self.all.get(glyph as usize).map(|(_, width)| *width)
    }

    /// The glyph for a sign, and its width.
    fn glyph(&mut self, sign: String) -> (u32, f32) {
        if let Some(n) = self.numbers.get(&*sign) {
            return (*n, self.all[*n as usize].1);
        }
        let sign: Box<str> = sign.into();
        let width = (self.painter.width)(&sign);
        let n = self.all.len() as u32;
        self.all.push((sign.clone(), width));
        self.numbers.insert(sign, n);
        (n, width)
    }

    /// Turns characters into glyphs, one for each cluster.
    pub fn shape(
        &mut self,
        chars: &[Char],
        range: Range<usize>,
        style: &TextStyle,
        rtl: bool,
        out: &mut Vec<Glyph>,
    ) {
        let from = out.len();
        let mut at = range.start;
        while at < range.end {
            let later = &chars[at + 1..range.end];
            let more = later.iter().take_while(|c| !c.starts_cluster()).count();
            let cluster = &chars[at..=at + more];
            out.push(if cluster.iter().all(|c| c.props().is_ignorable()) {
                Glyph::hidden(at as u32)
            } else {
                let (glyph, width) = self.glyph(cluster.iter().map(|c| c.get()).collect());
                Glyph::new(glyph, at as u32, width * style.size)
            });
            at += cluster.len();
        }
        if rtl {
            out[from..].reverse();
        }
    }
}
