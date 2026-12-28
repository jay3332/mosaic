//! What is written for texts, fields, spans and icons where their direction and their lines are concerned.

use mosaic_abi::{NodeKind, Overflow, PropId, TextAlign, TextDirection, TextWrap};
use mosaic_ir::builder::{boolean, float, int, string};
use mosaic_ir::style::Style;
use mosaic_ir::{Expr, Program};
use mosaic_js::css::Options;

use super::sheet::{own, sheet};
use super::style::{structure, value, variant};

/// The rules for one view, without the layout style sheet.
fn rules(kind: NodeKind, can_mirror: bool, values: Vec<(PropId, Expr)>) -> String {
    let base = values.iter().map(|(prop, e)| (*prop, value(e))).collect();
    let rules = Vec::new();
    let options = Options {
        can_mirror,
        ..Options::default()
    };
    let views = [(kind, Style { base, rules })];
    own(&sheet(&Program::default(), options, &views)).to_owned()
}

fn case(case: u32) -> Expr {
    variant(case, vec![])
}

fn font(size: f64, line: f64) -> Expr {
    let off = || boolean(false);
    let mut parts = vec![string("system"), float(size), float(line)];
    parts.extend([int(400), float(0.0), off(), off(), boolean(true)]);
    structure(parts)
}

/// What each side is where the page runs from right to left, if only the body asks.
const START: &str = "[dir=rtl]{--start:right}[dir=rtl] [dir=ltr]{--start:left}";

#[test]
fn sides_are_those_of_the_page() {
    let of = |can_mirror, align: TextAlign| {
        let align = case(align as u32);
        rules(NodeKind::Text, can_mirror, vec![(PropId::TextAlign, align)])
    };
    assert_eq!(of(false, TextAlign::Start), ".a{text-align:left}");
    assert_eq!(of(false, TextAlign::End), ".a{text-align:right}");
    assert_eq!(
        of(false, TextAlign::Justify),
        ".a{text-align:justify;text-align-last:left}"
    );
    assert_eq!(
        of(true, TextAlign::Center),
        format!("{START}.a{{text-align:center}}")
    );
    assert_eq!(
        of(true, TextAlign::Start),
        format!("{START}.a{{text-align:var(--start,left)}}")
    );
    assert_eq!(
        of(true, TextAlign::End),
        "[dir=rtl]{--start:right;--end:left}[dir=rtl] [dir=ltr]{--start:left;--end:right}\
         .a{text-align:var(--end,right)}"
    );
    assert_eq!(
        of(true, TextAlign::Justify),
        format!("{START}.a{{text-align:justify;text-align-last:var(--start,left)}}")
    );
}

/// The element inside has the direction, so that the padding stays on the sides of the page.
#[test]
fn a_direction_of_its_own_leaves_the_view_as_it_is() {
    let of = |kind, can_mirror, direction: TextDirection, start: f64| {
        let values = vec![
            (PropId::PadEnd, float(8.0)),
            (PropId::PadStart, float(start)),
            (PropId::TextDirection, case(direction as u32)),
        ];
        let all = rules(kind, can_mirror, values);
        all.split_once(".a>*{").expect("two elements").1.to_owned()
    };
    use TextDirection::{LeftToRight, RightToLeft};
    assert_eq!(
        of(NodeKind::Text, true, RightToLeft, 24.0),
        "direction:rtl;display:flow-root;unicode-bidi:normal}"
    );
    let field = |can_mirror, direction, start| {
        let all = of(NodeKind::TextInput, can_mirror, direction, start);
        let (_, margin) = all.split_once("margin").expect("a margin");
        let end = margin.find([';', '}']).expect("an end");
        margin[..end].to_owned()
    };
    assert_eq!(field(false, RightToLeft, 24.0), "-inline:-24px -8px");
    assert_eq!(field(true, RightToLeft, 8.0), "-inline:-8px");
    assert_eq!(
        field(true, LeftToRight, 24.0),
        "-inline:calc(-8px*var(--dir,1) - 16px) calc(8px*var(--dir,1) - 16px)"
    );
    assert_eq!(
        field(true, RightToLeft, 24.0),
        "-inline:calc(8px*var(--dir,1) - 16px) calc(-8px*var(--dir,1) - 16px)"
    );
}

#[test]
fn lines_end_where_the_program_says() {
    let of = |wrap: TextWrap, more: Vec<(PropId, Expr)>| {
        let mut values = vec![(PropId::Wrap, case(wrap as u32))];
        values.extend(more);
        values.sort_by_key(|(prop, _)| *prop);
        rules(NodeKind::Text, false, values)
    };
    assert_eq!(of(TextWrap::Balance, vec![]), ".a{text-wrap:balance}");
    assert_eq!(of(TextWrap::Off, vec![]), ".a{white-space:pre}");
    let cut = |lines| {
        let how = case(Overflow::Ellipsis as u32);
        vec![(PropId::MaxLines, int(lines)), (PropId::Overflow, how)]
    };
    assert_eq!(
        of(TextWrap::Off, cut(2)),
        ".a{white-space:pre}.a>*{-webkit-line-clamp:2;text-overflow:ellipsis;word-break:normal}"
    );
    // A browser only ends lines with an ellipsis where it counts them.
    assert_eq!(
        of(TextWrap::Off, cut(0)),
        ".a{white-space:pre}.a>*{-webkit-line-clamp:99999;text-overflow:ellipsis;word-break:normal}"
    );
}

/// Neither makes the line of the text higher: `1lh` is that of the text here, and the line of a part only counts if it is higher.
#[test]
fn a_part_can_be_raised_and_have_a_small_font() {
    let values = vec![
        (PropId::Font, font(11.0, 16.0)),
        (PropId::Raise, float(5.0)),
    ];
    assert_eq!(
        rules(NodeKind::Span, false, values),
        ".a{bottom:5px;font:11px/16px system-ui,sans-serif;\
         line-height:clamp(0px,(16px - 1lh)*1e5,16px);position:relative}"
    );
}

#[test]
fn icons_that_point_sideways_turn_round() {
    let data = |is_mirrored| {
        let parts = [string("x"), float(24.0), string("x"), float(2.0), case(0)];
        let mut data = parts.to_vec();
        data.push(boolean(is_mirrored));
        structure(data)
    };
    let of = |can_mirror, is_mirrored, more: Option<(PropId, Expr)>| {
        let mut values = vec![(PropId::Data, data(is_mirrored))];
        values.extend(more);
        rules(NodeKind::Icon, can_mirror, values)
    };
    let turned = of(true, true, None);
    assert!(
        turned.starts_with("[dir=rtl]{--dir:-1;--start:right}"),
        "{turned}"
    );
    assert!(turned.contains("--flip:var(--dir,1)"), "{turned}");
    let kept = Some((PropId::Mirror, boolean(false)));
    for other in [
        of(false, true, None),
        of(true, false, None),
        of(true, true, kept),
    ] {
        assert!(!other.contains("--flip"), "{other}");
    }
    // It is turned first and mirrored then, which is the same as turning it the other way.
    let turns = |mirrored: bool, turn: f64| {
        let values = vec![
            (PropId::Data, data(mirrored)),
            (PropId::Rotate, float(turn)),
        ];
        rules(NodeKind::Icon, true, values)
    };
    let turned = turns(true, 90.0);
    assert!(
        turned.contains("rotate:calc(var(--flip,1)*90deg)"),
        "{turned}"
    );
    assert!(turns(false, 90.0).contains("rotate:90deg"));
    assert!(!turns(true, 0.0).contains("rotate"));
    // It is as large as a line of the text around it.
    assert_eq!(of(false, true, None), ".a{height:1lh;width:1lh;--icon:1lh}");
}
