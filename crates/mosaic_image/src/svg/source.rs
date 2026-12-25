//! What shapes are painted with: solid colors and gradients.

use super::paint::{Gradient, Shape, Source, Spread, Stop};
use super::style::{Paint, Style};
use super::values::{Length, Transform, fraction};
use super::{Painter, Place, box_transform, diagonal};
use crate::Error;
use crate::color::premultiply;

impl<'a> Painter<'a> {
    /// What a shape is painted with, unless nothing of it can be seen.
    pub(super) fn source(
        &mut self,
        paint: Paint<'a>,
        opacity: f32,
        style: &Style<'a>,
        bounds: [f32; 4],
        place: Place<'_>,
    ) -> Result<Option<Source>, Error> {
        let color = style.solid(paint, opacity).filter(|color| color[3] > 0);
        if let Paint::Server(id, _) = paint
            && let Some(element) = self.find(id)
            && matches!(self.name(element), "linearGradient" | "radialGradient")
        {
            return self.gradient(element, opacity, color, bounds, place);
        }
        Ok(color.map(solid))
    }

    /// The `fallback` is for shapes without a width or height, if the gradient depends on those.
    fn gradient(
        &mut self,
        element: usize,
        opacity: f32,
        fallback: Option<[u8; 4]>,
        bounds: [f32; 4],
        place: Place<'_>,
    ) -> Result<Option<Source>, Error> {
        // A gradient can take over everything from another one.
        let mut chain = vec![element];
        while chain.len() < 8
            && let Some(next) = self.reference(chain[chain.len() - 1])
        {
            chain.push(next);
        }
        let Some(stops) = self.stops(&chain, opacity)? else {
            return Ok(None);
        };
        self.budget.spend(10_000)?;
        Ok(self.place_gradient(&chain, &stops, fallback, bounds, place))
    }

    /// Places and colors of the first gradient that has any.
    fn stops(&mut self, chain: &[usize], opacity: f32) -> Result<Option<Vec<Stop>>, Error> {
        let document = self.document;
        let is_stop = |child: &usize| document.elements[*child].name == "stop";
        for &element in chain {
            let count = document.elements[element].end - element;
            self.budget
                .spend(document.cost(element) + 3 * count as u64)?;
        }
        let owner = chain
            .iter()
            .copied()
            .find(|&e| document.children(e).any(|child| is_stop(&child)));
        let Some(owner) = owner else { return Ok(None) };
        let style = self.own_style(owner)?;
        let mut stops: Vec<Stop> = Vec::new();
        for child in document.children(owner).filter(is_stop) {
            let place = document
                .get(child, "offset")
                .and_then(fraction)
                .unwrap_or(0.0);
            let stop = self.style(child, &style)?;
            let Some(color) = stop.solid(stop.stop_color, stop.stop_opacity * opacity) else {
                return Ok(None);
            };
            stops.push((
                stops.last().map_or(place, |(last, _)| last.max(place)),
                color,
            ));
        }
        Ok(Some(stops))
    }

    fn place_gradient(
        &self,
        chain: &[usize],
        stops: &[Stop],
        fallback: Option<[u8; 4]>,
        bounds: [f32; 4],
        place: Place<'_>,
    ) -> Option<Source> {
        let document = self.document;
        let last = solid(stops.last()?.1);

        let get = |name| chain.iter().find_map(|&e| document.get(e, name));
        let mut transform = place.transform;
        let is_user_space = get("gradientUnits") == Some("userSpaceOnUse");
        if !is_user_space {
            let Some(from_box) = box_transform(bounds) else {
                return fallback.map(solid);
            };
            transform = transform.after(from_box);
        }
        if let Some(text) = get("gradientTransform") {
            transform = transform.after(Transform::read(text));
        }
        let [w, h] = if is_user_space {
            place.viewport
        } else {
            [1.0; 2]
        };
        let length = |name, whole: f32| get(name).and_then(Length::read).map(|v| v.of(whole));
        let shape = if self.name(chain[0]) == "linearGradient" {
            let from = [
                length("x1", w).unwrap_or(0.0),
                length("y1", h).unwrap_or(0.0),
            ];
            let to = [length("x2", w).unwrap_or(w), length("y2", h).unwrap_or(0.0)];
            if from == to {
                return Some(last);
            }
            // From the first point along the line to the second.
            let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
            transform = transform.after(Transform([dx, dy, -dy, dx, from[0], from[1]]));
            Shape::Linear
        } else {
            let to = [
                length("cx", w).unwrap_or(0.5 * w),
                length("cy", h).unwrap_or(0.5 * h),
            ];
            let to_radius = length("r", diagonal([w, h])).unwrap_or(0.5 * diagonal([w, h]));
            if to_radius <= 0.0 {
                return Some(last);
            }
            let from = [
                length("fx", w).unwrap_or(to[0]),
                length("fy", h).unwrap_or(to[1]),
            ];
            let from_radius = length("fr", diagonal([w, h])).unwrap_or(0.0);
            transform = transform.after(Transform::translate(from[0], from[1]));
            Shape::Radial {
                from_radius,
                to: [to[0] - from[0], to[1] - from[1]],
                growth: to_radius - from_radius,
            }
        };
        let spread = match get("spreadMethod") {
            Some("reflect") => Spread::Reflect,
            Some("repeat") => Spread::Repeat,
            _ => Spread::Pad,
        };
        Some(Source::Gradient(Gradient {
            transform: transform.inverse()?,
            shape,
            spread,
            colors: Gradient::colors(stops),
        }))
    }
}

fn solid(mut color: [u8; 4]) -> Source {
    premultiply(&mut color);
    Source::Color(color)
}
