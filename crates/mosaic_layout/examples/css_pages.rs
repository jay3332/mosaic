//! Writes pages that show random trees with the CSS of `docs/design/css-mapping.md`, together with the boxes this crate computes for them.
//! `tests/css/compare.js` opens the pages in a browser and compares.
//!
//! `cargo run -p mosaic_layout --example css_pages -- <directory> <first seed> <trees> [trees per page]`
//!
//! The style sheet is read out of the document, so the document is what is tested. The rest of the document (which classes a view gets) is
//! written out again here, without using the code of the crate.

use std::fmt::Write as _;

use mosaic_abi::{Align, Axis, Extent, Justify, NodeKind};
use mosaic_layout::{Edges, Layout, LayoutStyle, Size, Tracks};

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

/// What the child fills, and whether it holds a scroll, in a container with this main axis.
fn child_facts(node: &Node, inside: Facts, main: char) -> Facts {
    let style = &node.style;
    let own = |e: Extent| matches!(e, Extent::Auto | Extent::Hug);
    let filled_y = style.fill > 0.0 && main != 'x';
    let filled_x = style.fill > 0.0 && main != 'y';
    let given_y = filled_y || matches!(style.height, Extent::Fill(_) | Extent::Ratio(_));
    if node.kind == Some(NodeKind::Image) && given_y {
        let x = filled_x || own(style.width) || matches!(style.width, Extent::Fill(_));
        let y = filled_y || matches!(style.height, Extent::Fill(_));
        return Facts {
            fills_x: x && main == 'x',
            fills_y: y && main == 'y',
            holds_scroll: false,
        };
    }
    let height_px = matches!(style.height, Extent::Px(_));
    let by_ratio = has_ratio(node) && own(style.height) && !filled_y;
    Facts {
        fills_x: filled_x
            || matches!(style.width, Extent::Fill(_))
            || (style.width == Extent::Auto && inside.fills_x && !(has_ratio(node) && height_px)),
        fills_y: filled_y
            || matches!(style.height, Extent::Fill(_))
            || (style.height == Extent::Auto && inside.fills_y && !by_ratio),
        holds_scroll: inside.holds_scroll
            && !by_ratio
            && (filled_y || !matches!(style.height, Extent::Px(_) | Extent::Ratio(_))),
    }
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
    }
    match kind {
        NodeKind::Grid => Facts {
            fills_x: match &node.style.columns {
                Tracks::List(list) => list.iter().any(|e| matches!(e, Extent::Fill(_))),
                _ => true,
            },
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
        },
        _ => found,
    }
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
        Align::Stretch => "stretch",
        Align::Baseline => "first baseline",
        _ => "start",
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

fn picture(size: Size) -> String {
    format!(
        "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='{}' height='{}'/%3E",
        size.width, size.height
    )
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

/// Size, limits, place in the parent and space inside of one view.
fn outside(node: &Node, inside: Facts) -> Look {
    let style: &LayoutStyle = &node.style;
    let kind = node.kind.unwrap_or(NodeKind::Box);
    let mut look = Look::new("m");
    let image = kind == NodeKind::Image;
    let icon = kind == NodeKind::Icon;
    let ratio = has_ratio(node);
    // `aspect`, or that of an icon.
    let aspect = if style.aspect > 0.0 {
        style.aspect
    } else {
        1.0
    };

    // Width
    let covers = image && matches!(style.height, Extent::Fill(_) | Extent::Ratio(_));
    if style.width == Extent::Hug && !covers {
        look.add("hx");
    }
    match (style.width, style.height) {
        (Extent::Auto | Extent::Hug, Extent::Px(h)) if ratio => {
            look.add("w wr");
            if image && style.aspect <= 0.0 {
                look.set("width", "max-content");
            } else {
                let mut frame = style.border.top + style.border.bottom;
                if kind != NodeKind::Scroll {
                    frame += style.pad.top + style.pad.bottom;
                }
                let h = h.min(style.max_height).max(style.min_height).max(frame);
                look.set("width", format_args!("calc({h}px * {aspect})"));
            }
        }
        (Extent::Auto | Extent::Hug, _) if icon => {
            look.add("w");
            let inset = style.pad.start + style.pad.end + style.border.start + style.border.end;
            look.set("width", format_args!("{}px", node.picture.width + inset));
        }
        (Extent::Auto | Extent::Hug, _) if covers => look.add("fx"),
        (Extent::Auto, _) if inside.fills_x => look.add("fx"),
        (Extent::Auto | Extent::Hug, _) => {}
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
    match style.height {
        Extent::Auto | Extent::Hug if ratio => {
            look.add("hy");
            if style.aspect > 0.0 || icon {
                look.add("ratio");
                look.set("--ratio", aspect);
            }
        }
        Extent::Auto if inside.fills_y => look.add("fy"),
        Extent::Auto => {
            if inside.holds_scroll && style.align_self.is_none() && style.max_height.is_nan() {
                look.add("st");
            }
        }
        Extent::Hug => look.add("hy"),
        Extent::Px(v) => {
            look.add("h");
            look.set("height", format_args!("{v}px"));
            if image && style.aspect > 0.0 {
                look.add("ratio");
                look.set("--ratio", aspect);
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
    if inside.holds_scroll {
        look.add("s");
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
        ("min-width", style.min_width),
        ("min-height", style.min_height),
        ("max-width", style.max_width),
        ("max-height", style.max_height),
    ] {
        if limit.is_nan() {
            continue;
        }
        if kind == NodeKind::Layer && name.starts_with("max") {
            look.set(name, format_args!("min(100%,{limit}px)"));
        } else {
            look.set(name, format_args!("{limit}px"));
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
        look.set("--ax", x_word(align));
        look.set("--ay", y);
    }
    if style.column_span > 1 {
        look.add("sp");
        look.set("--span", style.column_span);
    }
    if style.row_span > 1 {
        look.set("grid-row", format_args!("span {}", style.row_span));
    }

    // Space inside
    edges(&mut look.css, "border", "-width", style.border);
    if kind != NodeKind::Scroll {
        edges(&mut look.css, "padding", "", style.pad);
    }
    look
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
                if align == Align::Baseline {
                    look.add("bl");
                }
            }
            justify(&mut look.css, style.justify);
        }
        NodeKind::Column => {
            look.add("C");
            look.set("gap", format_args!("{gap}px"));
            if let Some(align) = align {
                look.set("align-items", x_word(align));
            }
            justify(&mut look.css, style.justify);
        }
        NodeKind::Layer => look.add("C L"),
        NodeKind::Box => {
            look.add("B box");
            if let Some(align) = align {
                let baseline = align == Align::Baseline;
                look.set(
                    "align-items",
                    if baseline { "start" } else { y_word(align) },
                );
                look.set("justify-items", x_word(align));
            }
        }
        NodeKind::Grid => {
            look.add("B grid");
            look.set("gap", format_args!("{line_gap}px {gap}px"));
            if let Some(align) = align {
                look.set("align-items", y_word(align));
                look.set("justify-items", x_word(align));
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
                Tracks::Fit(v) => {
                    look.add("fit");
                    format!("repeat(auto-fill,minmax(min({v}px,100%),1fr))")
                }
                Tracks::List(list) => {
                    look.add(&format!("c{}", list.len()));
                    list.iter()
                        .map(|e| match e {
                            Extent::Px(v) => format!("{v}px "),
                            Extent::Fill(w) => format!("minmax(0,{w}fr) "),
                            _ => "max-content ".to_string(),
                        })
                        .collect()
                }
            };
            look.set("grid-template-columns", columns);
        }
        _ => {}
    }
}

/// Browsers derive the number of columns that fit from such limits while they measure, whatever the width becomes.
fn has_width_limits(style: &LayoutStyle) -> bool {
    let set = |limit: f32| !limit.is_nan();
    set(style.min_width)
        || set(style.max_width)
        || (style.aspect > 0.0 && (set(style.min_height) || set(style.max_height)))
}

fn element(arena: &Arena, id: u32, html: &mut String) {
    let node = &arena.nodes[id as usize];
    let style = &node.style;
    let kind = node.kind.unwrap_or(NodeKind::Box);
    let mut look = outside(node, facts(arena, id));
    // Some views are two elements: the outer one has the size, the inner one the children.
    let mut inner = None;
    match kind {
        NodeKind::Image => {
            let source = format!(" src=\"{}\"", picture(node.picture));
            *html += &look.open("img", &source);
            return;
        }
        NodeKind::Icon => {
            *html += &look.open("svg", " viewBox=\"0 0 24 24\"");
            *html += "</svg>";
            return;
        }
        NodeKind::Scroll => {
            look.add("scroll");
            let mut scroller = Look::new(match style.axis {
                Axis::Vertical => "C Sy",
                Axis::Horizontal => "R Sx",
                Axis::Both => "C Sy Sb",
            });
            if style.axis != Axis::Vertical {
                look.add("cut");
            }
            edges(&mut scroller.css, "padding", "", style.pad);
            inner = Some(scroller);
        }
        NodeKind::Grid if matches!(style.columns, Tracks::Fit(_)) && has_width_limits(style) => {
            look.add("limit");
            let mut grid = Look::default();
            arranges(&mut grid, kind, style);
            inner = Some(grid);
        }
        NodeKind::TextInput => look.add("cut"),
        NodeKind::Text if node.words.cut => look.add("cut"),
        _ => arranges(&mut look, kind, style),
    }
    *html += &look.open("div", "");
    if let Some(inner) = &inner {
        *html += &inner.open("div", "");
    }
    match kind {
        NodeKind::Text if node.words.cut => {
            *html += "<div class=\"cut-text\">";
            words(html, &node.words);
            *html += "</div>";
        }
        NodeKind::Text => words(html, &node.words),
        NodeKind::TextInput => *html += "<input class=\"edit\">",
        _ => {
            for &child in &node.children {
                element(arena, child, html);
            }
        }
    }
    if inner.is_some() {
        *html += "</div>";
    }
    *html += "</div>";
}

/// Boxes of all views in document order, relative to the window or, for a layer, to itself.
fn boxes(arena: &Arena, id: u32, x: f32, y: f32, out: &mut String) {
    let rect = arena.rect(id);
    let (x, y) = (x + rect.x, y + rect.y);
    let _ = write!(out, "{x},{y},{},{},", rect.width, rect.height);
    for &child in &arena.nodes[id as usize].children {
        boxes(arena, child, x, y, out);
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
fn tree(seed: u64) -> Arena {
    let choices = Choices {
        depth: 6,
        nodes: 60,
        programs: false,
        layers: false,
    };
    let mut arena = common::random_tree(seed, choices);
    if seed % 8 == 7 {
        let root = &mut arena.nodes[0];
        if matches!(root.kind, Some(NodeKind::Column)) {
            root.kind = Some(NodeKind::Layer);
            root.style.align_self = None;
        }
    }
    arena
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [directory, first, count, rest @ ..] = args.as_slice() else {
        eprintln!("usage: css_pages <directory> <first seed> <trees> [trees per page]");
        std::process::exit(2);
    };
    let first: u64 = first.parse().expect("first seed is a number");
    let count: u64 = count.parse().expect("number of trees is a number");
    let per_page: u64 = rest
        .first()
        .map_or(100, |n| n.parse().expect("trees per page is a number"));

    let mut page = first;
    while page < first + count {
        let end = (page + per_page).min(first + count);
        let mut html = String::from("<!doctype html><meta charset=utf-8><style>\n");
        html += style_sheet();
        // Text is made of boxes of a known size, so that the comparison doesn't depend on fonts.
        html += "body{margin:0;font-size:0;line-height:0;word-spacing:4px}\n.window{position:absolute;left:0;top:0}\n";
        html += ".window i{display:inline-block}\n.window .L{position:absolute}\n";
        html += ".cut-text{overflow:hidden;white-space:nowrap;text-overflow:ellipsis}\n";
        html += ".edit{width:160px;min-width:100%;max-width:100%;box-sizing:border-box;margin:0;border:0;padding:0;height:20px;font-size:0}\n";
        html += "</style>\n";
        let mut expected = String::from("[");
        for seed in page..end {
            let arena = tree(seed);
            let mut rng = Rng(seed ^ 0x5eed);
            let rtl = rng.chance(25);
            let _ = write!(
                html,
                "<div class=\"window C\" data-seed={seed}{}>",
                if rtl { " dir=rtl" } else { "" }
            );
            element(&arena, 0, &mut html);
            html += "</div>\n";
            let _ = write!(expected, "{{\"seed\":{seed},\"windows\":[");
            let mut layout = Layout::new();
            for i in 0..3 {
                let window = Size::new(
                    rng.pick(&[80.0, 150.0, 240.0, 333.0, 480.0, 750.0, 1200.0]),
                    rng.pick(&[60.0, 200.0, 401.0, 800.0]),
                );
                // The second and third size go through the incremental path.
                layout.update(&arena, &[0], window, rtl);
                let mut list = String::new();
                boxes(&arena, 0, 0.0, 0.0, &mut list);
                let _ = write!(
                    expected,
                    "{}{{\"width\":{},\"height\":{},\"boxes\":[{}]}}",
                    if i > 0 { "," } else { "" },
                    window.width,
                    window.height,
                    list.trim_end_matches(',')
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
