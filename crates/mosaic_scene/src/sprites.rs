//! Many parts of one picture, painted with one step of a drawing.

use std::sync::Arc;

use mosaic_paint::{
    Affine, Color, IRect, Image, ImagePaint, Painter, Point as PxPoint, Rect as PxRect,
};

use crate::picture::Picture;
use crate::place::round;
use crate::{ImageRef, Rect, Size};

/// One of the pictures that [`Canvas::sprites`](crate::Canvas::sprites) paints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    /// Where it goes.
    pub rect: Rect,
    /// The part of the sheet, in px of its natural size. Without it, all of the sheet.
    pub part: Option<Rect>,
    /// Whether left and right change places, before it is turned.
    pub mirrored: bool,
    /// Turns it clockwise around its middle, in degrees.
    pub rotate: f32,
    /// `0.0..=1.0`
    pub opacity: f32,
    /// By which its colors are multiplied, `0xRRGGBBAA`.
    pub tint: u32,
}

impl Sprite {
    /// All of the sheet as it is.
    pub const fn new(rect: Rect) -> Self {
        Self {
            rect,
            part: None,
            mirrored: false,
            rotate: 0.0,
            opacity: 1.0,
            tint: 0xffff_ffff,
        }
    }

    /// What it covers.
    pub(crate) fn bounds(&self) -> PxRect {
        let area = self.rect.px();
        if self.rotate == 0.0 {
            return area;
        }
        Affine::rotate(self.rotate)
            .around(area.center())
            .bounds(&area)
    }
}

/// What one call paints.
#[derive(Debug, PartialEq)]
pub(crate) struct Sprites {
    pub sheet: ImageRef,
    pub list: Vec<Sprite>,
    /// Whether enlarged pixels are mixed with each other.
    pub smooth: bool,
}

impl Sprites {
    /// How large all of the sheet is where it is enlarged the most, if this is its natural size.
    pub fn size_of_sheet(&self, natural: Size) -> Size {
        let mut most = 0.0_f32;
        for sprite in &self.list {
            let (area, part) = (sprite.rect.size, sprite.part.map_or(natural, |p| p.size));
            if part.width > 0.0 && part.height > 0.0 {
                most = most.max(area.width / part.width);
                most = most.max(area.height / part.height);
            }
        }
        Size::new(natural.width * most, natural.height * most)
    }

    /// Paints all of them in the coordinates of the painter.
    pub fn paint(&self, painter: &mut dyn Painter, picture: &Picture, opacity: f32) {
        let m = painter.current_transform();
        let Some(back) = m.invert() else { return };
        let mut brush = Brush {
            clip: painter.clip_bounds(),
            m,
            picture,
            smooth: self.smooth,
            opacity,
            last: None,
        };
        // Everything is in device pixels from here on. Far from the origin of a drawing the way back isn't exact, and edges have to be.
        painter.save();
        painter.transform(&back);
        let rest = painter.current_transform();
        painter.transform(&Affine::translate(-rest.e, -rest.f));
        for sprite in &self.list {
            brush.paint(painter, sprite);
        }
        painter.restore();
    }
}

struct Brush<'a> {
    clip: IRect,
    /// From the coordinates of the sprites to device pixels.
    m: Affine,
    picture: &'a Picture,
    smooth: bool,
    opacity: f32,
    /// The part that was cut out last, and where it was, because the same one often follows.
    last: Option<(IRect, Arc<Image>)>,
}

impl Brush<'_> {
    fn paint(&mut self, painter: &mut dyn Painter, sprite: &Sprite) {
        let area = sprite.rect.px();
        if area.is_empty() || sprite.opacity <= 0.0 {
            return;
        }
        let turn = if sprite.rotate == 0.0 {
            self.m
        } else {
            self.m.then_inner(&Affine::rotate(sprite.rotate))
        };
        let (center, half) = self.place(&area, &turn);
        // Somewhere that isn't a place, or without an end. It would cover a pixel at the start.
        if !center.iter().chain(&half).all(|v| v.is_finite()) {
            return;
        }
        let covered = PxRect {
            left: (center[0] - half[0]) as f32,
            top: (center[1] - half[1]) as f32,
            right: (center[0] + half[0]) as f32,
            bottom: (center[1] + half[1]) as f32,
        };
        let is_seen = |pixels: IRect| !pixels.intersect(&self.clip).is_empty();
        let is_level = turn.b == 0.0 && turn.c == 0.0;
        if is_level || (turn.a == 0.0 && turn.d == 0.0) {
            let pixels = whole(&covered);
            if !is_seen(pixels) {
                return;
            }
            let shape = PxRect::from(pixels);
            let rect = if self.smooth { covered } else { shape };
            if is_level {
                let flipped = [sprite.mirrored != (turn.a < 0.0), turn.d < 0.0];
                self.fill(painter, sprite, &turn, shape, rect, flipped);
            } else {
                // As it lies before a quarter turn around the middle of its pixels.
                let middle = shape.center();
                let before = |r: PxRect| PxRect {
                    left: r.top - middle.y,
                    top: middle.x - r.right,
                    right: r.bottom - middle.y,
                    bottom: middle.x - r.left,
                };
                let flipped = [sprite.mirrored != (turn.b < 0.0), turn.c > 0.0];
                painter.save();
                painter.transform(&Affine::new(0.0, 1.0, -1.0, 0.0, middle.x, middle.y));
                self.fill(painter, sprite, &turn, before(shape), before(rect), flipped);
                painter.restore();
            }
        } else if is_seen(covered.outer().grow(1)) {
            let (width, height) = (area.width(), area.height());
            let rect = PxRect::new(-width / 2.0, -height / 2.0, width, height);
            let [x, y] = center.map(|v| v as f32);
            painter.save();
            painter.transform(&Affine::new(turn.a, turn.b, turn.c, turn.d, x, y));
            self.fill(painter, sprite, &turn, rect, rect, [sprite.mirrored, false]);
            painter.restore();
        }
    }

    /// The middle of an area on the screen, and how far it reaches from there to the right and down. It is exact enough that two that
    /// share an edge share it there too.
    fn place(&self, area: &PxRect, turn: &Affine) -> ([f64; 2], [f64; 2]) {
        let [left, top, right, bottom] =
            [area.left, area.top, area.right, area.bottom].map(f64::from);
        let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
        let (width, height) = ((right - left) / 2.0, (bottom - top) / 2.0);
        let m = [self.m.a, self.m.b, self.m.c, self.m.d, self.m.e, self.m.f].map(f64::from);
        let [a, b, c, d] = [turn.a, turn.b, turn.c, turn.d].map(|v| f64::from(v).abs());
        (
            [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]],
            [a * width + c * height, b * width + d * height],
        )
    }

    /// Fills a shape with the part of the sheet stretched to `rect`.
    fn fill(
        &mut self,
        painter: &mut dyn Painter,
        sprite: &Sprite,
        turn: &Affine,
        shape: PxRect,
        rect: PxRect,
        flipped: [bool; 2],
    ) {
        let natural = self.picture.size;
        let part = sprite.part.map(|part| part.px());
        let width = part.map_or(natural.width, |part| part.width());
        let larger = sprite.rect.size.width * PxPoint::new(turn.a, turn.b).length() / width;
        let sheet = self.picture.for_width(natural.width * larger);
        let image: &Image = match part {
            None => sheet,
            Some(part) => {
                let Some(area) = pixels_of(&part, natural, sheet) else {
                    return;
                };
                if area == sheet.pixmap().bounds() {
                    sheet
                } else {
                    // With two sizes of the sheet, the last one can be of the other.
                    let is_last = |last: &(IRect, Arc<Image>)| last.0 == area;
                    if self.picture.larger.is_some() || !self.last.as_ref().is_some_and(is_last) {
                        self.last = sheet.part(&area).map(|image| (area, image));
                    }
                    let Some((_, image)) = &self.last else { return };
                    image
                }
            }
        };
        let paint = ImagePaint {
            tint: Color::hex(sprite.tint),
            flipped,
            hard: !self.smooth,
            ..ImagePaint::new(image, rect, self.opacity * sprite.opacity.min(1.0))
        };
        painter.fill_rrect(&shape.into(), &paint.into());
    }
}

/// The pixels whose middle is in a rectangle, but at least the one in its own middle.
fn whole(r: &PxRect) -> IRect {
    let side = |low: f32, high: f32| {
        let (from, to) = (round(low), round(high));
        if from < to {
            (from, to)
        } else {
            let at = ((low + high) / 2.0).floor().clamp(-1.0e9, 1.0e9) as i32;
            (at, at + 1)
        }
    };
    let (left, right) = side(r.left, r.right);
    let (top, bottom) = side(r.top, r.bottom);
    IRect {
        left,
        top,
        right,
        bottom,
    }
}

/// Which pixels of an image belong to a part of a picture with this natural size: whole ones, and at least one in each direction. Nothing
/// if the part is empty or outside.
fn pixels_of(part: &PxRect, natural: Size, image: &Image) -> Option<IRect> {
    if part.is_empty() {
        return None;
    }
    let side = |low: f32, high: f32, size: f32, pixels: u32| {
        let (low, high) = (low.max(0.0), high.min(size));
        if low >= high || pixels == 0 {
            return None;
        }
        let by = pixels as f32 / size;
        let pixels = pixels as i32;
        let from = ((low * by).round() as i32).min(pixels - 1);
        Some((from, ((high * by).round() as i32).clamp(from + 1, pixels)))
    };
    let (left, right) = side(part.left, part.right, natural.width, image.width())?;
    let (top, bottom) = side(part.top, part.bottom, natural.height, image.height())?;
    Some(IRect {
        left,
        top,
        right,
        bottom,
    })
}

#[cfg(test)]
mod tests {
    use mosaic_paint::Pixmap;

    use super::*;

    #[test]
    fn neighbors_share_no_pixel_and_leave_none_out() {
        for scale in [0.3, 0.99, 1.0, 1.5, 2.7, 3.3333] {
            let edge = |n: i32| (n as f32 * 16.0 - 77.3) * scale;
            for n in 0..200 {
                let tile = |n| PxRect {
                    left: edge(n),
                    top: 0.0,
                    right: edge(n + 1),
                    bottom: 1.0,
                };
                assert_eq!(whole(&tile(n)).right, whole(&tile(n + 1)).left);
            }
        }
        // Thinner than a pixel, and never outside of the pixels that it touches.
        for n in 0..100 {
            let thin = PxRect::new(n as f32 * 0.37 - 9.0, 0.0, 0.1, 0.1);
            let is = whole(&thin);
            assert_eq!((is.width(), is.height()), (1, 1));
            assert!(thin.outer().contains(&is));
        }
    }

    #[test]
    fn parts_are_whole_pixels_of_the_sheet() {
        let image = Image::new(Pixmap::new(20, 10));
        let of = |x, y, width, height, natural: f32| {
            let part = PxRect::new(x, y, width, height);
            pixels_of(&part, Size::new(natural, natural / 2.0), &image)
        };
        assert_eq!(of(5.0, 0.0, 5.0, 5.0, 20.0), Some(IRect::new(5, 0, 5, 5)));
        assert_eq!(of(4.8, 0.3, 5.0, 5.0, 20.0), Some(IRect::new(5, 0, 5, 5)));
        // A picture for a sharp screen.
        assert_eq!(of(5.0, 0.0, 2.0, 5.0, 10.0), Some(IRect::new(10, 0, 4, 10)));
        assert_eq!(of(-5.0, 8.0, 9.0, 5.0, 20.0), Some(IRect::new(0, 8, 4, 2)));
        assert_eq!(of(19.9, 9.9, 5.0, 5.0, 20.0), Some(IRect::new(19, 9, 1, 1)));
        assert_eq!(of(20.0, 0.0, 5.0, 5.0, 20.0), None);
        assert_eq!(of(3.0, 0.0, 0.0, 5.0, 20.0), None);
        assert_eq!(of(f32::NAN, 0.0, 5.0, 5.0, 20.0), None);
    }
}
