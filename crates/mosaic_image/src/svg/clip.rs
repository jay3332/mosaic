//! Clip paths and masks: what they leave of other elements.

use super::path::Lines;
use super::raster::{Area, Mask};
use super::style::Style;
use super::values::Transform;
use super::xml::MAX_DEPTH;
use super::{Painter, Place, box_transform, is_shape};
use crate::Error;
use crate::color::mul255;

impl<'a> Painter<'a> {
    /// What a clip path leaves of `target`, together with the clip that is already there.
    pub(super) fn clip(
        &mut self,
        element: usize,
        target: usize,
        place: Place<'_>,
    ) -> Result<Mask, Error> {
        self.check_work()?;
        if place.depth > MAX_DEPTH {
            return Ok(Mask::default());
        }
        let style = self.style(element, &Style::default());
        let mut place = place.transformed(Transform::IDENTITY);
        let own_clip;
        if let Some(clip) = self.find_kind(style.clip, "clipPath") {
            own_clip = self.clip(clip, target, place)?;
            place.clip = Some(&own_clip);
        }
        place = place.transformed(style.transform.map_or(Transform::IDENTITY, Transform::read));
        if self.document.get(element, "clipPathUnits") == Some("objectBoundingBox") {
            let Some(transform) = box_transform(self.bounds(target, place)) else {
                return Ok(Mask::default());
            };
            place = place.transformed(transform);
        }
        let mut result = Mask::default();
        self.add_clips(element, &style, place, &mut result)?;
        clip_mask(&mut result, place.clip);
        Ok(result)
    }

    /// Adds the shapes inside of an element to a mask.
    fn add_clips(
        &mut self,
        element: usize,
        style: &Style<'a>,
        place: Place<'_>,
        all: &mut Mask,
    ) -> Result<(), Error> {
        self.check_work()?;
        let document = self.document;
        let target = if self.name(element) == "use" {
            self.reference(element)
        } else {
            None
        };
        for child in document.children(element).chain(target) {
            let style = self.style(child, style);
            let mut place =
                place.transformed(style.transform.map_or(Transform::IDENTITY, Transform::read));
            if !style.is_displayed || !style.is_visible || place.depth > MAX_DEPTH {
                continue;
            }
            let mut own_clip = Mask::default();
            if let Some(clip) = self.find_kind(style.clip, "clipPath") {
                own_clip = self.clip(clip, child, place)?;
                self.take_memory(own_clip.pixels())?;
                place.clip = Some(&own_clip);
            }
            if is_shape(self.name(child)) {
                let lines = self.outline(child, 0.0, place);
                let mut mask = self.cover(lines, style.clip_even_odd, place);
                if style.clip.is_some() {
                    clip_mask(&mut mask, place.clip);
                }
                self.unite(all, mask);
            } else if matches!(self.name(child), "use" | "g") {
                let [x, y] = self.point(child, ["x", "y"], place.viewport);
                self.add_clips(
                    child,
                    &style,
                    place.transformed(Transform::translate(x, y)),
                    all,
                )?;
            }
            self.memory += own_clip.pixels();
        }
        Ok(())
    }

    /// Adds what a mask covers to another one.
    fn unite(&mut self, all: &mut Mask, mask: Mask) {
        let (a, b) = (Area::of(all), Area::of(&mask));
        if a.is_empty() {
            *all = mask;
            return;
        }
        if b.is_empty() {
            return;
        }
        let (x, y) = (a.left.min(b.left), a.top.min(b.top));
        let (width, height) = (a.right.max(b.right) - x, a.bottom.max(b.bottom) - y);
        self.work = self.work.saturating_sub(4 * (width * height) as u64);
        let data = (0..width * height).map(|i| {
            let (x, y) = (x + i % width, y + i / width);
            let (a, b) = (all.at(x, y), mask.at(x, y));
            a + mul255(b, 255 - a)
        });
        let data = data.collect();
        *all = Mask {
            x,
            y,
            width,
            height,
            data,
        };
    }

    /// A rectangle with left, top, width and height, together with the clip that is already there.
    pub(super) fn clip_rect(&mut self, [x, y, width, height]: [f32; 4], place: Place<'_>) -> Mask {
        let mut lines = Lines::default();
        lines.push([
            [x, y],
            [x + width, y],
            [x + width, y + height],
            [x, y + height],
        ]);
        let mut mask = self.cover(lines, false, place);
        clip_mask(&mut mask, place.clip);
        mask
    }

    /// How much a mask element leaves of `target`.
    pub(super) fn mask(
        &mut self,
        element: usize,
        target: usize,
        place: Place<'_>,
    ) -> Result<Mask, Error> {
        let document = self.document;
        let style = self.style(element, &Style::default());
        let is_relative = |name: &str, default: &str| {
            document.get(element, name).unwrap_or(default) == "objectBoundingBox"
        };
        let region_is_relative = is_relative("maskUnits", "objectBoundingBox");
        let content_is_relative = is_relative("maskContentUnits", "userSpaceOnUse");
        let mut region_place = place;
        let mut inner = place.transformed(Transform::IDENTITY);
        if region_is_relative || content_is_relative {
            let Some(transform) = box_transform(self.bounds(target, place)) else {
                return Ok(Mask::default());
            };
            if region_is_relative {
                region_place = Place {
                    viewport: [1.0; 2],
                    ..place.transformed(transform)
                };
            }
            if content_is_relative {
                inner = Place {
                    viewport: [1.0; 2],
                    ..place.transformed(transform)
                };
            }
        }
        let [w, h] = region_place.viewport;
        let side = |name, whole: f32, default: f32| {
            self.length(element, name, whole).unwrap_or(default * whole)
        };
        let region = [
            side("x", w, -0.1),
            side("y", h, -0.1),
            side("width", w, 1.2),
            side("height", h, 1.2),
        ];
        let clip = self.clip_rect(region, region_place);
        if Area::of(&clip).is_empty() {
            return Ok(Mask::default());
        }
        let mut layer = self.canvas()?;
        self.draw_children(
            element,
            &style,
            Place {
                clip: Some(&clip),
                ..inner
            },
            &mut layer,
        )?;
        let mask = layer.take_mask(style.mask_uses_alpha);
        self.spare.push(layer);
        Ok(mask)
    }
}

/// Reduces a mask, which must not be larger than `clip`.
pub(super) fn clip_mask(mask: &mut Mask, clip: Option<&Mask>) {
    let Some(clip) = clip else { return };
    if mask.width == 0 {
        return;
    }
    for (y, row) in mask.data.chunks_exact_mut(mask.width).enumerate() {
        for (v, clip) in row.iter_mut().zip(clip.row(mask.x, mask.y + y)) {
            *v = mul255(*v, *clip);
        }
    }
}
