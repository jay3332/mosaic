//! Styles of layout trees as the IR has them.

use mosaic_abi::{Align, Extent, NodeKind, Overflow, PropId};
use mosaic_ir::builder::{boolean, float, int, make, string};
use mosaic_ir::style::{Constant, Style, StyleValue};
use mosaic_ir::{Const, Expr, ExprKind, Sides, TypeTable};
use mosaic_js::css::Static;
use mosaic_layout::{Edges, Tracks};

use super::trees::{Arena, Node, Words};

/// An enum case.
pub fn variant(case: u32, parts: Vec<Expr>) -> Expr {
    make(ExprKind::Variant(case, parts), TypeTable::VOID)
}

/// A struct.
pub fn structure(parts: Vec<Expr>) -> Expr {
    make(ExprKind::Struct(parts), TypeTable::VOID)
}

/// A list.
pub fn list(parts: Vec<Expr>) -> Expr {
    make(ExprKind::List(parts), TypeTable::VOID)
}

/// A constant for a property.
pub fn value(e: &Expr) -> StyleValue {
    StyleValue::Const(Constant::new(e).expect("a constant"))
}

/// An `Extent`.
pub fn extent(extent: Extent) -> Expr {
    let of = |case, value: f32| variant(case, vec![float(value.into())]);
    match extent {
        Extent::Auto => variant(0, vec![]),
        Extent::Hug => variant(1, vec![]),
        Extent::Fill(weight) => of(2, weight),
        Extent::Px(v) => of(3, v),
        Extent::Ratio(part) => of(4, part),
    }
}

/// `Tracks`
pub fn tracks(tracks: &Tracks) -> Expr {
    match tracks {
        Tracks::Count(n) => variant(0, vec![int(i32::from(*n))]),
        Tracks::Fit { least, most, fills } => {
            let most = if *most == Tracks::NO_LIMIT { 0 } else { *most };
            let parts = vec![float((*least).into()), int(i32::from(most))];
            variant(if *fills { 3 } else { 1 }, parts)
        }
        Tracks::List(all) => variant(2, vec![list(all.iter().map(|e| extent(*e)).collect())]),
    }
}

/// Four lengths.
fn edges(edges: Edges, props: [PropId; 4]) -> impl Iterator<Item = (PropId, Expr)> {
    let all = [edges.top, edges.end, edges.bottom, edges.start];
    props
        .into_iter()
        .zip(all)
        .filter(|(_, v)| *v > 0.0)
        .map(|(prop, v)| (prop, float(v.into())))
}

/// Everything that `node` has that isn't what it would have anyway, in the order of the properties.
pub fn values(node: &Node) -> Vec<(PropId, Expr)> {
    use PropId as P;
    let style = &node.style;
    let mut out = Vec::new();
    for (prop, size) in [(P::Width, style.width), (P::Height, style.height)] {
        if size != Extent::Auto {
            out.push((prop, extent(size)));
        }
    }
    let numbers = [
        (P::MinWidth, style.min_width.length()),
        (P::MaxWidth, style.max_width.length()),
        (P::MinHeight, style.min_height.length()),
        (P::MaxHeight, style.max_height.length()),
        (P::LineGap, style.line_gap),
    ];
    out.extend(
        numbers
            .into_iter()
            .filter(|(_, v)| !v.is_nan())
            .map(|(prop, v)| (prop, float(v.into()))),
    );
    // What isn't a length is written down twice, as the checker does it.
    let others = [
        (P::MinWidth, P::MinWidthSize, style.min_width),
        (P::MaxWidth, P::MaxWidthSize, style.max_width),
        (P::MinHeight, P::MinHeightSize, style.min_height),
        (P::MaxHeight, P::MaxHeightSize, style.max_height),
    ];
    for (number, size, limit) in others {
        let whole = match limit.as_part() {
            _ if limit.is_hug() => Extent::Hug,
            Some(part) => Extent::Ratio(part),
            None => continue,
        };
        out.push((number, float(f64::NAN)));
        out.push((size, extent(whole)));
    }
    let numbers = [
        (P::Fill, style.fill),
        (P::Aspect, style.aspect),
        (P::Gap, style.gap),
    ];
    out.extend(
        numbers
            .into_iter()
            .filter(|(_, v)| *v > 0.0)
            .map(|(prop, v)| (prop, float(v.into()))),
    );
    out.extend(edges(
        style.pad,
        [P::PadTop, P::PadEnd, P::PadBottom, P::PadStart],
    ));
    out.extend(edges(
        style.border,
        [P::BorderTop, P::BorderEnd, P::BorderBottom, P::BorderStart],
    ));
    for (prop, span) in [
        (P::ColumnSpan, style.column_span),
        (P::RowSpan, style.row_span),
    ] {
        if span == u16::MAX {
            out.push((prop, int(i32::MAX)));
        } else if span > 1 {
            out.push((prop, int(i32::from(span))));
        }
    }
    let align = |align: Align| variant(align as u32, vec![]);
    out.extend(style.align.map(|a| (P::Align, align(a))));
    out.extend(style.align_self.map(|a| (P::AlignSelf, align(a))));
    let cases = [
        (P::Justify, style.justify as u32),
        (P::Axis, style.axis as u32),
        (P::Sticky, style.sticky as u32),
    ];
    out.extend(
        cases
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(prop, n)| (prop, variant(n, vec![]))),
    );
    if style.clip {
        out.push((P::Clip, boolean(true)));
    }
    if node.one_line.is_some() {
        out.push((P::Multiline, boolean(true)));
    }
    match node.kind {
        Some(NodeKind::Grid) => {
            out.push((P::Columns, tracks(&style.columns)));
            if let Some(rows) = &style.rows {
                let rows = rows.iter().map(|e| extent(*e)).collect();
                out.push((P::Rows, variant(2, vec![list(rows)])));
            }
        }
        Some(NodeKind::Icon) => {
            let data = vec![string("x"), float(24.0), string(""), float(2.0)];
            out.push((P::Data, structure(data)));
        }
        Some(NodeKind::Text) if node.words.cut => {
            // The two have the same sizes.
            let is_even = node.words.widths.len().is_multiple_of(2);
            let how = if is_even {
                Overflow::Ellipsis
            } else {
                Overflow::Clip
            };
            out.push((P::Overflow, variant(how as u32, vec![])));
        }
        _ => {}
    }
    out.sort_by_key(|(prop, _)| *prop);
    out
}

/// What `node` says, to be read when its box is wrong.
pub fn said(node: &Node) -> String {
    let all = values(node);
    let all = all.iter().map(|(prop, e)| format!("{prop:?} {}", short(e)));
    all.collect::<Vec<_>>().join(", ")
}

fn short(e: &Expr) -> String {
    let all = |parts: &[Expr]| parts.iter().map(short).collect::<Vec<_>>().join(" ");
    match &e.kind {
        ExprKind::Variant(case, parts) => format!("#{case}({})", all(parts)),
        ExprKind::Struct(parts) | ExprKind::List(parts) => format!("[{}]", all(parts)),
        ExprKind::Const(Const::Float(v)) => v.to_string(),
        ExprKind::Const(Const::Int(v)) => v.to_string(),
        _ => "?".into(),
    }
}

/// A tree without the program that would make it. Each view has its kind in `data-v`.
pub fn tree(arena: &Arena, id: u32) -> Static {
    let node = &arena.nodes[id as usize];
    let kind = node.kind.unwrap_or(NodeKind::Box);
    let base = values(node)
        .iter()
        .map(|(prop, e)| (*prop, value(e)))
        .collect();
    Static {
        kind,
        style: Style {
            base,
            rules: Vec::new(),
        },
        attributes: match kind {
            // An icon is as large as a line of its font.
            NodeKind::Icon => {
                format!("data-v=Icon style=line-height:{}px", node.picture.width)
            }
            _ => format!("data-v={}", kind.name()),
        },
        content: content(node),
        children: node
            .children
            .iter()
            .map(|&child| tree(arena, child))
            .collect(),
        uses_size: Sides::default(),
    }
}

fn content(node: &Node) -> String {
    match node.kind {
        Some(NodeKind::Text) => words(&node.words),
        Some(NodeKind::Image) => {
            format!(
                "src=\"{}\"",
                picture(node.picture.width, node.picture.height)
            )
        }
        Some(NodeKind::Icon) => "viewBox=\"0 0 24 24\"".into(),
        Some(NodeKind::TextInput) if node.one_line.is_some() => {
            vec!["a"; node.words.widths.len()].join("\n")
        }
        _ => String::new(),
    }
}

/// Text made of boxes, so that the comparison doesn't depend on fonts.
fn words(words: &Words) -> String {
    let below = words.height - words.ascent;
    let word = |w: &f32| {
        format!(
            "<i style=\"width:{w}px;height:{}px;vertical-align:-{below}px\"></i>",
            words.height
        )
    };
    words.widths.iter().map(word).collect::<Vec<_>>().join(" ")
}

/// A GIF of this size with one pixel in it. Browsers don't agree about the natural size of an SVG file.
fn picture(width: f32, height: f32) -> String {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend((width as u16).to_le_bytes());
    bytes.extend((height as u16).to_le_bytes());
    bytes.extend([
        0x80, 0, 0, 0, 0, 0, 255, 255, 255, 0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0,
    ]);
    bytes.extend([2, 2, 0x44, 1, 0, 0x3b]);
    let escaped = bytes.iter().map(|byte| format!("%{byte:02x}"));
    format!("data:image/gif,{}", escaped.collect::<String>())
}
