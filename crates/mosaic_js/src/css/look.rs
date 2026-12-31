//! What a view looks like, in CSS: everything that doesn't change where things are.

use mosaic_abi::{
    Blend, Cursor, Fit, LineStyle, NodeKind, Part as ViewPart, PropId, TextAlign, TextWrap,
};
use mosaic_ir::Expr;

use super::layout::Look;
use super::length::Length;
use super::motion::{Normal, Transition};
use super::print::two;
use super::rules::{BORDER_COLORS, BORDER_STYLES, Classes, split_list};
use super::slot::{Format, Part, Test};
use super::state::{Hole, Size, State, Val};
use super::value::{Longer, case, float, goes_outward};

/// A custom property that nobody sets. So a value with it is as if nothing were said, also when it is in a custom property itself.
pub(crate) const NOTHING: &str = "var(--no)";
const CURSORS: &[&str] = &[
    // As for the view around.
    NOTHING,
    "default",
    "pointer",
    "text",
    "grab",
    "grabbing",
    "crosshair",
    "move",
    "ew-resize",
    "ns-resize",
    "nesw-resize",
    "nwse-resize",
    "not-allowed",
    "wait",
    "none",
];
const BLENDS: &[&str] = &[
    "normal",
    "multiply",
    "screen",
    "overlay",
    "darken",
    "lighten",
    "plus-lighter",
    "difference",
];
const LINES: &[&str] = &["solid", "dashed", "dotted"];
/// Sides, because `start` in a browser is where the text itself starts, by its first letter.
const TEXT_ALIGNS: &[&str] = &["left", "center", "right", "justify"];
/// The same for pages that can be mirrored: `--start` and `--end` are the other way round where they are.
const SIDED_ALIGNS: &[&str] = &["var(--start,left)", "center", "var(--end,right)", "justify"];
/// The last line of a paragraph isn't stretched.
const LAST_LINES: &[&str] = &["auto", "auto", "auto", "left"];
const SIDED_LAST_LINES: &[&str] = &["auto", "auto", "auto", "var(--start,left)"];
/// What the lines of a view do if what is in it goes from left to right, and if it goes from right to left. A view with a `direction` of its own
/// takes one of these from the views around it.
const TURNED_ALIGNS: [(&str, &str, &[&str]); 2] = [
    ("--al", "--ll", TEXT_ALIGNS),
    ("--ar", "--lr", &["right", "center", "left", "justify"]),
];
const TURNED_LAST_LINES: [&[&str]; 2] = [LAST_LINES, &["auto", "auto", "auto", "right"]];
const FITS: &[&str] = &["cover", "contain", "fill", "none"];
/// `Align` as a point of the box.
const POINTS: &[&str] = &[
    "0",
    "50%",
    "100%",
    "50%",
    "0",
    "0 0",
    "50% 0",
    "100% 0",
    "0 100%",
    "50% 100%",
    "100% 100%",
];
/// The same for pages that can be mirrored: `--dir` is -1 where text goes from right to left.
const SIDED: &[&str] = &[
    "calc(50% - 50%*var(--dir,1))",
    "50%",
    "calc(50% + 50%*var(--dir,1))",
    "50%",
    "calc(50% - 50%*var(--dir,1))",
    "calc(50% - 50%*var(--dir,1)) 0",
    "50% 0",
    "calc(50% + 50%*var(--dir,1)) 0",
    "calc(50% - 50%*var(--dir,1)) 100%",
    "50% 100%",
    "calc(50% + 50%*var(--dir,1)) 100%",
];
const _: () = assert!(CURSORS.len() == Cursor::ALL.len());
const _: () = assert!(BLENDS.len() == Blend::ALL.len());
const _: () = assert!(LINES.len() == LineStyle::ALL.len());
const _: () = assert!(TEXT_ALIGNS.len() == TextAlign::ALL.len());
const _: () = assert!(SIDED_ALIGNS.len() == TextAlign::ALL.len());
const _: () = assert!(LAST_LINES.len() == TextAlign::ALL.len());
const _: () = assert!(SIDED_LAST_LINES.len() == TextAlign::ALL.len());
const _: () = assert!(FITS.len() == Fit::ALL.len());
const _: () = assert!(POINTS.len() == mosaic_abi::Align::ALL.len());
const _: () = assert!(SIDED.len() == POINTS.len());

/// What the look of a view depends on besides its state.
#[derive(Clone, Debug, Default)]
pub(crate) struct Setting {
    /// The page can be shown from right to left.
    pub can_mirror: bool,
    /// Some view has a `direction` of its own.
    pub turns: bool,
    /// Some font in the program has `tracking`, so that every font has to say what it has.
    pub has_tracking: bool,
    /// Some font in the program has digits of equal width.
    pub has_figures: bool,
    /// Some font in the program draws every letter and sign apart, without ligatures.
    pub has_apart: bool,
    /// Some text in the program is `.justify`, so that every alignment has to say what the last line does.
    pub has_justified: bool,
    /// Whether the lines of a `Span` are never higher than those of the text around it, if that is known.
    pub is_lower: Option<bool>,
    /// The view has an element for a gradient that goes outward.
    pub has_helper: bool,
    /// The same, and it says how far that one reaches under the border.
    pub has_edges: bool,
    /// Children have a `z`, which counts only among themselves.
    pub isolates: bool,
    /// Views in it ask for its width: names for the components whose root it is.
    pub container: Option<String>,
    /// The properties that `animate` moves.
    pub moves: Vec<&'static str>,
    /// People press it, and it isn't a `<button>`.
    pub is_pressed: bool,
    /// Something in it can show its exit when it is gone, and is placed in it then.
    pub is_left: bool,
    /// It covers something in the same `Box` that CSS would paint in front of it.
    pub covers: bool,
    /// What `enter` and `exit` add to.
    pub normal: Normal,
    /// These ask for its opacity.
    pub says_opacity: bool,
}

/// Widths of the border.
pub(crate) const EDGES: [PropId; 4] = PropId::BORDER_WIDTHS;

const RADII: [(PropId, &str); 4] = [
    (PropId::RadiusTopStart, "border-start-start-radius"),
    (PropId::RadiusTopEnd, "border-start-end-radius"),
    (PropId::RadiusBottomEnd, "border-end-end-radius"),
    (PropId::RadiusBottomStart, "border-end-start-radius"),
];

/// Adds values that have nothing to do with layout to the outermost element of a view.
pub(crate) fn add(
    look: &mut Look,
    kind: NodeKind,
    state: &State<'_, '_>,
    setting: &Setting,
    enter: Option<&Expr>,
) {
    let is_picture = look.classes.has(Classes::IMG);
    let mut copy = |prop: PropId, name: &'static str, format: Format| {
        if let Some(text) = state.text(prop, format) {
            look.set(name, text);
        }
    };
    for edge in 0..4 {
        let (color, style) = (PropId::BORDER_COLORS[edge], PropId::BORDER_STYLES[edge]);
        copy(color, BORDER_COLORS[edge], Format::Color);
        copy(style, BORDER_STYLES[edge], Format::Word(LINES));
    }
    for (prop, name) in RADII {
        copy(prop, name, Format::Px);
    }
    copy(PropId::Shadow, "box-shadow", Format::Shadow);
    copy(PropId::Opacity, "opacity", Format::Number);
    copy(PropId::Blend, "mix-blend-mode", Format::Word(BLENDS));
    copy(PropId::Z, "z-index", Format::Whole);
    copy(PropId::Color, "color", Format::Color);
    let (aligns, last_lines) = match setting.can_mirror {
        true => (SIDED_ALIGNS, SIDED_LAST_LINES),
        false => (TEXT_ALIGNS, LAST_LINES),
    };
    copy(PropId::TextAlign, "text-align", Format::Word(aligns));
    if setting.has_justified {
        copy(
            PropId::TextAlign,
            "text-align-last",
            Format::Word(last_lines),
        );
    }
    if setting.turns {
        for ((name, last, aligns), last_lines) in TURNED_ALIGNS.into_iter().zip(TURNED_LAST_LINES) {
            copy(PropId::TextAlign, name, Format::Word(aligns));
            if setting.has_justified {
                copy(PropId::TextAlign, last, Format::Word(last_lines));
            }
        }
    }
    copy(PropId::CaretColor, "--caret", Format::Color);
    copy(PropId::SelectionColor, "--picked", Format::Color);
    copy(PropId::PlaceholderColor, "--hint", Format::Color);
    copy(PropId::Font, "font", Format::Font);
    let points = if setting.can_mirror { SIDED } else { POINTS };
    if is_picture {
        copy(PropId::Fit, "object-fit", Format::Word(FITS));
        copy(PropId::Align, "object-position", Format::Word(points));
    }
    let degrees = match setting.normal.flips {
        true => Format::IconDegrees,
        false => Format::Degrees,
    };
    for (prop, name, format, usual) in [
        (PropId::Cursor, "cursor", Format::Word(CURSORS), NOTHING),
        (PropId::Scale, "scale", Format::SignedNumber, "1"),
        (PropId::Rotate, "rotate", degrees, "0deg"),
    ] {
        if let Some(text) = state.text(prop, format).filter(|text| text != usual) {
            look.set(name, text);
        }
    }
    let mut copy = |prop: PropId, name: &'static str, format: Format| {
        if let Some(text) = state.text(prop, format) {
            look.set(name, text);
        }
    };
    if setting.has_tracking {
        copy(PropId::Font, "letter-spacing", Format::Tracking);
    }
    if setting.has_figures {
        copy(PropId::Font, "font-variant-numeric", Format::Figures);
    }
    if setting.has_apart {
        copy(PropId::Font, "font-variant-ligatures", Format::Ligatures);
    }
    if kind == NodeKind::Layer {
        copy(PropId::Scrim, "--scrim", Format::Paint(Longer::Asked));
    }
    if let Some(ring) = state.text(PropId::FocusRing, Format::Color) {
        // One that can't be seen isn't for what is inside.
        let is_clear = state.test(PropId::FocusRing) == Some(Test::Clear);
        look.set(if is_clear { "outline-color" } else { "--ring" }, ring);
    }
    let sticks = [
        Classes::KT,
        Classes::KB,
        Classes::KS,
        Classes::KE,
        Classes::REL,
        Classes::L,
    ];
    let is_placed = sticks.into_iter().any(|class| look.classes.has(class))
        || state.place.parent.has(Classes::REL);
    if (setting.is_left || setting.covers) && !setting.has_helper && !is_placed {
        look.set("position", "relative");
    }
    background(look, kind, state, setting);
    if let Some(point) = state.text(PropId::TransformOrigin, Format::Word(points)) {
        look.set("transform-origin", point);
    }
    if let Some(container) = &setting.container {
        if container.is_empty() {
            look.set("container-type", "inline-size");
        } else {
            look.set("container", format!("{container}/inline-size"));
        }
    } else if state.by_width && !state.is_empty && kind != NodeKind::Canvas {
        look.set("contain", "inline-size");
    }
    // The style sheet would let the content count: `0%` is its height where nothing around has one, and it is the least height in a scroll.
    if state.by_height && state.place.parent.has(Classes::COLUMN) {
        look.set("flex-basis", "0px");
        if state.limit(PropId::MinHeight).is_none() {
            look.set("min-height", "0px");
        }
    }
    // The lengths among its columns would count without this.
    if state.by_width && kind == NodeKind::Grid {
        look.set("contain-intrinsic-inline-size", "0px");
    }
    let selects = match state.test(PropId::Selectable) {
        Some(Test::True) => Some("text"),
        // Nobody wants to copy what can't be seen either.
        _ => (setting.is_pressed || kind == NodeKind::Text && is_unseen(state)).then_some("none"),
    };
    if let Some(selects) = selects {
        look.set("-webkit-user-select", selects);
        look.set("user-select", selects);
    }
    if setting.says_opacity {
        let opacity = state.text(PropId::Opacity, Format::Number);
        look.set("--fade", opacity.unwrap_or_else(|| "1".into()));
    }
    motion(look, state, setting, enter);
    offset(look, state, setting);
    if state.flag(PropId::Clip) && kind != NodeKind::Scroll {
        look.set("overflow-x", "clip");
        look.set("overflow-y", "clip");
    }
    if setting.isolates {
        look.set("isolation", "isolate");
    }
    let blur = |prop| {
        let length = state.length(prop);
        (!length.is_zero()).then(|| {
            let text = length.text();
            format!("blur({text})")
        })
    };
    if let Some(blur) = blur(PropId::Blur) {
        look.set("filter", blur);
    }
    if let Some(blur) = blur(PropId::BackdropBlur) {
        look.set("-webkit-backdrop-filter", blur.clone());
        look.set("backdrop-filter", blur);
    }
    let lines = (
        state.flag(PropId::Underline),
        state.flag(PropId::Strikethrough),
    );
    match lines {
        (true, true) => look.set("text-decoration-line", "underline line-through"),
        (true, false) => look.set("text-decoration-line", "underline"),
        (false, true) => look.set("text-decoration-line", "line-through"),
        (false, false) => {}
    }
    match kind {
        NodeKind::Icon => icon(look, state, setting),
        NodeKind::Span => span(look, state, setting),
        _ => {}
    }
    if state.test(PropId::HoverOnly) == Some(Test::True) {
        look.set("pointer-events", "none");
    }
}

/// Adds what an image has that is an element in the view: how it fits and where it is, and corners like those of the view inside of its border.
pub(crate) fn add_to_image(look: &mut Look, state: &State<'_, '_>, setting: &Setting) {
    let points = if setting.can_mirror { SIDED } else { POINTS };
    for (prop, name, words) in [
        (PropId::Fit, "object-fit", FITS),
        (PropId::Align, "object-position", points),
    ] {
        if let Some(text) = state.text(prop, Format::Word(words)) {
            look.set(name, text);
        }
    }
    let [top, end, bottom, start] = EDGES.map(|edge| state.length(edge));
    let edges = [
        (&start, &top),
        (&end, &top),
        (&end, &bottom),
        (&start, &bottom),
    ];
    for ((prop, name), (x, y)) in RADII.into_iter().zip(edges) {
        if state.has(prop) {
            let less = |edge: &Length| {
                let rest = Length::sum([state.length(prop), edge.clone().times(Length::Px(-1.0))]);
                Length::max([rest, Length::ZERO]).text()
            };
            look.set(name, two(&less(x), &less(y)));
        }
    }
}

/// A part of a text.
fn span(look: &mut Look, state: &State<'_, '_>, setting: &Setting) {
    if state.case(PropId::Wrap) == Some(TextWrap::Off as u8) {
        look.set("white-space", "pre");
    }
    let raise = state.text(PropId::Raise, Format::SignedPx);
    if let Some(raise) = raise.filter(|raise| raise != "0") {
        // Not `vertical-align`, which makes the line higher.
        look.set("position", "relative");
        look.set("bottom", raise);
    }
    // It isn't behind spaces that hang past the end of a line. Whether lines end at spaces at all is still up to the text around.
    let ends =
        state.has(PropId::Background) && state.case(PropId::Wrap) != Some(TextWrap::Off as u8);
    let spaces = ends.then(|| state.text(PropId::Text, Format::Spaces));
    let spaces = spaces.flatten();
    // Each line has a whole background with all of its corners. Safari also needs this to count the spaces for the width of a text that is all in it.
    let has_shape = !has_plain_background(state) || state.has(PropId::RadiusTopStart);
    if spaces.is_some() || has_shape {
        look.set("-webkit-box-decoration-break", "clone");
        look.set("box-decoration-break", "clone");
    }
    if let Some(spaces) = spaces {
        look.set("white-space-collapse", spaces);
    }
    // A line is as high as that of the text, unless the font of a part has a higher one. For a browser every part has a say, and one in another
    // font stands a little higher or lower. One without a height has none.
    let line = state.part(PropId::Font, Part::FontLine, Format::Px);
    if let Some(line) = line {
        let line = if line == "0" { "0px".into() } else { line };
        let line = match setting.is_lower {
            Some(true) => "0".into(),
            Some(false) => line,
            None => format!("clamp(0px,({line} - 1lh)*1e5,{line})"),
        };
        look.set("line-height", line);
    }
}

/// The style sheet of the elements draws lines of width 2.
fn icon(look: &mut Look, state: &State<'_, '_>, setting: &Setting) {
    if setting.can_mirror && state.test(PropId::Mirror) != Some(Test::False) {
        let flip = state.part(PropId::Data, Part::IconMirrored, Format::Flip);
        if let Some(flip) = flip.filter(|flip| flip != "1") {
            look.set("--flip", flip);
        }
    }
    if state.test(PropId::Data) == Some(Test::Filled) {
        look.set("fill", "currentColor");
        look.set("stroke", "none");
        let rules = Format::Word(&["nonzero", "evenodd"]);
        if let Some(rule) = state.part(PropId::Data, Part::IconRule, rules) {
            look.set("fill-rule", rule);
        }
        return;
    }
    let width = state.text(PropId::StrokeWidth, Format::Number);
    let width = width.or_else(|| state.part(PropId::Data, Part::IconStroke, Format::Number));
    if let Some(width) = width {
        look.set("stroke-width", width);
    }
}

/// The longer side of the box, as far as it is known.
fn longer(kind: NodeKind, state: &State<'_, '_>) -> Longer {
    let limits = [
        PropId::MinWidth,
        PropId::MinWidthSize,
        PropId::MaxWidth,
        PropId::MaxWidthSize,
        PropId::MinHeight,
        PropId::MinHeightSize,
        PropId::MaxHeight,
        PropId::MaxHeightSize,
        PropId::Fill,
    ];
    let known = |prop| match state.size(prop) {
        Size::Px(Length::Px(v)) => Some(v),
        _ => None,
    };
    match (known(PropId::Width), known(PropId::Height)) {
        (Some(width), Some(height)) if limits.iter().all(|prop| !state.has(*prop)) => {
            Longer::Px((width.max(height) as f32).to_bits())
        }
        // A `Span` has no box that could be asked.
        _ if matches!(kind, NodeKind::Image | NodeKind::Icon | NodeKind::Span) => Longer::Guessed,
        _ => Longer::Asked,
    }
}

fn background(look: &mut Look, kind: NodeKind, state: &State<'_, '_>, setting: &Setting) {
    let longer = if setting.has_helper {
        Longer::Asked
    } else {
        longer(kind, state)
    };
    let paint = state.text(PropId::Background, Format::Paint(longer));
    if setting.has_helper {
        // The element in the view, which can be asked for its size, paints it.
        look.set("--paint", paint.unwrap_or_else(|| "0 0".into()));
        look.set("position", "relative");
        look.set("isolation", "isolate");
        if setting.has_edges {
            let [top, end, bottom, start] =
                EDGES.map(|edge| state.length(edge).times(Length::Px(-1.0)).text());
            look.set("--edge-y", two(&top, &bottom));
            look.set("--edge-x", two(&start, &end));
        }
        return;
    }
    let Some(paint) = paint else {
        return;
    };
    let has_border = EDGES.iter().any(|edge| !state.length(*edge).is_zero());
    if !has_border || has_plain_background(state) {
        look.set("background", paint);
        return;
    }
    // Gradients and pictures reach under the border, as everywhere else.
    let layers = split_list(&paint).map(|layer| {
        let is_color = !layer.contains(['(', super::state::OPEN]);
        if is_color {
            layer.to_string()
        } else {
            format!("{layer} border-box")
        }
    });
    look.set("background", layers.collect::<Vec<_>>().join(","));
}

/// Whether the background is certainly one color or nothing, and no gradient or picture.
fn has_plain_background(state: &State<'_, '_>) -> bool {
    let is_color = |e: &Expr| matches!(case(e), None | Some((0, _)));
    match state.get(PropId::Background) {
        Some(Val::Const(constant)) => is_color(constant.expr()),
        Some(Val::Token(id)) => state.read.themes.values(*id).iter().all(is_color),
        Some(Val::Slot { plain, .. }) => *plain,
        None => true,
    }
}

/// Whether the opacity of a view is written as 0.
fn is_unseen(state: &State<'_, '_>) -> bool {
    match state.get(PropId::Opacity) {
        Some(Val::Const(constant)) => float(constant.expr()) == 0.0,
        _ => false,
    }
}

/// Whether a view needs an element of its own for a gradient that goes outward.
pub(crate) fn needs_helper(kind: NodeKind, state: &State<'_, '_>) -> bool {
    let goes = match state.get(PropId::Background) {
        None => false,
        Some(Val::Const(constant)) => goes_outward(constant.expr()),
        Some(Val::Token(id)) => state.read.themes.values(*id).iter().any(goes_outward),
        Some(Val::Slot { test, .. }) => *test == Some(Test::Tag(2)),
    };
    goes && longer(kind, state) == Longer::Asked
}

/// A length and a percentage together, of which `0` is none. `mirrored` is for one along the lines where a page can run from right to left.
pub(super) fn distance(length: &str, part: &str, mirrored: bool) -> String {
    let part = if part == "0%" { "0" } else { part };
    match (length, part) {
        ("0", "0") => "0".into(),
        ("0", one) | (one, "0") if mirrored => format!("calc({one}*var(--dir,1))"),
        ("0", one) | (one, "0") => one.into(),
        _ if mirrored => format!("calc(({length} + {part})*var(--dir,1))"),
        _ => format!("calc({length} + {part})"),
    }
}

fn offset(look: &mut Look, state: &State<'_, '_>, setting: &Setting) {
    let text = |prop, format| state.text(prop, format).unwrap_or_else(|| "0".into());
    let sum = |length, part, mirrored| {
        let length = text(length, Format::SignedPx);
        distance(&length, &text(part, Format::SignedPercent), mirrored)
    };
    let x = sum(PropId::OffsetX, PropId::OffsetXPart, setting.can_mirror);
    let y = sum(PropId::OffsetY, PropId::OffsetYPart, false);
    if x != "0" || y != "0" {
        look.set("translate", if y == "0" { x } else { format!("{x} {y}") });
    }
}

/// The text of the motion that `animate` has for each part, if there is one.
fn motions(state: &State<'_, '_>) -> Option<[String; ViewPart::ALL.len()]> {
    let is_one = |e: &Expr| super::value::parts(e).is_empty();
    let same = match state.get(PropId::Animate)? {
        Val::Const(constant) => is_one(constant.expr()),
        Val::Token(id) => state.read.themes.values(*id).iter().all(is_one),
        // `Motion` is an enum, and `Motions` isn't.
        Val::Slot { plain, .. } => !plain,
    };
    if same {
        let text = state.text(PropId::Animate, Format::Motion)?;
        return Some(ViewPart::ALL.map(|_| text.clone()));
    }
    let [place, size, color, opacity] =
        ViewPart::ALL.map(|part| state.text(PropId::Animate, Format::PartMotion(part)));
    Some([place?, size?, color?, opacity?])
}

/// The part that a property of CSS belongs to.
fn part_of(name: &str) -> ViewPart {
    let mut props = PropId::ALL.iter();
    let prop = props.find(|prop| moved(**prop).contains(&name));
    prop.and_then(|prop| prop.part()).unwrap_or(ViewPart::Size)
}

/// `animate`, and `enter` where it is an animation of the style sheet. Such a one isn't there for people who want less motion, but for a fade.
fn motion(look: &mut Look, state: &State<'_, '_>, setting: &Setting, enter: Option<&Expr>) {
    if let Some(motions) = motions(state) {
        // `all` would also move what only a browser moves, what is inherited, and what the runtime writes: where a layer or the child of a `layout` is.
        let each = setting.moves.iter();
        let each = each.map(|name| format!("{name} {}", motions[part_of(name) as usize]));
        let all = each.collect::<Vec<_>>().join(",");
        look.set(
            "transition",
            if all.is_empty() { "none".into() } else { all },
        );
    }
    let Some(Val::Const(constant)) = state.get(PropId::Enter) else {
        return;
    };
    let transition = Transition::new(constant.expr(), enter);
    let Some(transition) = transition.filter(Transition::is_animation) else {
        return;
    };
    let sideways = state.place.parent.has(Classes::ROW);
    let normal = &setting.normal;
    let frames = transition.keyframes(normal, setting.can_mirror, sideways);
    let frames = frames.into_iter().map(|(frames, animation)| {
        let name = state.read.mark(Hole::Keyframes(frames));
        format!("{animation} {name}")
    });
    let frames = frames.collect::<Vec<_>>().join(",");
    if !frames.is_empty() {
        look.set("animation", frames);
    }
    if let Some(opacity) = transition
        .opacity(normal)
        .filter(|_| transition.repeats == 0)
    {
        let name = state
            .read
            .mark(Hole::Keyframes(format!("0%{{opacity:{opacity}}}")));
        let animation = transition.animation(ViewPart::Opacity);
        look.set(LESS_MOTION, format!("{animation} {name}"));
    }
}

/// Stands for `animation` for people who want less motion.
pub(crate) const LESS_MOTION: &str = "~animation";

/// Properties of CSS that change with one of Mosaic, for those that `animate` moves.
pub(crate) const fn moved(prop: PropId) -> &'static [&'static str] {
    use PropId as P;
    match prop {
        P::Width => &["width"],
        P::Height => &["height"],
        P::MinWidth | P::MinWidthSize => &["min-width"],
        P::MaxWidth | P::MaxWidthSize => &["max-width"],
        P::MinHeight | P::MinHeightSize => &["min-height"],
        P::MaxHeight | P::MaxHeightSize => &["max-height"],
        P::OffsetX | P::OffsetY | P::OffsetXPart | P::OffsetYPart => &["translate"],
        P::PadTop | P::PadEnd | P::PadBottom | P::PadStart => &["padding"],
        P::Gap | P::LineGap => &["gap"],
        P::Background => &["background"],
        P::BorderTop | P::BorderEnd | P::BorderBottom | P::BorderStart => &["border-width"],
        P::BorderTopColor | P::BorderEndColor | P::BorderBottomColor | P::BorderStartColor => {
            &["border-color"]
        }
        P::RadiusTopStart | P::RadiusTopEnd | P::RadiusBottomEnd | P::RadiusBottomStart => {
            &["border-radius"]
        }
        P::Shadow => &["box-shadow"],
        P::Opacity => &["opacity"],
        P::Blur => &["filter"],
        P::BackdropBlur => &["-webkit-backdrop-filter", "backdrop-filter"],
        P::Scale => &["scale"],
        P::Rotate => &["rotate"],
        P::Color => &["color"],
        _ => &[],
    }
}
