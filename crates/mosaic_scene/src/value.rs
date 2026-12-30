//! Values of properties.

use std::rc::Rc;

use mosaic_abi::{Blend, Extent, Part, PropId, Repeat, ValueKind};
use mosaic_paint::FillRule;

use crate::Str;

/// A value of a property, encoded as [`PropId::kind`] says.
///
/// Large values are shared, so copying one is cheap and a `Value` takes two words.
#[derive(Clone, Debug, Default)]
pub enum Value {
    /// Not set: the property's default.
    #[default]
    Unset,
    /// A length in px, a ratio, an angle in degrees, or a weight.
    F32(f32),
    /// A whole number.
    I32(i32),
    /// Yes or no.
    Bool(bool),
    /// The number of a case of the enum that belongs to the property.
    Enum(u8),
    /// `0xRRGGBBAA`
    Color(u32),
    /// A size.
    Extent(Extent),
    /// Text.
    Str(Str),
    /// A font at a size.
    Font(Rc<Font>),
    /// What fills a shape, unless it is a single color, which is a [`Value::Color`].
    Paint(Rc<Paint>),
    /// Shadow layers.
    Shadow(Rc<[ShadowLayer]>),
    /// How changes move, the same for all parts.
    Motion(Rc<Motion>),
    /// How changes move, for each part.
    Motions(Rc<Motions>),
    /// How a view comes or goes.
    Transition(Rc<Transition>),
    /// Grid columns.
    Tracks(Rc<Tracks>),
    /// A picture.
    Image(ImageRef),
    /// A vector icon.
    Icon(Rc<Icon>),
    /// Anything that is made of numbers, as [`ValueKind::Numbers`] says.
    Numbers(Rc<[f32]>),
}

/// A font at a size.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    /// Family name, or `system`, `system_mono`, `system_serif`, `system_rounded`.
    pub family: Str,
    /// Size in px.
    pub size: f32,
    /// Height of a line in px.
    pub line: f32,
    /// 100 to 900.
    pub weight: u16,
    /// Extra space between characters in px.
    pub tracking: f32,
    /// Extra space between words in px, on top of that. No program sets it: it is for whoever tries what people do to texts.
    pub words: f32,
    /// Slanted.
    pub italic: bool,
    /// Digits of equal width.
    pub tabular: bool,
    /// Letters and signs that are drawn as one.
    pub ligatures: bool,
}

/// What fills a shape.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    /// One color.
    Solid(u32),
    /// Colors along a line. 0° points up, 90° toward the right. The line is as long as in CSS: its ends touch the corners.
    Linear {
        /// Direction in degrees.
        angle: f32,
        /// Colors.
        stops: Vec<Stop>,
    },
    /// Colors outward from a point.
    Radial {
        /// Middle, as parts of the box.
        x: f32,
        /// Middle, as parts of the box.
        y: f32,
        /// Where the last color is, in units of the longer side.
        radius: f32,
        /// Colors.
        stops: Vec<Stop>,
    },
    /// Colors around a point, starting at `angle`, clockwise.
    Conic {
        /// Middle, as parts of the box.
        x: f32,
        /// Middle, as parts of the box.
        y: f32,
        /// Where it starts, in degrees; 0° points up.
        angle: f32,
        /// Colors.
        stops: Vec<Stop>,
    },
    /// Several, the first in front.
    Layers(Vec<Paint>),
    /// A picture covering the box.
    Picture(ImageRef),
}

/// A color along a gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// `0xRRGGBBAA`
    pub color: u32,
    /// 0 to 1.
    pub at: f32,
}

/// One layer of a shadow. The first of a list is in front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowLayer {
    /// Moved toward the right, in px.
    pub x: f32,
    /// Moved down.
    pub y: f32,
    /// CSS blur radius: twice the standard deviation.
    pub blur: f32,
    /// Grown on every side.
    pub spread: f32,
    /// `0xRRGGBBAA`
    pub color: u32,
    /// Inside the edge instead of outside.
    pub inset: bool,
}

/// How a change moves.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Motion {
    /// At once.
    #[default]
    Instant,
    /// Along a cubic Bézier curve, as `cubic-bezier` in CSS. Times in ms.
    Curve {
        /// How long.
        duration: f32,
        /// First control point, then second.
        points: [f32; 4],
        /// Wait before it starts.
        delay: f32,
    },
    /// Like a weight on a spring. Interruptions keep the current speed.
    Spring {
        /// Force per distance.
        stiffness: f32,
        /// Force per speed.
        damping: f32,
        /// Weight.
        mass: f32,
        /// Wait before it starts, in ms.
        delay: f32,
    },
    /// In steps of the same size and length, the last at the end. Times in ms.
    Steps {
        /// How many. Without one, it is at once.
        count: u32,
        /// How long all of them take.
        duration: f32,
        /// Wait before it starts.
        delay: f32,
    },
}

/// How each part of a view moves. The program fills in what counts for a part that the source leaves out.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Motions {
    /// Where it is painted.
    pub place: Motion,
    /// How large it is.
    pub size: Motion,
    /// What it is filled and drawn with.
    pub color: Motion,
    /// How much of it can be seen.
    pub opacity: Motion,
}

impl Motions {
    /// The motion of one part.
    pub fn of(&self, part: Part) -> Motion {
        match part {
            Part::Place => self.place,
            Part::Size => self.size,
            Part::Color => self.color,
            Part::Opacity => self.opacity,
        }
    }

    /// The same, to give it another one.
    pub const fn of_mut(&mut self, part: Part) -> &mut Motion {
        match part {
            Part::Place => &mut self.place,
            Part::Size => &mut self.size,
            Part::Color => &mut self.color,
            Part::Opacity => &mut self.opacity,
        }
    }
}

impl From<Motion> for Motions {
    /// The same for all parts.
    fn from(motion: Motion) -> Self {
        Self {
            place: motion,
            size: motion,
            color: motion,
            opacity: motion,
        }
    }
}

impl Motion {
    /// The same along a curve in a part of its time. A spring takes the time that it needs.
    pub(crate) fn shortened(&self, share: f64) -> Self {
        match *self {
            Self::Curve {
                duration,
                points,
                delay,
            } => Self::Curve {
                duration: (f64::from(duration) * share) as f32,
                points,
                delay: if delay < 0.0 {
                    (f64::from(delay) * share) as f32
                } else {
                    delay
                },
            },
            _ => *self,
        }
    }
}

/// How a view comes or goes: how it differs from its normal look at the far end.
#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    /// Times its opacity.
    pub opacity: f32,
    /// Moved toward the end, in px.
    pub offset_x: f32,
    /// Moved down.
    pub offset_y: f32,
    /// Moved toward the end by a part of its own width as well: 1 is all of it.
    pub offset_x_part: f32,
    /// Moved down by a part of its own height as well.
    pub offset_y_part: f32,
    /// Times its size.
    pub scale: f32,
    /// Turned, in degrees.
    pub rotate: f32,
    /// Takes no room there, so its neighbors move gradually.
    pub collapse: bool,
    /// How it gets there. The program fills in the theme's choice when the source leaves it out.
    pub motion: Motions,
    /// Wait before it starts, in ms, added to the motion's own.
    pub delay: f32,
    /// Whether it runs again.
    pub repeats: Repeat,
    /// Also when it comes or goes together with its parent.
    pub with_parent: bool,
}

/// Columns of a grid, or its first rows, which are always a list.
#[derive(Clone, Debug, PartialEq)]
pub enum Tracks {
    /// This many equal ones.
    Count(u32),
    /// As many equal ones as fit.
    Fit {
        /// Each is at least this wide.
        min: f32,
        /// There are never more; 0 is no limit.
        most: u32,
        /// Those in which nothing stands are left out.
        fills: bool,
    },
    /// One size each.
    List(Vec<Extent>),
}

/// A picture that the [`crate::Host`]'s image store knows. 0 is no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct ImageRef(pub u32);

/// A vector icon.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    /// Name for tools.
    pub name: Str,
    /// Side of its canvas.
    pub size: f32,
    /// SVG path data.
    pub path: Str,
    /// Line thickness; 0 fills the path.
    pub stroke: f32,
    /// Which points are inside when it is filled.
    pub fill_rule: FillRule,
    /// Points sideways, so it is shown the other way round where the layout runs from right to left.
    pub mirrored: bool,
}

impl Value {
    /// Calls a function with every picture in it.
    pub fn each_image(&self, f: &mut dyn FnMut(ImageRef)) {
        match self {
            Self::Image(image) => f(*image),
            Self::Paint(paint) => crate::fill::each_image(paint, f),
            _ => {}
        }
    }

    /// True when it is encoded as `kind` wants. `Unset` fits everywhere.
    pub fn fits(&self, kind: ValueKind) -> bool {
        matches!(
            (self, kind),
            (Self::Unset, _)
                | (Self::F32(_), ValueKind::F32)
                | (Self::I32(_), ValueKind::I32)
                | (Self::Bool(_), ValueKind::Bool)
                | (Self::Enum(_), ValueKind::Enum)
                | (Self::Color(_), ValueKind::Color | ValueKind::Paint)
                | (Self::Extent(_), ValueKind::Extent)
                | (Self::Str(_), ValueKind::Str)
                | (Self::Font(_), ValueKind::Font)
                | (Self::Paint(_), ValueKind::Paint)
                | (Self::Shadow(_), ValueKind::Shadow)
                | (Self::Motion(_) | Self::Motions(_), ValueKind::Motion)
                | (Self::Transition(_), ValueKind::Transition)
                | (Self::Tracks(_), ValueKind::Tracks)
                | (Self::Image(_), ValueKind::Image)
                | (Self::Icon(_), ValueKind::Icon)
                | (Self::Numbers(_), ValueKind::Numbers)
        )
    }

    /// What a node has when nothing sets `prop`, and its parent doesn't pass a value on.
    pub fn default_of(prop: PropId) -> Self {
        use PropId as P;
        match prop {
            P::Width | P::Height => Self::Extent(Extent::Auto),
            // No limit, no ratio, and "as the gap" are written as "not a number".
            P::MinWidth
            | P::MaxWidth
            | P::MinHeight
            | P::MaxHeight
            | P::Aspect
            | P::LineGap
            | P::StrokeWidth => Self::F32(f32::NAN),
            P::Opacity | P::Scale => Self::F32(1.0),
            P::ColumnSpan | P::RowSpan => Self::I32(1),
            P::Color => Self::Color(0x0000_00ff),
            P::Mirror => Self::Bool(true),
            P::TransformOrigin => Self::Enum(mosaic_abi::Align::Center as u8),
            P::Blend => Self::Enum(Blend::Normal as u8),
            _ => match prop.kind() {
                ValueKind::F32 => Self::F32(0.0),
                ValueKind::I32 => Self::I32(0),
                ValueKind::Bool => Self::Bool(false),
                ValueKind::Enum => Self::Enum(0),
                ValueKind::Color | ValueKind::Paint => Self::Color(0),
                ValueKind::Str => Self::Str(Str::default()),
                ValueKind::Image => Self::Image(ImageRef(0)),
                ValueKind::Extent => Self::Extent(Extent::Auto),
                _ => Self::Unset,
            },
        }
    }
}

impl PartialEq for Value {
    /// Equal means that setting one after the other changes nothing: the same bits for numbers (so NaN equals itself).
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Unset, Self::Unset) => true,
            (Self::F32(a), Self::F32(b)) => a.to_bits() == b.to_bits(),
            (Self::I32(a), Self::I32(b)) => a == b,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Enum(a), Self::Enum(b)) => a == b,
            (Self::Color(a), Self::Color(b)) => a == b,
            (Self::Extent(a), Self::Extent(b)) => a.encode() == b.encode(),
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Font(a), Self::Font(b)) => Rc::ptr_eq(a, b) || a == b,
            (Self::Paint(a), Self::Paint(b)) => Rc::ptr_eq(a, b) || a == b,
            (Self::Shadow(a), Self::Shadow(b)) => Rc::ptr_eq(a, b) || a == b,
            (Self::Motion(a), Self::Motion(b)) => Rc::ptr_eq(a, b) || a == b,
            (Self::Motions(a), Self::Motions(b)) => Rc::ptr_eq(a, b) || a == b,
            (Self::Transition(a), Self::Transition(b)) => Rc::ptr_eq(a, b) || a == b,
            (Self::Tracks(a), Self::Tracks(b)) => Rc::ptr_eq(a, b) || a == b,
            (Self::Image(a), Self::Image(b)) => a == b,
            (Self::Icon(a), Self::Icon(b)) => Rc::ptr_eq(a, b) || a == b,
            // Only things in space have them.
            (Self::Numbers(a), Self::Numbers(b)) if cfg!(feature = "space") => {
                Rc::ptr_eq(a, b)
                    || a.iter()
                        .map(|v| v.to_bits())
                        .eq(b.iter().map(|v| v.to_bits()))
            }
            _ => false,
        }
    }
}

impl Default for Font {
    /// What text looks like when nothing says otherwise.
    fn default() -> Self {
        Self {
            family: Str::from("system"),
            size: 16.0,
            line: 24.0,
            weight: 400,
            tracking: 0.0,
            words: 0.0,
            italic: false,
            tabular: false,
            ligatures: true,
        }
    }
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            offset_x_part: 0.0,
            offset_y_part: 0.0,
            scale: 1.0,
            rotate: 0.0,
            collapse: false,
            motion: Motions::default(),
            delay: 0.0,
            repeats: Repeat::Once,
            with_parent: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_fit_their_kinds() {
        for &prop in PropId::ALL {
            assert!(Value::default_of(prop).fits(prop.kind()), "{}", prop.name());
        }
    }

    #[test]
    fn unset_numbers_are_equal() {
        assert_eq!(Value::F32(f32::NAN), Value::F32(f32::NAN));
        assert_ne!(Value::F32(0.0), Value::F32(-0.0));
        assert_ne!(Value::Color(0), Value::I32(0));
    }

    #[test]
    fn small() {
        assert!(size_of::<Value>() <= 24);
    }
}
