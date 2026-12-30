//! Prints random trees and the boxes this crate gives them, one JSON object per line.
//! `spec/model/check_layout.py` compares them with the layout chapter of the specification, which it has transcribed.
//!
//! `cargo run -p mosaic_layout --example trees -- <first seed> <count> [grids] [limits]`
//!
//! With `grids`, half of the containers are a `Grid`. With `limits`, some limits aren't lengths.

#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use mosaic_abi::{Axis, Extent};
use mosaic_layout::{Edges, Limit, Size, Tracks};
use std::fmt::Write;

fn num(v: f32) -> String {
    if v.is_nan() {
        "null".into()
    } else {
        format!("{v}")
    }
}
fn ext(e: Extent) -> String {
    match e {
        Extent::Auto => "[\"auto\"]".into(),
        Extent::Hug => "[\"hug\"]".into(),
        Extent::Fill(w) => format!("[\"fr\",{w}]"),
        Extent::Px(v) => format!("[\"px\",{v}]"),
        Extent::Ratio(p) => format!("[\"%\",{p}]"),
    }
}
/// A length is a number, and everything else looks as in `ext`.
fn lim(limit: Limit) -> String {
    match limit.as_part() {
        _ if limit.is_hug() => "[\"hug\"]".into(),
        Some(p) => format!("[\"%\",{p}]"),
        None => num(limit.length()),
    }
}
fn edges(e: Edges) -> String {
    format!("[{},{},{},{}]", e.top, e.end, e.bottom, e.start)
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<u64> = args[..2].iter().map(|s| s.parse().unwrap()).collect();
    let has = |word| args[2..].iter().any(|s| s == word);
    let (grids, parts) = (has("grids"), has("limits"));
    for seed in a[0]..a[0] + a[1] {
        let mut arena = random_tree_by_size(
            seed,
            Choices {
                depth: 6,
                nodes: 40,
                programs: true,
                layers: false,
                grids,
            },
        );
        if parts {
            add_parts(&mut arena, seed);
        }
        let mut r = Rng(seed ^ 77);
        let window = Size::new(r.from(50, 900), r.from(50, 700));
        let rtl = r.chance(30);
        arena.layout(0, window, rtl);
        let mut out = format!(
            "{{\"seed\":{seed},\"window\":[{},{}],\"rtl\":{rtl},\"nodes\":[",
            window.width, window.height
        );
        for (i, n) in arena.nodes.iter().enumerate() {
            let s = &n.style;
            if i > 0 {
                out.push(',');
            }
            let list = |l: &[Extent]| {
                let all: Vec<String> = l.iter().map(|e| ext(*e)).collect();
                format!("[{}]", all.join(","))
            };
            let columns = match &s.columns {
                Tracks::Count(n) => format!("[\"count\",{n}]"),
                Tracks::Fit { least, most, fills } => {
                    let name = if *fills { "fill" } else { "fit" };
                    let most = if *most == Tracks::NO_LIMIT { 0 } else { *most };
                    format!("[\"{name}\",{least},{most}]")
                }
                Tracks::List(l) => format!("[\"list\",{}]", list(l)),
            };
            let rows = list(s.rows.as_ref().map_or(&[], |rows| rows));
            let span = match s.column_span {
                u16::MAX => "\"all\"".into(),
                n => n.to_string(),
            };
            let axis = match s.axis {
                Axis::Vertical => "v",
                Axis::Horizontal => "h",
                Axis::Both => "b",
            };
            let rect = n.cache.rect();
            write!(out, "{{\"kind\":\"{:?}\",\"width\":{},\"height\":{},\"min_width\":{},\"max_width\":{},\"min_height\":{},\"max_height\":{},\"fill\":{},\"aspect\":{},\"pad\":{},\"border\":{},\"gap\":{},\"line_gap\":{},\"columns\":{},\"rows\":{},\"column_span\":{},\"row_span\":{},\"align\":{},\"align_self\":{},\"justify\":\"{:?}\",\"axis\":\"{}\",\"children\":{:?},\"words\":{:?},\"lh\":{},\"ascent\":{},\"cut\":{},\"picture\":[{},{}],\"program\":\"{:?}\",\"clip\":{},\"one_line\":{},\"uses_width\":{},\"uses_height\":{},\"hidden\":{},\"rect\":[{},{},{},{}]}}",
                n.kind.unwrap(), ext(s.width), ext(s.height), lim(s.min_width), lim(s.max_width), lim(s.min_height), lim(s.max_height), num(s.fill), num(s.aspect),
                edges(s.pad), edges(s.border), s.gap, num(s.line_gap), columns, rows, span, s.row_span,
                s.align.map_or("null".into(), |a| format!("\"{a:?}\"")), s.align_self.map_or("null".into(), |a| format!("\"{a:?}\"")),
                s.justify, axis, n.children, n.words.widths, n.words.height, n.words.ascent, n.words.cut, n.picture.width, n.picture.height, n.program, s.clip, num(n.one_line.unwrap_or(f32::NAN)), n.uses_width, n.uses_height, n.cache.is_hidden(),
                rect.x, rect.y, rect.width, rect.height).unwrap();
        }
        println!("{out}]}}");
    }
}
