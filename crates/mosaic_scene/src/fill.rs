//! Fills, borders and shadows of boxes.

use mosaic_paint::{
    Color, Gradient, ImagePaint, LineStyle, Painter, Point as PxPoint, RRect, Rect as PxRect,
    Shadow, Side, Stop as PxStop,
};

use crate::look::{Fill, Look};
use crate::picture::{MIDDLE, Picture, Pictures, fitted};
use crate::{ImageRef, Paint, ShadowLayer, Stop};

/// What fills need besides a painter.
#[derive(Clone, Copy)]
pub(crate) struct Filler<'a> {
    pub pictures: &'a Pictures,
    /// The node that is painted.
    pub node: u32,
    /// Device pixels per px.
    pub scale: f32,
    /// Times every color's opacity.
    pub opacity: f32,
}

impl Filler<'_> {
    /// Fills a shape. Gradients and pictures are spread over `area`.
    pub fn fill(&self, painter: &mut dyn Painter, fill: &Fill, shape: &RRect, area: &PxRect) {
        match fill {
            Fill::Color(c) if c & 0xff == 0 => {}
            Fill::Color(c) => painter.fill_rrect(shape, &self.color(*c).into()),
            Fill::Paint(paint) => self.paint(painter, paint, shape, area),
        }
    }

    pub fn color(&self, color: u32) -> Color {
        Color::hex(color).faded(self.opacity)
    }

    pub fn paint(&self, painter: &mut dyn Painter, paint: &Paint, shape: &RRect, area: &PxRect) {
        match paint {
            Paint::Solid(color) => painter.fill_rrect(shape, &self.color(*color).into()),
            Paint::Layers(all) => {
                for paint in all.iter().rev() {
                    self.paint(painter, paint, shape, area);
                }
            }
            Paint::Picture(image) => {
                if let Some((_, picture)) = self.pictures.shown(self.node, *image) {
                    self.picture(
                        painter,
                        picture,
                        shape,
                        area,
                        mosaic_abi::Fit::Cover,
                        MIDDLE,
                    );
                }
            }
            _ => {
                if let Some(gradient) = self.gradient(paint, area) {
                    painter.fill_rrect(shape, &(&gradient).into());
                }
            }
        }
    }

    /// A gradient spread over an area. Nothing for other fills.
    pub fn gradient(&self, paint: &Paint, area: &PxRect) -> Option<Gradient> {
        let at = |x: f32, y: f32| {
            PxPoint::new(area.left + area.width() * x, area.top + area.height() * y)
        };
        let longer = area.width().max(area.height());
        match paint {
            Paint::Linear { angle, stops } => {
                Some(Gradient::linear(*area, *angle, self.stops(stops)))
            }
            Paint::Radial {
                x,
                y,
                radius,
                stops,
            } => Some(Gradient::radial(
                at(*x, *y),
                radius.max(0.0) * longer,
                self.stops(stops),
            )),
            Paint::Conic { x, y, angle, stops } => {
                Some(Gradient::conic(at(*x, *y), *angle, self.stops(stops)))
            }
            _ => None,
        }
    }

    fn stops(&self, stops: &[Stop]) -> Vec<PxStop> {
        stops
            .iter()
            .map(|s| PxStop::new(s.at, self.color(s.color)))
            .collect()
    }

    /// Paints a picture in a shape, spread over `area`. `at` is as in [`fitted`].
    pub fn picture(
        &self,
        painter: &mut dyn Painter,
        picture: &Picture,
        shape: &RRect,
        area: &PxRect,
        fit: mosaic_abi::Fit,
        at: (f32, f32),
    ) {
        let rect = fitted(fit, at, picture.size, area, self.scale);
        let inside = rect.left <= shape.rect.left
            && rect.top <= shape.rect.top
            && rect.right >= shape.rect.right
            && rect.bottom >= shape.rect.bottom;
        let zoom = painter.current_transform().max_scale();
        let paint = ImagePaint {
            image: picture.for_width(rect.width() * zoom),
            rect,
            opacity: self.opacity,
        };
        if inside {
            return painter.fill_rrect(shape, &paint.into());
        }
        painter.save();
        painter.clip_rrect(shape);
        painter.fill_rrect(&rect.into(), &paint.into());
        painter.restore();
    }

    /// Paints the shadows of a box that are outside it, or inside.
    pub fn shadows(&self, painter: &mut dyn Painter, look: &Look, shape: &RRect, inset: bool) {
        let Some(layers) = &look.shadow else { return };
        let covered = !inset && look.background.solid().is_some() && self.opacity == 1.0;
        for layer in layers.iter().rev() {
            if layer.inset == inset && layer.color & 0xff != 0 {
                painter.shadow(shape, &self.shadow(layer, covered));
            }
        }
    }

    fn shadow(&self, layer: &ShadowLayer, covered: bool) -> Shadow {
        let s = self.scale;
        Shadow {
            offset: PxPoint::new(layer.x * s, layer.y * s),
            blur: layer.blur.max(0.0) * s,
            spread: layer.spread * s,
            color: self.color(layer.color),
            inset: layer.inset,
            covered,
        }
    }

    /// Paints a border along the inside of a shape. Widths are those on the screen: top, right, bottom, left.
    pub fn border(
        &self,
        painter: &mut dyn Painter,
        look: &Look,
        widths: [f32; 4],
        shape: &RRect,
        rtl: bool,
    ) {
        if widths == [0.0; 4] {
            return;
        }
        let colors = on_screen(look.border_colors, rtl);
        let styles = on_screen(look.border_styles, rtl);
        let sides = std::array::from_fn(|i| Side {
            width: widths[i],
            style: line_style(styles[i]),
            color: self.color(colors[i]),
        });
        painter.border_sides(shape, &sides);
    }
}

/// Values for the top, end, bottom and start as values for the top, right, bottom and left.
pub(crate) fn on_screen<T: Copy>([top, end, bottom, start]: [T; 4], rtl: bool) -> [T; 4] {
    if rtl {
        [top, start, bottom, end]
    } else {
        [top, end, bottom, start]
    }
}

/// The part of a box to fill: less of it under an opaque border, whose edge would otherwise show a little of what is
/// behind it.
pub(crate) fn behind_border(look: &Look, widths: [f32; 4], shape: &RRect, rtl: bool) -> RRect {
    if widths == [0.0; 4] {
        return *shape;
    }
    let colors = on_screen(look.border_colors, rtl);
    let styles = on_screen(look.border_styles, rtl);
    let [top, right, bottom, left] = std::array::from_fn(|i| {
        let hides = colors[i] & 0xff == 0xff && styles[i] == mosaic_abi::LineStyle::Solid;
        if hides { widths[i] * 0.5 } else { 0.0 }
    });
    shape.inset(top, right, bottom, left)
}

fn line_style(style: mosaic_abi::LineStyle) -> LineStyle {
    match style {
        mosaic_abi::LineStyle::Solid => LineStyle::Solid,
        mosaic_abi::LineStyle::Dashed => LineStyle::Dashed,
        mosaic_abi::LineStyle::Dotted => LineStyle::Dotted,
    }
}

/// Calls a function with every picture that is a part of a paint.
pub(crate) fn each_image(paint: &Paint, f: &mut dyn FnMut(ImageRef)) {
    match paint {
        Paint::Picture(image) => f(*image),
        Paint::Layers(all) => all.iter().for_each(|paint| each_image(paint, f)),
        _ => {}
    }
}

/// Whether a picture is a part of it.
pub(crate) fn shows(fill: &Fill, image: ImageRef) -> bool {
    matches!(fill, Fill::Paint(paint) if paint_shows(paint, image))
}

pub(crate) fn paint_shows(paint: &Paint, image: ImageRef) -> bool {
    match paint {
        Paint::Picture(own) => *own == image,
        Paint::Layers(all) => all.iter().any(|p| paint_shows(p, image)),
        _ => false,
    }
}
