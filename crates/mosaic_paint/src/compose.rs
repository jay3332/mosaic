//! Putting coverage and colors together on a surface.

use crate::color::Color;
use crate::geom::{Affine, IRect, Point};
use crate::glyph::PlacedGlyph;
use crate::kernels::{Blend, Kernels, Ramp, Texture, add_px, div255, scale_px};
use crate::mask::{Clipped, Mask, RowBuf};
use crate::paint::{BESIDE, GradientShape, ImagePaint, stretched};
use crate::raster::{Cover, Run, Sink};
use crate::target::Order;

/// Pixels being painted. Positions are those of the whole picture, also when the surface is only a part of it.
pub(crate) struct Surface<'a> {
    pub pixels: &'a mut [u32],
    pub bounds: IRect,
    /// Pixels from the start of one row to the next.
    pub stride: usize,
}

impl Surface<'_> {
    /// Position of a pixel within `pixels`.
    pub fn index(&self, x: i32, y: i32) -> usize {
        (y - self.bounds.top) as usize * self.stride + (x - self.bounds.left) as usize
    }

    pub fn span(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        let at = self.index(x0, y);
        &mut self.pixels[at..at + (x1 - x0) as usize]
    }

    /// Paints one color through a glyph's mask.
    pub fn glyph(&mut self, k: &Kernels, glyph: &PlacedGlyph, clip: &IRect, color: u32) {
        let all = glyph.bounds();
        let part = all.intersect(clip);
        if part.is_empty() {
            return;
        }
        let mask = glyph.mask;
        // Rows are followed by zeros up to the stride, which leave pixels as they are.
        let end = all.left.saturating_add(mask.stride() as i32);
        if part == all && end <= self.bounds.right {
            let from = self.index(all.left, all.top);
            let to = self.index(all.left, all.bottom - 1) + mask.stride();
            k.glyph(
                &mut self.pixels[from..to],
                self.stride,
                mask.data(),
                mask.stride(),
                color,
            );
            return;
        }
        for y in part.top..part.bottom {
            let row = mask.row((y - all.top) as u32);
            let row = &row[(part.left - all.left) as usize..];
            k.over_solid_mask(self.span(y, part.left, part.right), row, color);
        }
    }
}

/// A linear map with the precision needed to compute positions far from the origin.
#[derive(Clone, Copy)]
struct Map {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Map {
    /// From the picture to coordinates in which `to_local` has been undone.
    fn inverse(m: &Affine) -> Option<Self> {
        let [a, b, c, d, e, f] = [m.a, m.b, m.c, m.d, m.e, m.f].map(f64::from);
        let det = a * d - b * c;
        let k = 1.0 / det;
        let ok = det != 0.0 && k.is_finite() && [a, b, c, d, e, f].iter().all(|v| v.is_finite());
        ok.then_some(Self {
            a: d * k,
            b: -b * k,
            c: -c * k,
            d: a * k,
            e: (c * f - d * e) * k,
            f: (b * e - a * f) * k,
        })
    }

    /// Moves the origin to `p`, and then scales.
    fn then(self, p: Point, x: f64, y: f64) -> Self {
        let (px, py) = (f64::from(p.x), f64::from(p.y));
        Self {
            a: self.a * x,
            b: self.b * y,
            c: self.c * x,
            d: self.d * y,
            e: (self.e - px) * x,
            f: (self.f - py) * y,
        }
    }

    /// The new first coordinate is `x * a + y * b`, and the second `x * c + y * d`.
    fn mix(self, a: f64, b: f64, c: f64, d: f64) -> Self {
        Self {
            a: self.a * a + self.b * b,
            b: self.a * c + self.b * d,
            c: self.c * a + self.d * b,
            d: self.c * c + self.d * d,
            e: self.e * a + self.f * b,
            f: self.e * c + self.f * d,
        }
    }

    /// Slope and start of both coordinates along the centers of a row of pixels.
    fn row(&self, y: i32) -> [f32; 4] {
        let y = f64::from(y) + 0.5;
        [
            self.a as f32,
            (self.c * y + self.e) as f32,
            self.b as f32,
            (self.d * y + self.f) as f32,
        ]
    }
}

#[derive(Clone, Copy)]
enum RampKind {
    Linear,
    Radial,
    /// With the amount to add to angles, in turns.
    Conic(f32),
}

/// Colors for the pixels of the picture.
pub(crate) struct Shader<'a> {
    kind: Kind<'a>,
    /// Whether every pixel is opaque.
    opaque: bool,
    /// Whether colors take the place of what is there, even if they aren't opaque: with `opacity`, only a part of it.
    replaces: bool,
    /// Whether the pixels of a picture have red and blue in another order than what is painted on.
    swapped: bool,
    /// `0..=255`
    opacity: u8,
    /// A premultiplied color by which those of a picture are multiplied, in the order of what is painted on.
    tint: Option<u32>,
}

enum Kind<'a> {
    Solid(u32),
    Ramp {
        ramp: &'a Ramp,
        kind: RampKind,
        map: Map,
    },
    /// A texture; positions in 32.32 fixed point for the pixel at the origin, and their changes per column and row.
    Texture {
        texture: Texture<'a>,
        origin: [i64; 2],
        column: [i64; 2],
        row: [i64; 2],
    },
    /// Pixels that keep their edges, with positions as for a texture.
    Hard {
        pixels: &'a [u32],
        /// Width and height.
        size: [usize; 2],
        origin: [i64; 2],
        column: [i64; 2],
        row: [i64; 2],
    },
    /// Pixels that match those of the picture one to one.
    Pixels {
        pixels: &'a [u32],
        bounds: IRect,
    },
}

impl<'a> Shader<'a> {
    /// One premultiplied color, in the order of what is painted on, like all others but those of pictures.
    pub fn solid(color: u32) -> Self {
        Self {
            kind: Kind::Solid(color),
            opaque: color >> 24 == 255,
            replaces: false,
            swapped: false,
            opacity: 255,
            tint: None,
        }
    }

    /// Pixels that are already in place, such as those of a layer.
    pub fn pixels(pixels: &'a [u32], bounds: IRect, opaque: bool, opacity: u8) -> Self {
        Self {
            kind: Kind::Pixels { pixels, bounds },
            opaque: opaque && opacity == 255,
            replaces: false,
            swapped: false,
            opacity,
            tint: None,
        }
    }

    /// Pixels that are already in place and take the place of what is there.
    pub fn replacement(pixels: &'a [u32], bounds: IRect, opacity: u8) -> Self {
        Self {
            replaces: true,
            ..Self::pixels(pixels, bounds, true, opacity)
        }
    }

    /// A gradient seen through a transform. Nothing if it can't be seen.
    pub fn gradient(
        shape: &GradientShape,
        ramp: &'a Ramp,
        opaque: bool,
        m: &Affine,
    ) -> Option<Self> {
        let last = ramp.segments.last()?;
        let map = Map::inverse(m)?;
        // Without any extent, everything is past the end.
        let end = || Self::solid(u32::from_le_bytes(last.base.map(|v| (v + 0.5) as u8)));
        let (kind, map) = match *shape {
            GradientShape::Linear { start, end: to } => {
                let d = to - start;
                let (dx, dy) = (f64::from(d.x), f64::from(d.y));
                let k = 1.0 / (dx * dx + dy * dy);
                if !k.is_finite() {
                    return Some(end());
                }
                let map = map.then(start, 1.0, 1.0).mix(dx * k, dy * k, 0.0, 0.0);
                (RampKind::Linear, map)
            }
            GradientShape::Radial { center, radius } => {
                let (x, y) = (1.0 / f64::from(radius.x), 1.0 / f64::from(radius.y));
                if !x.is_finite() || !y.is_finite() {
                    return Some(end());
                }
                (RampKind::Radial, map.then(center, x, y))
            }
            GradientShape::Conic { center, angle } => {
                // The kernel measures from the right and wants an offset of at most a turn.
                let turns = (f64::from(angle) - 90.0) / 360.0;
                let turns = if turns.is_finite() { turns } else { 0.0 };
                let add = -(turns - turns.floor());
                (RampKind::Conic(add as f32), map.then(center, 1.0, 1.0))
            }
        };
        // With numbers that are too large, positions along the gradient would overflow.
        let all = [map.a, map.b, map.c, map.d, map.e, map.f];
        if !all.iter().all(|v| v.abs() < 1e12) {
            return Some(end());
        }
        Some(Self {
            kind: Kind::Ramp { ramp, kind, map },
            opaque,
            replaces: false,
            swapped: false,
            opacity: 255,
            tint: None,
        })
    }

    /// A picture seen through a transform, for painting inside `area`. Nothing if it can't be seen.
    pub fn image(paint: &ImagePaint<'a>, m: &Affine, area: &IRect, order: Order) -> Option<Self> {
        const ONE: f64 = 4_294_967_296.0;
        let color = paint.factor();
        let tint = (paint.tint != Color::WHITE).then(|| order.pixel(color));
        // The tint has it already.
        let opacity = if tint.is_some() { 255 } else { color.a };
        let (width, height) = (paint.rect.width(), paint.rect.height());
        let image = paint.image;
        if color.a == 0 || paint.rect.is_empty() || image.width() == 0 || image.height() == 0 {
            return None;
        }
        let texels = f64::from(image.width()) * f64::from(image.height());
        let det = f64::from(m.a) * f64::from(m.d) - f64::from(m.b) * f64::from(m.c);
        let scale = (det.abs() * f64::from(width) * f64::from(height) / texels).sqrt();
        let image = image.for_scale(scale);
        let size = (image.width(), image.height());
        let (corner, right, down) = stretched(&paint.rect, size, paint.flipped);
        let map = Map::inverse(m)?.then(corner, right, down);
        // At the center of a pixel, and with whole numbers at the centers of the texture's pixels.
        let fixed = |v: f64| (v * ONE + 0.5).floor() as i64;
        let column = [fixed(map.a), fixed(map.b)];
        let row = [fixed(map.c), fixed(map.d)];
        let origin = [
            fixed((map.a + map.c) * 0.5 + map.e - 0.5),
            fixed((map.b + map.d) * 0.5 + map.f - 0.5),
        ];
        let pixmap = image.pixmap();
        let opaque = image.is_opaque() && color.a == 255;
        // Positions are used with 8 bits after the point, rounded.
        let origin = origin.map(|v| v.saturating_add(1 << 23));
        let whole = origin.map(|v| ((v >> 24) & 255 == 0).then_some(v >> 32));
        let texture = Texture::new(
            pixmap.pixels(),
            image.width() as usize,
            image.height() as usize,
        )?;
        let kind = match whole {
            [Some(x), Some(y)]
                if column == [1 << 32, 0]
                    && row == [0, 1 << 32]
                    && x.abs().max(y.abs()) < 1 << 30 =>
            {
                let bounds = IRect::new(
                    -x as i32,
                    -y as i32,
                    image.width() as i32,
                    image.height() as i32,
                );
                if bounds.contains(area) {
                    return Some(Self {
                        swapped: order != Order::Rgba,
                        tint,
                        ..Self::pixels(pixmap.pixels(), bounds, opaque, opacity)
                    });
                }
                Kind::Texture {
                    texture,
                    origin,
                    column,
                    row,
                }
            }
            _ if paint.hard && scale >= 1.0 => Kind::Hard {
                pixels: pixmap.pixels(),
                size: [image.width() as usize, image.height() as usize],
                origin: [
                    fixed((map.a + map.c) * 0.5 + map.e + BESIDE),
                    fixed((map.b + map.d) * 0.5 + map.f + BESIDE),
                ],
                column,
                row,
            },
            _ => Kind::Texture {
                texture,
                origin,
                column,
                row,
            },
        };
        Some(Self {
            kind,
            opaque,
            replaces: false,
            swapped: order != Order::Rgba,
            opacity,
            tint,
        })
    }

    /// The color of all pixels of a row, if they have the same one.
    fn flat(&self, k: &Kernels, y: i32) -> Option<u32> {
        match &self.kind {
            Kind::Solid(color) => Some(*color),
            Kind::Ramp {
                ramp,
                kind: RampKind::Linear,
                map,
            } if map.a == 0.0 => {
                let mut color = [0];
                k.ramp(&mut color, &[map.row(y)[1]], ramp);
                Some(color[0])
            }
            _ => None,
        }
    }

    /// Whether all rows are the same.
    fn same_rows(&self) -> bool {
        match &self.kind {
            Kind::Solid(_) => true,
            Kind::Ramp {
                kind: RampKind::Linear,
                map,
                ..
            } => map.c == 0.0,
            _ => false,
        }
    }

    /// The pixels themselves, if they are stored somewhere in the right order.
    fn stored(&self, y: i32, x0: i32, x1: i32) -> Option<&'a [u32]> {
        let Kind::Pixels { pixels, bounds } = &self.kind else {
            return None;
        };
        let at = (y - bounds.top) as usize * bounds.width() + (x0 - bounds.left) as usize;
        let as_they_are = self.opacity == 255 || self.replaces;
        (as_they_are && !self.swapped && self.tint.is_none())
            .then(|| &pixels[at..at + (x1 - x0) as usize])
    }

    /// Computes the colors of part of a row.
    fn row(&self, k: &Kernels, y: i32, x0: i32, out: &mut [u32], positions: &mut [f32]) {
        match &self.kind {
            Kind::Solid(color) => out.fill(*color),
            Kind::Ramp { ramp, kind, map } => {
                let m = map.row(y);
                let t = &mut positions[..out.len()];
                match kind {
                    RampKind::Linear => k.linear(t, x0, m[0], m[1]),
                    RampKind::Radial => k.radial(t, x0, &m),
                    RampKind::Conic(add) => {
                        k.conic(t, x0, &m);
                        k.turn(t, *add);
                    }
                }
                k.ramp(out, t, ramp);
            }
            Kind::Texture {
                texture,
                origin,
                column,
                row,
            } => {
                k.bilinear(out, texture, position(origin, column, row, x0, y), *column);
            }
            Kind::Hard {
                pixels,
                size: [width, height],
                origin,
                column,
                row,
            } => {
                let mut at = position(origin, column, row, x0, y);
                let on = |v: i64, size: usize| (v >> 32).clamp(0, size as i64 - 1) as usize;
                for to in out.iter_mut() {
                    *to = pixels[on(at[1], *height) * width + on(at[0], *width)];
                    at = [0, 1].map(|i| at[i].wrapping_add(column[i]));
                }
            }
            Kind::Pixels { pixels, bounds } => {
                let at = (y - bounds.top) as usize * bounds.width() + (x0 - bounds.left) as usize;
                out.copy_from_slice(&pixels[at..at + out.len()]);
            }
        }
        if self.swapped {
            k.swap_rb(out);
        }
        if self.opacity != 255 {
            k.scale(out, self.opacity);
        }
        if let Some(tint) = self.tint {
            let tint = tint.to_le_bytes().map(u32::from);
            for to in out.iter_mut() {
                let [a, b, c, d] = to.to_le_bytes().map(u32::from);
                let all = [a * tint[0], b * tint[1], c * tint[2], d * tint[3]];
                *to = u32::from_le_bytes(all.map(|v| div255(v) as u8));
            }
        }
    }
}

/// Where a pixel of the picture is in a texture.
fn position(origin: &[i64; 2], column: &[i64; 2], row: &[i64; 2], x: i32, y: i32) -> [i64; 2] {
    [0, 1].map(|i| {
        origin[i]
            .wrapping_add(column[i].wrapping_mul(x.into()))
            .wrapping_add(row[i].wrapping_mul(y.into()))
    })
}

/// Memory for rows of pixels, kept from one shape to the next.
#[derive(Default)]
pub(crate) struct Scratch {
    colors: Vec<u32>,
    positions: Vec<f32>,
    pub clipped: RowBuf,
}

/// Paints coverage it receives onto a surface.
pub(crate) struct Compose<'a, 's> {
    pub k: &'a Kernels,
    pub surface: &'a mut Surface<'s>,
    pub shader: &'a Shader<'a>,
    pub blend: Blend,
    pub scratch: &'a mut Scratch,
    /// Everything painted so far, extended by this.
    pub touched: &'a mut IRect,
}

impl Compose<'_, '_> {
    /// Passes itself to `draw`, behind a mask if there is one.
    pub fn through(&mut self, mask: Option<&Mask>, draw: impl FnOnce(&mut dyn Sink)) {
        match mask {
            None => draw(self),
            Some(mask) => {
                let mut row = std::mem::take(&mut self.scratch.clipped);
                row.clear();
                let mut clipped = Clipped {
                    k: self.k,
                    mask,
                    invert: false,
                    row,
                    out: self,
                };
                draw(&mut clipped);
                let row = clipped.row;
                self.scratch.clipped = row;
            }
        }
    }

    /// Paints a whole rectangle.
    pub fn rect(&mut self, r: IRect, mask: Option<&Mask>) {
        if !r.is_empty() {
            let run = Run {
                x0: r.left,
                x1: r.right,
                cover: Cover::Even(255),
            };
            self.through(mask, |sink| sink.rows(r.top, r.bottom, &[run], &[]));
        }
    }

    /// One color with normal blending.
    fn solid(&mut self, rows: (i32, i32), run: &Run, bytes: &[u8], color: u32) {
        let Self { k, surface, .. } = self;
        match run.cover {
            Cover::Even(cover) => {
                let color = scale_px(color, cover.into());
                for y in rows.0..rows.1 {
                    let to = surface.span(y, run.x0, run.x1);
                    if color >> 24 == 255 {
                        k.fill(to, color);
                    } else {
                        k.over_solid(to, color);
                    }
                }
            }
            Cover::Bytes(_) => {
                let mask = run.bytes(bytes).unwrap_or_default();
                for y in rows.0..rows.1 {
                    k.over_solid_mask(surface.span(y, run.x0, run.x1), mask, color);
                }
            }
        }
    }

    /// Any colors with any blending.
    fn general(&mut self, rows: (i32, i32), run: &Run, bytes: &[u8]) {
        let Self {
            k,
            surface,
            shader,
            blend,
            scratch,
            ..
        } = self;
        let n = (run.x1 - run.x0) as usize;
        if scratch.colors.len() < n {
            scratch.colors.resize(n, 0);
            scratch.positions.resize(n, 0.0);
        }
        let colors = &mut scratch.colors[..n];
        let mask = run.bytes(bytes);
        let mut ready = false;
        for y in rows.0..rows.1 {
            let to = surface.span(y, run.x0, run.x1);
            let normal = *blend == Blend::Normal;
            let covers = normal && shader.opaque && matches!(run.cover, Cover::Even(255));
            let stored = shader.stored(y, run.x0, run.x1);
            if covers && stored.is_none() && !shader.same_rows() {
                shader.row(k, y, run.x0, to, &mut scratch.positions);
                continue;
            }
            if stored.is_none() && !ready {
                shader.row(k, y, run.x0, colors, &mut scratch.positions);
                // In the other cases the colors are changed below.
                let kept = normal && matches!(run.cover, Cover::Even(255) | Cover::Bytes(_));
                ready = kept && shader.same_rows();
            }
            let from = stored.unwrap_or(&*colors);
            match (normal, run.cover) {
                (true, Cover::Even(255)) if shader.opaque => to.copy_from_slice(from),
                (true, cover) if shader.replaces => {
                    // Mostly pixels along edges, so there is no kernel for it.
                    for (i, (to, from)) in to.iter_mut().zip(from).enumerate() {
                        let part = match (cover, mask) {
                            (Cover::Even(v), _) => v.into(),
                            (_, mask) => mask.map_or(0, |m| u32::from(m[i])),
                        };
                        let part = div255(part * u32::from(shader.opacity));
                        *to = add_px(scale_px(*to, 255 - part), scale_px(*from, part));
                    }
                }
                (true, Cover::Even(255)) => k.over(to, from),
                (true, Cover::Bytes(_)) => k.over_mask(to, from, mask.unwrap_or_default()),
                (false, Cover::Even(255)) => k.blend(*blend, to, from),
                (_, cover) => {
                    if let Some(from) = stored {
                        colors.copy_from_slice(from);
                    }
                    match (cover, mask) {
                        (Cover::Even(v), _) => k.scale(colors, v),
                        (_, Some(mask)) => k.scale_mask(colors, mask),
                        _ => {}
                    }
                    if normal {
                        k.over(to, colors);
                    } else {
                        k.blend(*blend, to, colors);
                    }
                }
            }
        }
    }
}

impl Sink for Compose<'_, '_> {
    fn rows(&mut self, y0: i32, y1: i32, runs: &[Run], bytes: &[u8]) {
        let (Some(first), Some(last)) = (runs.first(), runs.last()) else {
            return;
        };
        *self.touched = self.touched.union(&IRect {
            left: first.x0,
            top: y0,
            right: last.x1,
            bottom: y1,
        });
        if self.blend == Blend::Normal {
            if let Kind::Solid(color) = self.shader.kind {
                for run in runs {
                    self.solid((y0, y1), run, bytes, color);
                }
                return;
            }
            if self.shader.flat(self.k, y0).is_some() {
                for y in y0..y1 {
                    let color = self.shader.flat(self.k, y).unwrap_or_default();
                    for run in runs {
                        self.solid((y, y + 1), run, bytes, color);
                    }
                }
                return;
            }
        }
        for run in runs {
            self.general((y0, y1), run, bytes);
        }
    }
}
