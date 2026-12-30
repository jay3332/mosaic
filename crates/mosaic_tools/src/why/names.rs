//! What the names in a call stand for: `pad` is four properties of a node, and `pad_x` says two of them more exactly.

use mosaic_abi::PropId;

/// How exactly each name says what it means, the vaguest first. In one list, a more exact name wins, wherever it stands.
const NAMES: [&[&str]; 3] = [
    &["size", "pad", "radius", "border", "label"],
    &["pad_x", "pad_y", "border_x", "border_y"],
    &[
        "pad_top",
        "pad_end",
        "pad_bottom",
        "pad_start",
        "border_top",
        "border_end",
        "border_bottom",
        "border_start",
    ],
];

/// The limits of a size: each as a length, and as a part of what is around it. A program writes both with one name.
pub(super) const LIMITS: [[PropId; 2]; 4] = [
    [PropId::MinWidth, PropId::MinWidthSize],
    [PropId::MaxWidth, PropId::MaxWidthSize],
    [PropId::MinHeight, PropId::MinHeightSize],
    [PropId::MaxHeight, PropId::MaxHeightSize],
];

/// The properties that a name stands for. None for a name that no view has by itself.
pub(crate) fn props(name: &str) -> Vec<PropId> {
    use PropId as P;
    let edges = |edges: &[usize]| {
        let of = |edge: &usize| {
            [
                P::BORDER_WIDTHS[*edge],
                P::BORDER_STYLES[*edge],
                P::BORDER_COLORS[*edge],
            ]
        };
        edges.iter().flat_map(of).collect()
    };
    match name {
        "size" => vec![P::Width, P::Height],
        "pad" => vec![P::PadTop, P::PadEnd, P::PadBottom, P::PadStart],
        "pad_x" => vec![P::PadStart, P::PadEnd],
        "pad_y" => vec![P::PadTop, P::PadBottom],
        "radius" => vec![
            P::RadiusTopStart,
            P::RadiusTopEnd,
            P::RadiusBottomEnd,
            P::RadiusBottomStart,
        ],
        "border" => edges(&[0, 1, 2, 3]),
        "border_x" => edges(&[1, 3]),
        "border_y" => edges(&[0, 2]),
        "border_top" => edges(&[0]),
        "border_end" => edges(&[1]),
        "border_bottom" => edges(&[2]),
        "border_start" => edges(&[3]),
        "label" => vec![P::Label, P::Hidden],
        "selection" => vec![P::SelectionStart, P::SelectionEnd, P::CaretFirst],
        "min_width" => LIMITS[0].to_vec(),
        "max_width" => LIMITS[1].to_vec(),
        "min_height" => LIMITS[2].to_vec(),
        "max_height" => LIMITS[3].to_vec(),
        "offset_x" => vec![P::OffsetX, P::OffsetXPart],
        "offset_y" => vec![P::OffsetY, P::OffsetYPart],
        _ => PropId::from_name(name).into_iter().collect(),
    }
}

/// How exact a name is: a higher number wins.
pub(super) fn rank(name: &str) -> usize {
    NAMES
        .iter()
        .position(|names| names.contains(&name))
        .unwrap_or(1)
}

/// The names that stand for several properties, for whoever looks for a name.
pub(super) const VAGUE: &[&str] = NAMES[0];

/// The shortest name for a property together with those that are written with it: `pad` for `pad_top`.
pub(crate) fn family(prop: PropId) -> &'static str {
    let vague = NAMES[0]
        .iter()
        .copied()
        .filter(|name| !matches!(*name, "size" | "label"));
    vague
        .clone()
        .find(|name| props(name).contains(&prop))
        .unwrap_or(plain(prop))
}

/// The name that a program writes for a property. The length and the part of an offset have one, and so have those of a limit.
pub(crate) const fn plain(prop: PropId) -> &'static str {
    match prop {
        PropId::OffsetXPart => PropId::OffsetX.name(),
        PropId::OffsetYPart => PropId::OffsetY.name(),
        PropId::MinWidthSize => PropId::MinWidth.name(),
        PropId::MaxWidthSize => PropId::MaxWidth.name(),
        PropId::MinHeightSize => PropId::MinHeight.name(),
        PropId::MaxHeightSize => PropId::MaxHeight.name(),
        _ => prop.name(),
    }
}

/// One name for properties of one [`family`] that have the same reason: `pad`, `pad_x`, or `pad_top, pad_start`.
pub(crate) fn together(all: &[PropId]) -> String {
    let mut wanted: Vec<PropId> = all.to_vec();
    wanted.sort();
    let fits = |name: &&str| {
        let mut props = props(name);
        // The width stands for all of a border, and `label` says with one name whether there is one.
        props.retain(|prop| !name.starts_with("border") || PropId::BORDER_WIDTHS.contains(prop));
        props.retain(|prop| *prop != PropId::Hidden);
        props.sort();
        props == wanted
    };
    let mut names = NAMES
        .iter()
        .copied()
        .flatten()
        .copied()
        .filter(|name| *name != "size");
    if let Some(name) = names.find(fits) {
        return name.to_owned();
    }
    let each =
        all.iter().map(
            |prop| match PropId::BORDER_WIDTHS.iter().position(|width| width == prop) {
                Some(side) => ["border_top", "border_end", "border_bottom", "border_start"][side],
                None => plain(*prop),
            },
        );
    let mut each: Vec<_> = each.collect();
    each.dedup();
    each.join(", ")
}
