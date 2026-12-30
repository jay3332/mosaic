//! Painting: what each call of a [`Painter`] becomes.

use mosaic_paint::{
    Affine, BESIDE, Blend, BlurredBox, Border, Color, Computed, Coverage, FillRule, Fingerprint,
    GradientShape, IRect, Image, ImagePaint, Layer, LineStyle, Paint, Painter, Path, PixelShader,
    PlacedGlyph, Point, RRect, Rect, Sampled, Shadow, Span, Stroke, stretched,
};

use crate::blur;
use crate::device::{Device, Filter, Mix, Texture};
use crate::map::Map;
use crate::programs::{Pictures, Programs, Run, Shaders};
use crate::record::{Clip, Combine, Extra, HARD, MaskClip, Quad, Recorder, Uses, ink, kind};
use crate::tiles;

/// Shadows of larger corners are blurred as pictures.
const MAX_CORNER: f32 = 400.0;
/// Masks up to this size are kept as a whole, larger ones only where they can be seen.
const WHOLE_MASK: usize = 1024;
/// Clips that a shader goes through for every pixel. Further ones go into a mask together.
const MOST_CLIPS: u32 = 8;
/// Pictures up to this size go into the atlas.
const SMALL_PICTURE: u32 = 128;
/// Shadows with a larger deviation, in pixels, are computed at half the size, and so on.
const SHARP_SHADOW: f32 = 16.0;

/// A picture being painted by a [`Renderer`](crate::Renderer).
///
/// Nothing reaches the device before [`Renderer::finish`](crate::Renderer::finish). Layers that are still open when this
/// goes away are finished.
pub struct Canvas<'a> {
    pub(crate) r: &'a mut Recorder,
    pub(crate) device: &'a mut dyn Device,
}

/// How a quad is covered.
#[derive(Clone, Copy)]
struct Cover {
    kind: u32,
    shape: [f32; 4],
    more: [f32; 2],
    /// Page of the atlas plus 1.
    mask: u16,
}

const SOLID: Cover = Cover {
    kind: kind::SOLID,
    shape: [0.0; 4],
    more: [0.0; 2],
    mask: 0,
};

/// What a quad is painted with.
#[derive(Clone, Copy)]
struct Ink {
    color: u32,
    kind: u32,
    record: u32,
    /// Page of the atlas plus 1.
    page: u16,
    extra: Extra,
}

impl Ink {
    const fn color(color: u32) -> Self {
        Self {
            color,
            kind: 0,
            record: 0,
            page: 0,
            extra: Extra::None,
        }
    }
}

/// A rectangle without another one, in at most four parts.
pub(crate) fn without(area: IRect, hole: &IRect) -> [IRect; 4] {
    let hole = area.intersect(hole);
    if hole.is_empty() {
        return [area, IRect::EMPTY, IRect::EMPTY, IRect::EMPTY];
    }
    let part = |left, top, right, bottom| IRect {
        left,
        top,
        right,
        bottom,
    };
    [
        part(area.left, area.top, area.right, hole.top),
        part(area.left, hole.top, hole.left, hole.bottom),
        part(hole.right, hole.top, area.right, hole.bottom),
        part(area.left, hole.bottom, area.right, area.bottom),
    ]
}

/// The pixels in a rectangle, not counting those it covers only in part.
fn inner(left: f32, top: f32, right: f32, bottom: f32) -> IRect {
    let r = IRect {
        left: left.ceil() as i32,
        top: top.ceil() as i32,
        right: right.floor() as i32,
        bottom: bottom.floor() as i32,
    };
    if r.is_empty() { IRect::EMPTY } else { r }
}

/// A large rectangle of pixels that an upright shape covers completely.
fn interior(shape: &RRect) -> IRect {
    let r = shape.rect;
    let [tl, tr, br, bl] = shape.radii;
    let (left, right) = (tl.x.max(bl.x), tr.x.max(br.x));
    let (top, bottom) = (tl.y.max(tr.y), bl.y.max(br.y));
    // Between the upper and lower corners, between the left and right ones, and up to the middle of all.
    let k = 0.293;
    [
        inner(r.left, r.top + top, r.right, r.bottom - bottom),
        inner(r.left + left, r.top, r.right - right, r.bottom),
        inner(
            r.left + left * k,
            r.top + top * k,
            r.right - right * k,
            r.bottom - bottom * k,
        ),
    ]
    .into_iter()
    .max_by_key(|r| r.width() * r.height())
    .unwrap_or_default()
}

/// The whole pixels that are left out of a shadow because the shape will be painted there: above, between and below
/// the corners.
fn covered(shape: &RRect) -> [IRect; 3] {
    let r = shape.rect;
    let [tl, tr, br, bl] = shape.radii;
    let (upper, lower) = (r.top + tl.y.max(tr.y), r.bottom - bl.y.max(br.y));
    let (left, right) = (tl.x.max(bl.x), tr.x.max(br.x));
    let (above, below) = if upper <= lower {
        ((tl.x, tr.x), (bl.x, br.x))
    } else {
        ((left, right), (left, right))
    };
    let lower = lower.max(upper.ceil());
    [
        inner(r.left + above.0, r.top, r.right - above.1, upper.ceil()),
        inner(r.left, upper, r.right, lower),
        inner(r.left + below.0, lower.floor(), r.right - below.1, r.bottom),
    ]
}

/// A transform without the whole pixels it moves things by, which are returned separately. What is left is rounded a
/// little, so that things look the same wherever they are.
fn split(m: &Affine) -> (Affine, (i32, i32)) {
    let part = |v: f32| {
        let v = (f64::from(v) * 256.0).round() / 256.0;
        let whole = v.floor();
        (whole.clamp(-1e9, 1e9) as i32, (v - whole) as f32)
    };
    let ((x, e), (y, f)) = (part(m.e), part(m.f));
    (Affine { e, f, ..*m }, (x, y))
}

/// Like `split`, together with the pixels that something within `bounds` may touch then. Nothing is split off if that is
/// so far away that it can't be computed there.
fn place(m: &Affine, bounds: &Rect) -> (Affine, (i32, i32), IRect) {
    let (near, at) = split(m);
    let all = near.pixels(bounds);
    let far = 1 << 20;
    if all.intersect(&IRect::new(-far, -far, 2 * far, 2 * far)) == all {
        (near, at, all)
    } else {
        (*m, (0, 0), m.pixels(bounds))
    }
}

fn shift(r: &IRect, (x, y): (i32, i32)) -> IRect {
    IRect {
        left: r.left.saturating_add(x),
        top: r.top.saturating_add(y),
        right: r.right.saturating_add(x),
        bottom: r.bottom.saturating_add(y),
    }
}

/// `x * y / 255` for each channel, rounded.
fn faded(color: u32, opacity: u8) -> u32 {
    let k = u32::from(opacity);
    let channel = |c: u8| {
        let v = u32::from(c) * k + 128;
        ((v + (v >> 8)) >> 8) as u8
    };
    u32::from_le_bytes(color.to_le_bytes().map(channel))
}

/// Whether the shader computes something other than the area of the pixels that a shape covers after a transform. It
/// measures distances from edges, which is only right if those of both directions are nearly perpendicular, if corners
/// aren't much flatter than a pixel, if a pixel has only one of them, and if there is room for all of them. The other shapes
/// are rare, and become masks. So do those with corners that are too large for the numbers in a shader.
fn is_awkward(m: &Affine, shape: &RRect) -> bool {
    let (x, y) = (m.a.hypot(m.b), m.c.hypot(m.d));
    let det = (m.a * m.d - m.b * m.c).abs();
    // As a radius of the sharpest bend in pixels, and the length of the corner.
    let is_flat = |r: &Point| {
        let (long, short) = ((r.x * x).max(r.y * y), (r.x * x).min(r.y * y));
        short > 0.0 && (long > 1.5 && short * short < long || long > 1e5)
    };
    // Upright ones with even corners have a formula of their own.
    let first = shape.radii[0];
    let is_even = m.is_upright() && x * first.x == y * first.y && shape.radii == [first; 4];
    let is_tiny = (shape.rect.width() * x).min(shape.rect.height() * y) < 2.5;
    det < 0.95 * x * y
        || shape.radii.iter().any(is_flat)
        || is_tiny && !is_even && !shape.is_rect()
        || !shape.fits()
}

/// Everything around a shape within some pixels, for the rule that tells it apart from the shape.
fn around(shape: &RRect, m: &Affine, area: &IRect) -> Path {
    let mut path = Path::new();
    if let Some(back) = m.invert() {
        path.rect(back.bounds(&(*area).into()));
    }
    path.rrect(shape);
    path
}

fn key_of(kind: u64, m: &Affine) -> Fingerprint {
    let mut key = Fingerprint::new(kind);
    key.add_floats(&[m.a, m.b, m.c, m.d, m.e, m.f]);
    key
}

fn add_rect(key: &mut Fingerprint, r: &IRect) {
    key.add(u64::from(r.left as u32) << 32 | u64::from(r.top as u32));
    key.add(u64::from(r.right as u32) << 32 | u64::from(r.bottom as u32));
}

/// Stands for a shape wherever it is.
fn add_shape(key: &mut Fingerprint, shape: &RRect) {
    key.add_floats(&[shape.rect.width(), shape.rect.height()]);
    shape.radii.iter().for_each(|r| key.add_floats(&[r.x, r.y]));
}

/// Something that computes coverage inside a rectangle.
type Draw<'a> = &'a mut dyn FnMut(&mut Coverage, &Affine, IRect, &mut dyn FnMut(Span));

impl Canvas<'_> {
    /// The pixels a shape within `bounds` may touch.
    fn visible(&self, bounds: &Rect) -> IRect {
        let area = self.r.state.m.pixels(bounds);
        area.intersect(&self.r.state.clip.bounds)
    }

    /// The rectangle of whole pixels that a shape is after the transform, if it is one.
    fn whole_pixels(&self, shape: &RRect) -> Option<IRect> {
        let m = &self.r.state.m;
        shape.is_rect().then(|| m.whole_pixels(&shape.rect))?
    }

    /// Adds a quad.
    fn quad(&mut self, area: IRect, cover: &Cover, ink: &Ink) {
        let (clip, page) = self.r.state.clip.at(&area);
        self.quad_with(area, cover, ink, (clip, page), 0, Combine::Fixed(Mix::Over));
    }

    fn quad_with(
        &mut self,
        area: IRect,
        cover: &Cover,
        ink: &Ink,
        (clip, page): (u32, u16),
        mode: u32,
        combine: Combine,
    ) {
        if area.is_empty() {
            return;
        }
        let quad = Quad {
            area: [area.left, area.top, area.right, area.bottom].map(|v| v as i16),
            shape: cover.shape,
            more: cover.more,
            color: ink.color,
            refs: [cover.kind | ink.kind | mode << 8, ink.record, clip],
        };
        let uses = Uses {
            mask: cover.mask,
            color: ink.page,
            clip: page,
            extra: ink.extra,
        };
        let plain = quad.refs == [0; 3] && ink.color >> 24 == 255;
        if plain && self.r.open.len() == 1 && area == self.r.layers[0].bounds {
            // Nothing painted so far can be seen any more.
            self.r.layers[0].clear();
            self.r.used = 1;
            if let Some(programs) = &mut self.r.programs {
                programs.forget();
            }
            self.r.background = Some(ink.color);
        }
        self.r.top().push(quad, uses, combine);
    }

    /// Describes an upright shape in pixels.
    fn upright(&mut self, shape: &RRect) -> Cover {
        let r = shape.rect;
        let first = shape.radii[0];
        if first.x == first.y && shape.radii == [first; 4] {
            return Cover {
                kind: kind::ROUNDED,
                shape: [r.left, r.top, r.right, r.bottom],
                more: [first.x, 0.0],
                mask: 0,
            };
        }
        self.record(shape)
    }

    /// Like `upright`, always with a record.
    fn record(&mut self, shape: &RRect) -> Cover {
        let r = shape.rect;
        let i = self.r.add(&[
            [1.0, 0.0, 0.0, 1.0],
            [0.0; 4],
            [r.left, r.top, r.right, r.bottom],
            shape.radii.map(|r| r.x),
            shape.radii.map(|r| r.y),
        ]);
        Cover {
            kind: kind::GENERAL,
            shape: [0.0; 4],
            more: [i as f32, 0.0],
            mask: 0,
        }
    }

    /// Describes a shape after the transform, near some pixels. Nothing if it has no area.
    fn cover(&mut self, shape: &RRect, area: &IRect) -> Option<Cover> {
        if let Some(shape) = self.r.state.m.upright(shape) {
            return Some(self.upright(&shape));
        }
        self.turned(shape, area)
    }

    /// Like `cover`, always with a record.
    fn turned(&mut self, shape: &RRect, area: &IRect) -> Option<Cover> {
        let map = Map::inverse(&self.r.state.m)?;
        let at = (area.left, area.top);
        let ([a, b, c, d], [x, y]) = map.near(at)?;
        // Edges relative to that pixel, so that they are exact wherever it is.
        let edge = |v: f32, by: f64| (f64::from(v) - by) as f32;
        let r = shape.rect;
        let i = self.r.add(&[
            [a, b, c, d],
            [at.0 as f32, at.1 as f32, 0.0, 0.0],
            [
                edge(r.left, x),
                edge(r.top, y),
                edge(r.right, x),
                edge(r.bottom, y),
            ],
            shape.radii.map(|r| r.x),
            shape.radii.map(|r| r.y),
        ]);
        Some(Cover {
            kind: kind::GENERAL,
            shape: [0.0; 4],
            more: [i as f32, 0.0],
            mask: 0,
        })
    }

    /// Adds a record with which something is clipped to a shape, or to what is around it. Returns its position.
    fn shape_clip(&mut self, cover: &Cover, next: u32, inverse: bool) -> u32 {
        let general = cover.kind == kind::GENERAL;
        self.r.add(&[
            [
                f32::from(u8::from(general)),
                next as f32,
                cover.more[0],
                f32::from(u8::from(inverse)),
            ],
            cover.shape,
        ])
    }

    /// Clips to a shape, or to what is around it.
    fn clip_cover(&mut self, cover: &Cover, solid: &IRect, inverse: bool) {
        let next = self.r.state.clip.shapes;
        let i = self.shape_clip(cover, next, inverse);
        let clip = &mut self.r.state.clip;
        (clip.shapes, clip.count) = (i, clip.count + 1);
        clip.solid = clip.solid.intersect(solid);
        self.link_clip();
    }

    /// Clips to a shape, or to what is around it within `area`, which has to be more than can be seen.
    fn clip_shape(&mut self, shape: &RRect, area: &IRect, inverse: bool) {
        let m = self.r.state.m;
        if inverse && is_awkward(&m, shape) {
            return self.clip_path(&around(shape, &m, area), FillRule::EvenOdd);
        }
        if !inverse {
            return self.clip_rrect(shape);
        }
        let visible = area.intersect(&self.r.state.clip.bounds);
        if let Some(cover) = self.cover(shape, &visible) {
            self.clip_cover(&cover, &IRect::EMPTY, true);
        }
    }

    /// Puts the mask in front of all shapes.
    fn link_clip(&mut self) {
        let clip = self.r.state.clip;
        self.r.state.clip.first = match clip.mask {
            None => clip.shapes,
            Some(mask) => {
                let offset = [mask.at.0 - mask.area.left, mask.at.1 - mask.area.top];
                let [x, y] = offset.map(|v| v as f32);
                self.r
                    .add(&[[2.0, clip.shapes as f32, 0.0, 0.0], [x, y, 0.0, 0.0]])
            }
        };
    }

    /// Prepares a paint for pixels near `area`. Nothing if it can't be seen.
    fn ink(&mut self, paint: &Paint, area: &IRect) -> Option<Ink> {
        match paint {
            Paint::Color(color) => (color.a > 0).then(|| Ink::color(color.premultiplied())),
            Paint::Gradient(gradient) => {
                gradient.ramp(&mut self.r.ramp);
                self.gradient(&gradient.shape, area)
            }
            Paint::Image(image) => self.image_ink(image, area),
        }
    }

    /// The gradient whose colors are in `ramp`.
    fn gradient(&mut self, shape: &GradientShape, area: &IRect) -> Option<Ink> {
        let segments = &self.r.ramp.segments;
        let last = segments.last()?;
        let end = Ink::color(u32::from_le_bytes(last.base.map(|v| (v + 0.5) as u8)));
        let map = Map::inverse(&self.r.state.m)?;
        let (kind, add, map) = match *shape {
            GradientShape::Linear { start, end: to } => {
                let d = to - start;
                let (dx, dy) = (f64::from(d.x), f64::from(d.y));
                let k = 1.0 / (dx * dx + dy * dy);
                if !k.is_finite() {
                    return Some(end);
                }
                (0.0, 0.0, map.then(start, 1.0, 1.0).along(dx * k, dy * k))
            }
            GradientShape::Radial { center, radius } => {
                let (x, y) = (1.0 / f64::from(radius.x), 1.0 / f64::from(radius.y));
                if !x.is_finite() || !y.is_finite() {
                    return Some(end);
                }
                (1.0, 0.0, map.then(center, x, y))
            }
            GradientShape::Conic { center, angle } => {
                let turns = (f64::from(angle) - 90.0) / 360.0;
                let turns = if turns.is_finite() { turns } else { 0.0 };
                let add = -(turns - turns.floor());
                (2.0, add as f32, map.then(center, 1.0, 1.0))
            }
        };
        if !map.is_sensible() {
            return Some(end);
        }
        let at = (area.left, area.top);
        let (m, [x, y]) = map.near(at)?;
        let n = segments.len() as f32;
        let i = self.r.data.len() as u32;
        self.r.data.extend_from_slice(&[
            [kind, n, add, 0.0],
            m,
            [x as f32, y as f32, at.0 as f32, at.1 as f32],
        ]);
        for s in segments {
            // Positions that can't be reached have no color of their own.
            let start = s.start.clamp(-1e30, 1e30);
            let per = |v: [f32; 4]| v.map(|v| v / 255.0);
            self.r
                .data
                .extend_from_slice(&[[start, 0.0, 0.0, 0.0], per(s.base), per(s.slope)]);
        }
        Some(Ink {
            kind: ink::GRADIENT,
            record: i,
            ..Ink::color(u32::MAX)
        })
    }

    fn image_ink(&mut self, paint: &ImagePaint, area: &IRect) -> Option<Ink> {
        let color = paint.factor();
        let (width, height) = (paint.rect.width(), paint.rect.height());
        let image = paint.image;
        if color.a == 0 || paint.rect.is_empty() || image.width() == 0 || image.height() == 0 {
            return None;
        }
        let m = self.r.state.m;
        let texels = f64::from(image.width()) * f64::from(image.height());
        let det = f64::from(m.a) * f64::from(m.d) - f64::from(m.b) * f64::from(m.c);
        let scale = (det.abs() * f64::from(width) * f64::from(height) / texels).sqrt();
        let is_hard = paint.hard && scale >= 1.0;
        let mut image = image.for_scale(scale);
        let mut part = image.pixmap().bounds();
        while part.width().max(part.height()) > self.r.limit as usize {
            // Only what can be seen, and with less detail if even that is too much.
            if let Some(seen) = self.texels(paint, image, area) {
                part = seen;
                break;
            }
            image = image.for_scale(0.5);
            part = image.pixmap().bounds();
        }
        let (width, height) = (image.width(), image.height());
        let mut out = Ink::color(color.premultiplied());
        let place;
        if width.max(height) <= SMALL_PICTURE && image.live_number().is_none() {
            let key = image.id();
            let (atlas, hard) = if is_hard {
                (&mut self.r.hard, HARD)
            } else {
                (&mut self.r.colors, 0)
            };
            let entry = match atlas.get(key) {
                Some(entry) => (entry.page, entry.at),
                None => {
                    let entry = atlas.add(key, width, height)?;
                    let found = (entry.page, entry.at);
                    atlas.pixels(image.pixmap().bytes());
                    found
                }
            };
            (out.kind, out.page, place) = (ink::ATLAS, (entry.0 + 1) | hard, entry.1);
        } else {
            let filter = if is_hard {
                Filter::Nearest
            } else {
                Filter::Linear
            };
            let i = self.r.pictures.get(image, &part, filter, self.device);
            (out.kind, out.extra) = (ink::EXTRA, Extra::Picture(i));
            place = (-part.left, -part.top);
        }
        let lies = stretched(&paint.rect, (width, height), paint.flipped);
        let beside = if is_hard { BESIDE } else { 0.0 };
        out.record = self.lay(lies, (width, height), place, beside, area)?;
        Some(out)
    }

    /// The part of a picture, stretched to a rectangle, that is needed for painting it all over the clip, or at least in
    /// `area`. It changes only now and then while the picture moves. Nothing if it is too large for a texture.
    fn texels(&self, paint: &ImagePaint, image: &Image, area: &IRect) -> Option<IRect> {
        let size = [image.width(), image.height()].map(|v| v as i32);
        let all = (image.width(), image.height());
        let (corner, right, down) = stretched(&paint.rect, all, paint.flipped);
        let map = Map::inverse(&self.r.state.m)?.then(corner, right, down);
        let limit = self.r.limit as i32;
        let whole = area.union(&self.r.state.clip.whole);
        // Large steps, unless that makes it too large.
        let ways = [(whole, limit / 4), (whole, limit / 16), (*area, limit / 16)];
        ways.into_iter().find_map(|(area, step)| {
            let step = step.clamp(1, 1024);
            let corners = [
                map.near((area.left, area.top))?.1,
                map.near((area.right, area.top))?.1,
                map.near((area.left, area.bottom))?.1,
                map.near((area.right, area.bottom))?.1,
            ];
            // With the neighbors that a pixel between two texels mixes. Beyond the edges, the last ones are repeated.
            let [(left, right), (top, bottom)] = [0, 1].map(|i| {
                let low = corners.iter().map(|c| c[i]).fold(f64::INFINITY, f64::min);
                let high = corners.iter().map(|c| c[i]).fold(f64::MIN, f64::max);
                let first = (low as i32).saturating_sub(2).clamp(0, size[i] - 1);
                let end = (high as i32).saturating_add(3).clamp(first + 1, size[i]);
                let up = end + (step - 1 - (end - 1) % step);
                (first / step * step, up.min(size[i]))
            });
            let fits = (right - left).max(bottom - top) <= limit;
            fits.then_some(IRect {
                left,
                top,
                right,
                bottom,
            })
        })
    }

    /// Describes how pixels near `area` find those of a picture that lies as [`stretched`] says, and that begins at `place` in a texture.
    /// `beside` is added to what they find.
    fn lay(
        &mut self,
        (corner, right, down): (Point, f64, f64),
        (width, height): (u32, u32),
        place: (i32, i32),
        beside: f64,
        area: &IRect,
    ) -> Option<u32> {
        let map = Map::inverse(&self.r.state.m)?.then(corner, right, down);
        let at = (area.left, area.top);
        let (m, [x, y]) = map.near(at)?;
        let (left, top) = (place.0 as f32, place.1 as f32);
        Some(self.r.add(&[
            m,
            [
                (x + f64::from(place.0) + beside) as f32,
                (y + f64::from(place.1) + beside) as f32,
                at.0 as f32,
                at.1 as f32,
            ],
            [
                left + 0.5,
                top + 0.5,
                left + width as f32 - 0.5,
                top + height as f32 - 0.5,
            ],
        ]))
    }

    /// Notes that the pixels behind a rectangle are needed, all of them, and gives those that there can be.
    fn behind(&mut self, rect: &Rect) -> IRect {
        let area = self.r.state.m.pixels(rect);
        // What is painted there may be blurred again by layers around it.
        let layers = self.r.open.iter().map(|&i| &self.r.layers[i as usize]);
        let reach = layers.map(|l| blur::reach(l.sigma)).sum();
        let whole = area.intersect(&self.r.state.clip.whole).grow(reach);
        self.r.backdrops.push(whole);
        area.intersect(&self.r.state.clip.outer)
    }

    /// Describes a shape, or clips to it if the shader for quads can't do that. Nothing if it has no area.
    fn cover_or_clip(&mut self, shape: &RRect, visible: &IRect) -> Option<Cover> {
        if self.whole_pixels(shape).is_some() {
            return Some(SOLID);
        }
        if is_awkward(&self.r.state.m, shape) {
            self.clip_rrect(shape);
            return Some(SOLID);
        }
        self.cover(shape, visible)
    }

    /// Paints a texture of the same device stretched to a rectangle, as [`Painter::image`] does with a picture: for 3D views. Its colors are
    /// premultiplied, and its first row is the upper one.
    ///
    /// It has to stay until the picture is finished. Only its largest version is looked at, so it should be about as large as it is seen.
    pub fn texture(&mut self, texture: Texture, rect: Rect, opacity: f32) {
        let opacity = (opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let visible = self.visible(&rect);
        if opacity == 0 || visible.is_empty() {
            return;
        }
        let Some(size) = self.device.size(texture) else {
            return;
        };
        let outer = self.r.state;
        let lies = stretched(&rect, size, [false; 2]);
        if let Some(record) = self.lay(lies, size, (0, 0), 0.0, &visible)
            && let Some(cover) = self.cover_or_clip(&rect.into(), &visible)
        {
            let ink = Ink {
                kind: ink::EXTRA,
                record,
                extra: Extra::Texture(texture),
                ..Ink::color(0x0101_0101 * u32::from(opacity))
            };
            let clip = self.r.state.clip.at(&visible);
            self.quad_with(visible, &cover, &ink, clip, 0, Combine::Fixed(Mix::Over));
        }
        self.r.state = outer;
    }

    /// The pictures that a shader reads. Nothing if there are too many, or one has too many numbers.
    fn sampled(&mut self, pictures: &[Sampled]) -> Option<Pictures> {
        let mut all = Pictures::default();
        if pictures.len() > all.len() {
            return None;
        }
        let limit = self.r.limit;
        for (picture, out) in pictures.iter().zip(&mut all) {
            let (width, height) = picture.size();
            let (i, size) = match *picture {
                Sampled::Colors(mut image) if width > 0 && height > 0 => {
                    // With less detail if it is too large.
                    while image.width().max(image.height()) > limit {
                        image = image.for_scale(0.5);
                    }
                    let i = self.r.pictures.get(
                        image,
                        &image.pixmap().bounds(),
                        Filter::Linear,
                        self.device,
                    );
                    (i, [image.width() as f32, image.height() as f32])
                }
                Sampled::Numbers(_) if width.div_ceil(4).max(height) > limit => return None,
                Sampled::Numbers(numbers) => {
                    let i = self.r.pictures.numbers(numbers, self.device);
                    (i, [width as f32, -(height as f32)])
                }
                _ => (self.r.pictures.nothing(self.device), [0.0; 2]),
            };
            *out = Some((self.r.pictures.texture(i)?, size));
        }
        Some(all)
    }

    /// What [`Painter::computed`] does with a shader.
    pub(crate) fn run(
        &mut self,
        programs: &mut Programs,
        computed: &Computed,
        shader: &PixelShader,
    ) {
        let visible = self.visible(&computed.rect);
        let opacity = computed.visible();
        if visible.is_empty() || opacity == 0 {
            return;
        }
        let m = self.r.state.m;
        let corner = Affine::translate(computed.rect.left, computed.rect.top);
        let to_picture = m.then_inner(&corner);
        let Some(to_view) = to_picture.invert() else {
            return;
        };
        let is_effect = computed.is_effect;
        let pictures = self.sampled(computed.pictures);
        let pipeline = if pictures.is_some()
            && Run::fits(computed.values.len(), computed.pictures.len(), is_effect)
        {
            programs.get(shader, self.device)
        } else {
            None
        };
        let Some(pipeline) = pipeline else {
            return computed.as_image(self);
        };
        let shape = computed.rect.into();
        let outer = self.r.state;
        let record = self.r.add(&[[0.0; 4]; 4]);
        let number = programs.runs.len() as u32;
        let mut combine = Combine::Fixed(Mix::Over);
        if is_effect {
            let area = self.behind(&computed.rect);
            let layer = self.r.top();
            let capture = layer.capture(area, 0.0, record);
            layer.captures[capture as usize].run = Some(number);
            combine = Combine::Behind(capture);
        }
        let first = programs.values.len() as u32;
        programs.values.extend_from_slice(computed.values);
        programs.runs.push(Run {
            key: shader.key,
            pipeline,
            area: visible,
            to_view,
            size: [computed.rect.width(), computed.rect.height()],
            values: (first, computed.values.len() as u32),
            pictures: pictures.unwrap_or_default(),
            to_picture: is_effect.then_some(to_picture),
            record,
            place: Default::default(),
            probe: Default::default(),
        });
        if let Some(cover) = self.cover_or_clip(&shape, &visible) {
            let ink = Ink {
                kind: ink::EXTRA,
                record,
                extra: Extra::Run(number),
                ..Ink::color(0x0101_0101 * u32::from(opacity))
            };
            let clip = self.r.state.clip.at(&visible);
            self.quad_with(visible, &cover, &ink, clip, 0, combine);
        }
        self.r.state = outer;
    }

    /// Computes the coverage of something in `region`, and leaves it in `scratch`.
    fn rasterize(&mut self, m: &Affine, region: IRect, draw: Draw) {
        let width = region.width();
        let size = width * region.height();
        self.r.needed = self.r.needed.max(size);
        let out = &mut self.r.scratch;
        out.clear();
        out.resize(size, 0);
        draw(&mut self.r.coverage, m, region, &mut |span| {
            let from = (span.area.left - region.left) as usize;
            for y in span.area.top..span.area.bottom {
                let row = &mut out[(y - region.top) as usize * width..][..width];
                let row = &mut row[from..from + span.area.width()];
                if span.bytes.is_empty() {
                    row.fill(span.cover);
                } else {
                    row.copy_from_slice(span.bytes);
                }
            }
        });
    }

    /// The part of something for which a mask is made, if only `visible` can be seen.
    fn region(&self, all: IRect, visible: &IRect) -> IRect {
        let most = WHOLE_MASK.min(self.r.limit as usize);
        if all.width() <= most && all.height() <= most {
            return all;
        }
        // In large steps, so that it stays the same for a while when it moves.
        let step = 256;
        let snapped = IRect {
            left: visible.left.div_euclid(step) * step,
            top: visible.top.div_euclid(step) * step,
            right: (visible.right.div_euclid(step) + 1).saturating_mul(step),
            bottom: (visible.bottom.div_euclid(step) + 1).saturating_mul(step),
        }
        .intersect(&all);
        if snapped.width().max(snapped.height()) <= self.r.limit as usize {
            snapped
        } else {
            all.intersect(visible)
        }
    }

    /// Paints something whose coverage is computed here and kept in the atlas. `bounds` are those before the transform,
    /// and `key` stands for everything that makes a difference apart from the transform.
    fn masked(&mut self, key: u64, bounds: &Rect, m: &Affine, paint: &Paint, draw: Draw) {
        let (m, at, all) = place(m, bounds);
        let visible = shift(&all, at).intersect(&self.r.state.clip.bounds);
        if visible.is_empty() {
            return;
        }
        let region = self.region(all, &shift(&visible, (-at.0, -at.1)));
        let mut full = key_of(key, &m);
        add_rect(&mut full, &region);
        let key = full.value();
        if self.r.masks.get(key).is_none() {
            self.rasterize(&m, region, draw);
            let (width, height) = (region.width(), region.height());
            let cut = tiles::cut(&self.r.scratch, width, height, self.r.limit as usize);
            let (size, bytes, pieces) = match &cut {
                Some(cut) => ((cut.width, cut.height), &cut.pixels, &cut.pieces[..]),
                None => ((width, height), &self.r.scratch, &[][..]),
            };
            let masks = &mut self.r.masks;
            let Some(entry) = masks.add(key, size.0 as u32, size.1 as u32) else {
                return;
            };
            (entry.cut, entry.pieces) = (cut.is_some(), pieces.into());
            masks.pixels(bytes);
        }
        let Some(ink) = self.ink(paint, &visible) else {
            return;
        };
        let origin = (region.left + at.0, region.top + at.1);
        let Some(entry) = self.r.masks.peek_mut(key) else {
            return;
        };
        let (page, slot, cut) = (entry.page + 1, entry.at, entry.cut);
        if !cut {
            let area = shift(&region, at).intersect(&visible);
            self.quad(area, &mask(page, slot, origin), &ink);
            return;
        }
        let pieces = std::mem::take(&mut entry.pieces);
        for piece in &pieces {
            let place = shift(&piece.area, origin);
            let area = place.intersect(&visible);
            let cover = piece.at.map_or(SOLID, |(x, y)| {
                mask(page, (slot.0 + x, slot.1 + y), (place.left, place.top))
            });
            self.quad(area, &cover, &ink);
        }
        if let Some(entry) = self.r.masks.peek_mut(key) {
            entry.pieces = pieces;
        }
    }

    /// Like `masked`, for something about a shape that is found again after the shape has moved.
    fn shape_masked(&mut self, key: &Fingerprint, shape: &RRect, paint: &Paint, draw: Draw) {
        let (x, y) = (shape.rect.left, shape.rect.top);
        let outer = self.r.state.m;
        let m = outer.then_inner(&Affine::translate(x, y));
        let is_exact = |a: f32, c: f32, e: f32, sum: f32| {
            let [a, c, e, x, y] = [a, c, e, x, y].map(f64::from);
            (a * x + c * y + e - f64::from(sum)).abs() < 0.01
        };
        let o = outer;
        if !is_exact(o.a, o.c, o.e, m.e) || !is_exact(o.b, o.d, o.f, m.f) {
            // The corner is so far away that its place was rounded too much. What can be seen may be somewhere else.
            let mut key = *key;
            key.add_floats(&[x, y]);
            return self.masked(key.value(), &shape.rect, &outer, paint, draw);
        }
        let bounds = shape.translate(Point::new(-x, -y)).rect;
        // The shape itself stays where it is, because rounding its numbers may give it another dash.
        let back = Affine::translate(-x, -y);
        self.masked(key.value(), &bounds, &m, paint, &mut |c, m, area, out| {
            draw(c, &m.then_inner(&back), area, out);
        });
    }

    /// Clips to something whose coverage is computed here.
    fn clip_masked(&mut self, key: u64, bounds: &Rect, draw: Draw) {
        let (m, at, all) = place(&self.r.state.m, bounds);
        self.r.state.clip.intersect_rect(&shift(&all, at));
        let visible = self.r.state.clip.bounds;
        if visible.is_empty() {
            return;
        }
        let before = self.r.state.clip.mask;
        let mut region = self.region(all, &shift(&visible, (-at.0, -at.1)));
        let mut full = key_of(key, &m);
        if let Some(before) = &before {
            region = region.intersect(&shift(&before.area, (-at.0, -at.1)));
            full.add(before.key);
            add_rect(&mut full, &shift(&before.area, (-at.0, -at.1)));
        }
        add_rect(&mut full, &region);
        let key = full.value();
        let area = shift(&region, at);
        if self.r.masks.get(key).is_none() {
            self.rasterize(&m, region, draw);
            let width = region.width();
            if let Some((before, entry)) = before.and_then(|b| Some((b, self.r.masks.peek(b.key)?)))
            {
                let left = (area.left - before.area.left) as usize;
                let top = (area.top - before.area.top) as usize;
                let rows = entry.pixels.chunks_exact(before.area.width()).skip(top);
                for (to, from) in self.r.scratch.chunks_exact_mut(width).zip(rows) {
                    for (to, from) in to.iter_mut().zip(&from[left..]) {
                        let v = u32::from(*to) * u32::from(*from) + 128;
                        *to = ((v + (v >> 8)) >> 8) as u8;
                    }
                }
            }
            let (width, height) = (width as u32, region.height() as u32);
            let Some(entry) = self.r.masks.add(key, width, height) else {
                return;
            };
            entry.pixels = self.r.scratch[..].into();
            self.r.masks.pixels(&self.r.scratch);
        }
        let Some(entry) = self.r.masks.get(key) else {
            return;
        };
        let clip = &mut self.r.state.clip;
        clip.mask = Some(MaskClip {
            key,
            area,
            page: entry.page,
            at: entry.at,
        });
        clip.solid = IRect::EMPTY;
        self.link_clip();
    }

    /// Prepares the shadow of an upright shape in pixels. Returns how to paint it, and the pixels that are so far from
    /// all edges that they are covered completely.
    fn blurred(&mut self, caster: &RRect, sigma: f32) -> Option<(Cover, IRect)> {
        let mut sigma = sigma.min(blur::MAX_SIGMA);
        let mut size = 1;
        while sigma > SHARP_SHADOW {
            sigma *= 0.5;
            size *= 2;
        }
        // A larger pixel averages what is in it, exactly as small ones do.
        let k = 1.0 / size as f32;
        let r = caster.rect;
        let small = RRect {
            rect: Rect {
                left: r.left * k,
                top: r.top * k,
                right: r.right * k,
                bottom: r.bottom * k,
            },
            radii: caster.radii.map(|r| r * k),
        };
        let shape = BlurredBox::new(&small, sigma);
        let key = shape.fingerprint();
        let (width, height) = shape.size();
        if self.r.masks.get(key).is_none() {
            // With empty pixels around it, so that it ends smoothly when it is enlarged.
            self.r.masks.add(key, width + 2, height + 2)?;
            let empty = [0; 64];
            let gap = |r: &mut Recorder, mut n: usize| {
                while n > 0 {
                    r.masks.pixels(&empty[..n.min(64)]);
                    n = n.saturating_sub(64);
                }
            };
            gap(self.r, width as usize + 2);
            for row in shape.paint().chunks_exact(width as usize) {
                gap(self.r, 1);
                self.r.masks.pixels(row);
                gap(self.r, 1);
            }
            gap(self.r, width as usize + 2);
        }
        let entry = self.r.masks.get(key)?;
        let (page, at) = (entry.page + 1, entry.at);
        const FAR: f32 = 1e7;
        let axis = |[start, middle, end]: [mosaic_paint::Part; 3]| {
            if end.from < end.to {
                (
                    [start.from as f32, end.from as f32, middle.at as f32 + 0.5],
                    (middle.from * size, middle.to * size),
                )
            } else {
                ([start.from as f32, FAR, FAR], (0, 0))
            }
        };
        let ([x0, x1, u], (left, right)) = axis(shape.columns());
        let ([y0, y1, v], (top, bottom)) = axis(shape.rows());
        let i = self.r.add(&[
            [x0, y0, x1, y1],
            [at.0 as f32 + 1.0, at.1 as f32 + 1.0, u, v],
            [k, width as f32 + 0.5, height as f32 + 0.5, 0.0],
        ]);
        let cover = Cover {
            kind: kind::PATCH,
            shape: [0.0; 4],
            more: [i as f32, 0.0],
            mask: page,
        };
        let middle = IRect {
            left,
            top,
            right,
            bottom,
        };
        Some((cover, middle))
    }

    /// A shadow by painting a shape and blurring the picture, for shapes that are turned or have very large corners.
    fn general_shadow(&mut self, shape: &RRect, caster: &RRect, shadow: &Shadow, sigma: f32) {
        let m = self.r.state.m;
        let outside = if shadow.inset { shape } else { caster };
        let area = m.pixels(&outside.rect).grow(1 + blur::reach(sigma));
        if area.intersect(&self.r.state.clip.bounds).is_empty() {
            return;
        }
        let edge = if shadow.covered && !shadow.inset {
            let by = 1.0 / m.mean_scale();
            shape.inset(by, by, by, by)
        } else {
            *shape
        };
        self.save();
        if shadow.inset {
            let bounds = m.pixels(&shape.rect);
            self.r.state.clip.intersect_rect(&bounds);
        }
        if !edge.rect.is_empty() {
            self.clip_shape(&edge, &area, !shadow.inset);
        }
        self.open(area, 255, Blend::Normal, sigma);
        if shadow.inset {
            self.clip_shape(caster, &area, true);
            let area = self.r.state.clip.bounds;
            let ink = Ink::color(shadow.color.premultiplied());
            self.quad(area, &SOLID, &ink);
        } else {
            self.fill_rrect(caster, &shadow.color.into());
        }
        self.pop_layer();
        self.restore();
    }

    /// Starts a layer. Nothing outside `area`, in pixels of the picture, will be painted on it.
    fn open(&mut self, area: IRect, opacity: u8, blend: Blend, sigma: f32) {
        // What blurs its backdrop looks at the edges of this, so they must not depend on the part that is painted.
        let clip = self.r.state.clip.outer;
        // Pixels outside the clip can still be blurred into it.
        let sigma = if blur::visible(sigma) { sigma } else { 0.0 };
        let reach = blur::reach(sigma);
        let inside = if opacity == 0 || self.r.state.clip.bounds.is_empty() {
            IRect::EMPTY
        } else {
            area.intersect(&clip.grow(reach))
        };
        let bounds = if inside.is_empty() {
            IRect::EMPTY
        } else {
            let all = inside.grow(reach).intersect(&clip.grow(reach));
            // Less of what can't be seen itself if a texture can't have it all.
            let spare = |size: usize| (self.r.limit as i32 - size as i32).max(0) / 2;
            let (x, y) = (spare(clip.width()), spare(clip.height()));
            all.intersect(&IRect {
                left: clip.left - x,
                top: clip.top - y,
                right: clip.right + x,
                bottom: clip.bottom + y,
            })
        };
        let inside = inside.intersect(&bounds);
        let (outer, saved) = (self.r.state, self.r.saved.len());
        let layer = self.r.open_layer(bounds);
        (layer.opacity, layer.blend, layer.sigma) = (opacity, blend, sigma);
        (layer.outer, layer.saved) = (outer, saved);
        let whole = area.intersect(&outer.clip.whole.grow(reach));
        self.r.state.clip = Clip::rect(inside);
        self.r.state.clip.whole = whole;
    }

    /// Paints the quads of a layer directly, if that gives the same picture. Returns whether it did.
    fn flatten(&mut self, i: u32) -> bool {
        let layer = &self.r.layers[i as usize];
        let clip = self.r.state.clip;
        if layer.sigma > 0.0
            || layer.blend != Blend::Normal
            || !layer.cuts.is_empty()
            || clip.at(&layer.touched).0 != 0
            || (layer.opacity < 255 && !layer.is_flat())
            || layer
                .batches
                .iter()
                .any(|b| b.combine != Combine::Fixed(Mix::Over))
        {
            return false;
        }
        let quads = std::mem::take(&mut self.r.layers[i as usize].quads);
        let batches = std::mem::take(&mut self.r.layers[i as usize].batches);
        let opacity = self.r.layers[i as usize].opacity;
        let parent = self.r.top();
        for batch in &batches {
            for quad in &quads[batch.first as usize..][..batch.count as usize] {
                let area = quad.area().intersect(&clip.bounds);
                if !area.is_empty() {
                    let quad = Quad {
                        area: [area.left, area.top, area.right, area.bottom].map(|v| v as i16),
                        color: faded(quad.color, opacity),
                        ..*quad
                    };
                    parent.push(quad, batch.uses, batch.combine);
                }
            }
        }
        // Everything inside of it is one level higher now.
        for inner in &mut self.r.layers[i as usize + 1..self.r.used] {
            inner.depth -= 1;
        }
        // Its memory is used again.
        let layer = &mut self.r.layers[i as usize];
        (layer.quads, layer.batches) = (quads, batches);
        layer.clear();
        true
    }
}

/// A mask from the atlas whose first pixel, at `from` in the page, is at `to` in the picture.
fn mask(page: u16, from: (i32, i32), to: (i32, i32)) -> Cover {
    Cover {
        kind: kind::MASK,
        shape: [(from.0 - to.0) as f32, (from.1 - to.1) as f32, 0.0, 0.0],
        more: [0.0; 2],
        mask: page,
    }
}

impl Painter for Canvas<'_> {
    fn save(&mut self) {
        self.r.saved.push(self.r.state);
    }

    fn restore(&mut self) {
        let depth = self.r.top().saved;
        if self.r.saved.len() > depth
            && let Some(state) = self.r.saved.pop()
        {
            self.r.state = state;
        }
    }

    fn transform(&mut self, m: &Affine) {
        self.r.state.m = self.r.state.m.then_inner(m);
    }

    fn current_transform(&self) -> Affine {
        self.r.state.m
    }

    fn clip_bounds(&self) -> IRect {
        self.r.state.clip.bounds
    }

    fn clip_rrect(&mut self, shape: &RRect) {
        if let Some(r) = self.whole_pixels(shape) {
            self.r.state.clip.intersect_rect(&r);
            return;
        }
        let m = self.r.state.m;
        let bounds = m.pixels(&shape.rect);
        self.r.state.clip.intersect_rect(&bounds);
        let visible = self.r.state.clip.bounds;
        if visible.is_empty() {
            return;
        }
        if self.r.state.clip.count >= MOST_CLIPS || is_awkward(&m, shape) {
            let mut key = Fingerprint::new(2);
            add_shape(&mut key, shape);
            key.add_floats(&[shape.rect.left, shape.rect.top]);
            return self.clip_masked(key.value(), &shape.rect, &mut |c, m, area, out| {
                c.rrect(shape, m, area, out);
            });
        }
        let solid = m.upright(shape).map(|s| interior(&s)).unwrap_or_default();
        match self.cover(shape, &visible) {
            Some(cover) => self.clip_cover(&cover, &solid, false),
            // A shape without any area.
            None => self.r.state.clip.bounds = IRect::EMPTY,
        }
    }

    fn clip_path(&mut self, path: &Path, rule: FillRule) {
        let key = path.fingerprint() ^ (rule as u64 + 1);
        self.clip_masked(key, &path.bounds(), &mut |c, m, area, out| {
            c.fill(path, rule, m, area, out);
        });
    }

    fn fill_rrect(&mut self, shape: &RRect, paint: &Paint) {
        let whole = self.whole_pixels(shape);
        let area = match whole {
            Some(r) => r.intersect(&self.r.state.clip.bounds),
            None => self.visible(&shape.rect),
        };
        if area.is_empty() {
            return;
        }
        if whole.is_none() && is_awkward(&self.r.state.m, shape) {
            let mut key = Fingerprint::new(1);
            add_shape(&mut key, shape);
            return self.shape_masked(&key, shape, paint, &mut |c, m, area, out| {
                c.rrect(shape, m, area, out);
            });
        }
        let Some(ink) = self.ink(paint, &area) else {
            return;
        };
        let cover = match whole {
            Some(_) => Some(SOLID),
            None => self.cover(shape, &area),
        };
        if let Some(cover) = cover {
            self.quad(area, &cover, &ink);
        }
    }

    fn border(&mut self, shape: &RRect, border: &Border, paint: &Paint) {
        let widths = border.widths.map(|w| w.max(0.0));
        let area = self.visible(&shape.rect);
        if area.is_empty() || !widths.iter().any(|w| *w > 0.0) {
            return;
        }
        let [top, right, bottom, left] = widths;
        let inside = shape.inset(top, right, bottom, left);
        let m = self.r.state.m;
        if border.style != LineStyle::Solid || is_awkward(&m, shape) || is_awkward(&m, &inside) {
            for part in 0..Coverage::border_parts(shape, border) {
                let mut key = Fingerprint::new(3 + border.style as u64 * 4 + part as u64);
                add_shape(&mut key, shape);
                key.add_floats(&border.widths);
                self.shape_masked(&key, shape, paint, &mut |c, m, area, out| {
                    c.border(shape, border, part, m, area, out);
                });
            }
            return;
        }
        if inside.rect.is_empty() {
            return self.fill_rrect(shape, paint);
        }
        let Some(ink) = self.ink(paint, &area) else {
            return;
        };
        let (cover, hole) = match (self.whole_pixels(shape), self.whole_pixels(&inside)) {
            (Some(_), Some(inside)) => (SOLID, inside),
            _ => match m.upright(shape).zip(m.upright(&inside)) {
                Some((outer, inner)) => {
                    let width = inner.rect.left - outer.rect.left;
                    let r = outer.radii[0];
                    let plain = r.x == r.y
                        && outer.radii == [r; 4]
                        && m.a == m.d
                        && widths == [widths[0]; 4];
                    let mut cover = if plain {
                        self.upright(&outer)
                    } else {
                        // Both shapes, one after the other.
                        let cover = self.record(&outer);
                        self.record(&inner);
                        cover
                    };
                    if plain {
                        (cover.kind, cover.more[1]) = (kind::RING, width);
                    } else {
                        cover.kind = kind::GENERAL_RING;
                    }
                    (cover, interior(&inner))
                }
                None => {
                    let Some(mut cover) = self.turned(shape, &area) else {
                        return;
                    };
                    self.turned(&inside, &area);
                    cover.kind = kind::GENERAL_RING;
                    (cover, IRect::EMPTY)
                }
            },
        };
        for part in without(area, &hole) {
            self.quad(part, &cover, &ink);
        }
    }

    fn shadow(&mut self, shape: &RRect, shadow: &Shadow) {
        let m = self.r.state.m;
        let blur = shadow.blur.max(0.0);
        let spread = if shadow.inset {
            -shadow.spread
        } else {
            shadow.spread
        };
        let caster = shape.spread(spread).translate(shadow.offset);
        let sigma = blur * 0.5 * m.mean_scale();
        if shadow.color.a == 0 || shape.rect.is_empty() || !sigma.is_finite() {
            return;
        }
        if caster.rect.is_empty() {
            // Shrunk to nothing: no shadow outside, and nothing but shadow inside.
            if shadow.inset {
                self.fill_rrect(shape, &Paint::Color(shadow.color));
            }
            return;
        }
        let blurs = blur::visible(sigma);
        let upright = m
            .upright(shape)
            .zip(m.upright(&caster))
            .filter(|(_, c)| c.radii.iter().all(|r| r.x.max(r.y) <= MAX_CORNER) && c.fits());
        let Some((shape, caster)) = upright else {
            return self.general_shadow(shape, &caster, shadow, sigma);
        };
        if shape.rect.is_empty() || caster.rect.is_empty() {
            return;
        }
        let bounds = shape.rect.outer();
        // Where the shape's own edge matters: around it if it won't be covered, and inside of it.
        let mut has_edge = shadow.inset || !shadow.covered;
        let mut has_caster = !blurs;
        let outer = self.r.state;
        // From here on everything is in pixels. Masks for shapes that the shader can't do are clips.
        self.r.state.m = Affine::IDENTITY;
        let around = outer.clip.bounds.grow(1);
        if has_edge && is_awkward(&Affine::IDENTITY, &shape) {
            has_edge = false;
            self.clip_shape(&shape, &around, !shadow.inset);
        }
        if has_caster && is_awkward(&Affine::IDENTITY, &caster) {
            has_caster = false;
            self.clip_shape(&caster, &around, shadow.inset);
        }
        let clip = self.r.state.clip;
        let area = if shadow.inset {
            bounds.intersect(&clip.bounds)
        } else {
            let reach = if blurs {
                (sigma.min(blur::MAX_SIGMA) * 3.0).ceil() as i32 + 1
            } else {
                0
            };
            caster.rect.outer().grow(reach).intersect(&clip.bounds)
        };
        if area.is_empty() {
            self.r.state = outer;
            return;
        }
        let ink = Ink::color(shadow.color.premultiplied());
        let (mut next, page) = clip.at(&area);
        let (mut cover, middle) = if blurs {
            let Some(found) = self.blurred(&caster, sigma) else {
                self.r.state = outer;
                return;
            };
            found
        } else if has_caster {
            (self.upright(&caster), interior(&caster))
        } else {
            (SOLID, IRect::EMPTY)
        };
        // Clipping to the shape, or to what is around it, isn't needed far from its edges.
        let (mut holes, mut free) = ([IRect::EMPTY; 3], IRect::EMPTY);
        if shadow.inset {
            holes[0] = middle;
            free = interior(&shape);
            if blurs {
                cover.kind = kind::AROUND_PATCH;
            } else if has_caster {
                next = self.shape_clip(&cover, next, true);
                cover = SOLID;
            }
        } else if shadow.covered {
            holes = covered(&shape);
        } else {
            holes[0] = interior(&shape);
        }
        let mut edge = next;
        if has_edge {
            let shape = self.upright(&shape);
            edge = self.shape_clip(&shape, next, !shadow.inset);
        }
        let mut parts = std::mem::take(&mut self.r.parts);
        parts.clear();
        parts.push(area);
        for hole in holes.iter().filter(|h| !h.is_empty()) {
            for i in 0..parts.len() {
                let [first, rest @ ..] = without(parts[i], hole);
                parts[i] = first;
                parts.extend(rest.iter().filter(|p| !p.is_empty()));
            }
        }
        for part in parts.iter().filter(|p| !p.is_empty()) {
            let far = if shadow.inset {
                free.contains(part)
            } else {
                part.intersect(&bounds).is_empty()
            };
            let clip = (if far { next } else { edge }, page);
            self.quad_with(*part, &cover, &ink, clip, 0, Combine::Fixed(Mix::Over));
        }
        self.r.parts = parts;
        self.r.state = outer;
    }

    fn fill_path(&mut self, path: &Path, rule: FillRule, paint: &Paint) {
        let key = path.fingerprint() ^ (rule as u64 + 3);
        let m = self.r.state.m;
        self.masked(key, &path.bounds(), &m, paint, &mut |c, m, area, out| {
            c.fill(path, rule, m, area, out);
        });
    }

    fn stroke_path(&mut self, path: &Path, stroke: &Stroke, paint: &Paint) {
        let bounds = Coverage::stroke_bounds(path, stroke);
        if self.visible(&bounds).is_empty() {
            return;
        }
        let mut key = Fingerprint::new(path.fingerprint());
        key.add(stroke.cap as u64 | (stroke.join as u64) << 8 | 1 << 16);
        key.add_floats(&[stroke.width, stroke.miter_limit, stroke.dash_offset]);
        key.add_floats(stroke.dash);
        let m = self.r.state.m;
        self.masked(key.value(), &bounds, &m, paint, &mut |c, m, area, out| {
            c.stroke(path, stroke, m, area, out);
        });
    }

    fn glyphs(&mut self, glyphs: &[PlacedGlyph], paint: &Paint) {
        let clip = self.r.state.clip;
        // Where they are matters for other paints and for clips that aren't rectangles.
        let area = if matches!(paint, Paint::Color(_)) && clip.first == 0 {
            clip.bounds
        } else {
            let bounds = glyphs.iter().map(PlacedGlyph::bounds);
            let all = bounds.fold(IRect::EMPTY, |all, b| all.union(&b));
            all.intersect(&clip.bounds)
        };
        if area.is_empty() {
            return;
        }
        let Some(ink) = self.ink(paint, &area) else {
            return;
        };
        let (record, page) = clip.at(&area);
        let mut uses = Uses {
            mask: 0,
            color: ink.page,
            clip: page,
            extra: ink.extra,
        };
        let combine = Combine::Fixed(Mix::Over);
        // This is most of what is painted, so quads of the same page go to the layer together.
        let r = &mut *self.r;
        let layer = &mut r.layers[r.open.last().map_or(0, |&i| i as usize)];
        let mut first = layer.quads.len();
        let mut touched = IRect::EMPTY;
        layer.quads.reserve(glyphs.len());
        for g in glyphs {
            let place = g.bounds();
            let seen = place.intersect(&clip.bounds);
            if seen.is_empty() {
                continue;
            }
            let key = g.mask.id();
            let found = r.masks.get(key).map(|e| (e.page, e.at));
            let (page, at) = match found {
                Some(found) => found,
                None => {
                    let (width, height) = (place.width() as u32, place.height() as u32);
                    let Some(entry) = r.masks.add(key, width, height) else {
                        continue;
                    };
                    let found = (entry.page, entry.at);
                    for y in 0..height {
                        r.masks.pixels(g.mask.row(y));
                    }
                    found
                }
            };
            if uses.mask != page + 1 {
                layer.join(first, uses, combine, &touched);
                (first, touched) = (layer.quads.len(), seen);
                uses.mask = page + 1;
            }
            touched = touched.union(&seen);
            let cover = mask(page + 1, at, (place.left, place.top));
            layer.quads.push(Quad {
                area: [seen.left, seen.top, seen.right, seen.bottom].map(|v| v as i16),
                shape: cover.shape,
                more: cover.more,
                color: ink.color,
                refs: [cover.kind | ink.kind, ink.record, record],
            });
        }
        layer.join(first, uses, combine, &touched);
    }

    fn backdrop_blur(&mut self, shape: &RRect, sigma: f32) {
        let m = self.r.state.m;
        let sigma = sigma * m.mean_scale();
        let visible = self.visible(&shape.rect);
        if !blur::visible(sigma) || visible.is_empty() {
            return;
        }
        let area = self.behind(&shape.rect);
        let outer = self.r.state;
        let Some(cover) = self.cover_or_clip(shape, &visible) else {
            return;
        };
        let record = self.r.add(&[[0.0; 4]; 4]);
        let i = self.r.open.last().copied().unwrap_or_default();
        let capture = self.r.top().capture(area, sigma, record);
        let ink = Ink {
            kind: ink::EXTRA,
            record,
            extra: Extra::Behind(i, capture),
            ..Ink::color(u32::MAX)
        };
        let clip = self.r.state.clip.at(&visible);
        self.quad_with(visible, &cover, &ink, clip, 0, Combine::Behind(capture));
        self.r.state = outer;
    }

    /// If the device refuses the shader of an effect, nothing changes what is behind it.
    fn computed(&mut self, computed: &Computed) {
        let shader = computed.shader.as_ref();
        let runner = shader.and_then(|s| s.runner.downcast_ref::<Shaders>());
        match shader.zip(runner) {
            Some((shader, runner)) => {
                let programs = self.r.programs.take();
                let mut programs = programs.unwrap_or_else(runner.start);
                programs.computed(self, computed, shader);
                self.r.programs = Some(programs);
            }
            None => computed.as_image(self),
        }
    }

    fn push_layer(&mut self, layer: &Layer) {
        let area = self.r.state.m.pixels(&layer.bounds);
        let opacity = (layer.opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let sigma = layer.blur * self.r.state.m.mean_scale();
        self.open(area, opacity, layer.blend, sigma);
    }

    fn pop_layer(&mut self) {
        if self.r.open.len() < 2 {
            return;
        }
        let Some(i) = self.r.open.pop() else { return };
        let layer = &self.r.layers[i as usize];
        self.r.saved.truncate(layer.saved);
        self.r.state = layer.outer;
        if layer.touched.is_empty() {
            self.r.used = i as usize;
            return;
        }
        if self.flatten(i) {
            if self.r.used == i as usize + 1 {
                self.r.used -= 1;
            }
            return;
        }
        let layer = &self.r.layers[i as usize];
        let mut area = layer.touched;
        if layer.sigma > 0.0 {
            area = area.grow(blur::reach(layer.sigma)).intersect(&layer.bounds);
        }
        let (opacity, blend) = (layer.opacity, layer.blend);
        let visible = area.intersect(&self.r.state.clip.bounds);
        if visible.is_empty() {
            // Together with all layers inside of it.
            self.r.used = i as usize;
            return;
        }
        let record = self.r.add(&[[0.0; 4]; 4]);
        let layer = &mut self.r.layers[i as usize];
        (layer.used, layer.record) = (true, record);
        let ink = Ink {
            kind: ink::EXTRA,
            record,
            extra: Extra::Layer(i),
            ..Ink::color(0x0101_0101 * u32::from(opacity))
        };
        let (mode, combine) = match blend {
            Blend::Normal => (0, Combine::Fixed(Mix::Over)),
            Blend::Plus => (0, Combine::Fixed(Mix::Plus)),
            Blend::Screen => (0, Combine::Fixed(Mix::Screen)),
            _ => {
                let capture = self.r.top().capture(visible, 0.0, record);
                (blend as u32, Combine::Behind(capture))
            }
        };
        let clip = self.r.state.clip.at(&visible);
        self.quad_with(visible, &SOLID, &ink, clip, mode, combine);
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.fill_rrect(&rect.into(), &color.into());
    }
}

impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        while self.r.open.len() > 1 {
            self.pop_layer();
        }
    }
}
