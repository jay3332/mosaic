//! Computed values of a node: what styles, rules, slots and tokens come down to.

use std::rc::Rc;

use mosaic_abi::{
    Align, Axis, Blend, Extent, Justify, LineStyle, PropId, Sticky, TextAlign, TextDirection,
};
use mosaic_layout::{LayoutStyle, Limit, Tracks};
use mosaic_text::{FontDb, TextStyle};

use crate::{Font, Paint, Point, ShadowLayer, Value};

/// What fills a shape.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fill {
    /// `0xRRGGBBAA`
    Color(u32),
    Paint(Rc<Paint>),
}

impl Fill {
    pub fn is_clear(&self) -> bool {
        matches!(self, Self::Color(c) if c & 0xff == 0)
    }

    /// The color, if it is a single one that hides everything behind it.
    pub fn solid(&self) -> Option<u32> {
        match self {
            Self::Color(c) if c & 0xff == 0xff => Some(*c),
            _ => None,
        }
    }

    fn from_value(value: &Value) -> Self {
        match value {
            Value::Color(c) => Self::Color(*c),
            Value::Paint(paint) => match **paint {
                Paint::Solid(c) => Self::Color(c),
                _ => Self::Paint(paint.clone()),
            },
            _ => Self::Color(0),
        }
    }
}

/// How a node looks, apart from its size and its text.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub background: Fill,
    pub scrim: Fill,
    pub shadow: Option<Rc<[ShadowLayer]>>,
    /// Top, end, bottom, start, like the styles.
    pub border_colors: [u32; 4],
    /// Top start, top end, bottom end, bottom start.
    pub radii: [f32; 4],
    pub opacity: f32,
    pub blur: f32,
    pub backdrop_blur: f32,
    pub scale: f32,
    /// In degrees.
    pub rotate: f32,
    /// Toward the end, and down.
    pub offset: Point,
    /// The same as parts of its own width and height, which are added.
    pub offset_part: Point,
    pub z: i32,
    pub border_styles: [LineStyle; 4],
    pub origin: Align,
    pub blend: Blend,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            background: Fill::Color(0),
            scrim: Fill::Color(0),
            shadow: None,
            border_colors: [0; 4],
            radii: [0.0; 4],
            opacity: 1.0,
            blur: 0.0,
            backdrop_blur: 0.0,
            scale: 1.0,
            rotate: 0.0,
            offset: Point::default(),
            offset_part: Point::default(),
            z: 0,
            border_styles: [LineStyle::Solid; 4],
            origin: Align::Center,
            blend: Blend::Normal,
        }
    }
}

impl Look {
    /// Whether changing to `new` changes everything inside the node too, or its place.
    pub fn moves(&self, new: &Self) -> bool {
        self.opacity != new.opacity
            || self.blur != new.blur
            || self.backdrop_blur != new.backdrop_blur
            || self.scale != new.scale
            || self.rotate != new.rotate
            || self.offset != new.offset
            || self.offset_part != new.offset_part
            || self.z != new.z
            || self.origin != new.origin
            || self.blend != new.blend
    }

    /// Sets a property to a value, or to its default if it is unset.
    pub fn set(&mut self, prop: PropId, value: &Value) {
        use PropId as P;
        let default;
        let value = if matches!(value, Value::Unset) {
            default = Value::default_of(prop);
            &default
        } else {
            value
        };
        let number = || finite(value);
        let length = || finite(value).max(0.0);
        let case = |all: fn(u8) -> Option<Align>, or| case(value, all, or);
        let line = || self::case(value, LineStyle::from_u8, LineStyle::Solid);
        match prop {
            P::Background => self.background = Fill::from_value(value),
            P::Scrim => self.scrim = Fill::from_value(value),
            P::Shadow => {
                self.shadow = match value {
                    Value::Shadow(layers) if !layers.is_empty() => Some(layers.clone()),
                    _ => None,
                }
            }
            P::BorderTopColor => self.border_colors[0] = color(value),
            P::BorderEndColor => self.border_colors[1] = color(value),
            P::BorderBottomColor => self.border_colors[2] = color(value),
            P::BorderStartColor => self.border_colors[3] = color(value),
            P::BorderTopStyle => self.border_styles[0] = line(),
            P::BorderEndStyle => self.border_styles[1] = line(),
            P::BorderBottomStyle => self.border_styles[2] = line(),
            P::BorderStartStyle => self.border_styles[3] = line(),
            P::RadiusTopStart => self.radii[0] = length(),
            P::RadiusTopEnd => self.radii[1] = length(),
            P::RadiusBottomEnd => self.radii[2] = length(),
            P::RadiusBottomStart => self.radii[3] = length(),
            P::Opacity => self.opacity = number().clamp(0.0, 1.0),
            P::Blur => self.blur = length(),
            P::BackdropBlur => self.backdrop_blur = length(),
            P::Scale => self.scale = number(),
            P::Rotate => self.rotate = number(),
            P::OffsetX => self.offset.x = number(),
            P::OffsetY => self.offset.y = number(),
            P::OffsetXPart => self.offset_part.x = number(),
            P::OffsetYPart => self.offset_part.y = number(),
            P::Z => self.z = whole(value),
            P::TransformOrigin => self.origin = case(Align::from_u8, Align::Center),
            P::Blend => self.blend = self::case(value, Blend::from_u8, Blend::Normal),
            _ => {}
        }
    }

    /// Whether any edge has a line that can be seen, with a border of these widths: top, end, bottom, start.
    pub fn has_border(&self, widths: [f32; 4]) -> bool {
        let edges = widths.into_iter().zip(self.border_colors);
        edges.into_iter().any(|(w, c)| w > 0.0 && c & 0xff != 0)
    }

    /// Turned or scaled when painted.
    pub fn transforms(&self) -> bool {
        self.scale != 1.0 || self.rotate != 0.0
    }
}

/// Where a point that an [`Align`] names is in a box, as parts of its width and height from the left and top.
pub(crate) fn origin_of(align: Align, rtl: bool) -> (f32, f32) {
    let (x, y) = match align {
        Align::TopStart => (0.0, 0.0),
        Align::Top => (0.5, 0.0),
        Align::TopEnd => (1.0, 0.0),
        Align::Start => (0.0, 0.5),
        Align::End => (1.0, 0.5),
        Align::BottomStart => (0.0, 1.0),
        Align::Bottom => (0.5, 1.0),
        Align::BottomEnd => (1.0, 1.0),
        Align::Center | Align::Stretch | Align::Baseline => (0.5, 0.5),
    };
    (if rtl { 1.0 - x } else { x }, y)
}

/// What children take over from their parent.
#[derive(Clone, Debug)]
pub(crate) struct Inherited {
    pub font: Rc<Font>,
    /// The font as text layout wants it.
    pub text: TextStyle,
    /// `0xRRGGBBAA`
    pub color: u32,
    pub focus_ring: u32,
    /// The ring of what is inside: the same one, unless it can't be seen. That is only for the node itself.
    pub ring_inside: u32,
    pub align: TextAlign,
    /// Lines start at the right side. Without a `direction` anywhere around, that is as in the window.
    pub rtl: bool,
}

impl Default for Inherited {
    fn default() -> Self {
        let font = Font::default();
        Self {
            text: TextStyle {
                size: font.size,
                line: font.line,
                weight: font.weight,
                ..TextStyle::default()
            },
            font: Rc::new(font),
            color: 0x0000_00ff,
            focus_ring: 0,
            ring_inside: 0,
            align: TextAlign::Start,
            rtl: false,
        }
    }
}

impl Inherited {
    fn set_ring(&mut self, ring: u32, parent: &Self) {
        self.focus_ring = ring;
        let is_seen = ring & 0xff != 0;
        self.ring_inside = if is_seen { ring } else { parent.focus_ring };
    }

    /// What children start with.
    pub fn inside(self: &Rc<Self>) -> Rc<Self> {
        if self.focus_ring == self.ring_inside {
            return self.clone();
        }
        Rc::new(Self {
            focus_ring: self.ring_inside,
            ..(**self).clone()
        })
    }

    pub fn set(&mut self, prop: PropId, value: &Value, parent: &Self, fonts: &mut FontDb) {
        let unset = matches!(value, Value::Unset);
        match prop {
            PropId::Color if unset => self.color = parent.color,
            PropId::Color => self.color = color(value),
            PropId::FocusRing if unset => self.set_ring(parent.focus_ring, parent),
            PropId::FocusRing => self.set_ring(color(value), parent),
            PropId::TextAlign if unset => self.align = parent.align,
            PropId::TextAlign => self.align = case(value, TextAlign::from_u8, TextAlign::Start),
            PropId::Direction if unset => self.rtl = parent.rtl,
            PropId::Direction => {
                let way = case(value, TextDirection::from_u8, TextDirection::LeftToRight);
                self.rtl = way == TextDirection::RightToLeft;
            }
            PropId::Font => match value {
                Value::Font(font) if Rc::ptr_eq(font, &self.font) => {}
                Value::Font(font) => {
                    self.text = text_style(font, fonts);
                    self.font = font.clone();
                }
                _ => {
                    self.font = parent.font.clone();
                    self.text = parent.text;
                }
            },
            _ => {}
        }
    }

    /// Whether text has to be laid out again when this changes to `new`.
    pub fn reshapes(&self, new: &Self) -> bool {
        self.text != new.text || (self.align, self.rtl) != (new.align, new.rtl)
    }

    /// Whether anything is different.
    pub fn differs(&self, new: &Self) -> bool {
        self.color != new.color
            || (self.focus_ring, self.ring_inside) != (new.focus_ring, new.ring_inside)
            || self.reshapes(new)
            || !(Rc::ptr_eq(&self.font, &new.font) || self.font == new.font)
    }
}

/// A font as text layout wants it.
pub(crate) fn text_style(font: &Font, fonts: &mut FontDb) -> TextStyle {
    TextStyle {
        family: fonts.family(&font.family),
        size: font.size,
        line: font.line,
        weight: font.weight,
        italic: font.italic,
        tracking: font.tracking,
        words: font.words,
        tabular: font.tabular,
        ligatures: font.ligatures,
        color: 0,
        kept: false,
        raise: 0.0,
    }
}

/// Sets a limit to a length. NaN takes a length away, and leaves what [`set_other`] sets, so it doesn't matter which of the two comes first.
fn set_length(limit: &mut Limit, v: f32) {
    if !v.is_nan() || !limit.length().is_nan() {
        *limit = Limit::px(v);
    }
}

/// Sets a limit that isn't a length. It only counts where there is no length.
fn set_other(limit: &mut Limit, extent: Extent) {
    if limit.length().is_nan() {
        *limit = match extent {
            Extent::Px(v) => Limit::px(v),
            Extent::Ratio(part) => Limit::part(part),
            Extent::Hug => Limit::HUG,
            Extent::Auto | Extent::Fill(_) => Limit::NONE,
        };
    }
}

/// Whether it is a limit that isn't a length. Those come after all other properties: only then it is known whether there is a length, which a
/// stronger style can take away again.
pub(crate) fn is_other_limit(prop: PropId) -> bool {
    use PropId as P;
    matches!(
        prop,
        P::MinWidthSize | P::MaxWidthSize | P::MinHeightSize | P::MaxHeightSize
    )
}

/// Sets a property of a layout style to a value, or to its default if it is unset.
pub(crate) fn set_layout(style: &mut LayoutStyle, prop: PropId, value: &Value) {
    use PropId as P;
    // Containers of different kinds place children in different ways unless told otherwise.
    if matches!(value, Value::Unset) {
        match prop {
            P::Align => return style.align = None,
            P::AlignSelf => return style.align_self = None,
            _ => {}
        }
    }
    let default;
    let value = if matches!(value, Value::Unset) {
        default = Value::default_of(prop);
        &default
    } else {
        value
    };
    // Here NaN has a meaning, and infinity is as good as a very large number.
    let number = || match value {
        Value::F32(v) => v.clamp(-1e9, 1e9),
        _ => f32::NAN,
    };
    let length = || finite(value).clamp(0.0, 1e9);
    let extent = || match value {
        Value::Extent(e) => *e,
        Value::F32(v) => Extent::Px(*v),
        _ => Extent::Auto,
    };
    let span = || whole(value).clamp(1, 1000) as u16;
    match prop {
        P::Width => style.width = extent(),
        P::Height => style.height = extent(),
        P::MinWidth => set_length(&mut style.min_width, number()),
        P::MaxWidth => set_length(&mut style.max_width, number()),
        P::MinHeight => set_length(&mut style.min_height, number()),
        P::MaxHeight => set_length(&mut style.max_height, number()),
        P::MinWidthSize => set_other(&mut style.min_width, extent()),
        P::MaxWidthSize => set_other(&mut style.max_width, extent()),
        P::MinHeightSize => set_other(&mut style.min_height, extent()),
        P::MaxHeightSize => set_other(&mut style.max_height, extent()),
        P::Fill => style.fill = finite(value),
        P::Aspect => style.aspect = number(),
        P::AlignSelf => style.align_self = Some(case(value, Align::from_u8, Align::Start)),
        P::ColumnSpan => style.column_span = span(),
        P::RowSpan => style.row_span = span(),
        P::Sticky => style.sticky = case(value, Sticky::from_u8, Sticky::Off),
        P::PadTop => style.pad.top = length(),
        P::PadEnd => style.pad.end = length(),
        P::PadBottom => style.pad.bottom = length(),
        P::PadStart => style.pad.start = length(),
        P::Gap => style.gap = length(),
        P::LineGap => style.line_gap = number(),
        P::Align => style.align = Some(case(value, Align::from_u8, Align::Start)),
        P::Justify => style.justify = case(value, Justify::from_u8, Justify::Start),
        P::Columns => {
            style.columns = match value {
                Value::Tracks(tracks) => match &**tracks {
                    crate::Tracks::Count(n) => Tracks::Count((*n).clamp(1, 1000) as u16),
                    crate::Tracks::Fit { min, most, fills } => Tracks::Fit {
                        least: *min,
                        most: match *most {
                            0 => Tracks::NO_LIMIT,
                            most => most.min(Tracks::NO_LIMIT.into()) as u16,
                        },
                        fills: *fills,
                    },
                    crate::Tracks::List(list) => Tracks::List(list.as_slice().into()),
                },
                _ => Tracks::default(),
            }
        }
        P::Rows => {
            style.rows = match value {
                Value::Tracks(tracks) => match &**tracks {
                    crate::Tracks::List(list) if !list.is_empty() => Some(list.clone().into()),
                    _ => None,
                },
                _ => None,
            }
        }
        P::Axis => style.axis = case(value, Axis::from_u8, Axis::Vertical),
        P::Clip => style.clip = yes(value),
        P::BorderTop => style.border.top = length(),
        P::BorderEnd => style.border.end = length(),
        P::BorderBottom => style.border.bottom = length(),
        P::BorderStart => style.border.start = length(),
        _ => {}
    }
}

/// A number, or 0 for something else, also for what isn't finite.
pub(crate) fn finite(value: &Value) -> f32 {
    match value {
        Value::F32(v) if v.is_finite() => *v,
        Value::I32(v) => *v as f32,
        _ => 0.0,
    }
}

pub(crate) fn whole(value: &Value) -> i32 {
    match value {
        Value::I32(v) => *v,
        _ => 0,
    }
}

pub(crate) fn yes(value: &Value) -> bool {
    matches!(value, Value::Bool(true))
}

pub(crate) fn color(value: &Value) -> u32 {
    match value {
        Value::Color(c) => *c,
        _ => 0,
    }
}

pub(crate) fn case<T>(value: &Value, all: fn(u8) -> Option<T>, or: T) -> T {
    match value {
        Value::Enum(n) => all(*n).unwrap_or(or),
        _ => or,
    }
}
