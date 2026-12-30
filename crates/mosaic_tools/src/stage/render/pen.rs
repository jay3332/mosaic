//! Writing labels on a picture.

use std::collections::HashMap;

use mosaic_paint::{
    Affine, Color, FillRule, GlyphMask, GlyphRasterizer, Painter, Path, PlacedGlyph, Point,
};
use mosaic_text::{
    FontDb, FontId, OutlineSink, Overflow, Paragraph, ParagraphStyle, Span, TextStyle, subpixel,
};

/// Fonts that are the same on every machine, and the letters that were drawn with them. All lengths are pixels of the picture.
pub(super) struct Pen {
    fonts: FontDb,
    raster: GlyphRasterizer,
    path: Path,
    letters: HashMap<(FontId, u32, u32, u8), GlyphMask>,
}

/// A piece of a label.
#[derive(Clone, Copy)]
pub(super) struct Words<'a> {
    pub text: &'a str,
    /// Stands out, and has the first of the two colors.
    pub is_strong: bool,
}

impl Pen {
    pub fn new() -> Self {
        Self {
            fonts: FontDb::bundled(),
            raster: GlyphRasterizer::new(),
            path: Path::new(),
            letters: HashMap::new(),
        }
    }

    /// A label in lines that are at most this wide. What needs more than `lines` of them ends with an ellipsis.
    pub fn label(&mut self, words: &[Words], size: f32, width: f32, lines: u32) -> Paragraph {
        let style = |is_strong| TextStyle {
            size,
            line: (size * 1.35).round(),
            weight: if is_strong { 600 } else { 450 },
            color: u16::from(!is_strong),
            ..TextStyle::default()
        };
        let spans = words.iter().map(|words| Span {
            text: words.text,
            style: style(words.is_strong),
        });
        let spans: Vec<Span> = spans.collect();
        let layout = ParagraphStyle {
            text: style(false),
            overflow: Overflow::Ellipsis,
            max_lines: lines,
            ..ParagraphStyle::default()
        };
        let mut label = Paragraph::new(&spans, layout);
        label.layout(&mut self.fonts, width);
        label
    }

    /// Lays a text out in one line, and says how wide that is.
    pub fn measure(&mut self, text: &mut Paragraph) -> f32 {
        text.layout(&mut self.fonts, f32::INFINITY).width
    }

    /// Paints a label with its upper left corner at a pixel.
    pub fn write(
        &mut self,
        painter: &mut dyn Painter,
        label: &Paragraph,
        (left, top): (i32, i32),
        colors: [Color; 2],
    ) {
        for run in (0..label.lines().len()).flat_map(|line| label.runs(line)) {
            let color = colors[usize::from(run.color).min(1)];
            for glyph in run.glyphs() {
                let (x, shift) = subpixel(glyph.x);
                let key = (run.font, glyph.id, run.size.to_bits(), shift);
                let mask = self.letters.entry(key).or_insert_with(|| {
                    self.path.clear();
                    let font = self.fonts.font(run.font);
                    font.outline(glyph.id, run.size, &mut Outline(&mut self.path));
                    let shift = Affine::translate(f32::from(shift) * 0.25, 0.0);
                    self.raster.mask(&self.path, &shift, FillRule::NonZero)
                });
                let placed = PlacedGlyph {
                    mask,
                    x: left + x,
                    y: top + glyph.y.round() as i32,
                };
                painter.glyphs(&[placed], &color.into());
            }
        }
    }
}

struct Outline<'a>(&'a mut Path);

impl OutlineSink for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(Point::new(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(Point::new(x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(Point::new(x1, y1), Point::new(x, y));
    }
    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0
            .cubic_to(Point::new(x1, y1), Point::new(x2, y2), Point::new(x, y));
    }
    fn close(&mut self) {
        self.0.close();
    }
}
