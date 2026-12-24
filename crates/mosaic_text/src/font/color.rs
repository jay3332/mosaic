//! Glyphs with their own colors: layered shapes (`COLR`) and pictures (`sbix`, `CBDT`).

use super::{Font, OutlineSink, emjc, outline::Placed};
use read_fonts::{
    TableProvider,
    model::{
        self,
        glyph::{
            GlyphSourceOrder,
            bitmap::{Origin, Pixels},
            color::{Brush, Color, CompositeMode, PaintSink},
            outline::{DrawMemory, DrawOptions, OutlineGlyphs},
        },
    },
    types::{BoundingBox, GlyphId, Matrix, Tag},
};
use std::borrow::Cow;

/// Tables with color pictures. Black and white ones (`EBDT`) look worse than outlines at any size we draw.
pub(super) const BITMAPS: GlyphSourceOrder = GlyphSourceOrder::COLOR_BITMAPS;

/// `[xx, yx, xy, yy, dx, dy]`: `x' = xx*x + xy*y + dx`, `y' = yx*x + yy*y + dy`.
pub type Transform = [f32; 6];

/// How layers combine. The numbers are those of the `COLR` table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Composite {
    Clear,
    Source,
    Destination,
    SourceOver,
    DestinationOver,
    SourceIn,
    DestinationIn,
    SourceOut,
    DestinationOut,
    SourceAtop,
    DestinationAtop,
    Xor,
    Plus,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Multiply,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl Composite {
    const ALL: [Self; 28] = [
        Self::Clear,
        Self::Source,
        Self::Destination,
        Self::SourceOver,
        Self::DestinationOver,
        Self::SourceIn,
        Self::DestinationIn,
        Self::SourceOut,
        Self::DestinationOut,
        Self::SourceAtop,
        Self::DestinationAtop,
        Self::Xor,
        Self::Plus,
        Self::Screen,
        Self::Overlay,
        Self::Darken,
        Self::Lighten,
        Self::ColorDodge,
        Self::ColorBurn,
        Self::HardLight,
        Self::SoftLight,
        Self::Difference,
        Self::Exclusion,
        Self::Multiply,
        Self::Hue,
        Self::Saturation,
        Self::Color,
        Self::Luminosity,
    ];

    fn from_table(mode: CompositeMode) -> Self {
        Self::ALL
            .get(mode as usize)
            .copied()
            .unwrap_or(Self::SourceOver)
    }
}

/// What a gradient does outside its ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Extend {
    /// Keeps the last color.
    Pad,
    /// Starts again.
    Repeat,
    /// Goes back and forth.
    Reflect,
}

/// A color at a place along a gradient.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ColorStop {
    /// 0 is the start, 1 the end.
    pub offset: f32,
    /// `0xRRGGBBAA`, not premultiplied.
    pub color: u32,
}

/// What an area is filled with. Points are in the space of the transform that comes with the fill.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fill<'a> {
    /// One color, `0xRRGGBBAA`.
    Solid(u32),
    /// Colors change along a line.
    Linear {
        /// Where the first stop is.
        from: (f32, f32),
        /// Where the last stop is.
        to: (f32, f32),
        /// Colors along the way.
        stops: &'a [ColorStop],
        /// Outside the ends.
        extend: Extend,
    },
    /// Colors change from one circle to another.
    Radial {
        /// Center and radius of the first circle.
        from: (f32, f32, f32),
        /// Center and radius of the second circle.
        to: (f32, f32, f32),
        /// Colors along the way.
        stops: &'a [ColorStop],
        /// Outside the ends.
        extend: Extend,
    },
    /// Colors change around a point.
    Sweep {
        /// The point.
        center: (f32, f32),
        /// Angle of the first stop, in degrees clockwise from the right with y going up.
        start: f32,
        /// Angle of the last stop.
        end: f32,
        /// Colors along the way.
        stops: &'a [ColorStop],
        /// Outside the ends.
        extend: Extend,
    },
}

/// Receives the steps that paint a color glyph.
///
/// Shapes arrive through [`OutlineSink`], in px like those of [`Font::outline`], between `begin_clip` and
/// `end_clip`. A shape limits everything until its `pop_clip`; clips nest.
pub trait ColorSink: OutlineSink {
    /// The path that follows is a clip.
    fn begin_clip(&mut self);
    /// The clip's path is complete. It may be empty, which hides everything inside.
    fn end_clip(&mut self);
    /// Removes the last clip.
    fn pop_clip(&mut self);
    /// Fills the current clip. `transform` places the fill's points in px.
    fn fill(&mut self, fill: Fill<'_>, transform: &Transform);
    /// What follows goes into a layer of its own.
    fn push_layer(&mut self);
    /// Combines the last layer with what is below it.
    fn pop_layer(&mut self, mode: Composite);
}

fn product(a: &Transform, b: &Transform) -> Transform {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

/// Turns the callbacks of the font reader into ours.
struct Adapter<'a> {
    outlines: OutlineGlyphs<'a>,
    palette: &'a [Color],
    text_color: u32,
    transforms: Vec<Transform>,
    stops: Vec<ColorStop>,
    sink: &'a mut dyn ColorSink,
}

impl Adapter<'_> {
    fn top(&self) -> Transform {
        self.transforms[self.transforms.len() - 1]
    }

    fn color(&self, index: u16, alpha: f32) -> u32 {
        // 0xFFFF is the color of the text around it.
        let rgba = match self.palette.get(usize::from(index)) {
            Some(c) if index != 0xFFFF => {
                u32::from_be_bytes([c.red(), c.green(), c.blue(), c.alpha()])
            }
            _ => self.text_color,
        };
        let a = (rgba & 0xFF) as f32 * alpha.clamp(0.0, 1.0);
        rgba & !0xFF | a.round() as u32
    }
}

impl PaintSink for Adapter<'_> {
    fn push_transform(&mut self, t: Matrix<f32>) {
        let next = product(&self.top(), &[t.xx, t.yx, t.xy, t.yy, t.dx, t.dy]);
        self.transforms.push(next);
    }
    fn pop_transform(&mut self) {
        // The first one, which is ours, always stays.
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }
    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let matrix = self.top();
        self.sink.begin_clip();
        if let Some(outline) = self.outlines.get(glyph) {
            // The part before any damage is as good as it gets.
            let _ = outline.draw(
                &DrawOptions::new(),
                DrawMemory::Scratch,
                &mut Placed {
                    sink: &mut Paths(self.sink),
                    matrix,
                },
            );
        }
        self.sink.end_clip();
    }
    fn push_clip_box(&mut self, b: BoundingBox<f32>) {
        use read_fonts::model::glyph::outline::PathSink;
        let matrix = self.top();
        self.sink.begin_clip();
        let mut placed = Placed {
            sink: &mut Paths(self.sink),
            matrix,
        };
        placed.move_to(b.x_min, b.y_min);
        placed.line_to(b.x_max, b.y_min);
        placed.line_to(b.x_max, b.y_max);
        placed.line_to(b.x_min, b.y_max);
        PathSink::close(&mut placed);
        self.sink.end_clip();
    }
    fn pop_clip(&mut self) {
        self.sink.pop_clip();
    }
    fn fill(&mut self, brush: Brush<'_>) {
        let transform = self.top();
        let mut stops = std::mem::take(&mut self.stops);
        stops.clear();
        let mut collect = |from: &[read_fonts::model::glyph::color::ColorStop]| {
            stops.extend(from.iter().map(|s| ColorStop {
                offset: s.offset,
                color: self.color(s.palette_index, s.alpha),
            }));
        };
        let extend = |e| match e {
            read_fonts::model::glyph::color::Extend::Repeat => Extend::Repeat,
            read_fonts::model::glyph::color::Extend::Reflect => Extend::Reflect,
            _ => Extend::Pad,
        };
        let fill = match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => Fill::Solid(self.color(palette_index, alpha)),
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend: e,
            } => {
                collect(color_stops);
                Fill::Linear {
                    from: (p0.x, p0.y),
                    to: (p1.x, p1.y),
                    stops: &stops,
                    extend: extend(e),
                }
            }
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend: e,
            } => {
                collect(color_stops);
                Fill::Radial {
                    from: (c0.x, c0.y, r0),
                    to: (c1.x, c1.y, r1),
                    stops: &stops,
                    extend: extend(e),
                }
            }
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend: e,
            } => {
                collect(color_stops);
                Fill::Sweep {
                    center: (c0.x, c0.y),
                    start: start_angle,
                    end: end_angle,
                    stops: &stops,
                    extend: extend(e),
                }
            }
        };
        self.sink.fill(fill, &transform);
        self.stops = stops;
    }
    fn push_layer(&mut self, _: CompositeMode) {
        self.sink.push_layer();
    }
    fn pop_layer_with_mode(&mut self, mode: CompositeMode) {
        self.sink.pop_layer(Composite::from_table(mode));
    }
}

/// Lends a color sink out as an outline sink.
struct Paths<'a>(&'a mut dyn ColorSink);

impl OutlineSink for Paths<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(cx, cy, x, y);
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.cubic_to(ax, ay, bx, by, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// The pixels of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitmapPixels<'a> {
    /// A PNG file.
    Png(&'a [u8]),
    /// Rows of blue, green, red and alpha bytes, premultiplied.
    Bgra {
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
        /// `width * height * 4` bytes.
        data: &'a [u8],
    },
    /// The format that an iPhone has for emoji.
    Emjc(&'a [u8]),
}

impl<'a> BitmapPixels<'a> {
    /// Width, height, and rows of blue, green, red and alpha bytes, premultiplied. Nothing for a PNG file, and for a
    /// damaged picture.
    pub fn bgra(self) -> Option<(u32, u32, Cow<'a, [u8]>)> {
        match self {
            Self::Png(_) => None,
            Self::Bgra {
                width,
                height,
                data,
            } => Some((width, height, data.into())),
            Self::Emjc(data) => {
                let (width, height) = emjc::size(data)?;
                Some((width, height, emjc::decode(data)?.into()))
            }
        }
    }
}

/// A glyph that is a picture, and the rectangle to scale it to, in px from the glyph's origin with y going down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphBitmap<'a> {
    /// The picture.
    pub pixels: BitmapPixels<'a>,
    /// Left edge.
    pub x: f32,
    /// Top edge. Usually negative: above the baseline.
    pub y: f32,
    /// Width to draw at.
    pub width: f32,
    /// Height to draw at.
    pub height: f32,
    /// Left and right have to be exchanged, as for a person who walks the other way.
    pub mirrored: bool,
}

/// A picture that only Apple's fonts have.
pub(super) struct ApplePicture<'a> {
    pixels: BitmapPixels<'a>,
    /// Width and height in pixels, and how many pixels an em has.
    size: [f32; 2],
    per_em: f32,
    /// Lower left corner, in pixels.
    at: [f32; 2],
    mirrored: bool,
}

/// Looks for a picture of Apple's: another one in a mirror, or in the format of an iPhone. Of all sizes it is the
/// smallest one that is large enough for `size`, and the largest one for 0 or if none is.
pub(super) fn apple_picture(
    font: &model::Font,
    glyph: GlyphId,
    size: f32,
) -> Option<ApplePicture<'_>> {
    let size = if size > 0.0 { size } else { f32::INFINITY };
    let table = font.tables().sbix().ok()?;
    let mut best: Option<ApplePicture> = None;
    for strike in table.strikes().iter().flatten() {
        let per_em = f32::from(strike.ppem());
        if per_em == 0.0
            || best.as_ref().is_some_and(|best| {
                let (new, old) = (per_em, best.per_em);
                !(size <= new && new < old || size > old && new > old)
            })
        {
            continue;
        }
        let mut entry = strike.glyph_data(glyph).ok()?;
        let mut mirrored = false;
        // One that refers to another one, which has the pixels.
        if let Some(e) = &entry
            && [b"flip", b"dupe"].contains(&&e.graphic_type().to_be_bytes())
        {
            mirrored = e.graphic_type() == Tag::new(b"flip");
            let other = u16::from_be_bytes(*e.data().first_chunk()?);
            entry = strike.glyph_data(other.into()).ok()?;
        }
        let Some(entry) = entry else { continue };
        let data = entry.data();
        let (pixels, (width, height)) = match &entry.graphic_type().to_be_bytes() {
            b"emjc" => (BitmapPixels::Emjc(data), emjc::size(data)?),
            b"png " => {
                // The first part of the file has the size.
                let side = |at: usize| Some(u32::from_be_bytes(*data.get(at..)?.first_chunk()?));
                (BitmapPixels::Png(data), (side(16)?, side(20)?))
            }
            _ => continue,
        };
        best = Some(ApplePicture {
            pixels,
            size: [width as f32, height as f32],
            per_em,
            at: [
                f32::from(entry.origin_offset_x()),
                f32::from(entry.origin_offset_y()),
            ],
            mirrored,
        });
    }
    best
}

impl Font {
    /// Paints a glyph made of colored shapes. `text_color` (`0xRRGGBBAA`) is used where the font asks for the color of
    /// the text. Returns false, without having painted anything, for other glyphs.
    pub fn paint_color(
        &self,
        glyph: u32,
        size: f32,
        text_color: u32,
        sink: &mut dyn ColorSink,
    ) -> bool {
        let Some(model) = self.model().filter(|_| self.has_color) else {
            return false;
        };
        let Some(glyph) = model.color_glyphs().get(GlyphId::new(glyph)) else {
            return false;
        };
        let scale = size / f32::from(model.units_per_em());
        let palettes = model.palettes();
        let palette = palettes.get(0);
        let mut adapter = Adapter {
            outlines: model.outline_glyphs(),
            palette: palette.as_ref().map_or(&[], |p| p.colors()),
            text_color,
            transforms: vec![[scale, 0.0, 0.0, -scale, 0.0, 0.0]],
            stops: Vec::new(),
            sink,
        };
        // An error means a damaged paint graph; what came before it has been painted.
        let _ = glyph.paint(&mut adapter);
        true
    }

    /// The picture for a glyph, from the strike closest to `size` device pixels, placed for text of that size.
    pub fn bitmap(&self, glyph: u32, size: f32) -> Option<GlyphBitmap<'_>> {
        let model = self.model().filter(|_| self.has_bitmaps)?;
        let (size, right, down) = match self.picture(size) {
            Some(p) => (p.size, p.right, p.down),
            None => (size, 0.0, 0.0),
        };
        let glyph = GlyphId::new(glyph);
        let bitmap = model
            .bitmap_strikes_with(BITMAPS)
            .select_bitmap(glyph, Some(size));
        let Some(bitmap) = bitmap else {
            let picture = apple_picture(model, glyph, size).filter(|_| self.has_pictures)?;
            let scale = size / picture.per_em;
            let [width, height] = picture.size.map(|v| v * scale);
            return Some(GlyphBitmap {
                pixels: picture.pixels,
                x: picture.at[0] * scale + right,
                y: down - picture.at[1] * scale - height,
                width,
                height,
                mirrored: picture.mirrored,
            });
        };
        let pixels = match bitmap.pixels() {
            Pixels::Png(data) => BitmapPixels::Png(data),
            Pixels::Bgra(b) => BitmapPixels::Bgra {
                width: b.width(),
                height: b.height(),
                data: b.data(),
            },
            Pixels::Mask(_) => return None,
        };
        let unit = size / f32::from(model.units_per_em());
        let (sx, sy) = (
            size / f32::from(bitmap.ppem_x().max(1)),
            size / f32::from(bitmap.ppem_y().max(1)),
        );
        let (width, height) = (bitmap.width() as f32 * sx, bitmap.height() as f32 * sy);
        // Height of the top edge above the baseline.
        let top = bitmap.y_bearing() as f32 * unit
            + bitmap.inner_y_bearing() as f32 * sy
            + if bitmap.origin() == Origin::BottomLeft {
                height
            } else {
                0.0
            };
        Some(GlyphBitmap {
            pixels,
            x: bitmap.x_bearing() as f32 * unit + bitmap.inner_x_bearing() as f32 * sx + right,
            y: down - top,
            width,
            height,
            mirrored: false,
        })
    }
}
