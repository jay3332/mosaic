//! The rules of section 10 of the language reference, one small tree at a time, with boxes worked out by hand.

use mosaic_abi::{Align, Axis, Extent, Justify, NodeKind};
use mosaic_layout::{Edges, Layout, LayoutStyle, Limit, Rect, Size, TEXT_INPUT_WIDTH, Tracks};

mod common;
use common::{Arena, Program};
use mosaic_abi::NodeKind::*;

const AUTO: Extent = Extent::Auto;
const HUG: Extent = Extent::Hug;
const FILL: Extent = Extent::Fill(1.0);

fn px(v: f32) -> Extent {
    Extent::Px(v)
}

fn part(v: f32) -> Extent {
    Extent::Ratio(v)
}

fn sized(width: Extent, height: Extent) -> LayoutStyle {
    LayoutStyle {
        width,
        height,
        ..LayoutStyle::default()
    }
}

fn plain() -> LayoutStyle {
    LayoutStyle::default()
}

/// A tree of one container that is `width` by `height`.
struct Scene {
    arena: Arena,
    top: u32,
}

impl Scene {
    fn new(kind: NodeKind, width: f32, height: f32, style: LayoutStyle) -> Self {
        let mut arena = Arena::default();
        let top = arena.add(
            None,
            kind,
            LayoutStyle {
                width: px(width),
                height: px(height),
                ..style
            },
        );
        Self { arena, top }
    }
    /// Its height hugs.
    fn hugging(kind: NodeKind, width: f32, style: LayoutStyle) -> Self {
        let mut scene = Self::new(kind, width, 0.0, style);
        scene.arena.style_mut(0).height = HUG;
        scene
    }
    fn add(&mut self, kind: NodeKind, style: LayoutStyle) -> u32 {
        self.arena.add(Some(self.top), kind, style)
    }
    /// A canvas of a fixed size: the simplest thing with one.
    fn block(&mut self, width: f32, height: f32) -> u32 {
        self.add(Canvas, sized(px(width), px(height)))
    }
    fn text(&mut self, widths: &[f32]) -> u32 {
        self.arena.text(self.top, widths)
    }
    fn picture(&mut self, kind: NodeKind, style: LayoutStyle, width: f32, height: f32) -> u32 {
        let id = self.add(kind, style);
        self.arena.nodes[id as usize].picture = Size::new(width, height);
        id
    }
    fn run(&self) -> Vec<[f32; 4]> {
        self.run_in(false)
    }
    fn run_in(&self, rtl: bool) -> Vec<[f32; 4]> {
        let arena = self.arena.fresh();
        arena.layout(self.top, Size::new(1000.0, 1000.0), rtl);
        (0..arena.nodes.len() as u32)
            .map(|id| {
                let r = arena.rect(id);
                [r.x, r.y, r.width, r.height]
            })
            .collect()
    }
}

/// Boxes of the children of a container, given as `[x, width]` of a row and so on.
fn along_x(boxes: &[[f32; 4]]) -> Vec<[f32; 2]> {
    boxes[1..].iter().map(|b| [b[0], b[2]]).collect()
}

fn along_y(boxes: &[[f32; 4]]) -> Vec<[f32; 2]> {
    boxes[1..].iter().map(|b| [b[1], b[3]]).collect()
}

#[test]
fn row_shares_free_space_by_weight() {
    let mut row = Scene::new(
        Row,
        400.0,
        100.0,
        LayoutStyle {
            gap: 10.0,
            ..plain()
        },
    );
    row.block(50.0, 10.0);
    row.add(Canvas, sized(FILL, px(10.0)));
    row.add(Canvas, sized(Extent::Fill(3.0), px(10.0)));
    row.text(&[30.0]);
    let boxes = row.run();
    // 400 - 3 gaps - 50 - 30 = 290
    assert_eq!(
        along_x(&boxes),
        [[0.0, 50.0], [60.0, 72.5], [142.5, 217.5], [370.0, 30.0]]
    );
    // In the middle by default.
    assert_eq!(boxes[1][1], 45.0);
    assert_eq!(boxes[4][1..], [42.0, 30.0, 16.0]);
}

#[test]
fn fill_freezes_at_limits_and_shares_again() {
    let mut row = Scene::new(Row, 300.0, 10.0, plain());
    let first = row.add(Canvas, sized(FILL, AUTO));
    row.arena.style_mut(first).max_width = Limit::px(20.0);
    let second = row.add(Canvas, sized(FILL, AUTO));
    row.arena.style_mut(second).min_width = Limit::px(200.0);
    row.add(Canvas, sized(FILL, AUTO));
    row.add(Canvas, sized(FILL, AUTO));
    let widths: Vec<f32> = along_x(&row.run()).iter().map(|b| b[1]).collect();
    assert_eq!(widths, [20.0, 200.0, 40.0, 40.0]);
}

#[test]
fn weights_below_one_leave_space_free() {
    let mut row = Scene::new(Row, 200.0, 10.0, plain());
    row.add(Canvas, sized(Extent::Fill(0.25), AUTO));
    row.add(Canvas, sized(Extent::Fill(0.5), AUTO));
    assert_eq!(along_x(&row.run()), [[0.0, 50.0], [50.0, 100.0]]);
}

#[test]
fn row_shrinks_text_in_proportion_and_nothing_else() {
    let mut row = Scene::new(Row, 200.0, 100.0, plain());
    row.block(100.0, 10.0);
    // Natural widths 164 and 64: 128 too much, so they lose 92 and 36, and both keep their longest word.
    row.text(&[40.0, 40.0, 40.0, 32.0]);
    row.text(&[20.0, 20.0, 16.0]);
    let boxes = row.run();
    let widths: Vec<f32> = along_x(&boxes).iter().map(|b| b[1]).collect();
    assert_eq!(widths[0], 100.0);
    assert!(
        (widths[1] - 164.0 * 100.0 / 228.0).abs() < 1e-3,
        "{widths:?}"
    );
    assert!(
        (widths[2] - 64.0 * 100.0 / 228.0).abs() < 1e-3,
        "{widths:?}"
    );
    // One word per line, then two and one.
    assert_eq!(boxes[2][3], 64.0);
    assert_eq!(boxes[3][3], 48.0);
}

#[test]
fn row_overflows_at_the_end() {
    for justify in [
        Justify::Start,
        Justify::Center,
        Justify::End,
        Justify::Evenly,
    ] {
        let mut row = Scene::new(Row, 100.0, 10.0, LayoutStyle { justify, ..plain() });
        row.block(80.0, 10.0);
        row.text(&[50.0]);
        assert_eq!(along_x(&row.run()), [[0.0, 80.0], [80.0, 50.0]]);
        // From right to left, the end is on the left.
        assert_eq!(along_x(&row.run_in(true)), [[20.0, 80.0], [-30.0, 50.0]]);
    }
}

#[test]
fn min_width_replaces_the_longest_word() {
    let mut row = Scene::new(Row, 100.0, 100.0, plain());
    row.block(80.0, 10.0);
    let text = row.text(&[50.0, 50.0]);
    assert_eq!(along_x(&row.run())[1], [80.0, 50.0]);
    row.arena.style_mut(text).min_width = Limit::px(0.0);
    assert_eq!(along_x(&row.run())[1], [80.0, 20.0]);
    row.arena.style_mut(text).min_width = Limit::px(70.0);
    row.arena.style_mut(text).max_width = Limit::px(60.0);
    // A minimum beats a maximum.
    assert_eq!(along_x(&row.run())[1], [80.0, 70.0]);
}

#[test]
fn a_limit_in_percent_is_a_part_of_the_space() {
    let mut row = Scene::new(Row, 400.0, 10.0, plain());
    let first = row.add(Canvas, sized(FILL, AUTO));
    row.arena.style_mut(first).max_width = Limit::part(0.25);
    row.add(Canvas, sized(FILL, AUTO));
    assert_eq!(along_x(&row.run()), [[0.0, 100.0], [100.0, 300.0]]);

    let mut column = Scene::new(Column, 200.0, 200.0, plain());
    for part in [1.0, 0.5, 2.0] {
        let wide = column.block(300.0, 10.0);
        column.arena.style_mut(wide).max_width = Limit::part(part);
    }
    let widths: Vec<f32> = along_x(&column.run()).iter().map(|b| b[1]).collect();
    assert_eq!(widths, [200.0, 100.0, 300.0]);
}

#[test]
fn a_limit_in_percent_has_no_say_in_how_wide_the_parent_is() {
    let mut column = Scene::new(Column, 500.0, 100.0, plain());
    let row = column.add(Row, sized(HUG, AUTO));
    let limited = LayoutStyle {
        max_width: Limit::part(0.5),
        ..sized(px(80.0), px(10.0))
    };
    column.arena.add(Some(row), Canvas, limited);
    let boxes = column.run();
    assert_eq!((boxes[1][2], boxes[2][2]), (80.0, 40.0));
}

#[test]
fn a_limit_in_percent_needs_a_height_that_is_given() {
    let limited = LayoutStyle {
        max_height: Limit::part(0.5),
        ..sized(AUTO, px(300.0))
    };
    for kind in [Column, Row] {
        let mut given = Scene::new(kind, 100.0, 200.0, plain());
        given.add(Canvas, limited.clone());
        assert_eq!(given.run()[1][3], 100.0, "{kind:?}");
        // Whatever stands in a column of a given height has one too. In a row that is only what is stretched.
        let mut hugs = Scene::new(Row, 100.0, 200.0, plain());
        let at_start = LayoutStyle {
            align_self: Some(Align::Start),
            ..sized(px(50.0), AUTO)
        };
        let inner = hugs.add(kind, at_start);
        hugs.arena.add(Some(inner), Canvas, limited.clone());
        assert_eq!(hugs.run()[2][3], 300.0, "{kind:?}");
    }
    // A cell always has a height.
    let mut cell = Scene::hugging(Box, 100.0, plain());
    cell.block(10.0, 60.0);
    let low = cell.block(10.0, 10.0);
    cell.arena.style_mut(low).min_height = Limit::part(0.5);
    assert_eq!(cell.run()[2][3], 30.0);
}

/// The lines of a flow count such a limit as they count a height in percent, whatever places the views in them.
#[test]
fn a_limit_in_percent_makes_a_line_of_a_flow_higher() {
    for align in [Align::Start, Align::Baseline] {
        let style = LayoutStyle {
            align: Some(align),
            ..plain()
        };
        let mut flow = Scene::new(Flow, 100.0, 200.0, style);
        flow.text(&[60.0]);
        let high = flow.text(&[40.0]);
        flow.arena.style_mut(high).min_height = Limit::part(0.5);
        flow.text(&[60.0]);
        let boxes = flow.run();
        assert_eq!((boxes[2][3], boxes[3][1]), (100.0, 100.0), "{align:?}");
    }
}

#[test]
fn what_is_at_least_as_wide_as_its_content_stays_whole() {
    let widths = |space: f32, stays_whole: bool| {
        let mut row = Scene::new(Row, space, 100.0, plain());
        row.text(&[40.0; 10]);
        let label = row.text(&[60.0, 60.0]);
        if stays_whole {
            row.arena.style_mut(label).min_width = Limit::HUG;
        }
        let boxes = row.run();
        (boxes[1][2], boxes[2][2])
    };
    assert_eq!(widths(200.0, false), (140.0, 60.0));
    assert_eq!(widths(200.0, true), (76.0, 124.0));
    // But it isn't wider than the whole row, as long as its words fit.
    assert_eq!(widths(100.0, true).1, 100.0);
    assert_eq!(widths(50.0, true).1, 60.0);
}

#[test]
fn a_size_that_grows_with_its_content() {
    let mut column = Scene::new(Column, 200.0, 200.0, plain());
    for (words, least, most) in [
        (1, Limit::HUG, Limit::NONE),
        (3, Limit::HUG, Limit::NONE),
        (1, Limit::NONE, Limit::HUG),
        (3, Limit::NONE, Limit::HUG),
    ] {
        let text = column.text(&vec![40.0; words]);
        let style = column.arena.style_mut(text);
        style.width = px(60.0);
        style.height = px(20.0);
        (style.min_width, style.max_width) = (least, most);
        (style.min_height, style.max_height) = (least, most);
    }
    let sizes: Vec<[f32; 2]> = column.run()[1..].iter().map(|b| [b[2], b[3]]).collect();
    // Three words are 128 wide, and a line is 16 high.
    assert_eq!(
        sizes,
        [[60.0, 20.0], [128.0, 20.0], [40.0, 16.0], [60.0, 20.0]]
    );
}

#[test]
fn justify_places_what_is_left() {
    let places = |justify| {
        let mut row = Scene::new(Row, 100.0, 10.0, LayoutStyle { justify, ..plain() });
        for _ in 0..2 {
            row.block(20.0, 10.0);
        }
        let boxes = row.run();
        [boxes[1][0], boxes[2][0]]
    };
    assert_eq!(places(Justify::Start), [0.0, 20.0]);
    assert_eq!(places(Justify::Center), [30.0, 50.0]);
    assert_eq!(places(Justify::End), [60.0, 80.0]);
    assert_eq!(places(Justify::Between), [0.0, 80.0]);
    assert_eq!(places(Justify::Around), [15.0, 65.0]);
    assert_eq!(places(Justify::Evenly), [20.0, 60.0]);
}

#[test]
fn align_places_across_the_row() {
    let place = |align| {
        let mut row = Scene::new(
            Row,
            100.0,
            50.0,
            LayoutStyle {
                align: Some(align),
                ..plain()
            },
        );
        row.add(Box, sized(px(10.0), AUTO));
        row.text(&[20.0]);
        row.block(10.0, 80.0);
        along_y(&row.run())
    };
    assert_eq!(place(Align::Start), [[0.0, 0.0], [0.0, 16.0], [0.0, 80.0]]);
    // What doesn't fit across sticks out on both sides.
    assert_eq!(
        place(Align::Center),
        [[25.0, 0.0], [17.0, 16.0], [-15.0, 80.0]]
    );
    assert_eq!(
        place(Align::End),
        [[50.0, 0.0], [34.0, 16.0], [-30.0, 80.0]]
    );
    // A fixed height is not stretched.
    assert_eq!(
        place(Align::Stretch),
        [[0.0, 50.0], [0.0, 50.0], [0.0, 80.0]]
    );
}

#[test]
fn hug_is_never_stretched() {
    let mut column = Scene::hugging(Column, 100.0, plain());
    column.text(&[20.0]);
    let hugs = column.text(&[20.0]);
    column.arena.style_mut(hugs).width = HUG;
    assert_eq!(along_x(&column.run()), [[0.0, 100.0], [0.0, 20.0]]);
}

#[test]
fn baselines_line_up() {
    let style = LayoutStyle {
        align: Some(Align::Baseline),
        ..plain()
    };
    let mut row = Scene::hugging(Row, 200.0, style);
    row.text(&[20.0]);
    let large = row.text(&[20.0]);
    row.arena.nodes[large as usize].words.height = 40.0;
    row.arena.nodes[large as usize].words.ascent = 30.0;
    // The baseline of a container is that of its first child, and of something without text its bottom edge.
    let padded = row.add(
        Box,
        LayoutStyle {
            pad: Edges::all(5.0),
            ..plain()
        },
    );
    row.arena.text(padded, &[20.0]);
    row.block(10.0, 25.0);
    let boxes = row.run();
    let tops: Vec<f32> = [1, 2, 3, 5].iter().map(|&i| boxes[i][1]).collect();
    assert_eq!(tops, [18.0, 0.0, 13.0, 5.0]);
    assert_eq!(boxes[0][3], 40.0);
}

#[test]
fn text_height_follows_from_its_width() {
    let mut column = Scene::hugging(
        Column,
        100.0,
        LayoutStyle {
            gap: 3.0,
            ..plain()
        },
    );
    let row = column.add(Row, plain());
    column
        .arena
        .add(Some(row), Canvas, sized(px(40.0), px(10.0)));
    let text = column.arena.text(row, &[25.0, 25.0, 25.0]);
    column.text(&[90.0]);
    let boxes = column.run();
    // 60 px: two words on the first line.
    assert_eq!(boxes[text as usize], [40.0, 0.0, 60.0, 32.0]);
    assert_eq!(boxes[row as usize], [0.0, 0.0, 100.0, 32.0]);
    assert_eq!(boxes[4], [0.0, 35.0, 100.0, 16.0]);
    assert_eq!(boxes[0][3], 51.0);
}

#[test]
fn size_includes_padding_and_border() {
    let style = LayoutStyle {
        pad: Edges {
            top: 1.0,
            end: 2.0,
            bottom: 3.0,
            start: 4.0,
        },
        border: Edges::all(10.0),
        ..plain()
    };
    let mut column = Scene::hugging(Column, 100.0, style.clone());
    column.block(5.0, 5.0);
    column.text(&[1.0]);
    assert_eq!(
        column.run(),
        [
            [0.0, 0.0, 100.0, 45.0],
            [14.0, 11.0, 5.0, 5.0],
            [14.0, 16.0, 74.0, 16.0],
        ]
    );
    assert_eq!(
        column.run_in(true)[1..],
        [[81.0, 11.0, 5.0, 5.0], [12.0, 16.0, 74.0, 16.0]]
    );
    // It is never smaller than those.
    let mut small = Scene::new(Box, 3.0, 3.0, style);
    small.text(&[1.0]);
    assert_eq!(small.run()[0], [0.0, 0.0, 26.0, 24.0]);
}

#[test]
fn an_auto_container_fills_when_something_inside_does() {
    let mut column = Scene::new(
        Column,
        300.0,
        200.0,
        LayoutStyle {
            align: Some(Align::Start),
            ..plain()
        },
    );
    let spans = column.add(Row, plain());
    column.arena.text(spans, &[30.0]);
    column.arena.add(Some(spans), Canvas, sized(FILL, FILL));
    let hugs = column.add(Row, plain());
    column.arena.text(hugs, &[30.0]);
    let asked = column.add(Row, sized(HUG, AUTO));
    column.arena.add(Some(asked), Canvas, sized(FILL, px(5.0)));
    let boxes = column.run();
    // It fills the height too, because the spacer does.
    assert_eq!(boxes[spans as usize], [0.0, 0.0, 300.0, 179.0]);
    assert_eq!(boxes[hugs as usize], [0.0, 179.0, 30.0, 16.0]);
    assert_eq!(boxes[asked as usize], [0.0, 195.0, 0.0, 5.0]);
}

#[test]
fn filling_stops_at_a_scroll_on_that_axis() {
    for (axis, width) in [(Axis::Vertical, 300.0), (Axis::Horizontal, 0.0)] {
        let mut column = Scene::new(
            Column,
            300.0,
            200.0,
            LayoutStyle {
                align: Some(Align::Start),
                ..plain()
            },
        );
        let scroll = column.add(Scroll, LayoutStyle { axis, ..plain() });
        column.arena.add(Some(scroll), Canvas, sized(FILL, px(5.0)));
        assert_eq!(column.run()[scroll as usize][2], width, "{axis:?}");
    }
}

#[test]
fn percentages() {
    let mut column = Scene::new(
        Column,
        200.0,
        100.0,
        LayoutStyle {
            pad: Edges::all(10.0),
            ..plain()
        },
    );
    let half = column.add(Row, sized(part(0.5), part(0.5)));
    column
        .arena
        .add(Some(half), Canvas, sized(part(0.5), part(0.5)));
    let boxes = column.run();
    assert_eq!(boxes[1], [10.0, 10.0, 90.0, 40.0]);
    assert_eq!(boxes[2], [0.0, 10.0, 45.0, 20.0]);
}

#[test]
fn a_part_of_a_height_that_hugs_is_auto() {
    for (height, half_height) in [(HUG, 16.0), (px(100.0), 8.0)] {
        let mut scene = Scene::new(Row, 200.0, 200.0, plain());
        let column = scene.add(Column, sized(AUTO, height));
        let row = scene.arena.add(Some(column), Row, plain());
        let half = scene.arena.add(Some(row), Row, sized(AUTO, part(0.5)));
        scene.arena.text(half, &[10.0]);
        // A column with a height of its own gives one to its children: here the 16 px of the text.
        let boxes = scene.run();
        assert_eq!(boxes[row as usize][3], 16.0);
        assert_eq!(boxes[half as usize][3], half_height);
    }
}

#[test]
fn a_percentage_counts_as_content_while_a_parent_hugs() {
    let mut column = Scene::hugging(Column, 200.0, plain());
    let hugs = column.add(Column, sized(HUG, AUTO));
    let text = column.arena.text(hugs, &[60.0]);
    column.arena.style_mut(text).width = part(0.5);
    let boxes = column.run();
    // The parent is as wide as the text would be, and the text half of that.
    assert_eq!(boxes[hugs as usize][2], 60.0);
    assert_eq!(boxes[text as usize][2], 30.0);
}

#[test]
fn only_scrolls_and_what_holds_them_shrink_in_a_column() {
    let mut column = Scene::new(Column, 100.0, 100.0, plain());
    let list = column.add(Column, plain());
    let title = column.arena.text(list, &[10.0]);
    let scroll = column.arena.add(Some(list), Scroll, plain());
    let long = column
        .arena
        .add(Some(scroll), Canvas, sized(AUTO, px(500.0)));
    let after = column.text(&[10.0]);
    column.arena.nodes[after as usize].words.height = 30.0;
    let boxes = column.run();
    assert_eq!(boxes[title as usize][3], 16.0);
    assert_eq!(boxes[scroll as usize], [0.0, 16.0, 100.0, 54.0]);
    assert_eq!(boxes[long as usize], [0.0, 0.0, 100.0, 500.0]);
    assert_eq!(boxes[after as usize], [0.0, 70.0, 100.0, 30.0]);
}

#[test]
fn scrolls_give_unlimited_space() {
    let style = |axis| LayoutStyle {
        axis,
        pad: Edges::all(5.0),
        gap: 2.0,
        ..plain()
    };
    let scene = |axis| {
        let mut scroll = Scene::new(Scroll, 100.0, 50.0, style(axis));
        let words = [80.0; 3];
        scroll.text(&words);
        scroll.add(Canvas, sized(AUTO, px(10.0)));
        scroll.add(Canvas, sized(FILL, px(100.0)));
        scroll.run()[1..].to_vec()
    };
    assert_eq!(
        scene(Axis::Vertical),
        [
            [5.0, 5.0, 90.0, 48.0],
            [5.0, 55.0, 90.0, 10.0],
            [5.0, 67.0, 90.0, 100.0],
        ]
    );
    assert_eq!(
        scene(Axis::Horizontal),
        [
            [5.0, 5.0, 248.0, 40.0],
            [255.0, 5.0, 0.0, 10.0],
            [257.0, 5.0, 0.0, 100.0],
        ]
    );
    assert_eq!(
        scene(Axis::Both),
        [
            [5.0, 5.0, 248.0, 16.0],
            [5.0, 23.0, 90.0, 10.0],
            [5.0, 35.0, 90.0, 100.0],
        ]
    );
}

/// A page whose footer is at the end of the window, or of the content if that is longer.
#[test]
fn what_fills_a_scroll_is_never_less_high_than_its_content() {
    let height_of_page = |content: f32, limit: f32| {
        let mut scroll = Scene::new(Scroll, 100.0, 100.0, plain());
        let filling = LayoutStyle {
            fill: 1.0,
            ..plain()
        };
        let page = scroll.add(
            Column,
            LayoutStyle {
                min_height: Limit::from(limit),
                ..filling.clone()
            },
        );
        let long = sized(AUTO, px(content));
        scroll.arena.add(Some(page), Canvas, long);
        scroll.arena.add(Some(page), Canvas, filling);
        scroll.run()[page as usize][3]
    };
    for content in [20.0, 80.0, 300.0] {
        for limit in [f32::NAN, 0.0, 60.0] {
            assert_eq!(height_of_page(content, limit), content.max(100.0));
        }
        assert_eq!(height_of_page(content, 150.0), content.max(150.0));
    }
}

/// Sideways, `min_width` says at which width lines break, as in a wide table.
#[test]
fn what_fills_a_sideways_scroll_can_be_narrower_than_its_text() {
    let style = LayoutStyle {
        axis: Axis::Horizontal,
        ..plain()
    };
    let mut scroll = Scene::new(Scroll, 100.0, 100.0, style);
    let page = scroll.add(
        Column,
        LayoutStyle {
            fill: 1.0,
            min_width: Limit::px(150.0),
            ..plain()
        },
    );
    scroll.arena.text(page, &[80.0; 5]);
    assert_eq!(scroll.run()[page as usize][2], 150.0);
}

#[test]
fn a_box_puts_everything_in_one_place() {
    let place = |align| {
        let mut stack = Scene::new(
            Box,
            100.0,
            60.0,
            LayoutStyle {
                align: Some(align),
                ..plain()
            },
        );
        stack.block(20.0, 10.0);
        stack.run()[1]
    };
    assert_eq!(place(Align::TopStart), [0.0, 0.0, 20.0, 10.0]);
    assert_eq!(place(Align::Top), [40.0, 0.0, 20.0, 10.0]);
    assert_eq!(place(Align::TopEnd), [80.0, 0.0, 20.0, 10.0]);
    assert_eq!(place(Align::Center), [40.0, 25.0, 20.0, 10.0]);
    assert_eq!(place(Align::BottomStart), [0.0, 50.0, 20.0, 10.0]);
    assert_eq!(place(Align::Bottom), [40.0, 50.0, 20.0, 10.0]);
    assert_eq!(place(Align::BottomEnd), [80.0, 50.0, 20.0, 10.0]);
    assert_eq!(place(Align::Start), [0.0, 25.0, 20.0, 10.0]);
    assert_eq!(place(Align::End), [80.0, 25.0, 20.0, 10.0]);

    // It hugs the largest child on each axis, and the others get that space.
    let mut column = Scene::hugging(
        Column,
        200.0,
        LayoutStyle {
            align: Some(Align::Start),
            ..plain()
        },
    );
    let stack = column.add(Box, plain());
    column
        .arena
        .add(Some(stack), Canvas, sized(px(50.0), px(10.0)));
    column
        .arena
        .add(Some(stack), Canvas, sized(px(10.0), px(40.0)));
    column.arena.add(Some(stack), Canvas, plain());
    let boxes = column.run();
    assert_eq!(boxes[stack as usize], [0.0, 0.0, 50.0, 40.0]);
    assert_eq!(boxes[4], [0.0, 0.0, 50.0, 40.0]);
}

#[test]
fn grid_columns() {
    let run = |columns: Tracks, width: f32| {
        let style = LayoutStyle {
            columns,
            gap: 10.0,
            line_gap: 4.0,
            ..plain()
        };
        let mut grid = Scene::hugging(Grid, width, style);
        for word in [30.0, 40.0, 50.0] {
            grid.text(&[word]);
        }
        grid.run()[1..].to_vec()
    };
    let list = |e: &[Extent]| Tracks::List(e.into());
    assert_eq!(
        run(Tracks::Count(2), 210.0),
        [
            [0.0, 0.0, 100.0, 16.0],
            [110.0, 0.0, 100.0, 16.0],
            [0.0, 20.0, 100.0, 16.0],
        ]
    );
    // Three of 60 fit into 200 with gaps of 10, but not four.
    assert_eq!(
        run(common::fit(60.0), 200.0),
        [
            [0.0, 0.0, 60.0, 16.0],
            [70.0, 0.0, 60.0, 16.0],
            [140.0, 0.0, 60.0, 16.0],
        ]
    );
    // Always at least one, however narrow.
    assert_eq!(run(common::fit(60.0), 30.0)[1], [0.0, 20.0, 30.0, 16.0]);
    assert_eq!(
        run(
            list(&[px(20.0), HUG, Extent::Fill(1.0), Extent::Fill(3.0)]),
            210.0
        ),
        [
            [0.0, 0.0, 20.0, 16.0],
            [30.0, 0.0, 40.0, 16.0],
            [80.0, 0.0, 30.0, 16.0],
        ]
    );
}

#[test]
fn grid_spans_and_rows() {
    let style = LayoutStyle {
        columns: Tracks::Count(3),
        ..plain()
    };
    let mut grid = Scene::hugging(Grid, 90.0, style);
    let tall = grid.add(
        Canvas,
        LayoutStyle {
            row_span: 2,
            min_height: Limit::px(50.0),
            ..plain()
        },
    );
    let wide = grid.add(
        Canvas,
        LayoutStyle {
            column_span: 2,
            min_height: Limit::px(10.0),
            ..plain()
        },
    );
    let next = grid.text(&[10.0]);
    // Doesn't fit after `next`, so it starts a new row. More columns than there are is all of them.
    let whole = grid.add(
        Canvas,
        LayoutStyle {
            column_span: 9,
            min_height: Limit::px(7.0),
            ..plain()
        },
    );
    let boxes = grid.run();
    // The rows need 10 and 16, and the tall one 24 more.
    assert_eq!(boxes[tall as usize], [0.0, 0.0, 30.0, 50.0]);
    assert_eq!(boxes[wide as usize], [30.0, 0.0, 60.0, 22.0]);
    assert_eq!(boxes[next as usize], [30.0, 22.0, 30.0, 28.0]);
    assert_eq!(boxes[whole as usize], [0.0, 50.0, 90.0, 7.0]);

    // Rows take what is left over only when they stretch.
    grid.arena.style_mut(0).height = px(77.0);
    assert!((grid.run()[whole as usize][1] - (50.0 + 40.0 / 3.0)).abs() < 1e-3);
    grid.arena.style_mut(0).align = Some(Align::Start);
    assert_eq!(grid.run()[whole as usize][1], 50.0);
}

#[test]
fn flow_wraps() {
    let style = LayoutStyle {
        gap: 10.0,
        line_gap: 4.0,
        justify: Justify::End,
        ..plain()
    };
    let mut flow = Scene::hugging(Flow, 100.0, style);
    flow.block(40.0, 10.0);
    flow.block(50.0, 20.0);
    flow.block(45.0, 10.0);
    flow.block(200.0, 10.0);
    let boxes = flow.run();
    assert_eq!(
        boxes,
        [
            [0.0, 0.0, 100.0, 48.0],
            [0.0, 5.0, 40.0, 10.0],
            [50.0, 0.0, 50.0, 20.0],
            [55.0, 24.0, 45.0, 10.0],
            [0.0, 38.0, 200.0, 10.0],
        ]
    );
    let mirrored: Vec<f32> = flow.run_in(true)[1..].iter().map(|b| b[0]).collect();
    assert_eq!(mirrored, [60.0, 0.0, 0.0, -100.0]);
}

#[test]
fn pictures_keep_their_ratio() {
    let start = LayoutStyle {
        align: Some(Align::Start),
        ..plain()
    };
    let mut column = Scene::new(Column, 100.0, 400.0, start);
    let natural = column.picture(Image, plain(), 80.0, 40.0);
    let limited = column.picture(Image, plain(), 200.0, 40.0);
    let narrow = column.picture(Image, sized(px(20.0), AUTO), 80.0, 40.0);
    let low = column.picture(Image, sized(AUTO, px(10.0)), 80.0, 40.0);
    let square = LayoutStyle {
        aspect: 1.0,
        ..sized(px(30.0), AUTO)
    };
    let square = column.picture(Image, square, 80.0, 40.0);
    let covers = column.picture(Image, sized(AUTO, FILL), 80.0, 40.0);
    let icon = column.picture(Icon, plain(), 24.0, 24.0);
    let boxes = column.run();
    let size = |id: u32| [boxes[id as usize][2], boxes[id as usize][3]];
    assert_eq!(size(natural), [80.0, 40.0]);
    assert_eq!(size(limited), [100.0, 20.0]);
    assert_eq!(size(narrow), [20.0, 10.0]);
    assert_eq!(size(low), [20.0, 10.0]);
    assert_eq!(size(square), [30.0, 30.0]);
    assert_eq!(size(covers), [100.0, 400.0 - 110.0 - 24.0]);
    assert_eq!(size(icon), [24.0, 24.0]);
}

#[test]
fn aspect_decides_one_side() {
    let ratio = |width, height| LayoutStyle {
        aspect: 2.0,
        ..sized(width, height)
    };
    let start = LayoutStyle {
        align: Some(Align::Start),
        ..plain()
    };
    let mut column = Scene::new(Column, 100.0, 400.0, start);
    column.add(Box, ratio(px(50.0), AUTO));
    column.add(Box, ratio(AUTO, px(30.0)));
    column.add(Box, ratio(FILL, AUTO));
    // Both are given, so there is nothing to decide.
    column.add(Box, ratio(px(50.0), px(50.0)));
    let limited = column.add(Box, ratio(FILL, AUTO));
    column.arena.style_mut(limited).max_height = Limit::px(20.0);
    // Content doesn't make it higher.
    let holds = column.add(Column, ratio(px(20.0), AUTO));
    column.arena.text(holds, &[10.0]);
    let sizes: Vec<_> = column.run()[1..].iter().map(|b| [b[2], b[3]]).collect();
    assert_eq!(
        sizes[..6],
        [
            [50.0, 25.0],
            [60.0, 30.0],
            [100.0, 50.0],
            [50.0, 50.0],
            [100.0, 20.0],
            [20.0, 10.0],
        ]
    );
}

#[test]
fn text_input_has_a_width_of_its_own() {
    let mut row = Scene::new(Row, 300.0, 20.0, plain());
    let input = row.add(TextInput, plain());
    assert_eq!(row.run()[input as usize][2], TEXT_INPUT_WIDTH);
    row.arena.style_mut(0).width = px(50.0);
    // It scrolls inside, so it can be as narrow as necessary.
    assert_eq!(row.run()[input as usize][2], 50.0);
}

#[test]
fn a_scene_has_a_size_of_its_own() {
    let mut row = Scene::new(Row, 400.0, 500.0, plain());
    let scene = row.add(SceneView, plain()) as usize;
    assert_eq!(row.run()[scene][2..], [320.0, 240.0]);
    // Its picture is there in any size, so it can be as narrow as necessary.
    row.arena.style_mut(0).width = px(50.0);
    assert_eq!(row.run()[scene][2..], [50.0, 240.0]);
}

#[test]
fn a_layer_is_a_column_without_a_gap() {
    // `gap` is its distance to the anchor.
    let mut layer = Scene::new(
        Layer,
        200.0,
        100.0,
        LayoutStyle {
            gap: 8.0,
            align: Some(Align::Center),
            ..plain()
        },
    );
    layer.block(40.0, 20.0);
    layer.block(100.0, 30.0);
    assert_eq!(
        layer.run()[1..],
        [[80.0, 0.0, 40.0, 20.0], [50.0, 20.0, 100.0, 30.0]]
    );
}

#[test]
fn right_to_left_mirrors_everything_inside() {
    let mut arena = common::random_tree_by_size(
        77,
        common::Choices {
            depth: 6,
            nodes: 200,
            programs: true,
            layers: false,
            grids: false,
        },
    );
    for seed in 0..300 {
        arena = common::random_tree_by_size(
            seed,
            common::Choices {
                depth: 6,
                nodes: 60,
                programs: true,
                layers: false,
                grids: false,
            },
        );
        let window = Size::new(400.0, 300.0);
        arena.layout(0, window, false);
        let left: Vec<_> = (0..arena.nodes.len() as u32)
            .map(|id| arena.rect(id))
            .collect();
        let mirrored = arena.fresh();
        mirrored.layout(0, window, true);
        for (id, node) in mirrored.nodes.iter().enumerate() {
            let (a, b) = (left[id], mirrored.rect(id as u32));
            let around = node.parent.map_or(window.width, |p| left[p as usize].width);
            if mirrored.nodes[id].cache.is_hidden() {
                continue;
            }
            assert_eq!(
                (a.y, a.width, a.height),
                (b.y, b.width, b.height),
                "{seed} {id}"
            );
            assert!(
                (around - a.x - a.width - b.x).abs() < 0.01,
                "{seed} {id}: {a:?} {b:?}"
            );
        }
    }
    assert!(!arena.nodes.is_empty());
}

#[test]
fn a_custom_layout_places_its_children() {
    let mut masonry = Scene::hugging(Custom, 312.0, plain());
    for height in [30.0, 10.0, 20.0, 5.0, 5.0] {
        masonry.add(Canvas, sized(AUTO, px(height)));
    }
    let boxes = masonry.run();
    assert_eq!(
        boxes,
        [
            [0.0, 0.0, 312.0, 31.0],
            [0.0, 0.0, 100.0, 30.0],
            [106.0, 0.0, 100.0, 10.0],
            [212.0, 0.0, 100.0, 20.0],
            [106.0, 16.0, 100.0, 5.0],
            [212.0, 26.0, 100.0, 5.0],
        ]
    );

    // What it doesn't place is hidden, with everything inside, until it does.
    let mut layout = Layout::new();
    let window = Size::new(500.0, 500.0);
    let mut arena = masonry.arena.fresh();
    arena.nodes[0].program = Program::Skips;
    layout.update(&arena, &[0], window, false);
    let hidden =
        |arena: &Arena| -> Vec<bool> { (1..6).map(|i| arena.nodes[i].cache.is_hidden()).collect() };
    assert_eq!(hidden(&arena), [false, true, false, true, false]);
    arena.nodes[0].program = Program::Masonry;
    layout.changed_content(0);
    layout.update(&arena, &[0], window, false);
    assert_eq!(hidden(&arena), [false; 5]);
    assert_eq!(arena.rect(2).width, 100.0);
}

/// What scrolls sideways is a row, also for the baseline that it has in another one.
#[test]
fn a_scroll_sideways_has_the_baseline_of_a_row() {
    let first_line = |align_self| LayoutStyle {
        align_self,
        ..sized(px(10.0), px(50.0))
    };
    for kind in [Row, NodeKind::Scroll] {
        let mut arena = Arena::default();
        let baseline = LayoutStyle {
            align: Some(Align::Baseline),
            ..plain()
        };
        let row = arena.add(None, Row, baseline);
        let style = LayoutStyle {
            axis: Axis::Horizontal,
            align: Some(Align::Start),
            ..plain()
        };
        let inner = arena.add(Some(row), kind, style);
        arena.add(Some(inner), Canvas, first_line(None));
        let low = LayoutStyle {
            height: px(20.0),
            ..first_line(Some(Align::Baseline))
        };
        arena.add(Some(inner), Canvas, low);
        let beside = arena.add(Some(row), Canvas, sized(px(10.0), px(30.0)));
        arena.layout(0, Size::new(300.0, 300.0), false);
        // The line is at the bottom of the second child, 10 above that of the view beside.
        assert_eq!(
            (arena.rect(inner).y, arena.rect(beside).y),
            (10.0, 0.0),
            "{kind:?}"
        );
    }
}

/// A hidden child and everything inside of it have the box (0, 0, 0, 0), whether they were shown before or not.
#[test]
fn nothing_inside_of_a_hidden_child_has_a_box() {
    let mut arena = Arena::default();
    let root = arena.add(None, NodeKind::Custom, sized(px(300.0), AUTO));
    arena.add(Some(root), Canvas, sized(px(10.0), px(10.0)));
    let child = arena.add(
        Some(root),
        Row,
        LayoutStyle {
            gap: 5.0,
            ..plain()
        },
    );
    let inner = [20.0, 30.0].map(|w| arena.add(Some(child), Row, sized(px(w), AUTO)));
    let leaf = arena.add(Some(inner[1]), Canvas, sized(px(8.0), px(9.0)));
    let window = Size::new(500.0, 500.0);
    let mut layout = Layout::new();
    let mut show = |program, arena: &mut Arena| {
        arena.nodes[root as usize].program = program;
        layout.changed_content(root);
        let mut moved = layout.update(arena, &[root], window, false).to_vec();
        moved.retain(|&id| id >= child);
        moved.sort_unstable();
        (moved, [inner[0], inner[1], leaf].map(|id| arena.rect(id)))
    };
    let empty = [Rect::default(); 3];
    // Every second child.
    assert_eq!(show(Program::Skips, &mut arena), (vec![child], empty));
    let (_, shown) = show(Program::Masonry, &mut arena);
    let at = |x, width, height| Rect {
        x,
        y: 0.0,
        width,
        height,
    };
    assert_eq!(shown[1..], [at(25.0, 30.0, 9.0), at(0.0, 8.0, 9.0)]);
    let all = vec![child, inner[0], inner[1], leaf];
    assert_eq!(show(Program::Skips, &mut arena), (all.clone(), empty));
    assert_eq!(show(Program::Masonry, &mut arena), (all, shown));
}

/// A few items of a long list exist far away from the others. They have the width of the column, and no room in it.
#[test]
fn children_that_stand_alone() {
    let style = LayoutStyle {
        gap: 10.0,
        ..plain()
    };
    let mut column = Scene::hugging(Column, 100.0, style);
    let all = [20.0, 40.0, 60.0].map(|height| column.add(Row, sized(AUTO, px(height))));
    let mut check = |apart: [Option<f32>; 3], expected: [[f32; 2]; 3], height| {
        for (id, apart) in all.into_iter().zip(apart) {
            column.arena.nodes[id as usize].apart = apart;
        }
        let boxes = column.run();
        assert_eq!(along_y(&boxes)[..3], expected, "{apart:?}");
        assert_eq!(boxes[0][3], height, "{apart:?}");
        assert!(boxes[1..].iter().all(|b| b[2] == 100.0), "{boxes:?}");
    };
    check(
        [Some(-500.0), None, None],
        [[-500.0, 20.0], [0.0, 40.0], [50.0, 60.0]],
        110.0,
    );
    check(
        [None, Some(-3.0), Some(900.0)],
        [[0.0, 20.0], [-3.0, 40.0], [900.0, 60.0]],
        20.0,
    );
    check(
        [Some(1.0), Some(2.0), Some(3.0)],
        [[1.0, 20.0], [2.0, 40.0], [3.0, 60.0]],
        0.0,
    );
}

/// Views that come or go push their neighbors gradually, and what is in them doesn't notice.
#[test]
fn a_part_of_the_room() {
    let gap = |gap| LayoutStyle { gap, ..plain() };
    let set = |scene: &mut Scene, id: u32, room| scene.arena.nodes[id as usize].room = Some(room);
    let mut column = Scene::hugging(Column, 100.0, gap(10.0));
    let all = [20.0, 40.0, 60.0].map(|height| column.add(Row, sized(AUTO, px(height))));
    let half = sized(px(30.0), part(0.5));
    column.arena.add(Some(all[1]), Canvas, half);
    let mut check = |rooms: [f32; 3], expected: [[f32; 2]; 3], height| {
        for (id, room) in all.into_iter().zip(rooms) {
            set(&mut column, id, room);
        }
        let boxes = column.run();
        assert_eq!(along_y(&boxes)[..3], expected, "{rooms:?}");
        assert_eq!(boxes[0][3], height, "{rooms:?}");
        // In the middle of the height it has when all of it is there.
        assert_eq!(boxes[4], [0.0, 10.0, 30.0, 20.0]);
    };
    check(
        [1.0, 1.0, 1.0],
        [[0.0, 20.0], [30.0, 40.0], [80.0, 60.0]],
        140.0,
    );
    // One gap goes away with it.
    check(
        [1.0, 0.25, 1.0],
        [[0.0, 20.0], [22.5, 10.0], [42.5, 60.0]],
        102.5,
    );
    check(
        [1.0, 0.0, 1.0],
        [[0.0, 20.0], [20.0, 0.0], [30.0, 60.0]],
        90.0,
    );
    check(
        [0.5, 1.0, 1.0],
        [[0.0, 10.0], [15.0, 40.0], [65.0, 60.0]],
        125.0,
    );
    check(
        [1.0, 1.0, 0.5],
        [[0.0, 20.0], [30.0, 40.0], [75.0, 30.0]],
        105.0,
    );
    // Several at once.
    check(
        [0.5, 0.5, 1.0],
        [[0.0, 10.0], [15.0, 20.0], [40.0, 60.0]],
        100.0,
    );
    check([0.0, 0.0, 0.0], [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]], 0.0);

    // Sideways, text keeps its lines, and views that fill have the rest.
    let mut row = Scene::new(Row, 100.0, 50.0, gap(8.0));
    let text = row.text(&[20.0, 20.0]);
    row.add(Canvas, sized(FILL, px(50.0)));
    set(&mut row, text, 0.5);
    assert_eq!(
        row.run()[1..],
        [[0.0, 17.0, 22.0, 16.0], [26.0, 0.0, 74.0, 50.0]]
    );
    assert_eq!(
        row.run_in(true)[1..],
        [[78.0, 17.0, 22.0, 16.0], [0.0, 0.0, 74.0, 50.0]]
    );

    // Lines of a flow break where they don't fit.
    let mut flow = Scene::hugging(Flow, 100.0, gap(10.0));
    let blocks = [0; 3].map(|_| flow.block(40.0, 10.0));
    assert_eq!(flow.run()[3], [0.0, 20.0, 40.0, 10.0]);
    set(&mut flow, blocks[0], 0.2);
    assert_eq!(
        along_x(&flow.run()),
        [[0.0, 8.0], [10.0, 40.0], [60.0, 40.0]]
    );

    // Without an axis, it is the height.
    let mut cell = Scene::hugging(Box, 100.0, plain());
    let block = cell.block(40.0, 40.0);
    set(&mut cell, block, 0.5);
    let boxes = cell.run();
    assert_eq!((boxes[1][2], boxes[1][3], boxes[0][3]), (40.0, 20.0, 20.0));
}

#[test]
fn a_column_without_weight_still_gives_way() {
    let width = |columns: &[Extent], column_span| {
        let mut arena = Arena::default();
        let row = arena.add(None, Row, plain());
        let grid = LayoutStyle {
            width: HUG,
            columns: Tracks::List(columns.into()),
            ..plain()
        };
        let grid = arena.add(Some(row), Grid, grid);
        let wide = LayoutStyle {
            column_span,
            ..sized(px(100.0), px(10.0))
        };
        arena.add(Some(grid), Canvas, wide);
        arena.add(Some(grid), Canvas, sized(px(10.0), px(10.0)));
        arena.layout(row, Size::new(500.0, 500.0), false);
        arena.rect(grid).width
    };
    // u is 100 for the first view, and W is 1.
    assert_eq!(width(&[Extent::Fill(0.0), FILL], 1), 100.0);
    // What covers the second column doesn't widen the first.
    assert_eq!(width(&[HUG, Extent::Fill(0.0)], 2), 10.0);
}

/// A grid with one column that is 100 wide, and these rows.
fn rows(rows: &[Extent], height: Extent) -> Scene {
    let mut scene = Scene::hugging(
        Grid,
        100.0,
        LayoutStyle {
            rows: Some(rows.to_vec().into()),
            gap: 5.0,
            ..plain()
        },
    );
    scene.arena.style_mut(0).height = height;
    scene
}

#[test]
fn rows_that_are_written_out() {
    // A head, what is left, a foot, and one more row that isn't written out.
    let mut page = rows(&[HUG, FILL, px(20.0)], px(200.0));
    for height in [30.0, 10.0, 10.0, 15.0] {
        page.add(Canvas, sized(AUTO, px(height)));
    }
    let row = |scene: &Scene| scene.run()[1..].iter().map(|b| b[1]).collect::<Vec<_>>();
    // 200 - 30 - 20 - 15 - 3 gaps = 120
    assert_eq!(row(&page), [0.0, 35.0, 160.0, 185.0]);
    page.arena.style_mut(0).height = HUG;
    assert_eq!(page.run()[0][3], 30.0 + 10.0 + 20.0 + 15.0 + 15.0);
    // What a row with a weight can't hold sticks out.
    page.arena.style_mut(0).height = px(60.0);
    assert_eq!(row(&page), [0.0, 35.0, 40.0, 65.0]);
    // Empty rows and their gaps count.
    let mut empty = rows(&[px(20.0), HUG, FILL, px(1.0)], HUG);
    assert_eq!(empty.run()[0][3], 36.0);
    // Without a child the grid is as high too.
    empty.add(Canvas, sized(AUTO, px(8.0)));
    assert_eq!(empty.run()[0][3], 36.0);
}

#[test]
fn rows_with_a_weight_hug_together() {
    let mut grid = rows(&[FILL, Extent::Fill(3.0)], HUG);
    grid.add(Canvas, sized(AUTO, px(20.0)));
    grid.add(Canvas, sized(AUTO, px(30.0)));
    // `1fr` is 20, because of the first.
    assert_eq!(grid.run()[0][3], 20.0 + 60.0 + 5.0);
    assert_eq!(grid.run()[2][1], 25.0);
    // Less than one in all doesn't take everything.
    let mut half = rows(&[Extent::Fill(0.5)], HUG);
    half.add(Canvas, sized(AUTO, px(40.0)));
    assert_eq!(half.run()[0][3], 20.0);
    half.arena.style_mut(0).height = px(100.0);
    half.arena.style_mut(1).height = FILL;
    assert_eq!(half.run()[1][3], 50.0);
}

#[test]
fn a_child_in_a_row_with_a_weight_never_makes_others_higher() {
    let mut grid = rows(&[HUG, FILL], HUG);
    let tall = LayoutStyle {
        row_span: 2,
        ..sized(AUTO, px(80.0))
    };
    grid.arena.style_mut(0).columns = Tracks::Count(2);
    grid.add(Canvas, tall);
    let small = grid.add(Canvas, sized(AUTO, px(10.0)));
    let last = grid.add(Canvas, sized(AUTO, FILL));
    let boxes = grid.run();
    assert_eq!(boxes[small as usize][1..], [0.0, 47.5, 10.0]);
    assert_eq!(boxes[last as usize][1..], [15.0, 47.5, 65.0]);
}

#[test]
fn height_that_is_left_goes_to_rows_that_are_not_written_out() {
    let tops = |style: LayoutStyle, count: usize| {
        let mut grid = rows(&[HUG, px(10.0)], px(200.0));
        grid.arena.style_mut(0).align = style.align;
        for _ in 0..count {
            grid.add(Canvas, sized(AUTO, px(30.0)));
        }
        grid.run()[1..].iter().map(|b| b[1]).collect::<Vec<_>>()
    };
    let align = |align| LayoutStyle {
        align: Some(align),
        ..plain()
    };
    // 200 - 30 - 10 - 60 - 3 gaps = 85
    assert_eq!(tops(plain(), 4), [0.0, 35.0, 50.0, 127.5]);
    assert_eq!(tops(plain(), 2), [0.0, 35.0]);
    assert_eq!(tops(align(Align::Stretch), 4)[3], 127.5);
    // 30 high in a row of 10, at the top of it and in the middle.
    assert_eq!(tops(align(Align::Start), 4), [0.0, 35.0, 50.0, 85.0]);
    assert_eq!(tops(align(Align::Center), 4), [0.0, 25.0, 50.0, 85.0]);
}

#[test]
fn a_scroll_scrolls_in_the_row_that_gives_way() {
    let mut grid = rows(&[HUG, FILL, HUG], px(100.0));
    grid.add(Canvas, sized(AUTO, px(20.0)));
    let scroll = grid.add(Scroll, plain());
    grid.arena.add(Some(scroll), Canvas, sized(AUTO, px(500.0)));
    grid.add(Canvas, sized(AUTO, px(10.0)));
    assert_eq!(along_y(&grid.run())[1], [25.0, 60.0]);
    // Around it, a column with too little room makes the grid lower, and with it the scroll.
    let mut column = Scene::new(Column, 100.0, 80.0, plain());
    column.add(Canvas, sized(AUTO, px(30.0)));
    let style = LayoutStyle {
        rows: Some(vec![FILL].into()),
        ..plain()
    };
    let grid = column.add(Grid, style);
    let scroll = column.arena.add(Some(grid), Scroll, plain());
    let long = sized(AUTO, px(500.0));
    column.arena.add(Some(scroll), Canvas, long);
    assert_eq!(column.run()[scroll as usize][3], 50.0);
    // Rows that hug don't give way.
    column.arena.style_mut(grid).rows = Some(vec![HUG].into());
    assert_eq!(column.run()[scroll as usize][3], 500.0);
}

fn fitting(most: u16, fills: bool) -> Tracks {
    Tracks::Fit {
        least: 60.0,
        most,
        fills,
    }
}

#[test]
fn columns_with_a_limit_and_without_empty_ones() {
    let widths = |columns: Tracks, width: f32, spans: &[u16]| {
        let style = LayoutStyle {
            columns,
            gap: 10.0,
            ..plain()
        };
        let mut grid = Scene::hugging(Grid, width, style);
        for &column_span in spans {
            grid.add(
                Canvas,
                LayoutStyle {
                    column_span,
                    ..plain()
                },
            );
        }
        grid.run()[1..].iter().map(|b| b[2]).collect::<Vec<_>>()
    };
    const ALL: u16 = u16::MAX;
    let none = Tracks::NO_LIMIT;
    // Six of 60 fit into 410 with gaps of 10.
    assert_eq!(widths(fitting(none, false), 410.0, &[1]), [60.0]);
    assert_eq!(widths(fitting(4, false), 410.0, &[1]), [95.0]);
    assert_eq!(widths(fitting(9, false), 410.0, &[1]), [60.0]);
    assert_eq!(widths(fitting(4, false), 130.0, &[1]), [60.0]);
    // Three children fill the line, if none asks for all of it.
    let whole = [130.0; 3];
    assert_eq!(widths(fitting(none, true), 410.0, &[1, 1, 1]), whole);
    assert_eq!(widths(fitting(none, true), 410.0, &[1; 7])[6], 60.0);
    assert_eq!(widths(fitting(2, true), 410.0, &[1, 1, 1]), [200.0; 3]);
    assert_eq!(widths(fitting(none, true), 410.0, &[1, ALL]), [60.0, 410.0]);
    assert_eq!(widths(fitting(none, true), 410.0, &[2]), [410.0]);
    // `.all` is every column of a list too.
    assert_eq!(widths(Tracks::Count(3), 410.0, &[ALL, 1]), [410.0, 130.0]);
    // Content alone doesn't say how many fit, so it is one.
    let mut grid = Scene::hugging(Grid, 0.0, plain());
    grid.arena.style_mut(0).width = HUG;
    grid.arena.style_mut(0).columns = fitting(3, true);
    grid.block(70.0, 10.0);
    grid.block(30.0, 10.0);
    assert_eq!(grid.run()[0][2], 70.0);
}

#[test]
fn align_in_a_grid() {
    let place = |inside: Option<Align>, own: Option<Align>, width: Extent| {
        let style = LayoutStyle {
            align: inside,
            rows: Some(vec![px(50.0)].into()),
            ..plain()
        };
        let mut grid = Scene::hugging(Grid, 100.0, style);
        let child = grid.add(
            Box,
            LayoutStyle {
                width,
                align_self: own,
                ..plain()
            },
        );
        grid.arena
            .add(Some(child), Canvas, sized(px(20.0), px(10.0)));
        grid.run()[1]
    };
    let table = [
        (Align::Start, [0.0, 0.0, 100.0, 10.0]),
        (Align::Center, [0.0, 20.0, 100.0, 10.0]),
        (Align::End, [0.0, 40.0, 100.0, 10.0]),
        (Align::Baseline, [0.0, 0.0, 100.0, 10.0]),
        (Align::Stretch, [0.0, 0.0, 100.0, 50.0]),
        (Align::TopStart, [0.0, 0.0, 20.0, 10.0]),
        (Align::Top, [40.0, 0.0, 20.0, 10.0]),
        (Align::TopEnd, [80.0, 0.0, 20.0, 10.0]),
        (Align::BottomStart, [0.0, 40.0, 20.0, 10.0]),
        (Align::Bottom, [40.0, 40.0, 20.0, 10.0]),
        (Align::BottomEnd, [80.0, 40.0, 20.0, 10.0]),
    ];
    for (align, expected) in table {
        assert_eq!(place(Some(align), None, AUTO), expected, "{align:?}");
        assert_eq!(place(None, Some(align), AUTO), expected, "{align:?}");
        assert_eq!(place(Some(Align::Top), Some(align), AUTO), expected);
    }
    // What has a width of its own stands at the start.
    for width in [px(20.0), HUG, part(0.2)] {
        let boxed = place(Some(Align::Center), None, width);
        assert_eq!(boxed, [0.0, 20.0, 20.0, 10.0]);
    }
}

#[test]
fn a_view_with_a_direction_of_its_own() {
    let style = LayoutStyle {
        pad: Edges {
            start: 7.0,
            ..Edges::ZERO
        },
        gap: 10.0,
        ..plain()
    };
    let mut row = Scene::new(Row, 400.0, 20.0, style.clone());
    row.block(50.0, 20.0);
    let inner = row.add(
        Row,
        LayoutStyle {
            width: px(100.0),
            ..style
        },
    );
    let first = row
        .arena
        .add(Some(inner), Canvas, sized(px(20.0), px(20.0)));
    let second = row
        .arena
        .add(Some(inner), Canvas, sized(px(30.0), px(20.0)));
    row.arena.nodes[inner as usize].rtl = Some(true);
    row.arena.turns = true;
    let sides = |boxes: &[[f32; 4]]| [inner, first, second].map(|id| boxes[id as usize][0]);
    // The row stands where it did, 7 + 50 + 10 from the start. In it everything begins at the right.
    assert_eq!(sides(&row.run_in(false)), [67.0, 73.0, 33.0]);
    // From right to left it is the outer row that turns, and nothing changes in the inner one.
    assert_eq!(sides(&row.run_in(true)), [233.0, 73.0, 33.0]);
    row.arena.nodes[inner as usize].rtl = Some(false);
    assert_eq!(sides(&row.run_in(true)), [233.0, 7.0, 37.0]);
}
