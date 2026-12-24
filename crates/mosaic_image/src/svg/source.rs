//! What shapes are painted with: solid colors and gradients.

use super::paint::{Gradient, Shape, Source, Spread};
use super::style::{Paint, Style};
use super::values::{Length, Transform, fraction};
use super::{Painter, Place, box_transform, diagonal};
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
    ) -> Option<Source> {
        if let Paint::Server(id, _) = paint
            && let Some(element) = self.find(id)
            && matches!(self.name(element), "linearGradient" | "radialGradient")
        {
            return self.gradient(element, opacity, style, bounds, place);
        }
        style
            .solid(paint, opacity)
            .filter(|color| color[3] > 0)
            .map(solid)
    }

    fn gradient(
        &mut self,
        element: usize,
        opacity: f32,
        style: &Style<'a>,
        bounds: [f32; 4],
        place: Place<'_>,
    ) -> Option<Source> {
        // A gradient can take over everything from another one.
        let mut chain = vec![element];
        while chain.len() < 8
            && let Some(next) = self.reference(chain[chain.len() - 1])
        {
            chain.push(next);
        }
        let document = self.document;
        let is_stop = |child: &usize| self.document.elements[*child].name == "stop";
        let owner = chain
            .iter()
            .copied()
            .find(|&e| document.children(e).any(|child| is_stop(&child)))?;
        let mut stops: Vec<(f32, [u8; 4])> = Vec::new();
        for child in document.children(owner).filter(is_stop) {
            let place = document
                .get(child, "offset")
                .and_then(fraction)
                .unwrap_or(0.0);
            let stop = self.style(child, style);
            let color = stop.solid(stop.stop_color, stop.stop_opacity * opacity)?;
            stops.push((
                stops.last().map_or(place, |(last, _)| last.max(place)),
                color,
            ));
        }
        let last = solid(stops.last()?.1);

        let get = |name| chain.iter().find_map(|&e| document.get(e, name));
        let mut transform = place.transform;
        let is_user_space = get("gradientUnits") == Some("userSpaceOnUse");
        if !is_user_space {
            transform = transform.after(box_transform(bounds)?);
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
        let shape = if self.name(element) == "linearGradient" {
            let from = [
                length("x1", w).unwrap_or(0.0),
                length("y1", h).unwrap_or(0.0),
            ];
            let to = [length("x2", w).unwrap_or(w), length("y2", h).unwrap_or(0.0)];
            if from == to {
                return Some(last);
            }
            Shape::Linear(from, to)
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
            Shape::Radial {
                from,
                from_radius: length("fr", diagonal([w, h])).unwrap_or(0.0),
                to,
                to_radius,
            }
        };
        let spread = match get("spreadMethod") {
            Some("reflect") => Spread::Reflect,
            Some("repeat") => Spread::Repeat,
            _ => Spread::Pad,
        };
        self.work = self.work.saturating_sub(10_000);
        Some(Source::Gradient(Gradient {
            inverse: transform.inverse()?,
            shape,
            spread,
            colors: Gradient::colors(&stops),
        }))
    }
}

fn solid(mut color: [u8; 4]) -> Source {
    premultiply(&mut color);
    Source::Color(color)
}
