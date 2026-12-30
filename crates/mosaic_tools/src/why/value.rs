//! Values of properties as they would be written in a program.

use mosaic_abi::{
    Align, Anchor, Axis, Blend, Cursor, Extent, Fit, InputKind, Justify, LineStyle, Live, Overflow,
    Part, PropId, Role, Sticky, TextAlign, TextDirection, TextWrap, Tristate, ValueKind,
};
use mosaic_scene::{Motion, Motions, Paint, Tracks, Value};

/// A value of a property: `#1f6feb`, `16px`, `.center`. What has no short form is told in words.
pub(crate) fn written(prop: PropId, value: &Value) -> String {
    match value {
        Value::Unset => "none".to_owned(),
        Value::F32(number) if number.is_nan() => "none".to_owned(),
        Value::F32(part) if matches!(prop, PropId::OffsetXPart | PropId::OffsetYPart) => {
            number_of(*part * 100.0) + "%"
        }
        Value::F32(number) => {
            let text = number_of(*number);
            text + if is_length(prop) { "px" } else { "" }
        }
        Value::I32(number) => number.to_string(),
        Value::Bool(yes) => yes.to_string(),
        Value::Enum(case) => match name_of(prop, *case) {
            Some(name) => format!(".{name}"),
            None => format!("case {case}"),
        },
        Value::Color(color) => color_of(*color),
        Value::Extent(extent) => extent_of(*extent),
        Value::Str(text) => format!("{:?}", &**text),
        Value::Font(font) => {
            let slanted = if font.italic { " italic" } else { "" };
            format!(
                "{} {}px/{}px {}{slanted}",
                &*font.family,
                number_of(font.size),
                number_of(font.line),
                font.weight
            )
        }
        Value::Paint(paint) => paint_of(paint),
        Value::Shadow(layers) if layers.is_empty() => "none".to_owned(),
        Value::Shadow(layers) => {
            let layers = layers.iter().map(|layer| {
                let numbers = [layer.x, layer.y, layer.blur, layer.spread];
                let numbers = numbers.map(|n| number_of(n) + "px").join(" ");
                let inset = if layer.inset { "inset " } else { "" };
                format!("{inset}{numbers} {}", color_of(layer.color))
            });
            layers.collect::<Vec<_>>().join(", ")
        }
        Value::Motion(motion) => motion_of(motion),
        Value::Motions(motions) => motions_of(motions),
        Value::Transition(transition) => motions_of(&transition.motion),
        Value::Tracks(tracks) => match &**tracks {
            Tracks::Count(count) => count.to_string(),
            Tracks::Fit { min, most, fills } => {
                let name = if *fills { "fill" } else { "fit" };
                let most = (*most != 0).then(|| format!(", most: {most}"));
                let min = number_of(*min);
                format!(".{name}(min: {min}px{})", most.unwrap_or_default())
            }
            Tracks::List(all) => {
                let all: Vec<_> = all.iter().map(|one| extent_of(*one)).collect();
                format!("[{}]", all.join(", "))
            }
        },
        Value::Image(image) if image.0 == 0 => "none".to_owned(),
        Value::Image(_) => "a picture".to_owned(),
        Value::Icon(icon) => format!("the icon `{}`", &*icon.name),
        // Whatever a thing in space is given. Which field each of them is, only the library knows.
        Value::Numbers(numbers) => {
            let numbers: Vec<_> = numbers.iter().map(|one| number_of(*one)).collect();
            format!("[{}]", numbers.join(", "))
        }
    }
}

/// With at most two digits after the point.
pub(super) fn number_of(number: f32) -> String {
    let rounded = (f64::from(number) * 100.0).round() / 100.0;
    // No sign for what is nearly nothing.
    (rounded + 0.0).to_string()
}

pub(super) fn extent_of(extent: Extent) -> String {
    match extent {
        Extent::Auto => ".auto".to_owned(),
        Extent::Hug => ".hug".to_owned(),
        Extent::Fill(1.0) => ".fill".to_owned(),
        Extent::Fill(weight) => number_of(weight) + "fr",
        Extent::Px(size) => number_of(size) + "px",
        Extent::Ratio(part) => number_of(part * 100.0) + "%",
    }
}

/// `#1f6feb`, with two more digits if something shines through.
fn color_of(color: u32) -> String {
    match color & 0xff {
        0xff => format!("#{:06x}", color >> 8),
        _ => format!("#{color:08x}"),
    }
}

fn paint_of(paint: &Paint) -> String {
    let colors = |stops: &[mosaic_scene::Stop]| {
        let colors = stops.iter().map(|stop| color_of(stop.color));
        colors.collect::<Vec<_>>().join(", ")
    };
    match paint {
        Paint::Solid(color) => color_of(*color),
        Paint::Linear { angle, stops } => {
            format!("linear {}deg, {}", number_of(*angle), colors(stops))
        }
        Paint::Radial { stops, .. } => format!("radial, {}", colors(stops)),
        Paint::Conic { stops, .. } => format!("conic, {}", colors(stops)),
        Paint::Layers(layers) => {
            let layers: Vec<_> = layers.iter().map(paint_of).collect();
            layers.join(" over ")
        }
        Paint::Picture(_) => "a picture".to_owned(),
    }
}

/// One motion if all parts have the same, and otherwise that of each.
fn motions_of(motions: &Motions) -> String {
    if *motions == Motions::from(motions.place) {
        return motion_of(&motions.place);
    }
    let parts = Part::ALL.map(|part| {
        let name = format!("{part:?}").to_lowercase();
        format!("{name}: {}", motion_of(&motions.of(part)))
    });
    parts.join(", ")
}

fn motion_of(motion: &Motion) -> String {
    match motion {
        Motion::Instant => "at once".to_owned(),
        Motion::Curve { duration, .. } => format!("a curve of {}ms", number_of(*duration)),
        Motion::Spring {
            stiffness, damping, ..
        } => format!(
            "a spring with stiffness {} and damping {}",
            number_of(*stiffness),
            number_of(*damping)
        ),
        Motion::Steps {
            count, duration, ..
        } => format!("{count} steps in {}ms", number_of(*duration)),
    }
}

/// Whether a number of this property is a length, rather than a ratio or an angle.
fn is_length(prop: PropId) -> bool {
    use PropId as P;
    prop.kind() == ValueKind::F32
        && !matches!(
            prop,
            P::Fill
                | P::Aspect
                | P::Opacity
                | P::Scale
                | P::Rotate
                | P::StrokeWidth
                | P::ValueNow
                | P::ValueMin
                | P::ValueMax
        )
}

/// The name of a case of the enum that belongs to a property.
fn name_of(prop: PropId, case: u8) -> Option<&'static str> {
    use PropId as P;
    match prop {
        P::Align | P::AlignSelf | P::TransformOrigin => Align::from_u8(case).map(Align::name),
        P::Justify => Justify::from_u8(case).map(Justify::name),
        P::Axis | P::FocusGroup => Axis::from_u8(case).map(Axis::name),
        P::Sticky => Sticky::from_u8(case).map(Sticky::name),
        P::BorderTopStyle | P::BorderEndStyle | P::BorderBottomStyle | P::BorderStartStyle => {
            LineStyle::from_u8(case).map(LineStyle::name)
        }
        P::Cursor => Cursor::from_u8(case).map(Cursor::name),
        P::Blend => Blend::from_u8(case).map(Blend::name),
        P::TextAlign => TextAlign::from_u8(case).map(TextAlign::name),
        P::Overflow => Overflow::from_u8(case).map(Overflow::name),
        P::Role => Role::from_u8(case).map(Role::name),
        P::Checked | P::Expanded => Tristate::from_u8(case).map(Tristate::name),
        P::Live => Live::from_u8(case).map(Live::name),
        P::Input => InputKind::from_u8(case).map(InputKind::name),
        P::Fit => Fit::from_u8(case).map(Fit::name),
        P::Anchor => Anchor::from_u8(case).map(Anchor::name),
        P::TextDirection => TextDirection::from_u8(case).map(TextDirection::name),
        P::Wrap => TextWrap::from_u8(case).map(TextWrap::name),
        _ => None,
    }
}
