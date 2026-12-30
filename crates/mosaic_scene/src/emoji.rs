//! Letters with colors of their own, drawn once into a picture.

use mosaic_paint::{
    Affine, Color, FillRule, IRect, Image, Painter, Path, Pixmap, Point as PxPoint, Rect as PxRect,
    Renderer,
};
use mosaic_text::{
    BitmapPixels, ColorSink, ColorStop, Composite, Extend, Fill, Font, GlyphBitmap, GlyphFormat,
    OutlineSink, PaintedSign, Transform,
};

use crate::glyphs::{Outline, around};

/// Pictures larger than this on a side are cut.
const LARGEST: i32 = 1024;

/// The picture of a letter at a size, and where it goes relative to the letter's origin. Nothing if its font has no
/// colors for it, or they can't be read.
pub(crate) fn draw(
    font: &Font,
    glyph: u32,
    size: f32,
    color: u32,
    renderer: &mut Renderer,
) -> Option<(Image, IRect)> {
    match font.format(glyph) {
        GlyphFormat::Outline => None,
        GlyphFormat::Bitmap if let Some(sign) = font.paint_sign(glyph, size, color | 0xff) => {
            painted(sign)
        }
        GlyphFormat::Bitmap => picture(&font.bitmap(glyph, size)?, renderer),
        GlyphFormat::Color => {
            let mut extent = Reach::default();
            if !font.paint_color(glyph, size, color, &mut extent) {
                return None;
            }
            let area = limited(extent.all);
            if area.is_empty() {
                return Some((Image::new(Pixmap::new(1, 1)), IRect::new(0, 0, 1, 1)));
            }
            let (width, height) = (area.width() as u32, area.height() as u32);
            let mut layers = Layers {
                renderer,
                area,
                path: Path::new(),
                clips: Vec::new(),
                cover: Pixmap::new(width, height),
                layers: vec![Pixmap::new(width, height)],
            };
            font.paint_color(glyph, size, color, &mut layers);
            while layers.layers.len() > 1 {
                layers.pop_layer(Composite::SourceOver);
            }
            Some((Image::new(layers.layers.pop()?), area))
        }
    }
}

fn limited(r: PxRect) -> IRect {
    let r = r.outer();
    IRect {
        left: r.left.max(-LARGEST),
        top: r.top.max(-LARGEST),
        right: r.right.min(LARGEST),
        bottom: r.bottom.min(LARGEST),
    }
}

/// A picture that something else has painted, in the size of the text.
fn painted(sign: PaintedSign) -> Option<(Image, IRect)> {
    let (width, height) = (sign.width, sign.height);
    let (pixels, _) = sign.pixels.as_chunks::<4>();
    let pixels = pixels
        .iter()
        .map(|p| Color::hex(u32::from_be_bytes(*p)).premultiplied());
    let pixmap = Pixmap::from_pixels(width, height, pixels.collect())?;
    let area = IRect::new(sign.left, sign.top, width as i32, height as i32);
    Some((Image::new(pixmap), area))
}

/// A picture from the font, scaled to the size of the text.
fn picture(bitmap: &GlyphBitmap<'_>, renderer: &mut Renderer) -> Option<(Image, IRect)> {
    let mut pixmap = match bitmap.pixels {
        #[cfg(feature = "picture-emoji")]
        BitmapPixels::Png(data) => mosaic_paint::png::decode(data).ok()?,
        #[cfg(not(feature = "picture-emoji"))]
        BitmapPixels::Png(_) => return None,
        other => {
            let (width, height, data) = other.bgra()?;
            let (pixels, _) = data.as_chunks::<4>();
            let pixels = pixels
                .iter()
                .map(|&[b, g, r, a]| u32::from_le_bytes([r, g, b, a]))
                .collect();
            Pixmap::from_pixels(width, height, pixels)?
        }
    };
    if bitmap.mirrored {
        let width = pixmap.width() as usize;
        let rows = pixmap.pixels_mut().chunks_mut(width);
        rows.for_each(<[u32]>::reverse);
    }
    let whole = PxRect::new(bitmap.x, bitmap.y, bitmap.width, bitmap.height);
    let area = limited(whole);
    if area.is_empty() {
        return None;
    }
    let mut out = Pixmap::new(area.width() as u32, area.height() as u32);
    let bounds = out.bounds();
    let mut canvas = renderer.paint(&mut out, bounds);
    canvas.transform(&Affine::translate(-area.left as f32, -area.top as f32));
    canvas.image(&Image::new(pixmap), whole, 1.0);
    drop(canvas);
    Some((Image::new(out), area))
}

/// Finds out how large a letter is.
#[derive(Default)]
struct Reach {
    path: Path,
    all: PxRect,
}

impl OutlineSink for Reach {
    fn move_to(&mut self, x: f32, y: f32) {
        Outline(&mut self.path).move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        Outline(&mut self.path).line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        Outline(&mut self.path).quad_to(cx, cy, x, y);
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        Outline(&mut self.path).cubic_to(ax, ay, bx, by, x, y);
    }
    fn close(&mut self) {}
}

impl ColorSink for Reach {
    fn begin_clip(&mut self) {
        self.path.clear();
    }
    fn end_clip(&mut self) {
        let b = self.path.bounds();
        if !self.path.is_empty() {
            self.all = if self.all.is_empty() {
                b
            } else {
                PxRect {
                    left: self.all.left.min(b.left),
                    top: self.all.top.min(b.top),
                    right: self.all.right.max(b.right),
                    bottom: self.all.bottom.max(b.bottom),
                }
            };
        }
    }
    fn pop_clip(&mut self) {}
    fn fill(&mut self, _: Fill<'_>, _: &Transform) {}
    fn push_layer(&mut self) {}
    fn pop_layer(&mut self, _: Composite) {}
}

/// Draws the steps of a letter.
struct Layers<'a> {
    renderer: &'a mut Renderer,
    /// The part of the letter's plane that the pictures are.
    area: IRect,
    path: Path,
    clips: Vec<Path>,
    /// How much of each pixel the current clips leave.
    cover: Pixmap,
    /// The last one is painted on.
    layers: Vec<Pixmap>,
}

impl OutlineSink for Layers<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        Outline(&mut self.path).move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        Outline(&mut self.path).line_to(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        Outline(&mut self.path).quad_to(cx, cy, x, y);
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        Outline(&mut self.path).cubic_to(ax, ay, bx, by, x, y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

impl ColorSink for Layers<'_> {
    fn begin_clip(&mut self) {
        self.path.clear();
    }

    fn end_clip(&mut self) {
        self.clips.push(std::mem::take(&mut self.path));
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, fill: Fill<'_>, transform: &Transform) {
        let [xx, yx, xy, yy, dx, dy] = *transform;
        let Some(back) = Affine::new(xx, yx, xy, yy, dx, dy).invert() else {
            return;
        };
        let (width, height) = (self.cover.width(), self.cover.height());
        self.cover.reset(width, height);
        let bounds = self.cover.bounds();
        let mut canvas = self.renderer.paint(&mut self.cover, bounds);
        let (left, top) = (self.area.left as f32, self.area.top as f32);
        canvas.transform(&Affine::translate(-left, -top));
        for clip in &self.clips {
            canvas.clip_path(clip, FillRule::NonZero);
        }
        canvas.fill_rect(around(self.area), Color::WHITE);
        drop(canvas);

        let Some(to) = self.layers.last_mut() else {
            return;
        };
        let rows = to.pixels_mut().chunks_exact_mut(width as usize);
        for (y, (to, cover)) in rows
            .zip(self.cover.pixels().chunks_exact(width as usize))
            .enumerate()
        {
            for (x, (to, cover)) in to.iter_mut().zip(cover).enumerate() {
                let cover = cover >> 24;
                if cover == 0 {
                    continue;
                }
                let at = PxPoint::new(left + x as f32 + 0.5, top + y as f32 + 0.5);
                let color = shade(&fill, back.apply(at)).map(|c| c * cover as f32 / 255.0);
                *to = pack(combine(unpack(*to), color, Composite::SourceOver));
            }
        }
    }

    fn push_layer(&mut self) {
        self.layers
            .push(Pixmap::new(self.cover.width(), self.cover.height()));
    }

    fn pop_layer(&mut self, mode: Composite) {
        if self.layers.len() < 2 {
            return;
        }
        if let Some(from) = self.layers.pop()
            && let Some(to) = self.layers.last_mut()
        {
            for (to, from) in to.pixels_mut().iter_mut().zip(from.pixels()) {
                *to = pack(combine(unpack(*to), unpack(*from), mode));
            }
        }
    }
}

/// A premultiplied color, each part from 0 to 1.
type Rgba = [f32; 4];

fn unpack(p: u32) -> Rgba {
    p.to_le_bytes().map(|c| f32::from(c) / 255.0)
}

fn pack(c: Rgba) -> u32 {
    let a = c[3].clamp(0.0, 1.0);
    u32::from_le_bytes(c.map(|c| (c.clamp(0.0, a) * 255.0 + 0.5) as u8))
}

fn premultiplied(color: u32) -> Rgba {
    unpack(Color::hex(color).premultiplied())
}

/// The color of a fill at a point.
fn shade(fill: &Fill<'_>, p: PxPoint) -> Rgba {
    match *fill {
        Fill::Solid(color) => premultiplied(color),
        Fill::Linear {
            from,
            to,
            stops,
            extend,
        } => {
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let length = dx * dx + dy * dy;
            let along = (p.x - from.0) * dx + (p.y - from.1) * dy;
            along_stops(
                stops,
                extend,
                if length > 0.0 { along / length } else { 0.0 },
            )
        }
        Fill::Radial {
            from,
            to,
            stops,
            extend,
        } => match between_circles(from, to, p) {
            Some(at) => along_stops(stops, extend, at),
            None => [0.0; 4],
        },
        Fill::Sweep {
            center,
            start,
            end,
            stops,
            extend,
        } => {
            let angle = (-(p.y - center.1)).atan2(p.x - center.0).to_degrees();
            let angle = angle.rem_euclid(360.0);
            let turn = end - start;
            along_stops(
                stops,
                extend,
                if turn == 0.0 {
                    0.0
                } else {
                    (angle - start) / turn
                },
            )
        }
    }
}

/// Which circle between two circles, or beyond them, goes through a point: 0 is the first, 1 the second. The largest
/// if there are two.
fn between_circles(from: (f32, f32, f32), to: (f32, f32, f32), p: PxPoint) -> Option<f32> {
    let (cx, cy, cr) = (to.0 - from.0, to.1 - from.1, to.2 - from.2);
    let (px, py) = (p.x - from.0, p.y - from.1);
    let a = cx * cx + cy * cy - cr * cr;
    let b = px * cx + py * cy + from.2 * cr;
    let c = px * px + py * py - from.2 * from.2;
    let fits = |t: &f32| t.is_finite() && from.2 + t * cr >= 0.0;
    if a.abs() < 1e-6 {
        return Some(c / (2.0 * b)).filter(fits);
    }
    let root = (b * b - a * c).sqrt();
    let (one, two) = ((b + root) / a, (b - root) / a);
    [one.max(two), one.min(two)].into_iter().find(fits)
}

fn along_stops(stops: &[ColorStop], extend: Extend, at: f32) -> Rgba {
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return [0.0; 4];
    };
    let length = last.offset - first.offset;
    let at = match extend {
        _ if length <= 0.0 => at,
        Extend::Pad => at,
        Extend::Repeat => first.offset + (at - first.offset).rem_euclid(length),
        Extend::Reflect => {
            let there = (at - first.offset).rem_euclid(2.0 * length);
            first.offset + length - (there - length).abs()
        }
    };
    let after = stops.partition_point(|s| s.offset <= at);
    if after == 0 {
        return premultiplied(first.color);
    }
    let low = &stops[after - 1];
    let Some(high) = stops.get(after) else {
        return premultiplied(last.color);
    };
    let part = (at - low.offset) / (high.offset - low.offset);
    let (low, high) = (premultiplied(low.color), premultiplied(high.color));
    std::array::from_fn(|i| low[i] + (high[i] - low[i]) * part)
}

/// Puts `over` on `under`.
fn combine(under: Rgba, over: Rgba, mode: Composite) -> Rgba {
    use Composite as C;
    let (ua, oa) = (under[3], over[3]);
    let mixed = |of_over: f32, of_under: f32| -> Rgba {
        std::array::from_fn(|i| over[i] * of_over + under[i] * of_under)
    };
    // Blends every channel of the straight colors where both are, and adds what is only in one of them.
    let blended = |f: fn(f32, f32) -> f32| -> Rgba {
        let straight = |c: f32, a: f32| if a > 0.0 { c / a } else { 0.0 };
        let mut out = mixed(1.0 - ua, 1.0 - oa);
        for i in 0..3 {
            out[i] += oa * ua * f(straight(under[i], ua), straight(over[i], oa));
        }
        out[3] = oa + ua - oa * ua;
        out
    };
    match mode {
        C::Clear => [0.0; 4],
        C::Source => over,
        C::Destination => under,
        C::DestinationOver => mixed(1.0 - ua, 1.0),
        C::SourceIn => mixed(ua, 0.0),
        C::DestinationIn => mixed(0.0, oa),
        C::SourceOut => mixed(1.0 - ua, 0.0),
        C::DestinationOut => mixed(0.0, 1.0 - oa),
        C::SourceAtop => mixed(ua, 1.0 - oa),
        C::DestinationAtop => mixed(1.0 - ua, oa),
        C::Xor => mixed(1.0 - ua, 1.0 - oa),
        C::Plus => mixed(1.0, 1.0).map(|c| c.min(1.0)),
        C::Multiply => blended(|u, o| u * o),
        C::Screen => blended(|u, o| u + o - u * o),
        C::Overlay => blended(|u, o| hard_light(o, u)),
        C::Darken => blended(f32::min),
        C::Lighten => blended(f32::max),
        C::ColorDodge => blended(|u, o| {
            if u == 0.0 {
                0.0
            } else {
                (u / (1.0 - o)).min(1.0)
            }
        }),
        C::ColorBurn => blended(|u, o| {
            if u >= 1.0 {
                1.0
            } else {
                1.0 - ((1.0 - u) / o).min(1.0)
            }
        }),
        C::HardLight => blended(hard_light),
        C::SoftLight => blended(|u, o| {
            if o <= 0.5 {
                return u - (1.0 - 2.0 * o) * u * (1.0 - u);
            }
            let d = if u <= 0.25 {
                ((16.0 * u - 12.0) * u + 4.0) * u
            } else {
                u.sqrt()
            };
            u + (2.0 * o - 1.0) * (d - u)
        }),
        C::Difference => blended(|u, o| (u - o).abs()),
        C::Exclusion => blended(|u, o| u + o - 2.0 * u * o),
        // No font in use mixes by hue, saturation or lightness.
        C::SourceOver | C::Hue | C::Saturation | C::Color | C::Luminosity => mixed(1.0, 1.0 - oa),
    }
}

fn hard_light(under: f32, over: f32) -> f32 {
    if over <= 0.5 {
        under * 2.0 * over
    } else {
        let over = 2.0 * over - 1.0;
        under + over - under * over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(offset: f32, color: u32) -> ColorStop {
        ColorStop { offset, color }
    }

    #[test]
    fn stops_extend() {
        let stops = [stop(0.0, 0xff), stop(1.0, 0xffff_ffff)];
        let grey = |extend, at| (along_stops(&stops, extend, at)[0] * 100.0).round();
        assert_eq!(grey(Extend::Pad, -1.0), 0.0);
        assert_eq!(grey(Extend::Pad, 0.25), 25.0);
        assert_eq!(grey(Extend::Pad, 9.0), 100.0);
        assert_eq!(grey(Extend::Repeat, 1.25), 25.0);
        assert_eq!(grey(Extend::Repeat, -0.25), 75.0);
        assert_eq!(grey(Extend::Reflect, 1.25), 75.0);
        assert_eq!(grey(Extend::Reflect, 2.25), 25.0);
        assert_eq!(along_stops(&[], Extend::Pad, 0.0), [0.0; 4]);
    }

    #[test]
    fn circles() {
        let at = |from, to, x| between_circles(from, to, PxPoint::new(x, 0.0));
        // Growing around one point.
        assert_eq!(at((0.0, 0.0, 0.0), (0.0, 0.0, 10.0), 5.0), Some(0.5));
        assert_eq!(at((0.0, 0.0, 10.0), (0.0, 0.0, 20.0), 5.0), Some(-0.5));
        // The same size: a tube, with nothing beside it.
        let tube = |x, y| between_circles((0.0, 0.0, 1.0), (10.0, 0.0, 1.0), PxPoint::new(x, y));
        assert_eq!(tube(5.0, 0.0), Some(0.6));
        assert_eq!(tube(5.0, 2.0), None);
    }

    #[test]
    fn combining() {
        let (red, half) = ([1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.5, 0.5]);
        assert_eq!(
            combine(red, half, Composite::SourceOver),
            [0.5, 0.0, 0.5, 1.0]
        );
        assert_eq!(
            combine(red, half, Composite::DestinationIn),
            [0.5, 0.0, 0.0, 0.5]
        );
        assert_eq!(
            combine(red, half, Composite::Multiply),
            [0.5, 0.0, 0.0, 1.0]
        );
        assert_eq!(combine([0.0; 4], half, Composite::Multiply), half);
        assert_eq!(pack(unpack(0x8040_2010)), 0x8040_2010);
    }

    #[test]
    fn pictures_from_fonts() {
        // One white pixel, twice as large.
        let bitmap = GlyphBitmap {
            pixels: BitmapPixels::Bgra {
                width: 1,
                height: 1,
                data: &[10, 20, 30, 255],
            },
            x: 1.0,
            y: -2.0,
            width: 2.0,
            height: 2.0,
            mirrored: false,
        };
        let (image, area) = picture(&bitmap, &mut Renderer::new()).unwrap();
        assert_eq!(area, IRect::new(1, -2, 2, 2));
        assert_eq!(image.pixmap().pixels(), [0xff0a_141e; 4]);

        // Two pixels, as they are and exchanged.
        let two = |mirrored| {
            let bitmap = GlyphBitmap {
                pixels: BitmapPixels::Bgra {
                    width: 2,
                    height: 1,
                    data: &[10, 20, 30, 255, 40, 50, 60, 255],
                },
                height: 1.0,
                mirrored,
                ..bitmap
            };
            let (image, _) = picture(&bitmap, &mut Renderer::new()).unwrap();
            image.pixmap().pixels().to_vec()
        };
        assert_eq!(two(false), [0xff0a_141e, 0xff28_323c]);
        assert_eq!(two(true), [0xff28_323c, 0xff0a_141e]);
    }
}
