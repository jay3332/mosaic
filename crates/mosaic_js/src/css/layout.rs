//! The classes and values that make a browser lay a view out like `mosaic_layout`, as `docs/design/css-mapping.md` says.

use mosaic_abi::{Align, Anchor, Axis, Justify, NodeKind, Overflow, PropId, Sticky, TextWrap};

use super::form::{Form, has_plain_height, has_width_in_px};
use super::hug::{self, Along};
use super::length::Length;
use super::rules::{BORDER_WIDTHS, Classes};
use super::slot::{Format, Part, Test};
use super::state::{Columns, Inside, Limit, Size, State, plain};

type C = Classes;

/// Along which axis a container puts its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Main {
    X,
    Y,
    /// Each child has a cell.
    Both,
}

pub(crate) fn main_axis(kind: NodeKind, state: &State<'_, '_>) -> Main {
    match kind {
        NodeKind::Row | NodeKind::Flow => Main::X,
        NodeKind::Scroll if axis(state) == Axis::Horizontal => Main::X,
        NodeKind::Box | NodeKind::Grid => Main::Both,
        _ => Main::Y,
    }
}

pub(crate) fn axis(state: &State<'_, '_>) -> Axis {
    let axis = state.case(PropId::Axis).and_then(Axis::from_u8);
    axis.unwrap_or(Axis::Vertical)
}

pub(crate) fn has_ratio(kind: NodeKind, state: &State<'_, '_>) -> bool {
    state.is_positive(PropId::Aspect) || matches!(kind, NodeKind::Image | NodeKind::Icon)
}

/// What a view cuts by itself. Pictures are always cut.
pub(crate) fn clips(kind: NodeKind, state: &State<'_, '_>) -> bool {
    state.flag(PropId::Clip) && !matches!(kind, NodeKind::Image | NodeKind::Icon)
}

/// What a view fills, whether it holds a scroll and whether it can be cut short, as a container with this main axis sees it.
pub(crate) fn as_child(kind: NodeKind, state: &State<'_, '_>, main: Main) -> Inside {
    if kind == NodeKind::Layer {
        return Inside::default();
    }
    let filled = state.is_positive(PropId::Fill);
    let (filled_x, filled_y) = (filled && main != Main::Y, filled && main != Main::X);
    let (width, height) = (state.size(PropId::Width), state.size(PropId::Height));
    let fills_width = filled_x || matches!(width, Size::Fill(_));
    let fills_height = filled_y || matches!(height, Size::Fill(_));
    if kind == NodeKind::Image && (fills_height || matches!(height, Size::Part(..))) {
        let fills_x = fills_width || width.is_own();
        return Inside {
            fills_x: main == Main::X && fills_x,
            fills_y: main == Main::Y && fills_height,
            others_x: main == Main::Both && !fills_x,
            others_y: main == Main::Both && !fills_height,
            ..Inside::default()
        };
    }
    let has_ratio = has_ratio(kind, state);
    let by_ratio = has_ratio && height.is_own() && !filled_y;
    let is_px = matches!(height, Size::Px(_));
    let inside = state.inside;
    let fills_x = fills_width
        || width == Size::Auto && inside.fills_x && !(has_ratio && is_px && !state.by_width);
    let fills_y = fills_height || height == Size::Auto && inside.fills_y && !by_ratio;
    let bends = !by_ratio && (filled_y || !matches!(height, Size::Px(_) | Size::Part(..)));
    let holds_scroll = inside.holds_scroll && bends;
    let cuts = inside.cut_short && bends;
    // Beside others, only what gets its height from there passes on that it is low.
    let align = state.case(PropId::AlignSelf);
    let is_auto = height == Size::Auto;
    let gets_height = main == Main::Y
        || fills_y
        || holds_scroll
        || is_auto && align == Some(Align::Stretch as u8);
    Inside {
        fills_x,
        fills_y,
        holds_scroll,
        cut_short: cuts && gets_height,
        cut_stretched: cuts && !gets_height && is_auto && align.is_none(),
        others_x: main == Main::Both && !fills_x,
        others_y: main == Main::Both && !fills_y,
    }
}

/// What the content of a view fills and holds, from what its children do.
pub(crate) fn of_content(kind: NodeKind, state: &State<'_, '_>, children: Inside) -> Inside {
    let align = state.case(PropId::Align).and_then(Align::from_u8);
    let stretches = match kind {
        NodeKind::Row => align == Some(Align::Stretch),
        _ => align.is_none_or(|align| align == Align::Stretch),
    };
    let children = Inside {
        cut_short: children.cut_short || children.cut_stretched && stretches,
        cut_stretched: false,
        ..children
    };
    let mut inside = match kind {
        NodeKind::Row | NodeKind::Column => children,
        NodeKind::Box => Inside {
            fills_x: children.fills_x && !children.others_x,
            fills_y: children.fills_y && !children.others_y,
            ..children
        },
        NodeKind::Layer => Inside {
            fills_x: children.fills_x && is_in_window(state),
            fills_y: children.fills_y && is_in_window(state),
            ..children
        },
        NodeKind::Grid => Inside {
            fills_x: state.columns_fill(),
            holds_scroll: children.holds_scroll && state.rows_fill(),
            cut_short: children.cut_short && state.rows_fill(),
            ..Inside::default()
        },
        NodeKind::Flow => Inside {
            fills_x: children.fills_x,
            ..Inside::default()
        },
        NodeKind::Scroll => {
            let axis = axis(state);
            Inside {
                fills_x: children.fills_x && axis == Axis::Vertical,
                fills_y: children.fills_y && axis == Axis::Horizontal,
                holds_scroll: children.holds_scroll || axis != Axis::Horizontal,
                cut_short: children.cut_short || axis != Axis::Horizontal,
                ..Inside::default()
            }
        }
        _ => Inside::default(),
    };
    let has_lines = kind == NodeKind::TextInput && state.flag(PropId::Multiline);
    inside.cut_short |= has_lines || clips(kind, state);
    inside
}

/// Whether a layer belongs to the window, and not to a view.
fn is_in_window(state: &State<'_, '_>) -> bool {
    matches!(
        anchor(state),
        Anchor::Window
            | Anchor::WindowTop
            | Anchor::WindowBottom
            | Anchor::WindowStart
            | Anchor::WindowEnd
            | Anchor::WindowTopEnd
            | Anchor::WindowBottomEnd
            | Anchor::WindowTopStart
            | Anchor::WindowBottomStart
    )
}

fn anchor(state: &State<'_, '_>) -> Anchor {
    let anchor = state.case(PropId::Anchor).and_then(Anchor::from_u8);
    anchor.unwrap_or(Anchor::Window)
}

/// Classes and values of one element. The values are longhands.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    pub classes: Classes,
    pub values: Vec<(&'static str, String)>,
}

impl Look {
    fn new(classes: Classes) -> Self {
        Self {
            classes,
            values: Vec::new(),
        }
    }

    fn add(&mut self, classes: Classes) {
        self.classes = self.classes.with(classes);
    }

    pub fn set(&mut self, name: &'static str, value: impl Into<String>) {
        self.values.push((name, value.into()));
    }

    fn set_length(&mut self, name: &'static str, value: &Length) {
        self.set(name, value.text());
    }
}

/// The word of an alignment across.
fn x_word(align: Align) -> &'static str {
    match align {
        Align::Center | Align::Top | Align::Bottom => "center",
        Align::End | Align::TopEnd | Align::BottomEnd => "end",
        Align::Stretch => "stretch",
        _ => "start",
    }
}

/// The word of an alignment down.
fn y_word(align: Align) -> &'static str {
    match align {
        Align::Center => "center",
        Align::End | Align::BottomStart | Align::Bottom | Align::BottomEnd => "end",
        Align::Stretch => "normal",
        Align::Baseline => "first baseline",
        _ => "start",
    }
}

/// In a `Box`, `.start` and `.end` are the middle of those sides.
fn y_word_in_box(align: Align) -> &'static str {
    match align {
        Align::Start | Align::End => "center",
        _ => y_word(align),
    }
}

/// Whether a place says nothing about the width in a `Grid`, where the view is stretched then.
const fn is_upright(align: Align) -> bool {
    matches!(
        align,
        Align::Start | Align::Center | Align::End | Align::Baseline
    )
}

/// Four edges, in the order in which CSS has them.
type Edges = [Length; 4];

const PADS: [PropId; 4] = [
    PropId::PadTop,
    PropId::PadEnd,
    PropId::PadBottom,
    PropId::PadStart,
];
const BORDERS: [PropId; 4] = [
    PropId::BorderTop,
    PropId::BorderEnd,
    PropId::BorderBottom,
    PropId::BorderStart,
];
const PADDING: [&str; 4] = [
    "padding-block-start",
    "padding-inline-end",
    "padding-block-end",
    "padding-inline-start",
];
const MARGIN: [&str; 4] = [
    "margin-block-start",
    "margin-inline-end",
    "margin-block-end",
    "margin-inline-start",
];

fn edges(state: &State<'_, '_>, props: [PropId; 4]) -> Edges {
    props.map(|prop| state.length(prop))
}

fn set_edges(look: &mut Look, state: &State<'_, '_>, names: [&'static str; 4], props: [PropId; 4]) {
    for (name, prop) in names.into_iter().zip(props) {
        if state.has(prop) {
            look.set_length(name, &state.length(prop));
        }
    }
}

/// A length on the other side of 0.
fn negated(length: &Length) -> Length {
    length.clone().times(Length::Px(-1.0))
}

fn negative(length: &Length) -> String {
    negated(length).text()
}

/// The margins of a field, which lies over the padding of its view.
fn around_field(state: &State<'_, '_>) -> Edges {
    let mut margins = edges(state, PADS).map(|pad| negated(&pad));
    let [_, end, _, start] = &margins;
    let own = state.case(PropId::TextDirection);
    if let Some(own) = own.filter(|_| state.read.can_mirror && start != end) {
        // With a direction of its own, the start of the field can be the end of the view.
        let half = |a: &Length, b: Length| Length::sum([a.clone(), b]).times(Length::Px(0.5));
        let middle = half(start, end.clone());
        let page = || Length::Text("var(--dir,1)".into());
        let more = half(start, negated(end)).times(page());
        let less = half(end, negated(start)).times(page());
        let (more, less) = if own == 1 { (less, more) } else { (more, less) };
        margins[1] = Length::sum([middle.clone(), less]);
        margins[3] = Length::sum([middle, more]);
    }
    margins
}

/// Padding and border together, across and down. The padding of a scroll is inside of what scrolls.
pub(crate) fn frame(kind: NodeKind, state: &State<'_, '_>) -> [Length; 2] {
    let mut parts = edges(state, BORDERS).map(|b| vec![b]);
    if kind != NodeKind::Scroll {
        for (part, pad) in parts.iter_mut().zip(edges(state, PADS)) {
            part.push(pad);
        }
    }
    let [top, end, bottom, start] = parts.map(Length::sum);
    [Length::sum([start, end]), Length::sum([top, bottom])]
}

/// A length after a greatest and a least one.
fn limited(length: Length, most: Option<Length>, least: Option<Length>, frame: Length) -> Length {
    let length = match most {
        Some(most) => Length::min([length, most]),
        None => length,
    };
    Length::max([Some(length), least, Some(frame)].into_iter().flatten())
}

/// `aspect`, or that of an icon.
fn aspect(state: &State<'_, '_>) -> Length {
    if state.is_positive(PropId::Aspect) {
        state.number(PropId::Aspect).unwrap_or(Length::Px(1.0))
    } else {
        Length::Px(1.0)
    }
}

/// Classes and values of each element of a view, the outermost first.
pub(crate) fn looks(kind: NodeKind, form: Form, state: &State<'_, '_>) -> Vec<Look> {
    let mut view = if kind == NodeKind::Layer {
        layer(state)
    } else {
        outside(kind, state)
    };
    if state.place.parent.has(C::REL) && kind != NodeKind::Layer {
        // In a `layout`, where the program places it.
        view.set("position", "absolute");
        view.set("grid-row", "1");
        view.set("grid-column", "1");
    }
    let clips = clips(kind, state);
    match (kind, form) {
        (_, Form::Limited) => {
            view.add(if clips { C::CL } else { C::LIMIT });
            let mut container = Look::default();
            arranges(&mut container, kind, state);
            vec![view, container]
        }
        (NodeKind::Text, _) => text(view, form, state),
        (NodeKind::TextInput, _) => {
            view.add(C::CUT.with(C::AREA));
            let mut field = Look::default();
            for (name, margin) in MARGIN.into_iter().zip(around_field(state)) {
                if !margin.is_zero() {
                    field.set_length(name, &margin);
                }
            }
            directed(&mut field, state);
            vec![view, field]
        }
        (NodeKind::Platform, _) => {
            view.add(C::CUT);
            vec![view]
        }
        (NodeKind::Canvas, Form::Over) => {
            view.add(C::REL);
            vec![view, Look::new(C::CANVAS.with(C::OVER))]
        }
        (NodeKind::Canvas, _) => {
            view.add(C::CANVAS);
            vec![view]
        }
        (NodeKind::SceneView, _) => {
            view.add(C::REL);
            let (width, height) = hug::SCENE;
            view.set("contain", "size");
            view.set("contain-intrinsic-size", format!("{width}px {height}px"));
            vec![view]
        }
        (NodeKind::Image, Form::Over) => {
            view.add(C::REL);
            vec![view, Look::new(C::IMG.with(C::OVER))]
        }
        (NodeKind::Image, _) => {
            view.add(C::IMG);
            vec![view]
        }
        (NodeKind::Icon, Form::Over) => {
            view.add(C::REL);
            vec![view, Look::new(C::OVER)]
        }
        (NodeKind::Custom, _) => {
            view.add(C::REL);
            view.set("display", "grid");
            vec![view]
        }
        (NodeKind::Scroll, _) => scroll(view, form, state),
        _ => {
            arranges(&mut view, kind, state);
            if kind == NodeKind::Box {
                view.add(C::CL.when(clips));
            } else if clips && kind != NodeKind::Layer && state.limit(PropId::MinWidth).is_none() {
                view.set("min-width", "0");
            }
            vec![view]
        }
    }
}

/// Size, limits, place in the parent and space inside of a view.
fn outside(kind: NodeKind, state: &State<'_, '_>) -> Look {
    let mut look = Look::new(C::M);
    let (image, icon) = (kind == NodeKind::Image, kind == NodeKind::Icon);
    let size = |prop| match state.size(prop) {
        // A `layout` gives its children no size that these could be a part of.
        Size::Part(..) | Size::Fill(_) if state.place.parent.has(C::REL) => Size::Auto,
        size => size,
    };
    let (width, height) = (size(PropId::Width), size(PropId::Height));
    let limit = |prop| match state.limit(prop) {
        Some(Limit::Part(..)) if state.place.parent.has(C::REL) => None,
        limit => limit,
    };
    // A ratio goes by no other limits.
    let px = |prop| state.limit_in_px(prop);
    let given_aspect = state.is_positive(PropId::Aspect);
    let has_ratio = has_ratio(kind, state);
    let parent = state.place.parent;
    let [frame_x, frame_y] = frame(kind, state);
    // The size of an icon is that of its drawing.
    let [width, mut height] = match (width, height) {
        (width, height) if !icon => [width, height],
        (width, height) => {
            [(width, &frame_x), (height, &frame_y)].map(|(size, frame)| match size {
                Size::Px(v) => Size::Px(Length::sum([v, frame.clone()])),
                size => size,
            })
        }
    };
    let covers = image && matches!(height, Size::Fill(_) | Size::Part(..));
    let along = |size: &Size, least, most| Along {
        size: size.clone(),
        least: limit(least),
        most: limit(most),
    };
    let across = along(&width, PropId::MinWidth, PropId::MaxWidth);
    let hug::Across {
        along: across,
        hugs: hugs_x,
        is_rigid,
    } = hug::across(kind, state, across, frame_x.clone());
    let mut width = across.size.clone();
    let upright = along(&height, PropId::MinHeight, PropId::MaxHeight);
    let upright = hug::upright(kind, state, upright, frame_y.clone());
    let mut filled = state.is_positive(PropId::Fill);
    if filled && upright.hugs && !parent.has(C::ROW) {
        // `fill` would say how high it is. What is left of it is the width of the cell.
        filled = false;
        if parent.has(C::CELLS) {
            width = Size::Fill(Length::Px(1.0));
        }
    }
    if hugs_x && parent.has(C::CELLS) {
        width = Size::Hug;
        if filled {
            filled = false;
            height = Size::Fill(Length::Px(1.0));
        }
    }
    let limit = |prop| match prop {
        PropId::MinWidth => across.least.clone(),
        PropId::MaxWidth => across.most.clone(),
        PropId::MinHeight => upright.along.least.clone(),
        _ => upright.along.most.clone(),
    };

    match (&width, &height) {
        (Size::Auto | Size::Hug, Size::Px(h)) if has_ratio && !state.by_width => {
            look.add(C::W.with(C::WR));
            let in_cell = parent.has(C::CELLS);
            if !image || given_aspect {
                let (most, least) = (px(PropId::MaxHeight), px(PropId::MinHeight));
                let height = limited(h.clone(), most, least, frame_y.clone());
                let width = if given_aspect {
                    height.times(aspect(state))
                } else {
                    Length::sum([height, negated(&frame_y), frame_x.clone()])
                };
                look.set_length("width", &width);
            } else if in_cell && state.limit(PropId::MinWidth).is_some() {
                look.set("width", "max-content");
            }
        }
        (Size::Auto | Size::Hug, _) if icon => {
            look.add(C::W);
            let width = Length::sum([LINE, frame_x.clone()]);
            look.set_length("width", &width);
        }
        (Size::Auto | Size::Hug, _) if covers => look.add(C::FX),
        (Size::Auto, _) if state.inside.fills_x => look.add(C::FX),
        (Size::Auto, _) => {}
        (Size::Hug, _) => look.add(C::HX),
        (Size::Px(v) | Size::Part(v, _), _) => {
            look.add(C::W);
            look.set_length("width", v);
        }
        (Size::Fill(weight), _) => {
            look.add(C::FX);
            set_weight(&mut look, "--fx", weight);
        }
    }

    let icon_width = match &width {
        _ if !icon || filled || !height.is_own() || !has_width_in_px(state) => None,
        Size::Px(width) => Some(width.clone()),
        width if width.is_own() => Some(Length::sum([LINE, frame_x.clone()])),
        _ => None,
    };
    if let Some(width) = icon_width {
        look.add(C::H);
        let (most, least) = (px(PropId::MaxWidth), px(PropId::MinWidth));
        let width = limited(width, most, least, frame_x.clone());
        let height = if given_aspect {
            width.over(aspect(state))
        } else {
            Length::sum([width, negated(&frame_x), frame_y.clone()])
        };
        look.set_length("height", &height);
    } else if upright.hugs {
        look.add(C::HY.with(C::P.when(matches!(height, Size::Part(..)))));
    } else {
        set_height(&mut look, kind, &height, state);
    }
    if upright.is_at_top {
        look.set("align-self", "start");
    }
    if is_rigid {
        look.set("flex-shrink", "0");
    }
    look.add(C::S.when(state.inside.cut_short && upright.shrinks));
    if kind == NodeKind::TextInput && state.flag(PropId::Multiline) {
        let line = Length::sum([LINE, frame_y]);
        // A part of something that nobody knows would make all of this unset.
        let most = px(PropId::MaxHeight);
        look.set_length("--line", &Length::min([line].into_iter().chain(most)));
    }
    let has_width = look.classes.has(C::W) || hugs_x && parent.has(C::ROW);
    let breaks = kind == NodeKind::Text && (filled || !has_width);
    look.add(C::TX.when(breaks && limit(PropId::MaxWidth).is_none()));
    if kind == NodeKind::Box {
        look.add(C::OX.when(state.inside.others_x));
        look.add(C::OY.when(state.inside.others_y));
    }
    if filled {
        look.add(C::FL);
        let weight = state.number(PropId::Fill).unwrap_or(Length::Px(1.0));
        look.set("--fl", plain(&weight));
    }
    look.add(C::PIC.when(image || icon));
    look.add(C::COVER.when(covers));
    if icon {
        self::icon(&mut look, state, &width, &height);
    }
    for (name, prop) in LIMITS {
        let limit = match (&height, prop) {
            (Size::Px(height), PropId::MinHeight) if image && !given_aspect => {
                least_height(limit(prop), state, height)
            }
            _ => limit(prop),
        };
        if let Some(limit) = limit {
            look.set(name, limit.text());
        }
    }
    let fills = |look: &Look, class| filled || look.classes.has(class);
    // `min-height` takes the place of the height of the content, which would stick out where all of it can be scrolled to. So the view starts from
    // that height, and only grows. A width is different: with a least one, what is inside breaks its lines.
    if parent.has(C::Y) && fills(&look, C::FY) && state.limit(PropId::MinHeight).is_some() {
        look.set("flex-basis", "auto");
        look.set("flex-shrink", "0");
    }
    let along = [
        (parent.has(C::OX) && fills(&look, C::FX), OTHERS_X),
        (parent.has(C::OY) && fills(&look, C::FY), OTHERS_Y),
    ];
    for (_, names) in along.into_iter().filter(|(is_so, _)| *is_so) {
        for (name, prop) in names {
            // A least size in percent has no say in how large the box is, and what fills it is as large as that anyway.
            let is_least = matches!(prop, PropId::MinWidth | PropId::MinHeight);
            match limit(prop) {
                Some(Limit::Part(..)) if is_least => {}
                Some(Limit::Hug) if is_least => look.set(name, "fit-content"),
                Some(limit) => {
                    if let Some(length) = limit.in_function() {
                        look.set(name, inner_text(&length));
                    }
                }
                None => {}
            }
        }
    }
    place(&mut look, kind, state, &width, &height);
    set_edges(&mut look, state, BORDER_WIDTHS, BORDERS);
    if kind != NodeKind::Scroll {
        set_edges(&mut look, state, PADDING, PADS);
    }
    look
}

/// The size of an icon, which is what it takes up by nature. The height of one that isn't always a length follows from the width.
fn icon(look: &mut Look, state: &State<'_, '_>, width: &Size, height: &Size) {
    look.add(C::ICON);
    let mut size = LINE;
    if !has_plain_height(state) {
        let in_row = state.place.parent.has(C::ROW);
        let filled = state.is_positive(PropId::Fill);
        if height.is_own() && (in_row || !filled) {
            look.add(C::BY);
            let [x, y] = frame(NodeKind::Icon, state);
            // Limits of the height count for the natural width too.
            let limit = |prop| state.limit_in_px(prop);
            let (most, least) = (limit(PropId::MaxHeight), limit(PropId::MinHeight));
            if state.is_positive(PropId::Aspect) {
                let by = |width| Length::sum([width, x.clone()]).over(aspect(state));
                let height = Length::sum([by(Length::Part(1.0)), negated(&y)]);
                look.set_length("--by", &height);
                let height = limited(by(size), most, least, y);
                let natural = Length::sum([height.times(aspect(state)), negated(&x)]);
                size = Length::max([natural, Length::ZERO]);
            } else {
                // The drawing is as high as it is wide.
                look.set_length("--by", &Length::Part(1.0));
                let height = Length::sum([size, y.clone()]);
                let height = limited(height, most, least, y.clone());
                size = Length::sum([height, negated(&y)]);
            }
        }
        // One that fills a row gives way, unless a limit in px takes the place of the one in percent.
        let fills_row = in_row && (filled || matches!(width, Size::Fill(_)));
        if fills_row && state.limit_in_px(PropId::MaxWidth).is_some() {
            look.set("--least", "var(--icon)");
        }
    }
    look.set("--icon", inner_text(&size));
}

/// `min_height` of an image with this height. If nothing is left inside of the frame, only that keeps Safari from making it larger.
fn least_height(least: Option<Limit>, state: &State<'_, '_>, height: &Length) -> Option<Limit> {
    let [_, frame] = frame(NodeKind::Image, state);
    if frame.is_zero() || least == Some(Limit::Hug) {
        return least;
    }
    let least = least.and_then(Limit::in_function);
    let px = least.as_ref().map_or(Some(0.0), Length::known);
    let least = match (height.known(), px, frame.known()) {
        (Some(height), Some(px), Some(whole)) if height.max(px) > whole => least,
        (Some(_), Some(_), Some(_)) => Some(frame),
        _ => Some(Length::max(least.into_iter().chain([frame]))),
    };
    least.map(Limit::Length)
}

/// Where others say how large a `Box` is, `!important` rules for what fills it look at these limits.
const OTHERS_X: [(&str, PropId); 2] = [("--nx", PropId::MinWidth), ("--xx", PropId::MaxWidth)];
const OTHERS_Y: [(&str, PropId); 2] = [("--ny", PropId::MinHeight), ("--xy", PropId::MaxHeight)];

pub(crate) const LIMITS: [(&str, PropId); 4] = [
    ("min-width", PropId::MinWidth),
    ("min-height", PropId::MinHeight),
    ("max-width", PropId::MaxWidth),
    ("max-height", PropId::MaxHeight),
];

/// The style sheet has 1 for these two.
fn set_weight(look: &mut Look, name: &'static str, weight: &Length) {
    if weight.known() != Some(1.0) {
        look.set(name, plain(weight));
    }
}

/// The height of a view, unless it is computed from the width.
fn set_height(look: &mut Look, kind: NodeKind, height: &Size, state: &State<'_, '_>) {
    let given_aspect = state.is_positive(PropId::Aspect);
    match height {
        Size::Auto | Size::Hug if has_ratio(kind, state) => {
            look.add(C::HY);
            if given_aspect && kind != NodeKind::Icon {
                look.add(C::RATIO);
                look.set("--ratio", plain(&aspect(state)));
            }
        }
        Size::Auto if state.inside.fills_y => look.add(C::FY),
        Size::Auto => {
            let is_free = !state.has(PropId::AlignSelf)
                && state.limit(PropId::MaxHeight).is_none()
                && state.limit(PropId::MinHeight) != Some(Limit::Hug);
            look.add(C::ST.when(state.inside.holds_scroll && is_free));
        }
        Size::Hug => look.add(C::HY),
        Size::Px(v) => {
            look.add(C::H);
            look.set_length("height", v);
            if kind == NodeKind::Image && given_aspect {
                look.add(C::RATIO);
                look.set("--ratio", plain(&aspect(state)));
            }
        }
        Size::Part(v, _) => {
            look.add(C::H.with(C::P));
            look.set_length("height", v);
        }
        Size::Fill(weight) => {
            look.add(C::FY);
            set_weight(look, "--fy", weight);
        }
    }
}

/// Where a view goes in what is around it.
fn place(look: &mut Look, kind: NodeKind, state: &State<'_, '_>, width: &Size, height: &Size) {
    let align = state.case(PropId::AlignSelf).and_then(Align::from_u8);
    if let Some(align) = align {
        look.add(C::AS);
        let (mut x, mut y) = (x_word(align), y_word(align));
        if align == Align::Baseline {
            look.add(C::AB);
            if matches!(height, Size::Part(..)) {
                y = "start";
            }
        }
        if align == Align::Stretch {
            match kind {
                NodeKind::Canvas if !has_ratio(kind, state) => y = "stretch",
                NodeKind::Image | NodeKind::Icon => {
                    y = "start";
                    if width.is_own() && matches!(height, Size::Px(_)) {
                        x = "start";
                    }
                    let has_ratio = kind == NodeKind::Image && state.is_positive(PropId::Aspect);
                    if has_ratio && *width == Size::Auto && height.is_own() {
                        look.set("width", "auto");
                    }
                }
                _ => {}
            }
        }
        look.add(C::AM.when(matches!(align, Align::Start | Align::End)));
        look.add(C::AC.when(is_upright(align)));
        // Nobody can scroll to what is before the start of the content.
        let within = |word| match word {
            "center" if state.in_scroll => "safe center",
            "end" if state.in_scroll => "safe end",
            _ => word,
        };
        look.set("--ax", within(x));
        look.set("--ay", within(y));
    }
    let span = |prop| state.text(prop, Format::Count).filter(|n| n != "1");
    let parent = state.place.parent;
    if state.is_across_all() {
        if parent.columns != 1 {
            look.add(C::SPAN);
            look.set("--col", "1/-1");
        }
    } else if let Some(span) = span(PropId::ColumnSpan).filter(|_| state.is_wide()) {
        look.add(C::SPAN);
        if parent.has(C::GRID) && parent.columns == 0 && !parent.has(C::FIT) {
            // Only the grid knows how many columns it has.
            look.set("grid-column", format!("span min({span},var(--n))"));
        }
        look.set("--span", span);
    }
    if let Some(span) = span(PropId::RowSpan) {
        look.set("grid-row", format!("span {span}"));
    }
    match state.case(PropId::Sticky).and_then(Sticky::from_u8) {
        None | Some(Sticky::Off) => {}
        Some(Sticky::Top) => look.add(C::KT),
        Some(Sticky::Bottom) => look.add(C::KB),
        Some(Sticky::Start) => look.add(C::KS),
        Some(Sticky::End) => look.add(C::KE),
    }
}

/// A layer is laid out in the window, whatever it is written in, so its classes don't depend on the parent.
fn layer(state: &State<'_, '_>) -> Look {
    let mut look = Look::new(C::M.with(C::COLUMN).with(C::L));
    if let Some(align) = state.case(PropId::Align).and_then(Align::from_u8) {
        look.set("align-items", x_word(align));
        look.add(C::AL.when(x_word(align) != "stretch"));
    }
    let (x, y) = match anchor(state) {
        Anchor::Window => (2.0, 2.0),
        Anchor::WindowTop | Anchor::WindowBottom => (0.0, 1.0),
        Anchor::WindowStart | Anchor::WindowEnd => (1.0, 0.0),
        Anchor::WindowTopEnd
        | Anchor::WindowBottomEnd
        | Anchor::WindowTopStart
        | Anchor::WindowBottomStart => (1.0, 1.0),
        _ => (0.0, 0.0),
    };
    let gap = state.length(PropId::Gap);
    for (name, times) in [("--gx", x), ("--gy", y)] {
        let gap = gap.clone().times(Length::Px(times));
        if times > 0.0 && !gap.is_zero() {
            look.set_length(name, &gap);
        }
    }

    let (width, height) = (state.size(PropId::Width), state.size(PropId::Height));
    let has_aspect = state.is_positive(PropId::Aspect);
    let filled = state.is_positive(PropId::Fill);
    let limit = |prop| state.limit_in_px(prop);
    let along = |size: &Size, least, most, fills| {
        let is_full = matches!(size, Size::Fill(_)) || *size == Size::Auto && fills;
        let along = Along {
            size: size.clone(),
            least: state.limit(least),
            most: state.limit(most),
        };
        (along, is_full)
    };
    let (across, is_wide) = along(
        &width,
        PropId::MinWidth,
        PropId::MaxWidth,
        state.inside.fills_x,
    );
    let across = hug::layer(across, is_wide, true);
    let (upright, is_high) = along(
        &height,
        PropId::MinHeight,
        PropId::MaxHeight,
        state.inside.fills_y && !has_aspect,
    );
    let upright = hug::layer(upright, is_high || filled, false);
    match (&width, &height) {
        (Size::Auto | Size::Hug, Size::Px(h)) if has_aspect => {
            look.add(C::W);
            let [_, frame] = frame(NodeKind::Layer, state);
            let (most, least) = (limit(PropId::MaxHeight), limit(PropId::MinHeight));
            let height = limited(h.clone(), most, least, frame);
            look.set_length("width", &height.times(aspect(state)));
        }
        _ if across.hugs => {}
        (Size::Px(v), _) => {
            look.add(C::W);
            look.set_length("width", v);
        }
        (Size::Part(_, part), _) => {
            look.add(C::W);
            look.set_length("width", &part_of("var(--aw)", part));
        }
        (Size::Fill(_), _) => look.add(C::LX),
        (Size::Auto, _) if state.inside.fills_x => look.add(C::LX),
        _ => {}
    }
    look.add(C::LY.when(filled && !upright.hugs));
    match &height {
        height if height.is_own() && has_aspect && !filled => {
            look.add(C::RATIO);
            look.set("--ratio", plain(&aspect(state)));
        }
        _ if upright.hugs => {}
        Size::Px(v) => {
            look.add(C::H);
            look.set_length("height", v);
        }
        Size::Part(_, part) => {
            look.add(C::H);
            look.set_length("height", &part_of("var(--ah)", part));
        }
        Size::Fill(_) => look.add(C::LY),
        Size::Auto if state.inside.fills_y => look.add(C::LY),
        _ => {}
    }
    let is_hug = |prop| state.limit(prop) == Some(Limit::Hug);
    for (name, prop) in LIMITS {
        let (limit, all) = match prop {
            PropId::MinWidth => (&across.along.least, "var(--aw)"),
            PropId::MaxWidth => (&across.along.most, "var(--aw)"),
            PropId::MinHeight => (&upright.along.least, "var(--ah)"),
            _ => (&upright.along.most, "var(--ah)"),
        };
        let limit = match limit {
            Some(Limit::Length(length)) => length.clone(),
            Some(Limit::Part(_, part)) => part_of(all, part),
            Some(Limit::Hug) | None => {
                // At least as large as the content is also more than there is room for.
                match prop {
                    PropId::MinWidth if is_hug(prop) => look.set(name, "min-content"),
                    PropId::MaxHeight if is_hug(PropId::MinHeight) => look.set(name, "none"),
                    _ => {}
                }
                continue;
            }
        };
        let free = match prop {
            PropId::MaxWidth => "100% - var(--gx)",
            PropId::MaxHeight => "100% - var(--gy)",
            // What the layer asks for, which has no more room than that.
            _ if is_hug(prop) => all,
            _ => {
                look.set_length(name, &limit);
                continue;
            }
        };
        look.set(name, format!("min({free},{})", inner_text(&limit)));
    }
    set_edges(&mut look, state, BORDER_WIDTHS, BORDERS);
    set_edges(&mut look, state, PADDING, PADS);
    look
}

/// The text of a length inside of a function, where 0 needs a unit.
fn inner_text(length: &Length) -> String {
    if length.is_zero() {
        "0px".into()
    } else {
        length.text()
    }
}

fn part_of(all: &str, part: &Length) -> Length {
    Length::Text(all.into()).times(part.clone())
}

fn justify(look: &mut Look, state: &State<'_, '_>) {
    const WORDS: &[&str] = &[
        "normal",
        "safe center",
        "safe end",
        "space-between",
        "space-around",
        "space-evenly",
    ];
    const _: () = assert!(WORDS.len() == Justify::ALL.len());
    if let Some(word) = state.text(PropId::Justify, Format::Word(WORDS)) {
        look.set("justify-content", word);
    }
}

/// How a container places its children.
fn arranges(look: &mut Look, kind: NodeKind, state: &State<'_, '_>) {
    let align = state.case(PropId::Align).and_then(Align::from_u8);
    let stretches = align.is_none_or(|align| x_word(align) == "stretch");
    let baseline = align == Some(Align::Baseline);
    let gaps = |look: &mut Look, has_lines: bool| {
        let gap = state.text(PropId::Gap, Format::Px);
        let line = has_lines
            .then(|| state.limit_in_px(PropId::LineGap))
            .flatten();
        let line = line.map(|gap| gap.text()).or_else(|| gap.clone());
        if let Some(line) = line {
            look.set("row-gap", line);
        }
        if let Some(gap) = gap {
            look.set("column-gap", gap);
        }
    };
    match kind {
        NodeKind::Row | NodeKind::Flow => {
            look.add(C::ROW.with(C::FLOW.when(kind == NodeKind::Flow)));
            gaps(look, kind == NodeKind::Flow);
            if let Some(align) = align {
                look.set("align-items", y_word(align));
                look.add(C::BL.when(baseline));
                look.add(C::STR.when(align == Align::Stretch));
            }
            justify(look, state);
        }
        NodeKind::Column => {
            look.add(C::COLUMN.with(C::AL.when(!stretches)));
            gaps(look, false);
            if let Some(align) = align {
                look.set("align-items", x_word(align));
            }
            justify(look, state);
        }
        NodeKind::Box => {
            look.add(C::CELLS.with(C::BOX).with(C::AL.when(!stretches)));
            if let Some(align) = align {
                let down = if baseline {
                    "start"
                } else {
                    y_word_in_box(align)
                };
                look.set("align-items", down);
                look.set("justify-items", x_word(align));
            }
        }
        NodeKind::Grid => {
            let is_upright = align.is_some_and(is_upright);
            look.add(C::CELLS.with(C::GRID));
            look.add(C::AL.when(!stretches && !is_upright));
            look.add(C::AV.when(is_upright).with(C::BL.when(baseline)));
            gaps(look, true);
            if let Some(align) = align {
                look.set("align-items", y_word(align));
                look.set(
                    "justify-items",
                    if is_upright { "stretch" } else { x_word(align) },
                );
            }
            if align.is_none_or(|align| align == Align::Stretch) {
                look.set("align-content", "stretch");
            }
            let one = ("minmax(0,1fr)".to_string(), Columns::Count(1));
            let (columns, count) = state.columns().unwrap_or(one);
            look.set("grid-template-columns", columns);
            if let Some(rows) = state.rows() {
                look.set("grid-template-rows", rows);
            }
            match count {
                Columns::Fit => look.add(C::FIT),
                Columns::Count(n) => look.add(C::columns(n)),
                Columns::Unknown => {
                    let count = state.part(PropId::Columns, Part::Whole, Format::ColumnCount);
                    look.set("--n", count.unwrap_or_default());
                }
            }
        }
        _ => {}
    }
}

/// The direction that a program gives a text, in place of that of its first letter. It is for an element inside of the view, whose `padding_start`
/// and the like go by the direction of the page.
fn directed(look: &mut Look, state: &State<'_, '_>) {
    if let Some(case) = state.case(PropId::TextDirection) {
        look.set("direction", if case == 1 { "rtl" } else { "ltr" });
        look.set("unicode-bidi", "normal");
    }
}

/// A line of the font, which is also how large an icon is by nature.
pub(crate) const LINE: Length = Length::Lines(1.0);

/// Text, which is an element of its own if something is cut.
fn text(mut view: Look, form: Form, state: &State<'_, '_>) -> Vec<Look> {
    let overflow = state.case(PropId::Overflow).and_then(Overflow::from_u8);
    let overflow = overflow.unwrap_or(Overflow::Wrap);
    let lines = state.is_positive(PropId::MaxLines);
    let lines = lines.then(|| state.number_of_lines()).flatten();
    let height = |lines: &Length| match lines {
        Length::Px(n) => Length::Lines(*n),
        lines => LINE.times(lines.clone()),
    };
    match state.case(PropId::Wrap).and_then(TextWrap::from_u8) {
        Some(TextWrap::Balance) => view.set("text-wrap", "balance"),
        Some(TextWrap::Off) => view.set("white-space", "pre"),
        Some(TextWrap::Auto) | None => {}
    }
    if form == Form::One {
        // Then it only has a greatest number of lines, and nothing else says how high it is.
        if let Some(lines) = &lines {
            view.set("overflow-x", "clip");
            view.set("overflow-y", "clip");
            let [_, frame] = frame(NodeKind::Text, state);
            view.set_length("max-height", &Length::sum([height(lines), frame]));
        }
        return vec![view];
    }
    let mut inner = Look::default();
    if overflow != Overflow::Ellipsis {
        // It is a `<span>`. Any word for a block does, but `block` is what the elements of all other views are anyway.
        inner.set("display", "flow-root");
    }
    if overflow == Overflow::Wrap {
        // Unlike a `Span` it is a paragraph.
        inner.set("unicode-bidi", "plaintext");
    }
    directed(&mut inner, state);
    match overflow {
        Overflow::Wrap => {
            view.add(C::CUT.when(clips(NodeKind::Text, state)));
            if let Some(lines) = &lines {
                inner.set("overflow-x", "clip");
                inner.set("overflow-y", "clip");
                inner.set_length("max-height", &height(lines));
            }
        }
        Overflow::Ellipsis => {
            view.add(C::CUT);
            inner.add(C::ELL);
            let is_any = state.test(PropId::MaxLines) == Some(Test::Zero);
            let is_off = state.case(PropId::Wrap) == Some(TextWrap::Off as u8);
            if is_off {
                inner.set("text-overflow", "ellipsis");
            }
            let lines = lines.filter(|lines| lines.known() != Some(1.0));
            let most = lines.map(|lines| plain(&lines));
            // Without a number it is no block, and lines that are too long don't end with an ellipsis then.
            let any = if is_off { "99999" } else { "none" };
            if let Some(most) = most.or(is_any.then(|| any.into())) {
                inner.set("-webkit-line-clamp", most);
                inner.set("word-break", "normal");
            }
        }
        Overflow::Clip => {
            view.add(C::CUT);
            inner.add(C::CLIP);
            if let Some(lines) = &lines {
                inner.set_length("max-height", &height(lines));
            }
        }
    }
    vec![view, inner]
}

/// A scroll has the padding on what holds the children.
fn scroll(mut view: Look, form: Form, state: &State<'_, '_>) -> Vec<Look> {
    let axis = axis(state);
    let (scroller, container) = match axis {
        Axis::Vertical => (C::SY, C::COLUMN.with(C::Y)),
        Axis::Horizontal => (C::SX, C::ROW.with(C::X)),
        Axis::Both => (C::SY.with(C::SB), C::COLUMN.with(C::Y).with(C::Z)),
    };
    let mut container = Look::new(container);
    set_edges(&mut container, state, PADDING, PADS);
    if form == Form::ScrollSelf {
        container.add(scroller);
        // Views stick to the edge itself, not to the padding.
        let sticks = [
            ("--kt", Axis::Horizontal),
            ("--ke", Axis::Vertical),
            ("--kb", Axis::Horizontal),
            ("--ks", Axis::Vertical),
        ];
        for ((name, other), pad) in sticks.into_iter().zip(edges(state, PADS)) {
            if axis != other && !pad.is_zero() {
                container.set(name, negative(&pad));
            }
        }
    } else {
        container.add(C::M);
        let fills = state.children_fill_y && axis != Axis::Horizontal;
        container.add(C::FY.when(fills));
    }
    if form.scroller() == Some(0) {
        view.add(scroller);
    } else {
        let cuts = axis != Axis::Vertical || clips(NodeKind::Scroll, state);
        view.add(C::SCROLL.with(C::CUT.when(cuts)));
    }
    let scroller = Look::new(scroller);
    match form {
        Form::Scroll2 | Form::ScrollSelf => vec![view, container],
        Form::Around3 => vec![view, scroller],
        Form::Around2 => vec![view],
        _ => vec![view, scroller, container],
    }
}
