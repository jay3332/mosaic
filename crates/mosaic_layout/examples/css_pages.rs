//! Writes pages that show random trees with the CSS of `docs/design/css-mapping.md`, together with the boxes this crate computes for them.
//! `tests/css/compare.js` opens the pages in a browser and compares.
//!
//! `cargo run -p mosaic_layout --example css_pages -- <directory> <first seed> <trees> [trees per page] [grids]`
//!
//! With `grids`, half of the containers are a `Grid`.
//!
//! The style sheet is read out of the document, so the document is what is tested. The rest of the document (which classes a view gets) is
//! written out again here, without using the code of the crate.

use std::fmt::Write as _;

use mosaic_abi::{Align, Axis, Extent, Justify, NodeKind, Sticky};
use mosaic_layout::{Edges, Layout, LayoutStyle, Point, Size, Tracks, content_size, sticky_shift};

#[path = "../tests/common/mod.rs"]
mod common;
use common::{Arena, Choices, Node, Rng, Words};

const DOCUMENT: &str = include_str!("../../../docs/design/css-mapping.md");

/// What a view says about its content to the views around it.
#[derive(Clone, Copy, Default)]
struct Facts {
    fills_x: bool,
    fills_y: bool,
    holds_scroll: bool,
    /// Can be less high than its content.
    cut_short: bool,
}

/// The main axis of a container: `x`, `y`, or `b` when each child has a cell.
fn main_axis(node: &Node) -> char {
    match node.kind {
        Some(NodeKind::Row | NodeKind::Flow) => 'x',
        Some(NodeKind::Scroll) if node.style.axis == Axis::Horizontal => 'x',
        Some(NodeKind::Box | NodeKind::Grid) => 'b',
        _ => 'y',
    }
}

fn has_ratio(node: &Node) -> bool {
    node.style.aspect > 0.0 || matches!(node.kind, Some(NodeKind::Image | NodeKind::Icon))
}

fn has_weight(list: &[Extent]) -> bool {
    list.iter().any(|e| matches!(e, Extent::Fill(_)))
}

/// Whether what is in a `Grid` can become lower with it.
fn shares_height(node: &Node) -> bool {
    node.style
        .rows
        .as_ref()
        .is_some_and(|rows| has_weight(rows))
}

fn own(extent: Extent) -> bool {
    matches!(extent, Extent::Auto | Extent::Hug)
}

/// What the child fills, and whether it holds a scroll, in a container with this main axis.
fn child_facts(node: &Node, inside: Facts, main: char) -> Facts {
    let style = &node.style;
    let filled_y = style.fill > 0.0 && main != 'x';
    let filled_x = style.fill > 0.0 && main != 'y';
    let given_y = filled_y || matches!(style.height, Extent::Fill(_) | Extent::Ratio(_));
    if node.kind == Some(NodeKind::Image) && given_y {
        let x = filled_x || own(style.width) || matches!(style.width, Extent::Fill(_));
        let y = filled_y || matches!(style.height, Extent::Fill(_));
        return Facts {
            fills_x: x && main == 'x',
            fills_y: y && main == 'y',
            ..Facts::default()
        };
    }
    let height_px = matches!(style.height, Extent::Px(_));
    let by_ratio = has_ratio(node) && own(style.height) && !filled_y;
    let bends =
        !by_ratio && (filled_y || !matches!(style.height, Extent::Px(_) | Extent::Ratio(_)));
    Facts {
        fills_x: filled_x
            || matches!(style.width, Extent::Fill(_))
            || (style.width == Extent::Auto
                && inside.fills_x
                && (node.uses_width || !(has_ratio(node) && height_px))),
        fills_y: filled_y
            || matches!(style.height, Extent::Fill(_))
            || (style.height == Extent::Auto && inside.fills_y && !by_ratio),
        holds_scroll: inside.holds_scroll && bends,
        cut_short: inside.cut_short && bends,
    }
}

/// Whether the children of a `Box` say how wide and how high it is, because some don't fill it.
fn others(arena: &Arena, node: &Node) -> [bool; 2] {
    let mut others = [false; 2];
    if node.kind == Some(NodeKind::Box) {
        for &id in &node.children {
            let child = &arena.nodes[id as usize];
            let style = &child.style;
            let facts = child_facts(child, facts(arena, id), 'b');
            let filled = style.fill > 0.0;
            let covers = child.kind == Some(NodeKind::Image)
                && matches!(style.height, Extent::Fill(_) | Extent::Ratio(_));
            others[0] |= !(filled
                || facts.fills_x
                || matches!(style.width, Extent::Fill(_))
                || (covers && own(style.width)));
            others[1] |= !(filled || facts.fills_y || matches!(style.height, Extent::Fill(_)));
        }
    }
    others
}

/// What a view cuts by itself. Pictures are always cut.
fn clips(node: &Node) -> bool {
    node.style.clip && !matches!(node.kind, Some(NodeKind::Image | NodeKind::Icon))
}

/// Whether a parent gives this child its own height, which is less if that has to be.
fn is_stretched(node: &Node, parent: &Node) -> bool {
    let style = &node.style;
    let filled = style.fill > 0.0 && main_axis(parent) != 'x';
    let usual = parent.style.align.unwrap_or(match parent.kind {
        Some(NodeKind::Row | NodeKind::Flow) => Align::Center,
        _ => Align::Stretch,
    });
    filled
        || matches!(style.height, Extent::Fill(_))
        || (style.height == Extent::Auto && style.align_self.unwrap_or(usual) == Align::Stretch)
}

fn facts(arena: &Arena, id: u32) -> Facts {
    let node = &arena.nodes[id as usize];
    let kind = node.kind.unwrap_or(NodeKind::Box);
    let main = main_axis(node);
    let mut found = Facts::default();
    for &child in &node.children {
        let inside = child_facts(&arena.nodes[child as usize], facts(arena, child), main);
        found.fills_x |= inside.fills_x;
        found.fills_y |= inside.fills_y;
        found.holds_scroll |= inside.holds_scroll;
        found.cut_short |= inside.cut_short
            && (main == 'y'
                || inside.fills_y
                || inside.holds_scroll
                || is_stretched(&arena.nodes[child as usize], node));
    }
    let cuts = clips(node) || node.one_line.is_some();
    let mut found = match kind {
        NodeKind::Grid => Facts {
            fills_x: match &node.style.columns {
                Tracks::List(list) => has_weight(list),
                _ => true,
            },
            holds_scroll: found.holds_scroll && shares_height(node),
            cut_short: found.cut_short && shares_height(node),
            ..Facts::default()
        },
        NodeKind::Flow => Facts {
            fills_x: found.fills_x,
            ..Facts::default()
        },
        NodeKind::Scroll => Facts {
            fills_x: found.fills_x && node.style.axis == Axis::Vertical,
            fills_y: found.fills_y && node.style.axis == Axis::Horizontal,
            holds_scroll: found.holds_scroll || node.style.axis != Axis::Horizontal,
            cut_short: found.cut_short || node.style.axis != Axis::Horizontal,
        },
        NodeKind::Box => {
            let [x, y] = others(arena, node);
            Facts {
                fills_x: found.fills_x && !x,
                fills_y: found.fills_y && !y,
                ..found
            }
        }
        NodeKind::Layer if node.style.beside => Facts {
            fills_x: false,
            fills_y: false,
            ..found
        },
        _ => found,
    };
    found.cut_short |= cuts;
    // What it shows has no say in its width.
    found.fills_x |= node.uses_width;
    found
}

fn x_word(align: Align) -> &'static str {
    match align {
        Align::Center | Align::Top | Align::Bottom => "center",
        Align::End | Align::TopEnd | Align::BottomEnd => "end",
        Align::Stretch => "stretch",
        _ => "start",
    }
}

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

fn edges(css: &mut String, name: &str, suffix: &str, e: Edges) {
    if e != Edges::ZERO {
        let _ = write!(
            css,
            "{name}-block{suffix}:{}px {}px;{name}-inline{suffix}:{}px {}px;",
            e.top, e.bottom, e.start, e.end
        );
    }
}

fn justify(css: &mut String, j: Justify) {
    let word = match j {
        Justify::Start => return,
        Justify::Center => "safe center",
        Justify::End => "safe end",
        Justify::Between => "space-between",
        Justify::Around => "space-around",
        Justify::Evenly => "space-evenly",
    };
    let _ = write!(css, "justify-content:{word};");
}

fn words(html: &mut String, words: &Words) {
    let below = words.height - words.ascent;
    for (i, w) in words.widths.iter().enumerate() {
        let space = if i > 0 { " " } else { "" };
        let _ = write!(
            html,
            "{space}<i style=\"width:{w}px;height:{}px;vertical-align:-{below}px\"></i>",
            words.height
        );
    }
}

/// A GIF of this size with one pixel in it. That is the last one, because on systems of Apple the size is how far the pixels reach. Browsers don't
/// agree about the natural size of an SVG file.
fn picture(size: Size) -> String {
    let (width, height) = (size.width as u16, size.height as u16);
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend(width.to_le_bytes());
    bytes.extend(height.to_le_bytes());
    bytes.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255, 0x2c]);
    bytes.extend(width.saturating_sub(1).to_le_bytes());
    bytes.extend(height.saturating_sub(1).to_le_bytes());
    bytes.extend([1, 0, 1, 0, 0]);
    bytes.extend([2, 2, 0x44, 1, 0, 0x3b]);
    bytes
        .iter()
        .fold("data:image/gif,".to_string(), |mut url, byte| {
            let _ = write!(url, "%{byte:02x}");
            url
        })
}

/// The attribute that says which picture an element shows. One that isn't there yet has none.
fn source(size: Size) -> String {
    if size.width > 0.0 {
        format!(" src=\"{}\"", picture(size))
    } else {
        String::new()
    }
}

/// Classes and inline style of one element.
#[derive(Default)]
struct Look {
    class: String,
    css: String,
}

impl Look {
    fn new(class: &str) -> Self {
        Self {
            class: class.to_string(),
            css: String::new(),
        }
    }
    fn add(&mut self, class: &str) {
        self.class.push(' ');
        self.class.push_str(class);
    }
    fn has_class(&self, class: &str) -> bool {
        self.class.split(' ').any(|name| name == class)
    }
    fn set(&mut self, property: &str, value: impl std::fmt::Display) {
        let _ = write!(self.css, "{property}:{value};");
    }
    fn open(&self, tag: &str, more: &str) -> String {
        format!(
            "<{tag} class=\"{}\" style=\"{}\"{more}>",
            self.class, self.css
        )
    }
}

/// The height of a view, unless it is computed from the width.
fn height(node: &Node, inside: Facts, look: &mut Look) {
    let style = &node.style;
    let given = style.aspect > 0.0;
    match style.height {
        Extent::Auto | Extent::Hug if has_ratio(node) => {
            look.add("hy");
            if given && node.kind != Some(NodeKind::Icon) {
                look.add("ratio");
                look.set("--ratio", style.aspect);
            }
        }
        Extent::Auto if inside.fills_y => look.add("fy"),
        Extent::Auto => {
            if inside.holds_scroll
                && style.align_self.is_none()
                && style.max_height.length().is_nan()
            {
                look.add("st");
            }
        }
        Extent::Hug => look.add("hy"),
        Extent::Px(v) => {
            look.add("h");
            look.set("height", format_args!("{v}px"));
            if node.kind == Some(NodeKind::Image) && given {
                look.add("ratio");
                look.set("--ratio", style.aspect);
            }
        }
        Extent::Ratio(p) => {
            look.add("h p");
            look.set("height", format_args!("{}%", p * 100.0));
        }
        Extent::Fill(w) => {
            look.add("fy");
            look.set("--fy", w);
        }
    }
}

/// Size, limits, place in the parent and space inside of one view.
fn outside(node: &Node, parent: Option<NodeKind>, others: [bool; 2], inside: Facts) -> Look {
    let style: &LayoutStyle = &node.style;
    let kind = node.kind.unwrap_or(NodeKind::Box);
    let mut look = Look::new("m");
    let image = kind == NodeKind::Image;
    let icon = kind == NodeKind::Icon;
    let ratio = has_ratio(node);
    let frame_x = style.pad.start + style.pad.end + style.border.start + style.border.end;
    let frame_y = style.pad.top + style.pad.bottom + style.border.top + style.border.bottom;
    // `aspect`, or that of an icon, which is that of the drawing alone.
    let drawing = icon && style.aspect <= 0.0;
    let aspect = if style.aspect > 0.0 {
        style.aspect
    } else {
        1.0
    };

    // Width
    let in_cell = matches!(parent, Some(NodeKind::Box | NodeKind::Grid));
    let covers = image && matches!(style.height, Extent::Fill(_) | Extent::Ratio(_));
    // The style sheet contains a `<canvas>` along both axes.
    if node.uses_width && (kind != NodeKind::Canvas || ratio) {
        contain(&mut look);
    }
    match (style.width, style.height) {
        (Extent::Auto | Extent::Hug, Extent::Px(h)) if ratio && !node.uses_width => {
            look.add("w wr");
            if !image || style.aspect > 0.0 {
                let mut frame = style.border.top + style.border.bottom;
                if kind != NodeKind::Scroll {
                    frame += style.pad.top + style.pad.bottom;
                }
                let h = h
                    .min(style.max_height.length())
                    .max(style.min_height.length())
                    .max(frame);
                if drawing {
                    look.set("width", format_args!("{}px", h - frame_y + frame_x));
                } else {
                    look.set("width", format_args!("calc({h}px * {aspect})"));
                }
            } else if !style.min_width.length().is_nan() && in_cell {
                look.set("width", "max-content");
            }
        }
        (Extent::Auto | Extent::Hug, _) if icon => {
            look.add("w");
            look.set("width", format_args!("{}px", node.picture.width + frame_x));
        }
        (Extent::Auto | Extent::Hug, _) if covers => look.add("fx"),
        (Extent::Auto, _) if inside.fills_x => look.add("fx"),
        (Extent::Auto, _) => {}
        (Extent::Hug, _) => look.add("hx"),
        (Extent::Px(v), _) => {
            look.add("w");
            look.set("width", format_args!("{v}px"));
        }
        (Extent::Ratio(p), _) => {
            look.add("w");
            look.set("width", format_args!("{}%", p * 100.0));
        }
        (Extent::Fill(w), _) => {
            look.add("fx");
            look.set("--fx", w);
        }
    }

    // Height
    let icon_width = match style.width {
        Extent::Px(width) => Some(width),
        Extent::Auto | Extent::Hug => Some(node.picture.width + frame_x),
        _ => None,
    };
    match (style.height, icon_width) {
        (Extent::Auto | Extent::Hug, Some(width)) if icon && style.fill <= 0.0 => {
            look.add("h");
            let width = width
                .min(style.max_width.length())
                .max(style.min_width.length())
                .max(frame_x);
            if drawing {
                look.set("height", format_args!("{}px", width - frame_x + frame_y));
            } else {
                look.set("height", format_args!("calc({width}px / {aspect})"));
            }
        }
        _ => height(node, inside, &mut look),
    }
    if inside.cut_short {
        look.add("s");
    }
    let is_given = look.has_class("w") && style.fill <= 0.0;
    if kind == NodeKind::Text && !is_given && style.max_width.length().is_nan() {
        look.add("tx");
    }
    if let Some(line) = node.one_line {
        let least = (line + frame_y).min(style.max_height.length()).max(frame_y);
        look.set("--line", format_args!("{least}px"));
    }
    if style.fill > 0.0 {
        look.add("fl");
        look.set("--fl", style.fill);
    }

    // Limits
    if image || icon {
        look.add("pic");
    }
    if covers {
        look.add("cover");
    }
    if icon {
        look.add("icon");
        look.set("--icon", format_args!("{}px", node.picture.width));
    }
    for (name, limit) in [
        ("min-width", style.min_width.length()),
        ("min-height", style.min_height.length()),
        ("max-width", style.max_width.length()),
        ("max-height", style.max_height.length()),
    ] {
        if !limit.is_nan() {
            look.set(name, format_args!("{limit}px"));
        }
    }
    if parent == Some(NodeKind::Box) {
        let filled = style.fill > 0.0;
        for (is_set, name, limit) in [
            (
                others[0] && (filled || look.has_class("fx")),
                "--nx",
                style.min_width.length(),
            ),
            (
                others[0] && (filled || look.has_class("fx")),
                "--xx",
                style.max_width.length(),
            ),
            (
                others[1] && (filled || look.has_class("fy")),
                "--ny",
                style.min_height.length(),
            ),
            (
                others[1] && (filled || look.has_class("fy")),
                "--xy",
                style.max_height.length(),
            ),
        ] {
            if is_set && !limit.is_nan() {
                look.set(name, format_args!("{limit}px"));
            }
        }
    }

    if let (true, Extent::Px(h)) = (image && style.aspect <= 0.0, style.height) {
        let frame = style.pad.top + style.pad.bottom + style.border.top + style.border.bottom;
        if h.max(style.min_height.length()) <= frame {
            look.set("min-height", format_args!("{frame}px"));
        }
    }

    // Place in parent
    if let Some(align) = style.align_self {
        look.add("as");
        let mut y = y_word(align);
        if align == Align::Baseline {
            look.add("ab");
            if matches!(style.height, Extent::Ratio(_)) {
                y = "start";
            }
        }
        let mut x = x_word(align);
        if align == Align::Stretch {
            match kind {
                NodeKind::Canvas if !ratio => y = "stretch",
                NodeKind::Image | NodeKind::Icon => {
                    y = "start";
                    if own(style.width) && matches!(style.height, Extent::Px(_)) {
                        x = "start";
                    }
                    let ratio = image && style.aspect > 0.0;
                    if ratio && style.width == Extent::Auto && own(style.height) {
                        look.set("width", "auto");
                    }
                }
                _ => {}
            }
        }
        if matches!(align, Align::Start | Align::End) {
            look.add("am");
        }
        if is_upright(align) {
            look.add("ac");
        }
        // Nobody can scroll to what is before the start of the content.
        let in_scroll = parent == Some(NodeKind::Scroll);
        let within = |word| match word {
            "center" if in_scroll => "safe center",
            "end" if in_scroll => "safe end",
            _ => word,
        };
        look.set("--ax", within(x));
        look.set("--ay", within(y));
    }
    if style.column_span > 1 {
        look.add("sp");
        match style.column_span {
            u16::MAX => look.set("--col", "1 / -1"),
            n => look.set("--span", n),
        }
    }
    if style.row_span > 1 {
        look.set("grid-row", format_args!("span {}", style.row_span));
    }
    match style.sticky {
        Sticky::Off => {}
        Sticky::Top => look.add("kt"),
        Sticky::Bottom => look.add("kb"),
        Sticky::Start => look.add("ks"),
        Sticky::End => look.add("ke"),
    }

    // Space inside
    edges(&mut look.css, "border", "-width", style.border);
    if kind != NodeKind::Scroll {
        edges(&mut look.css, "padding", "", style.pad);
    }
    look
}

/// Says that what a view shows has no say in its width.
fn contain(look: &mut Look) {
    look.set("contain", "inline-size");
    look.set("contain-intrinsic-inline-size", 0);
}

/// A layer is laid out in the window, whatever it is written in, so its classes don't depend on the parent.
fn layer(node: &Node, inside: Facts, gaps: Size) -> Look {
    let style: &LayoutStyle = &node.style;
    let mut look = Look::new("m C L");
    if let Some(align) = style.align {
        look.set("align-items", x_word(align));
        doesnt_stretch(&mut look, align);
    }
    for (name, gap) in [("--gx", gaps.width), ("--gy", gaps.height)] {
        if gap > 0.0 {
            look.set(name, format_args!("{gap}px"));
        }
    }
    if node.uses_width {
        contain(&mut look);
    }
    match (style.width, style.height) {
        (width, Extent::Px(h)) if own(width) && style.aspect > 0.0 && !node.uses_width => {
            look.add("w");
            let frame = style.border.top + style.border.bottom + style.pad.top + style.pad.bottom;
            let h = h
                .min(style.max_height.length())
                .max(style.min_height.length())
                .max(frame);
            look.set("width", format_args!("calc({h}px * {})", style.aspect));
        }
        (Extent::Px(v), _) => {
            look.add("w");
            look.set("width", format_args!("{v}px"));
        }
        (Extent::Ratio(p), _) => {
            look.add("w");
            look.set("width", format_args!("calc(var(--aw) * {p})"));
        }
        (Extent::Fill(_), _) => look.add("lx"),
        (Extent::Auto, _) if inside.fills_x => look.add("lx"),
        _ => {}
    }
    let filled = style.fill > 0.0;
    match style.height {
        height if own(height) && style.aspect > 0.0 && !filled => {
            look.add("ratio");
            look.set("--ratio", style.aspect);
        }
        Extent::Px(v) => {
            look.add("h");
            look.set("height", format_args!("{v}px"));
        }
        Extent::Ratio(p) => {
            look.add("h");
            look.set("height", format_args!("calc(var(--ah) * {p})"));
        }
        height if height != Extent::Hug && inside.fills_y => look.add("ly"),
        Extent::Fill(_) => look.add("ly"),
        _ => {}
    }
    if filled {
        look.add("ly");
    }
    for (name, limit) in [
        ("min-width", style.min_width.length()),
        ("min-height", style.min_height.length()),
    ] {
        if !limit.is_nan() {
            look.set(name, format_args!("{limit}px"));
        }
    }
    for (name, gap, limit) in [
        ("max-width", "--gx", style.max_width.length()),
        ("max-height", "--gy", style.max_height.length()),
    ] {
        if !limit.is_nan() {
            look.set(name, format_args!("min(100% - var({gap}),{limit}px)"));
        }
    }
    edges(&mut look.css, "border", "-width", style.border);
    edges(&mut look.css, "padding", "", style.pad);
    look
}

/// Whether a place says nothing about the width in a `Grid`, where the child is stretched then.
fn is_upright(align: Align) -> bool {
    matches!(
        align,
        Align::Start | Align::Center | Align::End | Align::Baseline
    )
}

/// Entries of `columns` or `rows`.
fn tracks(list: &[Extent]) -> String {
    let entry = |e: &Extent| match e {
        Extent::Px(v) => format!("{v}px "),
        Extent::Fill(w) => format!("minmax(0,{w}fr) "),
        _ => "max-content ".to_string(),
    };
    list.iter().map(entry).collect()
}

/// Says so on a column, box or grid that doesn't stretch its children sideways.
fn doesnt_stretch(look: &mut Look, align: Align) {
    if x_word(align) != "stretch" {
        look.add("al");
    }
}

/// How a container places its children.
fn arranges(look: &mut Look, kind: NodeKind, style: &LayoutStyle) {
    let gap = style.gap;
    let line_gap = if style.line_gap.is_nan() {
        gap
    } else {
        style.line_gap
    };
    let align = style.align;
    match kind {
        NodeKind::Row | NodeKind::Flow => {
            look.add(if kind == NodeKind::Row { "R" } else { "R flow" });
            look.set("gap", format_args!("{line_gap}px {gap}px"));
            if let Some(align) = align {
                look.set("align-items", y_word(align));
                match align {
                    Align::Baseline => look.add("bl"),
                    Align::Stretch => look.add("str"),
                    _ => {}
                }
            }
            justify(&mut look.css, style.justify);
        }
        NodeKind::Column => {
            look.add("C");
            look.set("gap", format_args!("{gap}px"));
            if let Some(align) = align {
                look.set("align-items", x_word(align));
                doesnt_stretch(look, align);
            }
            justify(&mut look.css, style.justify);
        }
        NodeKind::Box => {
            look.add("B box");
            if let Some(align) = align {
                let baseline = align == Align::Baseline;
                look.set(
                    "align-items",
                    if baseline {
                        "start"
                    } else {
                        y_word_in_box(align)
                    },
                );
                look.set("justify-items", x_word(align));
                doesnt_stretch(look, align);
            }
        }
        NodeKind::Grid => {
            look.add("B grid");
            look.set("gap", format_args!("{line_gap}px {gap}px"));
            if let Some(align) = align {
                look.set("align-items", y_word(align));
                if is_upright(align) {
                    look.add("av");
                } else {
                    look.set("justify-items", x_word(align));
                    doesnt_stretch(look, align);
                }
                if align == Align::Baseline {
                    look.add("bl");
                }
            }
            if align.is_none_or(|a| a == Align::Stretch) {
                look.set("align-content", "stretch");
            }
            let columns = match &style.columns {
                Tracks::Count(n) => {
                    look.add(&format!("c{n}"));
                    format!("repeat({n},minmax(0,1fr))")
                }
                Tracks::Fit { least, most, fills } => {
                    look.add("fit");
                    let word = if *fills { "auto-fit" } else { "auto-fill" };
                    let mut low = format!("min({least}px,100%)");
                    if *most != Tracks::NO_LIMIT {
                        low = format!("max({low},(100% + {gap}px)/{most}.5 - {gap}px)");
                    }
                    format!("repeat({word},minmax({low},1fr))")
                }
                Tracks::List(list) => {
                    look.add(&format!("c{}", list.len()));
                    tracks(list)
                }
            };
            look.set("grid-template-columns", columns);
            if let Some(rows) = &style.rows {
                look.set("grid-template-rows", tracks(rows));
            }
        }
        _ => {}
    }
}

/// Whether a picture or canvas has a height that comes from its cell in a grid, but isn't just that of the cell. Then it is two elements.
fn asks_cell(arena: &Arena, node: &Node) -> bool {
    let style = &node.style;
    let parent = node.parent.map(|p| &arena.nodes[p as usize]);
    let Some(grid) = parent.filter(|p| p.kind == Some(NodeKind::Grid)) else {
        return false;
    };
    let filled = style.fill > 0.0 || matches!(style.height, Extent::Fill(_));
    // Only a row that is written out can be lower than what stands in it.
    let least = style.pad.top + style.pad.bottom + style.border.top + style.border.bottom;
    let can_be_higher =
        grid.style.rows.is_some() && (least > 0.0 || !style.min_height.length().is_nan());
    (filled && (!style.max_height.length().is_nan() || can_be_higher))
        || (style.fill <= 0.0 && matches!(style.height, Extent::Ratio(_)))
}

/// Whether the height of an icon is a length. Otherwise it is two elements.
fn has_plain_height(style: &LayoutStyle) -> bool {
    let known = own(style.width) || matches!(style.width, Extent::Px(_));
    style.fill <= 0.0 && (matches!(style.height, Extent::Px(_)) || (own(style.height) && known))
}

/// Browsers derive the number of columns that fit from such limits while they measure, whatever the width becomes.
fn has_width_limits(style: &LayoutStyle) -> bool {
    let set = |limit: f32| !limit.is_nan();
    set(style.min_width.length())
        || set(style.max_width.length())
        || (style.aspect > 0.0
            && (set(style.min_height.length()) || set(style.max_height.length())))
}

/// Whether a view in a scroll, or in a row, column or flow in it, has a height that a browser only finds when the height of the scroll is
/// known. `main` is the main axis of its parent, and `direct` says that this is the scroll.
fn asks_height(arena: &Arena, id: u32, main: char, direct: bool) -> bool {
    let node = &arena.nodes[id as usize];
    let style = &node.style;
    let filled = style.fill > 0.0 && main != 'x';
    if matches!(style.height, Extent::Ratio(_)) && !filled {
        return true;
    }
    let children = || node.children.iter().copied();
    if direct && child_facts(node, facts(arena, id), main).fills_y {
        // Its least height isn't that of its content.
        let is_loose = |node: &Node| {
            !node.style.min_height.length().is_nan() || node.kind == Some(NodeKind::Icon)
        };
        let is_box = node.kind == Some(NodeKind::Box);
        if is_loose(node) || (is_box && children().any(|c| is_loose(&arena.nodes[c as usize]))) {
            return true;
        }
    }
    let given = !filled && (matches!(style.height, Extent::Px(_)) || has_ratio(node));
    !given && asks_inside(arena, id)
}

/// Whether the same holds for something in a row, column or flow, which has no height of its own.
fn asks_inside(arena: &Arena, id: u32) -> bool {
    let node = &arena.nodes[id as usize];
    let children = || node.children.iter().copied();
    match node.kind {
        Some(NodeKind::Column) => {
            // Shares of what is left differ from shares of everything, unless one view gets all of it.
            let weights = children().filter_map(|c| weight_y(arena, c));
            weights.clone().count() > 1
                || weights.clone().any(|w| w < 1.0)
                || children().any(|c| asks_height(arena, c, 'y', false))
        }
        Some(NodeKind::Row | NodeKind::Flow) => {
            children().any(|c| asks_height(arena, c, 'x', false))
        }
        _ => false,
    }
}

/// The weight with which a view fills the height of a column.
fn weight_y(arena: &Arena, id: u32) -> Option<f32> {
    let node = &arena.nodes[id as usize];
    if !child_facts(node, facts(arena, id), 'y').fills_y {
        None
    } else if node.style.fill > 0.0 {
        Some(node.style.fill)
    } else if let Extent::Fill(weight) = node.style.height {
        Some(weight)
    } else {
        Some(1.0)
    }
}

/// The same for a direct child of a scroll that scrolls sideways, and its width.
fn asks_width(arena: &Arena, id: u32, main: char) -> bool {
    let node = &arena.nodes[id as usize];
    let style = &node.style;
    (matches!(style.width, Extent::Ratio(_)) && !(style.fill > 0.0 && main == 'x'))
        || (child_facts(node, facts(arena, id), main).fills_x && !style.min_width.length().is_nan())
}

/// A scroll is up to three elements: the view, what scrolls, and the container of the children.
fn scroll(arena: &Arena, id: u32, mut look: Look, html: &mut String, gaps: Size) {
    let node = &arena.nodes[id as usize];
    let style = &node.style;
    let children = &node.children;
    let mut fills_y = false;
    for &child in children {
        fills_y |= child_facts(&arena.nodes[child as usize], facts(arena, child), 'y').fills_y;
    }
    let by_height = || children.iter().any(|&c| asks_height(arena, c, 'y', true));
    let by_width = || {
        children
            .iter()
            .any(|&c| asks_width(arena, c, main_axis(node)))
    };
    let (scroller, inner, one) = match style.axis {
        Axis::Vertical => ("Sy", "C Y", by_height()),
        Axis::Horizontal => ("Sx", "R X", by_width()),
        Axis::Both => (
            "Sy Sb",
            "C Y Z",
            children.len() > 1
                || by_height()
                || by_width()
                || children.iter().any(|&c| {
                    let child = &arena.nodes[c as usize].style;
                    child.align_self.is_some() || !child.min_width.length().is_nan()
                }),
        ),
    };
    let mut container = Look::new(inner);
    edges(&mut container.css, "padding", "", style.pad);
    // Two elements are enough where the least size of the view doesn't come from its content in another way.
    let parent = node.parent.and_then(|p| arena.nodes[p as usize].kind);
    // Three are right everywhere, so some scrolls have them although two would do.
    let short = !one
        && !style.clip
        && !id.is_multiple_of(4)
        && style.axis == Axis::Vertical
        && !children.is_empty()
        && style.sticky == Sticky::Off
        && (style.min_height.length().is_nan() || !fills_y)
        && match parent {
            None | Some(NodeKind::Column | NodeKind::Layer) => true,
            Some(NodeKind::Row | NodeKind::Flow) => style.max_width.length().is_nan(),
            _ => false,
        };
    if one {
        // Views stick to the edge itself, not to the padding.
        container.add(scroller);
        for (name, pad, axis) in [
            ("--kt", style.pad.top, Axis::Horizontal),
            ("--kb", style.pad.bottom, Axis::Horizontal),
            ("--ks", style.pad.start, Axis::Vertical),
            ("--ke", style.pad.end, Axis::Vertical),
        ] {
            if pad > 0.0 && style.axis != axis {
                container.set(name, format_args!("-{pad}px"));
            }
        }
    } else {
        container.add("m");
        if fills_y && style.axis != Axis::Horizontal {
            container.add("fy");
        }
    }
    if short {
        look.add(scroller);
    } else {
        look.add("scroll");
        if style.axis != Axis::Vertical || style.clip {
            look.add("cut");
        }
    }
    *html += &look.open("div", "");
    if !short && !one {
        *html += &Look::new(scroller).open("div", "");
    }
    // A `Column` that is everything in it can be the content itself.
    let only = !one
        && style.axis == Axis::Vertical
        && style.pad == Edges::ZERO
        && id.is_multiple_of(2)
        && is_plain_column(arena, children);
    if only {
        let mut column = String::new();
        element(arena, children[0], gaps, &mut column);
        *html += &column.replacen("class=\"m", "class=\"m Y", 1);
    } else {
        *html += &container.open("div", " data-in");
        for &child in children {
            let own_box =
                one && style.axis == Axis::Both && follows_wide(&arena.nodes[child as usize]);
            if own_box {
                *html += "<div class=\"C Z\">";
            }
            element(arena, child, gaps, html);
            if own_box {
                *html += "</div>";
            }
        }
        *html += "</div>";
    }
    *html += if short || one {
        "</div>"
    } else {
        "</div></div>"
    };
}

/// Whether the height of a view follows from a width that may be larger than the visible part of a scroll.
fn follows_wide(node: &Node) -> bool {
    let style = &node.style;
    let icon = node.kind == Some(NodeKind::Icon);
    has_ratio(node)
        && !icon
        && own(style.height)
        && style.fill <= 0.0
        && matches!(style.width, Extent::Auto | Extent::Hug | Extent::Fill(_))
        && style.align_self.is_none()
        && style.min_width.length().is_nan()
        && style.sticky == Sticky::Off
}

/// Whether there is only one view, a `Column` that is as wide as what it is in and as high as its content or that.
fn is_plain_column(arena: &Arena, children: &[u32]) -> bool {
    let [child] = children else {
        return false;
    };
    let node = &arena.nodes[*child as usize];
    let style = &node.style;
    let limits = [
        style.min_width.length(),
        style.max_width.length(),
        style.min_height.length(),
        style.max_height.length(),
    ];
    let filled = style.fill > 0.0;
    node.kind == Some(NodeKind::Column)
        && matches!(style.width, Extent::Auto | Extent::Fill(_))
        && match style.height {
            Extent::Px(_) | Extent::Ratio(_) => false,
            Extent::Fill(weight) => weight >= 1.0,
            _ => true,
        }
        && !filled
        && !style.clip
        && style.aspect <= 0.0
        && style.align_self.is_none()
        && style.sticky == Sticky::Off
        && limits.iter().all(|limit| limit.is_nan())
        && !node
            .children
            .iter()
            .any(|&c| asks_height(arena, c, 'y', true))
}

/// `gaps` is what a layer leaves free at the edges of the window.
fn element(arena: &Arena, id: u32, gaps: Size, html: &mut String) {
    let node = &arena.nodes[id as usize];
    let style = &node.style;
    let kind = node.kind.unwrap_or(NodeKind::Box);
    let inside = facts(arena, id);
    let mut look = if kind == NodeKind::Layer {
        layer(node, inside, gaps)
    } else {
        let parent = node.parent.map(|p| &arena.nodes[p as usize]);
        let others = parent.map_or([false; 2], |parent| others(arena, parent));
        outside(node, parent.and_then(|p| p.kind), others, inside)
    };
    for (told, class) in others(arena, node).into_iter().zip(["ox", "oy"]) {
        if told {
            look.add(class);
        }
    }
    // Some views are two elements: the outer one has the size, the inner one the children.
    let mut inner = None;
    match kind {
        NodeKind::Image | NodeKind::Canvas if asks_cell(arena, node) => {
            look.add("rel");
            *html += &look.open("div", "");
            *html += &if kind == NodeKind::Image {
                format!("<img class=\"over\"{}></div>", source(node.picture))
            } else {
                "<canvas class=\"over\"></canvas></div>".to_string()
            };
            return;
        }
        NodeKind::Image => {
            *html += &look.open("img", &source(node.picture));
            return;
        }
        NodeKind::Icon if has_plain_height(style) => {
            *html += &look.open("svg", " viewBox=\"0 0 24 24\"");
            *html += "</svg>";
            return;
        }
        NodeKind::Icon => {
            look.add("rel");
            let main = node
                .parent
                .map_or('y', |p| main_axis(&arena.nodes[p as usize]));
            let filled_y = style.fill > 0.0 && main != 'x';
            if own(style.height) && !filled_y {
                look.add("by");
                let aspect = if style.aspect > 0.0 {
                    style.aspect
                } else {
                    1.0
                };
                let (pad, border) = (style.pad, style.border);
                let x = pad.start + pad.end + border.start + border.end;
                let y = pad.top + pad.bottom + border.top + border.bottom;
                // Limits of the height count for the natural width too.
                let limited = |h: f32| {
                    h.min(style.max_height.length())
                        .max(style.min_height.length())
                        .max(y)
                };
                if style.aspect > 0.0 {
                    look.set(
                        "--by",
                        format_args!("calc((100% + {x}px) / {aspect} - {y}px)"),
                    );
                    let natural = limited((node.picture.width + x) / aspect);
                    look.set(
                        "--icon",
                        format_args!("{}px", (natural * aspect - x).max(0.0)),
                    );
                } else {
                    // The drawing is as high as it is wide.
                    look.set("--by", "100%");
                    let natural = limited(node.picture.width + y) - y;
                    look.set("--icon", format_args!("{natural}px"));
                }
            }
            // An icon that fills a row gives way, unless a limit in px takes the place of the one in percent.
            let fills_row =
                main == 'x' && (style.fill > 0.0 || matches!(style.width, Extent::Fill(_)));
            if fills_row && !style.max_width.length().is_nan() {
                look.set("--least", "var(--icon)");
            }
            *html += &look.open("div", "");
            *html += "<svg class=\"over\" viewBox=\"0 0 24 24\"></svg></div>";
            return;
        }
        NodeKind::Scroll => {
            scroll(arena, id, look, html, gaps);
            return;
        }
        NodeKind::Canvas if style.aspect <= 0.0 => {
            *html += &look.open("canvas", "");
            *html += "</canvas>";
            return;
        }
        NodeKind::Grid
            if matches!(style.columns, Tracks::Fit { .. }) && has_width_limits(style) =>
        {
            look.add(if clips(node) { "cl" } else { "limit" });
            let mut grid = Look::default();
            arranges(&mut grid, kind, style);
            inner = Some(grid);
        }
        NodeKind::TextInput => look.add("cut area"),
        NodeKind::Canvas => look.add("rel"),
        NodeKind::Text if node.words.cut || clips(node) => look.add("cut"),
        NodeKind::Row | NodeKind::Column | NodeKind::Flow | NodeKind::Grid if clips(node) => {
            look.add("cl");
            let mut container = Look::default();
            arranges(&mut container, kind, style);
            inner = Some(container);
        }
        NodeKind::Box if clips(node) => {
            arranges(&mut look, kind, style);
            look.add("cl");
        }
        _ => arranges(&mut look, kind, style),
    }
    *html += &look.open("div", "");
    if let Some(inner) = &inner {
        *html += &inner.open("div", "");
    }
    match kind {
        NodeKind::Text if node.words.cut => {
            // The two kinds of `overflow` have the same sizes.
            let class = if id.is_multiple_of(2) { "ell" } else { "clip" };
            *html += &Look::new(class).open("div", "");
            words(html, &node.words);
            *html += "</div>";
        }
        NodeKind::Text if clips(node) => {
            *html += "<div>";
            words(html, &node.words);
            *html += "</div>";
        }
        NodeKind::Text => words(html, &node.words),
        NodeKind::Canvas => *html += "<canvas class=\"over\"></canvas>",
        NodeKind::TextInput => {
            let pad = style.pad;
            let mut input = Look::default();
            let around = Edges {
                top: -pad.top,
                bottom: -pad.bottom,
                start: -pad.start,
                end: -pad.end,
            };
            edges(&mut input.css, "margin", "", around);
            if node.one_line.is_some() {
                *html += &input.open("textarea", " rows=1");
                *html += &vec!["a"; node.words.widths.len()].join("\n");
                *html += "</textarea>";
            } else {
                *html += &input.open("input", "");
            }
        }
        _ => {
            for &child in &node.children {
                element(arena, child, gaps, html);
            }
        }
    }
    if inner.is_some() {
        *html += "</div>";
    }
    *html += "</div>";
}

/// Everything in a window as it is seen, with some scrolls scrolled.
struct Seen<'a> {
    arena: &'a Arena,
    rtl: bool,
    /// How far each scroll is scrolled.
    scrolled: Vec<Point>,
    /// Boxes of all views in document order, relative to the window or, for a layer, to itself.
    boxes: String,
    /// How far the scrolls are scrolled, in document order.
    scrolls: String,
}

impl Seen<'_> {
    /// `around` is the nearest scroll.
    fn add(&mut self, id: u32, x: f32, y: f32, around: Option<u32>) {
        let node = &self.arena.nodes[id as usize];
        let rect = self.arena.rect(id);
        let (mut x, mut y) = (x + rect.x, y + rect.y);
        if let Some(scroll) = around {
            let shift = sticky_shift(self.arena, id, self.scrolled[scroll as usize], self.rtl);
            x += shift.x;
            y += shift.y;
        }
        let _ = write!(self.boxes, "{x},{y},{},{},", rect.width, rect.height);
        let mut around = around;
        if node.kind == Some(NodeKind::Scroll) {
            let at = self.scrolled[id as usize];
            let _ = write!(self.scrolls, "{},{},", at.x, at.y);
            x -= at.x;
            y -= at.y;
            around = Some(id);
        }
        for &child in &node.children {
            self.add(child, x, y, around);
        }
    }
}

/// Whole pixels, because Chromium scrolls by those. Its steps of 1/64 px can put the end a little earlier, and so the last whole pixel out of
/// reach: positions stay a tenth of a pixel away from the end.
fn random_scroll(arena: &Arena, id: u32, rng: &mut Rng, rtl: bool) -> Point {
    let (rect, border) = (arena.rect(id), arena.nodes[id as usize].style.border);
    let content = content_size(arena, id);
    let width = (content.width - (rect.width - border.start - border.end) - 0.1).max(0.0);
    let height = (content.height - (rect.height - border.top - border.bottom) - 0.1).max(0.0);
    let part = rng.pick(&[0.0, 0.25, 0.5, 1.0]);
    let x = (width * part).floor();
    Point::new(if rtl { -x } else { x }, (height * part).floor())
}

/// Whether a scroll is as small as its padding, across and down. A browser keeps room for the padding however small the scroll is, so it scrolls a
/// little less far. It doesn't scroll at all if nothing shows.
fn is_cramped(arena: &Arena, id: u32) -> [bool; 2] {
    let (rect, style) = (arena.rect(id), &arena.nodes[id as usize].style);
    let (pad, border) = (style.pad, style.border);
    [
        rect.width <= pad.start + pad.end + border.start + border.end,
        rect.height <= pad.top + pad.bottom + border.top + border.bottom,
    ]
}

/// Whether something around a view lines up baselines. In a browser that of a scroll is never below its lower edge.
fn lines_up(arena: &Arena, mut id: u32) -> bool {
    loop {
        let node = &arena.nodes[id as usize];
        let parent = node
            .parent
            .map(|p| (p, arena.nodes[p as usize].style.align));
        if node.style.align_self == Some(Align::Baseline) {
            return true;
        }
        match parent {
            Some((_, Some(Align::Baseline))) => return true,
            Some((parent, _)) => id = parent,
            None => return false,
        }
    }
}

/// How far a view and everything that sticks out of it reach: to the left, to the right and down.
fn reach(arena: &Arena, id: u32, x: f32, y: f32) -> [f32; 3] {
    let node = &arena.nodes[id as usize];
    let rect = arena.rect(id);
    let (x, y) = (x + rect.x, y + rect.y);
    let mut far = [x, x + rect.width, y + rect.height];
    let mut add = |to: [f32; 3]| far = [far[0].min(to[0]), far[1].max(to[1]), far[2].max(to[2])];
    match node.kind {
        Some(NodeKind::Scroll | NodeKind::TextInput | NodeKind::Image | NodeKind::Icon) => {}
        Some(NodeKind::Text) => {
            let (pad, border) = (node.style.pad, node.style.border);
            let lead = pad.start + border.start;
            let top = pad.top + border.top;
            let width = (rect.width - lead - pad.end - border.end).max(0.0);
            let lines = node.words.lines(width);
            let wide = lead + node.words.widths().least;
            let right = x + rect.width;
            add([right - wide, x + wide, y + top + lines.height]);
        }
        _ => {
            for &child in &node.children {
                add(reach(arena, child, x, y));
            }
        }
    }
    far
}

/// A browser also scrolls to what sticks out of the views in a scroll. That never happens in a program without layout errors.
fn has_more(arena: &Arena, id: u32) -> bool {
    arena.nodes[id as usize].children.iter().any(|&child| {
        let rect = arena.rect(child);
        let far = reach(arena, child, 0.0, 0.0);
        far[0] < rect.x - 0.5 || far[1] > rect.right() + 0.5 || far[2] > rect.bottom() + 0.5
    })
}

/// Makes some views inside scrolls stick, also inside of others that do.
fn add_sticky(arena: &mut Arena, rng: &mut Rng) {
    let mut in_scroll: Vec<bool> = Vec::new();
    for id in 0..arena.nodes.len() {
        let parent = arena.nodes[id].parent.map(|p| p as usize);
        let inside =
            parent.is_some_and(|p| in_scroll[p] || arena.nodes[p].kind == Some(NodeKind::Scroll));
        if inside && rng.chance(30) {
            arena.nodes[id].style.sticky = rng.pick(&[
                Sticky::Top,
                Sticky::Top,
                Sticky::Bottom,
                Sticky::Start,
                Sticky::End,
            ]);
        }
        in_scroll.push(inside);
    }
}

fn style_sheet() -> &'static str {
    let from = DOCUMENT
        .split_once("## Stylesheet")
        .and_then(|(_, rest)| rest.split_once("```css\n"))
        .and_then(|(_, rest)| rest.split_once("```"));
    from.map_or("", |(css, _)| css)
}

/// A tree whose root is sometimes a layer.
fn tree(seed: u64, grids: bool) -> Arena {
    let choices = Choices {
        depth: 6,
        nodes: 60,
        programs: false,
        layers: false,
        grids,
    };
    let mut arena = common::random_tree_by_size(seed, choices);
    if seed % 2 == 1 {
        add_sticky(&mut arena, &mut Rng(!seed));
    }
    if seed % 8 == 7 {
        let root = &mut arena.nodes[0];
        if matches!(root.kind, Some(NodeKind::Column)) {
            root.kind = Some(NodeKind::Layer);
            root.style.align_self = None;
            root.style.beside = seed % 16 == 7;
        }
    }
    for node in &mut arena.nodes {
        // CSS has nothing like it for the height alone. A picture as the root view of a component stands in an element of its own.
        node.uses_height = false;
        if matches!(node.kind, Some(NodeKind::Image | NodeKind::Icon)) {
            node.uses_width = false;
        }
    }
    for id in 0..arena.nodes.len() as u32 {
        // Where a height in % or a weight depends on it, a view that cuts is one element, and views further out count the least width of its content.
        let depends = asks_inside(&arena, id);
        let node = &mut arena.nodes[id as usize];
        // Without children it would stand on the inner edge of its padding, and it has nothing to cut.
        let is_empty = node.children.is_empty() && node.kind != Some(NodeKind::Text);
        if depends || is_empty {
            node.style.clip = false;
        }
        // Lines that end where the text says so, because its letters have no width here.
        if node.one_line.is_some() {
            node.words.widths = vec![1e5; node.words.widths.len().max(1)];
            node.words.height = 20.0;
            node.words.ascent = 10.0;
            node.one_line = Some(20.0);
        }
    }
    arena
}

/// Whether a text with a `max_width` sticks out of its place, because a word is longer. CSS can't say that without changing how wide the text is by
/// nature.
fn word_sticks_out(arena: &Arena) -> bool {
    arena.nodes.iter().enumerate().any(|(id, node)| {
        let style = &node.style;
        let frame = style.pad.start + style.pad.end + style.border.start + style.border.end;
        node.kind == Some(NodeKind::Text)
            && !style.max_width.length().is_nan()
            && own(style.width)
            && node.parent.is_some_and(|parent| {
                let parent = &arena.nodes[parent as usize];
                !matches!(parent.kind, Some(NodeKind::Row | NodeKind::Flow))
            })
            && node.words.widths().least + frame > arena.rect(id as u32).width + 0.5
    })
}

/// The size of an `Icon` in px is that of its drawing. In a page it is that of the whole box, like for everything else.
fn with_frames(arena: &Arena) -> Arena {
    let mut arena = arena.clone();
    for node in &mut arena.nodes {
        if node.kind == Some(NodeKind::Icon) {
            let style = &mut node.style;
            let (pad, border) = (style.pad, style.border);
            if let Extent::Px(width) = &mut style.width {
                *width += pad.start + pad.end + border.start + border.end;
            }
            if let Extent::Px(height) = &mut style.height {
                *height += pad.top + pad.bottom + border.top + border.bottom;
            }
        }
    }
    arena
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [directory, first, count, rest @ ..] = args.as_slice() else {
        eprintln!("usage: css_pages <directory> <first seed> <trees> [trees per page] [grids]");
        std::process::exit(2);
    };
    let first: u64 = first.parse().expect("first seed is a number");
    let count: u64 = count.parse().expect("number of trees is a number");
    let per_page: u64 = rest
        .first()
        .map_or(100, |n| n.parse().expect("trees per page is a number"));
    let grids = rest.get(1).is_some_and(|word| word == "grids");

    let mut page = first;
    while page < first + count {
        let end = (page + per_page).min(first + count);
        let mut html = String::from("<!doctype html><meta charset=utf-8><style>\n");
        html += "@layer{";
        html += style_sheet();
        html += "}\n";
        // Text is made of boxes of a known size, so that the comparison doesn't depend on fonts.
        html += "body{margin:0;font-size:0;line-height:0;word-spacing:4px}\n.window{position:absolute;left:0;top:0}\n";
        html += ".window i{display:inline-block}\n.window .L{position:absolute;inset-inline-start:60px;inset-block-start:30px}\n";
        html += "input,textarea{height:20px;font-size:0;line-height:20px}\ntextarea{height:auto;resize:none}\n";
        html += "</style>\n";
        let mut expected = String::from("[");
        for seed in page..end {
            let arena = tree(seed, grids);
            let mut rng = Rng(seed ^ 0x5eed);
            let rtl = rng.chance(25);
            let is_layer = arena.nodes[0].kind == Some(NodeKind::Layer);
            let mut gaps = Size::default();
            if is_layer {
                gaps = Size::new(rng.pick(&[0.0, 8.0, 48.0]), rng.pick(&[0.0, 8.0, 48.0]));
            }
            let _ = write!(
                html,
                "<div class=\"window {}\" data-seed={seed}{}>",
                if is_layer {
                    rng.pick(&["C", "R bl", "B box", "B grid c3", "Sx", "C Sy Sb"])
                } else {
                    "C"
                },
                if rtl { " dir=rtl" } else { "" }
            );
            element(&with_frames(&arena), 0, gaps, &mut html);
            html += "</div>\n";
            let _ = write!(expected, "{{\"seed\":{seed},\"windows\":[");
            let mut layout = Layout::new();
            for i in 0..3 {
                let window = Size::new(
                    rng.pick(&[80.0, 150.0, 240.0, 333.0, 480.0, 750.0, 1200.0]),
                    rng.pick(&[60.0, 200.0, 401.0, 800.0]),
                );
                // The second and third size go through the incremental path.
                let room = Size::new(window.width - gaps.width, window.height - gaps.height);
                layout.update(&arena, &[0], room, rtl);
                let mut seen = Seen {
                    arena: &arena,
                    rtl,
                    scrolled: vec![Point::default(); arena.nodes.len()],
                    boxes: String::new(),
                    scrolls: String::new(),
                };
                let (mut skip, mut lower) = (false, false);
                for id in 0..arena.nodes.len() as u32 {
                    if arena.nodes[id as usize].kind == Some(NodeKind::Scroll) {
                        seen.scrolled[id as usize] = random_scroll(&arena, id, &mut rng, rtl);
                        let [narrow, low] = is_cramped(&arena, id);
                        skip |= narrow || low || has_more(&arena, id);
                        lower |= low && lines_up(&arena, id);
                    }
                }
                if skip {
                    seen.scrolled.fill(Point::default());
                }
                // A view that sticks may move even where nothing is scrolled.
                skip &= arena.nodes.iter().any(|n| n.style.sticky != Sticky::Off);
                skip |= lower || word_sticks_out(&arena);
                seen.add(0, 0.0, 0.0, None);
                let _ = write!(
                    expected,
                    "{}{{\"skip\":{skip},\"width\":{},\"height\":{},\"boxes\":[{}],\"scrolls\":[{}]}}",
                    if i > 0 { "," } else { "" },
                    window.width,
                    window.height,
                    seen.boxes.trim_end_matches(','),
                    seen.scrolls.trim_end_matches(',')
                );
            }
            expected += "]}";
            if seed + 1 < end {
                expected.push(',');
            }
        }
        expected.push(']');
        let _ = writeln!(
            html,
            "<script type=\"application/json\" id=\"expected\">{expected}</script>"
        );
        let path = std::path::Path::new(directory).join(format!("trees-{page}.html"));
        if let Err(error) = std::fs::write(&path, html) {
            eprintln!("can't write {}: {error}", path.display());
            std::process::exit(1);
        }
        println!("{}", path.display());
        page = end;
    }
}
