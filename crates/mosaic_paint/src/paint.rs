//! What shapes are filled with, and how lines and shadows look.

use crate::color::Color;
use crate::geom::{Point, Rect};
use crate::image::Image;
use crate::kernels::{Blend, Ramp, Segment};
use crate::math;

/// What fills a shape.
#[derive(Clone, Copy, Debug)]
pub enum Paint<'a> {
    /// One color.
    Color(Color),
    /// Colors that change gradually.
    Gradient(&'a Gradient),
    /// A picture. Beyond its edges the outermost pixels are repeated.
    Image(ImagePaint<'a>),
}

impl From<Color> for Paint<'_> {
    fn from(color: Color) -> Self {
        Self::Color(color)
    }
}

impl<'a> From<&'a Gradient> for Paint<'a> {
    fn from(gradient: &'a Gradient) -> Self {
        Self::Gradient(gradient)
    }
}

impl<'a> From<ImagePaint<'a>> for Paint<'a> {
    fn from(image: ImagePaint<'a>) -> Self {
        Self::Image(image)
    }
}

/// A picture stretched to a rectangle.
#[derive(Clone, Copy, Debug)]
pub struct ImagePaint<'a> {
    /// The picture.
    pub image: &'a Image,
    /// Where all of it goes.
    pub rect: Rect,
    /// `0.0..=1.0`
    pub opacity: f32,
    /// By which its colors are multiplied. White changes nothing.
    pub tint: Color,
    /// Whether left and right change places, and top and bottom.
    pub flipped: [bool; 2],
    /// Whether its pixels keep their edges where it is enlarged.
    pub hard: bool,
}

impl<'a> ImagePaint<'a> {
    /// The picture as it is.
    pub const fn new(image: &'a Image, rect: Rect, opacity: f32) -> Self {
        Self {
            image,
            rect,
            opacity,
            tint: Color::WHITE,
            flipped: [false; 2],
            hard: false,
        }
    }

    /// The color that each of its pixels is multiplied by.
    pub fn factor(&self) -> Color {
        self.tint.faded(self.opacity)
    }
}

/// The middle of a pixel is often exactly between two pixels of an enlarged picture. So much is added to its position, in pixels of the
/// picture, where these stay hard, or rounding would decide which one it is.
pub const BESIDE: f64 = 1.0 / 1024.0;

/// Where the pixels of a picture are that is stretched to a rectangle: the corner with the first one, and how many there are for a length
/// of 1 to the right and down.
pub fn stretched(
    rect: &Rect,
    (width, height): (u32, u32),
    flipped: [bool; 2],
) -> (Point, f64, f64) {
    let side = |low: f32, high: f32, pixels: u32, is_flipped: bool| {
        let step = f64::from(pixels) / f64::from(high - low);
        if is_flipped {
            (high, -step)
        } else {
            (low, step)
        }
    };
    let (x, right) = side(rect.left, rect.right, width, flipped[0]);
    let (y, down) = side(rect.top, rect.bottom, height, flipped[1]);
    (Point::new(x, y), right, down)
}

/// A color at a position along a gradient.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stop {
    /// `0.0` is the start and `1.0` the end. A position before an earlier stop's counts as that stop's.
    pub at: f32,
    /// The color there.
    pub color: Color,
}

impl Stop {
    /// Makes a stop.
    pub const fn new(at: f32, color: Color) -> Self {
        Self { at, color }
    }
}

/// How the position along a gradient follows from a point.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum GradientShape {
    /// Along the line between two points.
    Linear {
        /// Position 0.
        start: Point,
        /// Position 1.
        end: Point,
    },
    /// Outward from a point.
    Radial {
        /// Position 0.
        center: Point,
        /// Distance to position 1, horizontally and vertically.
        radius: Point,
    },
    /// Clockwise around a point.
    Conic {
        /// The point.
        center: Point,
        /// Direction of position 0 in degrees; 0 is up and 90 to the right.
        angle: f32,
    },
}

/// Colors that change gradually. They are mixed premultiplied and in sRGB, as in CSS.
#[derive(Clone, PartialEq, Debug)]
pub struct Gradient {
    /// Direction and extent.
    pub shape: GradientShape,
    /// Colors. Before the first and after the last the color stays the same.
    pub stops: Vec<Stop>,
}

impl Gradient {
    /// A linear gradient through a box as in CSS: 0 degrees goes up, 90 to the right, and the first and last color
    /// reach exactly the corners.
    pub fn linear(area: Rect, degrees: f32, stops: Vec<Stop>) -> Self {
        let (sin, cos) = math::sin_cos(degrees.into());
        let (sin, cos) = (sin as f32, cos as f32);
        let half = (area.width() * sin.abs() + area.height() * cos.abs()) * 0.5;
        let to_end = Point::new(sin * half, -cos * half);
        let center = area.center();
        let shape = GradientShape::Linear {
            start: center - to_end,
            end: center + to_end,
        };
        Self { shape, stops }
    }

    /// A circular gradient.
    pub fn radial(center: Point, radius: f32, stops: Vec<Stop>) -> Self {
        let radius = Point::new(radius, radius);
        let shape = GradientShape::Radial { center, radius };
        Self { shape, stops }
    }

    /// A gradient around a point.
    pub fn conic(center: Point, degrees: f32, stops: Vec<Stop>) -> Self {
        let angle = degrees;
        let shape = GradientShape::Conic { center, angle };
        Self { shape, stops }
    }

    /// Prepares the colors. Returns whether all are opaque.
    pub fn ramp(&self, out: &mut Ramp) -> bool {
        let segments = &mut out.segments;
        segments.clear();
        let mut opaque = true;
        let mut before: Option<(f32, [f32; 4])> = None;
        for stop in &self.stops {
            opaque &= stop.color.a == 255;
            let color = stop.color;
            let alpha = f32::from(color.a);
            let base = [color.r, color.g, color.b, 255].map(|c| f32::from(c) * alpha / 255.0);
            let at = match before {
                // Also for a position that is not a number.
                Some((last, _)) if stop.at >= last => stop.at,
                Some((last, _)) => last,
                None if stop.at.is_nan() => 0.0,
                None => stop.at,
            };
            if let Some((last, from)) = before
                && at - last > 1e-6
            {
                let slope = std::array::from_fn(|c| (base[c] - from[c]) / (at - last));
                if let Some(segment) = segments.last_mut() {
                    segment.slope = slope;
                }
            }
            if segments.is_empty() {
                segments.push(constant(at, base));
            }
            segments.push(constant(at, base));
            before = Some((at, base));
        }
        opaque
    }
}

fn constant(at: f32, base: [f32; 4]) -> Segment {
    Segment {
        start: at,
        origin: if at.is_finite() { at } else { 0.0 },
        base,
        slope: [0.0; 4],
    }
}

/// What the ends of lines look like.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cap {
    /// Straight, at the end itself.
    #[default]
    Butt,
    /// Half a circle beyond the end.
    Round,
    /// Straight, half the line's width beyond the end.
    Square,
}

/// What the corners of lines look like.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Join {
    /// Pointed, unless the point would be longer than the miter limit allows.
    #[default]
    Miter,
    /// Round.
    Round,
    /// Cut off.
    Bevel,
}

/// How a line is drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stroke<'a> {
    /// Thickness.
    pub width: f32,
    /// Ends.
    pub cap: Cap,
    /// Corners.
    pub join: Join,
    /// The longest a point may be, as a multiple of the width. Longer ones are cut off.
    pub miter_limit: f32,
    /// Lengths of dashes and the gaps between them, alternating. Empty for a continuous line.
    pub dash: &'a [f32],
    /// Where in the pattern the line starts.
    pub dash_offset: f32,
}

impl Stroke<'_> {
    /// A continuous line with straight ends and pointed corners.
    pub const fn new(width: f32) -> Self {
        Self {
            width,
            cap: Cap::Butt,
            join: Join::Miter,
            miter_limit: 4.0,
            dash: &[],
            dash_offset: 0.0,
        }
    }
}

/// How a border is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LineStyle {
    /// Continuous.
    #[default]
    Solid,
    /// Dashes twice as long as the border is wide.
    Dashed,
    /// Round dots.
    Dotted,
}

/// A line along the inside of a rounded rectangle.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Border {
    /// Widths of the sides: top, right, bottom, left.
    pub widths: [f32; 4],
    /// Continuous, dashed or dotted.
    pub style: LineStyle,
}

impl Border {
    /// The same width on all sides.
    pub const fn solid(width: f32) -> Self {
        Self {
            widths: [width; 4],
            style: LineStyle::Solid,
        }
    }
}

/// One side of a border whose sides may look different from each other.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Side {
    /// How thick it is.
    pub width: f32,
    /// Continuous, dashed or dotted.
    pub style: LineStyle,
    /// Its color.
    pub color: Color,
}

/// A blurred copy of a shape, drawn around or inside it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Shadow {
    /// How far the copy is moved.
    pub offset: Point,
    /// Softness as in CSS: twice the standard deviation of the blur.
    pub blur: f32,
    /// How much larger the copy is on every side.
    pub spread: f32,
    /// Its color.
    pub color: Color,
    /// Inside the shape, as if it were a hole, instead of around it.
    pub inset: bool,
    /// Whether something opaque will cover the shape. The shadow may then reach under its edge, which avoids a light
    /// line along rounded corners and is faster. Without it nothing is painted under the shape, not even at its edge.
    pub covered: bool,
}

/// A group of things painted together and then treated as one picture.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layer {
    /// Nothing outside this rectangle is painted, apart from the blur of what is inside.
    pub bounds: Rect,
    /// `0.0..=1.0`
    pub opacity: f32,
    /// How the group combines with what is behind it.
    pub blend: Blend,
    /// Standard deviation of a blur applied to the group, or 0.
    pub blur: f32,
}

impl Layer {
    /// A layer that changes nothing.
    pub const fn new(bounds: Rect) -> Self {
        Self {
            bounds,
            opacity: 1.0,
            blend: Blend::Normal,
            blur: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernels::Kernels;

    fn colors(stops: &[(f32, Color)], at: &[f32]) -> Vec<Color> {
        let stops = stops.iter().map(|&(at, c)| Stop::new(at, c)).collect();
        let gradient = Gradient::linear(Rect::default(), 0.0, stops);
        let mut ramp = Ramp::default();
        gradient.ramp(&mut ramp);
        let mut out = vec![0; at.len()];
        Kernels::best().ramp(&mut out, at, &ramp);
        out.into_iter().map(Color::from_premultiplied).collect()
    }

    #[test]
    fn stops() {
        let (black, white) = (Color::BLACK, Color::WHITE);
        let red = Color::rgb(255, 0, 0);
        let grey = |v| Color::rgb(v, v, v);
        assert_eq!(
            colors(
                &[(0.25, black), (0.75, white)],
                &[-1.0, 0.0, 0.25, 0.5, 0.75, 9.0]
            ),
            [black, black, black, grey(128), white, white]
        );
        // A sudden change belongs to the later stop, and positions never go back.
        assert_eq!(
            colors(
                &[(0.0, black), (0.5, black), (0.2, red), (1.0, red)],
                &[0.49, 0.5, 0.51]
            ),
            [black, red, red]
        );
        assert_eq!(colors(&[(0.3, red)], &[0.0, 1.0]), [red, red]);
        let odd = [(f32::NAN, black), (f32::NAN, red), (f32::INFINITY, white)];
        assert_eq!(colors(&odd, &[-1.0, 0.5]), [black, red]);
    }

    #[test]
    fn mixing_is_premultiplied() {
        // Halfway to transparent black, red stays red.
        let c = colors(&[(0.0, Color::rgb(255, 0, 0)), (1.0, Color::CLEAR)], &[0.5]);
        assert_eq!(c, [Color::rgba(255, 0, 0, 128)]);
    }

    #[test]
    fn css_angles() {
        let area = Rect::new(10.0, 10.0, 200.0, 100.0);
        let line = |degrees| match Gradient::linear(area, degrees, vec![]).shape {
            GradientShape::Linear { start, end } => (start, end),
            _ => unreachable!(),
        };
        let p = Point::new;
        assert_eq!(line(180.0), (p(110.0, 10.0), p(110.0, 110.0)));
        assert_eq!(line(90.0), (p(10.0, 60.0), p(210.0, 60.0)));
        // The corner in the direction of the angle has position 1.
        let (start, end) = line(45.0);
        let d = end - start;
        let to_corner = p(210.0, 10.0) - start;
        let at = (to_corner.x * d.x + to_corner.y * d.y) / (d.x * d.x + d.y * d.y);
        assert!((at - 1.0).abs() < 1e-5);
    }
}
