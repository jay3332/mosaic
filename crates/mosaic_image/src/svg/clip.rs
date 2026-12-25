//! Clip paths and masks: what they leave of other elements.

use super::raster::{Area, Mask, mul255};
use super::style::Style;
use super::values::Transform;
use super::xml::MAX_DEPTH;
use super::{Painter, Place, box_transform, is_shape, rectangle};
use crate::Error;

impl<'a> Painter<'a> {
    /// What a clip path leaves of `target`, together with the clip that is already there.
    pub(super) fn clip(
        &mut self,
        element: usize,
        target: usize,
        place: Place<'_>,
    ) -> Result<Mask, Error> {
        if place.depth > MAX_DEPTH {
            return Ok(Mask::default());
        }
        let style = self.style(element, &Style::default())?;
        let mut place = place.transformed(Transform::IDENTITY);
        let mut own_clip = Mask::default();
        if let Some(clip) = self.find_kind(style.clip, "clipPath") {
            own_clip = self.clip(clip, target, place)?;
            place.clip = Some(&own_clip);
        }
        place = place.transformed(style.transform.map_or(Transform::IDENTITY, Transform::read));
        if self.document.get(element, "clipPathUnits") == Some("objectBoundingBox") {
            let Some(transform) = box_transform(self.bounds(target, place)?) else {
                own_clip.free(&mut self.budget);
                return Ok(Mask::default());
            };
            place = place.transformed(transform);
        }
        let mut result = Mask::default();
        self.add_clips(element, &style, place, &mut result)?;
        self.reduce(&mut result, place.clip)?;
        own_clip.free(&mut self.budget);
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
        let document = self.document;
        let target = if self.name(element) == "use" {
            self.reference(element)
        } else {
            None
        };
        for child in document.children(element).chain(target) {
            let style = self.style(child, style)?;
            let mut place =
                place.transformed(style.transform.map_or(Transform::IDENTITY, Transform::read));
            if !style.is_displayed || !style.is_visible || place.depth > MAX_DEPTH {
                continue;
            }
            let mut own_clip = Mask::default();
            if let Some(clip) = self.find_kind(style.clip, "clipPath") {
                own_clip = self.clip(clip, child, place)?;
                place.clip = Some(&own_clip);
            }
            if is_shape(self.name(child)) {
                let lines = self.outline(child, 0.0, place)?;
                let mut mask = self.cover(&lines, style.clip_even_odd, place)?;
                if style.clip.is_some() {
                    self.reduce(&mut mask, place.clip)?;
                }
                self.unite(all, mask)?;
            } else if matches!(self.name(child), "use" | "g") {
                let [x, y] = self.point(child, ["x", "y"], place.viewport);
                self.add_clips(
                    child,
                    &style,
                    place.transformed(Transform::translate(x, y)),
                    all,
                )?;
            }
            own_clip.free(&mut self.budget);
        }
        Ok(())
    }

    /// Adds what a mask covers to another one.
    fn unite(&mut self, all: &mut Mask, mask: Mask) -> Result<(), Error> {
        let (a, b) = (Area::of(all), Area::of(&mask));
        if b.is_empty() {
            return Ok(());
        }
        if a.is_empty() {
            *all = mask;
            return Ok(());
        }
        let whole = Area {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        };
        if whole != a {
            self.budget.spend(whole.pixels() / 2)?;
            let mut larger = Mask::new(whole, &mut self.budget)?;
            for y in a.top..a.bottom {
                larger.row_mut(a.left, y)[..a.width()].copy_from_slice(all.row(a.left, y));
            }
            std::mem::replace(all, larger).free(&mut self.budget);
        }
        self.budget.spend(b.pixels())?;
        for y in b.top..b.bottom {
            for (v, covered) in all.row_mut(b.left, y).iter_mut().zip(mask.row(b.left, y)) {
                *v += mul255(*covered, 255 - *v);
            }
        }
        mask.free(&mut self.budget);
        Ok(())
    }

    /// A rectangle with left, top, width and height, together with the clip that is already there.
    pub(super) fn clip_rect(
        &mut self,
        [x, y, width, height]: [f32; 4],
        place: Place<'_>,
    ) -> Result<Mask, Error> {
        let lines = rectangle([x, y, x + width, y + height]);
        let mut mask = self.cover(&lines, false, place)?;
        self.reduce(&mut mask, place.clip)?;
        Ok(mask)
    }

    /// Reduces a mask by a clip.
    fn reduce(&mut self, mask: &mut Mask, clip: Option<&Mask>) -> Result<(), Error> {
        let area = Area::of(mask);
        if let Some(clip) = clip {
            self.budget.spend(area.pixels() / 2)?;
            for y in area.top..area.bottom {
                clip.reduce(area.left, y, mask.row_mut(area.left, y));
            }
        }
        Ok(())
    }

    /// How much a mask element leaves of `target`.
    pub(super) fn mask(
        &mut self,
        element: usize,
        target: usize,
        place: Place<'_>,
    ) -> Result<Mask, Error> {
        let document = self.document;
        let style = self.style(element, &Style::default())?;
        let is_relative = |name: &str, default: &str| {
            document.get(element, name).unwrap_or(default) == "objectBoundingBox"
        };
        let region_is_relative = is_relative("maskUnits", "objectBoundingBox");
        let content_is_relative = is_relative("maskContentUnits", "userSpaceOnUse");
        let mut region_place = place;
        let mut inner = place.transformed(Transform::IDENTITY);
        if region_is_relative || content_is_relative {
            let Some(transform) = box_transform(self.bounds(target, place)?) else {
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
        let clip = self.clip_rect(region, region_place)?;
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
        let mask = layer.take_mask(style.mask_uses_alpha, &mut self.budget)?;
        clip.free(&mut self.budget);
        self.spare.push(layer);
        Ok(mask)
    }
}
