//! Where the values of properties come from, and what a change of one leads to.

use mosaic_abi::{Extent, Interaction, NodeKind, PropId, TextAlign, Tristate};

use super::{Spec, World, block, column, px, row, text, view};
use crate::{Cond, Input, NodeId, Point, Size, StyleDef, StyleRule, StyleValue, ThemeId, Value};

const RED: u32 = 0xff00_00ff;
const GREEN: u32 = 0x00ff_00ff;
const BLUE: u32 = 0x0000_ffff;

fn color(c: u32) -> Value {
    Value::Color(c)
}

fn background(world: &World, node: NodeId) -> Value {
    world.scene.prop(node, PropId::Background)
}

fn hovered() -> Cond {
    Cond::Interaction(Interaction::Hovered)
}

/// A pixel as `0xRRGGBB`.
fn pixel(world: &World, x: i32, y: i32) -> u32 {
    let [r, g, b, _] = world.pixels.get(x, y).to_le_bytes();
    u32::from_be_bytes([0, r, g, b])
}

fn world(spec: Spec) -> (World, NodeId) {
    let mut world = World::new(200.0, 100.0);
    let node = world.add(spec);
    world.check();
    (world, node)
}

#[test]
fn later_rules_and_layers_win() {
    let spec = block(20.0, 20.0, RED)
        .when(Cond::Slot(0), &[(PropId::Background, color(GREEN))])
        .when(Cond::Slot(1), &[(PropId::Background, color(BLUE))]);
    let (mut world, node) = world(spec);
    assert_eq!(background(&world, node), color(RED));
    world.set(node, 0, Value::Bool(true));
    world.check();
    assert_eq!(background(&world, node), color(GREEN));
    world.set(node, 1, Value::Bool(true));
    world.check();
    assert_eq!(background(&world, node), color(BLUE));
    world.set(node, 0, Value::Bool(false));
    world.check();
    assert_eq!(pixel(&world, 5, 5), 0x0000ff);

    // The base of a layer on top wins over the rules below it, and has slots of its own.
    let on_top = world.scene.define_style(StyleDef {
        base: vec![(PropId::Background, StyleValue::Slot(0))],
        rules: Vec::new(),
    });
    let layer = world.scene.add_layer(node, on_top);
    assert_eq!(layer, 1);
    world.check();
    // Nothing was given to it yet, which means the default, not what is below.
    assert_eq!(
        background(&world, node),
        Value::default_of(PropId::Background)
    );
    world.scene.set(node, layer, 0, color(0x1234_56ff));
    world.check();
    assert_eq!(background(&world, node), color(0x1234_56ff));
    world.check();
    assert_eq!(pixel(&world, 5, 5), 0x123456);
    world.scene.set(node, layer, 0, Value::Unset);
    world.check();
    assert_eq!(pixel(&world, 5, 5), 0xffffff);
}

#[test]
fn tokens_and_dark() {
    let spec = row().with([
        block(20.0, 20.0, 0).token(PropId::Background, 0),
        block(20.0, 20.0, RED).when(Cond::Dark, &[(PropId::Background, color(BLUE))]),
        block(20.0, 20.0, GREEN).token(PropId::Width, 1),
    ]);
    let mut world = World::new(200.0, 100.0);
    world.scene.set_theme(vec![color(GREEN), px(20.0)], false);
    let node = world.add(spec);
    world.check();
    assert_eq!(
        [5, 25, 45].map(|x| pixel(&world, x, 5)),
        [0x00ff00, 0xff0000, 0x00ff00]
    );
    world.scene.set_theme(vec![color(RED), px(20.0)], false);
    let frame = world.check();
    // Only what uses the token is painted, and nothing is laid out.
    assert_eq!(frame.damage, [mosaic_paint::IRect::new(0, 0, 20, 20)]);
    world.scene.set_theme(vec![color(RED), px(50.0)], true);
    world.check();
    assert_eq!(
        [5, 25, 89].map(|x| pixel(&world, x, 5)),
        [0xff0000, 0x0000ff, 0x00ff00]
    );
    assert_eq!(world.at(world.child(node, 2)), [40.0, 0.0, 50.0, 20.0]);
    // A token that a shorter theme doesn't have counts as not set.
    world.scene.set_theme(vec![], true);
    world.check();
    assert_eq!(world.at(world.child(node, 2))[2], 0.0);
}

#[test]
fn hover_reaches_all_views_around_the_pointer() {
    let lit = |spec: Spec, c: u32| spec.when(hovered(), &[(PropId::Background, color(c))]);
    let spec = lit(block(60.0, 60.0, 0), RED).with([lit(block(20.0, 20.0, 0), GREEN)]);
    let (mut world, node) = world(spec);
    let inner = world.child(node, 0);
    world.point_at(5.0, 5.0);
    world.check();
    assert_eq!(
        [pixel(&world, 5, 5), pixel(&world, 40, 40)],
        [0x00ff00, 0xff0000]
    );
    world.point_at(40.0, 40.0);
    let frame = world.check();
    assert_eq!(frame.damage, [mosaic_paint::IRect::new(0, 0, 20, 20)]);
    assert!(world.scene.is(node, Interaction::Hovered));
    assert!(!world.scene.is(inner, Interaction::Hovered));
    world.point_at(90.0, 5.0);
    world.check();
    assert_eq!(
        [pixel(&world, 5, 5), pixel(&world, 40, 40)],
        [0xffffff, 0xffffff]
    );
}

#[test]
fn what_is_inherited() {
    let blue_when_hovered = column().color(RED).when(
        hovered(),
        &[
            (PropId::Color, color(BLUE)),
            (PropId::TextAlign, Value::Enum(TextAlign::End as u8)),
        ],
    );
    let spec = blue_when_hovered.with([
        column().with([text("inherits").wide()]),
        text("own").color(GREEN),
        // Spans take it from the text around them.
        text("a").with([view(NodeKind::Span).p(PropId::Text, super::string("b"))]),
    ]);
    let (mut world, node) = world(spec.size(150.0, 90.0));
    let looks = |world: &World, node: NodeId| {
        let ix = world.scene.nodes.find(node).unwrap();
        let i = &world.scene.nodes[ix].inherited;
        (i.color, i.align)
    };
    let inner = world.child(world.child(node, 0), 0);
    let own = world.child(node, 1);
    let span = world.child(world.child(node, 2), 0);
    let start = TextAlign::Start;
    assert_eq!(looks(&world, inner), (RED, start));
    assert_eq!(looks(&world, own), (GREEN, start));
    assert_eq!(looks(&world, span), (RED, start));
    let pixels = world.pixels.clone();
    world.point_at(5.0, 85.0);
    world.check();
    assert_eq!(looks(&world, inner), (BLUE, TextAlign::End));
    assert_eq!(looks(&world, own), (GREEN, TextAlign::End));
    assert_eq!(looks(&world, span).0, BLUE);
    assert_ne!(pixels.pixels(), world.pixels.pixels());
    // Moving a view elsewhere changes what it inherits.
    world.scene.insert(world.scene.root(), inner, None);
    world.check();
    assert_eq!(looks(&world, inner).0, looks(&world, world.scene.root()).0);
    world.point_at(195.0, 95.0);
    world.scene.insert(node, inner, None);
    world.check();
    assert_eq!(looks(&world, inner), (RED, start));
}

#[test]
fn conditions_about_widths() {
    let narrow = |from: f32, to: f32| {
        block(10.0, 10.0, RED).when(
            Cond::SelfWidth(from, to),
            &[(PropId::Background, color(GREEN))],
        )
    };
    let spec = row().wide().with([
        // A component of a certain width: what is inside goes by that, and it itself too.
        column()
            .p(PropId::Width, Value::Extent(Extent::Ratio(0.5)))
            .watch()
            .when(
                Cond::SelfWidth(120.0, f32::INFINITY),
                &[(PropId::PadTop, Value::F32(7.0))],
            )
            .with([row().with([narrow(0.0, 120.0)])]),
        // Outside of any component, the window counts.
        narrow(0.0, 220.0),
        block(10.0, 10.0, RED).when(
            Cond::WindowWidth(220.0, 300.0),
            &[(PropId::Background, color(GREEN))],
        ),
    ]);
    let (mut world, node) = world(spec);
    let part = world.child(node, 0);
    let inner = world.child(world.child(part, 0), 0);
    let looks = |world: &World| {
        [inner, world.child(node, 1), world.child(node, 2)]
            .map(|n| background(world, n) == color(GREEN))
    };
    assert_eq!(world.at(part)[2], 100.0);
    assert_eq!(looks(&world), [true, true, false]);
    world.resize(230.0, 100.0, 1.0);
    world.check();
    assert_eq!(looks(&world), [true, false, true]);
    world.resize(260.0, 100.0, 1.0);
    world.check();
    assert_eq!(world.at(part)[2], 130.0);
    assert_eq!(looks(&world), [false, false, true]);
    assert_eq!(world.at(inner)[1], 7.0);
    world.resize(300.0, 100.0, 1.0);
    world.check();
    assert_eq!(looks(&world), [false, false, false]);
}

#[test]
fn disabled_and_checked_come_from_properties() {
    let spec = column()
        .slot(PropId::Disabled, 0)
        .with([block(10.0, 10.0, RED)
            .slot(PropId::Checked, 0)
            .when(
                Cond::Interaction(Interaction::Disabled),
                &[(PropId::Background, color(BLUE))],
            )
            .when(
                Cond::Interaction(Interaction::Checked),
                &[(PropId::Width, px(30.0))],
            )]);
    let (mut world, node) = world(spec);
    let inner = world.child(node, 0);
    world.set(node, 0, Value::Bool(true));
    world.check();
    // Everything in something that is disabled is disabled.
    assert!(world.scene.is(inner, Interaction::Disabled));
    assert_eq!(pixel(&world, 5, 5), 0x0000ff);
    world.set(inner, 0, Value::Enum(Tristate::On as u8));
    world.check();
    assert_eq!(world.at(inner)[2], 30.0);
    world.set(node, 0, Value::Unset);
    world.set(inner, 0, Value::Unset);
    world.check();
    assert_eq!(pixel(&world, 5, 5), 0xff0000);
    assert_eq!(world.at(inner)[2], 10.0);
}

#[test]
fn reduced_motion() {
    let spec =
        block(10.0, 10.0, RED).when(Cond::ReducedMotion, &[(PropId::Background, color(GREEN))]);
    let (mut world, _) = world(spec);
    world.scene.set_reduced_motion(true);
    world.check();
    assert_eq!(pixel(&world, 5, 5), 0x00ff00);
}

#[test]
fn a_pointer_that_can_hover() {
    let spec = block(10.0, 10.0, RED).when(Cond::CanHover, &[(PropId::Background, color(GREEN))]);
    let (mut world, _) = world(spec);
    assert_eq!(pixel(&world, 5, 5), 0x00ff00);
    world.scene.set_can_hover(false);
    world.check();
    assert_eq!(pixel(&world, 5, 5), 0xff0000);
}

#[test]
fn only_layout_properties_lay_out() {
    let custom = view(NodeKind::Custom).with([block(20.0, 20.0, RED)
        .slot(PropId::Background, 0)
        .slot(PropId::Height, 1)]);
    let (mut world, node) = world(custom);
    let inner = world.child(node, 0);
    world.set(inner, 0, color(RED));
    world.set(inner, 1, px(20.0));
    world.check();
    world.host.arranged = 0;
    world.set(inner, 0, color(BLUE));
    world.check();
    assert_eq!(pixel(&world, 5, 5), 0x0000ff);
    assert_eq!(world.host.arranged, 0);
    world.set(inner, 1, px(30.0));
    world.check();
    assert!(world.host.arranged > 0);
    assert_eq!(world.at(node)[3], 30.0);
}

#[test]
fn says_what_a_view_could_have() {
    let spec = block(20.0, 20.0, RED)
        .when(Cond::Slot(0), &[(PropId::Background, color(GREEN))])
        .when(Cond::Slot(1), &[(PropId::Background, color(BLUE))]);
    let (mut world, node) = world(spec);
    world.set(node, 0, Value::Bool(true));
    world.check();
    // The strongest is first, whether it applies or not.
    let said = world.scene.said(node, PropId::Background);
    assert_eq!(
        said,
        [
            (false, color(BLUE)),
            (true, color(GREEN)),
            (true, color(RED))
        ]
    );
    assert_eq!(world.scene.said(node, PropId::Opacity), []);
}

#[test]
fn knows_the_size_before_the_layout_gives_another() {
    let spec = column().f(PropId::PadTop, 3.0).p(PropId::Width, px(100.0));
    let (world, node) = world(spec.with([block(20.0, 20.0, RED)]));
    assert_eq!(world.at(node)[2..], [100.0, 23.0]);
    let (natural, least) = world.scene.natural_size(node).unwrap();
    assert_eq!((natural.height, least <= natural.width), (23.0, true));
}

#[test]
fn nothing_happens_for_the_same_value() {
    let (mut world, node) = world(block(20.0, 20.0, RED).slot(PropId::Background, 0));
    world.set(node, 0, color(BLUE));
    world.frame();
    world.set(node, 0, color(BLUE));
    assert!(world.scene.is_settled());
    // Twice changed is not changed.
    world.set(node, 0, color(RED));
    world.set(node, 0, color(BLUE));
    assert!(world.check().is_unchanged());
}

#[test]
fn nodes_with_the_same_styles_share_them() {
    let mut world = World::new(200.0, 100.0);
    let def = StyleDef {
        base: vec![(PropId::Width, StyleValue::Const(px(5.0)))],
        rules: vec![StyleRule {
            cond: Cond::Slot(0),
            values: vec![(PropId::Height, StyleValue::Const(px(5.0)))],
        }],
    };
    let style = world.scene.define_style(def.clone());
    let other = world.scene.define_style(StyleDef::default());
    let nodes: Vec<NodeId> = (0..100)
        .map(|_| {
            let node = world.scene.create(NodeKind::Box, style);
            world.scene.add_layer(node, other);
            world.scene.insert(world.scene.root(), node, None);
            node
        })
        .collect();
    // One for nothing, one for the root, and two for the nodes.
    assert!(
        world.scene.sheets.stacks.len() <= 4,
        "{}",
        world.scene.sheets.stacks.len()
    );
    world.set(nodes[50], 0, Value::Bool(true));
    world.check();
    let heights: Vec<f32> = nodes.iter().map(|&n| world.at(n)[3]).collect();
    assert_eq!(heights.iter().filter(|&&h| h == 5.0).count(), 1);
    assert_eq!(heights[50], 5.0);
}

#[test]
fn a_limit_is_a_length_or_something_else() {
    let part = Value::Extent(Extent::Ratio(0.5));
    let wide = || block(300.0, 10.0, RED);
    // The two properties come in any order, and a length wins.
    let first = wide()
        .p(PropId::MaxWidthSize, part.clone())
        .slot(PropId::MaxWidth, 0);
    let second = wide()
        .slot(PropId::MaxWidth, 0)
        .p(PropId::MaxWidthSize, part);
    for spec in [first, second] {
        let mut world = World::new(200.0, 100.0);
        let node = world.add(column().with([spec]));
        let limited = world.child(node, 0);
        for (length, width) in [(f32::NAN, 100.0), (40.0, 40.0), (f32::NAN, 100.0)] {
            world.set(limited, 0, Value::F32(length));
            world.check();
            assert_eq!(world.at(limited)[2], width, "{length}");
        }
    }
    let mut world = World::new(200.0, 100.0);
    let hugs = column()
        .p(PropId::Width, Value::Extent(Extent::Px(300.0)))
        .p(PropId::MaxWidthSize, Value::Extent(Extent::Hug));
    let node = world.add(column().with([hugs.with([block(70.0, 10.0, BLUE)])]));
    world.check();
    assert_eq!(world.at(world.child(node, 0))[2], 70.0);
}

#[test]
fn values_that_make_no_sense() {
    let bad = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -5.0,
        f32::MAX,
        f32::MIN,
    ];
    let props = [
        PropId::MinWidth,
        PropId::MaxWidth,
        PropId::PadStart,
        PropId::BorderTop,
        PropId::Gap,
        PropId::Aspect,
        PropId::Fill,
        PropId::RadiusTopStart,
        PropId::Opacity,
        PropId::Blur,
        PropId::BackdropBlur,
        PropId::Scale,
        PropId::Rotate,
        PropId::OffsetX,
        PropId::OffsetY,
    ];
    for prop in props {
        for v in bad {
            let spec = column()
                .f(prop, v)
                .fill(RED)
                .with([block(10.0, 10.0, BLUE).f(prop, v), text("x").f(prop, v)]);
            let mut world = World::new(200.0, 100.0);
            world.add(spec);
            world.check();
            world.input(Input::Wheel {
                time: 0.0,
                position: Point::new(v, v),
                delta: Point::new(v, v),
                precise: true,
                modifiers: Default::default(),
            });
            world.point_at(v, 3.0);
            world.check();
        }
    }
    // The wrong kind of value counts as none.
    let mut world = World::new(200.0, 100.0);
    let node = world.add(
        block(10.0, 10.0, RED)
            .slot(PropId::Width, 0)
            .slot(PropId::Text, 1),
    );
    world.set(node, 0, super::string("wide"));
    world.set(node, 1, Value::F32(3.0));
    world.set(node, 200, Value::F32(3.0));
    world.check();
    world.resize(f32::NAN, f32::INFINITY, f32::NAN);
    world.check();
    assert_eq!(world.scene.window_size(), Size::default());
}

/// Every text begins at the side where the window does. Its letters decide in which direction it goes from there, or its style.
#[test]
fn text_has_its_own_direction() {
    let mut world = World::new(200.0, 200.0);
    let words = |words: &str| text(words).wide();
    let given = words("1.").p(PropId::TextDirection, Value::Enum(1));
    let node = world.add(column().wide().with([
        words("Hb."),
        words("\u{5d0}\u{5d1}."),
        words("1."),
        given,
        words("Hb.").p(PropId::TextAlign, Value::Enum(2)),
    ]));
    // The first and last column of pixels with something in it, and whether that is a full stop.
    let ink = |world: &World, n| {
        let [_, y, _, h] = world.at(world.child(node, n));
        let is_inked = |x: &i32| {
            let mut rows = y as i32..(y + h) as i32;
            rows.any(|y| world.pixels.get(*x, y) != world.pixels.get(100, 199))
        };
        let all: Vec<i32> = (0..200).filter(is_inked).collect();
        // The stop is as low as the baseline, and nothing of it is above the middle of the line.
        let is_stop = |x: i32| {
            let mut rows = y as i32..(y + h / 2.0) as i32;
            rows.all(|y| world.pixels.get(x, y) == world.pixels.get(100, 199))
        };
        [all[0], all[all.len() - 1]].map(|x| (x, is_stop(x)))
    };
    for rtl in [false, true] {
        world.scene.set_rtl(rtl);
        world.check();
        for (n, stop_first) in [(0, false), (1, true), (2, false), (3, true), (4, false)] {
            let [first, last] = ink(&world, n);
            let at_right = rtl != (n == 4);
            assert_eq!([first.0 > 100, last.0 > 100], [at_right; 2], "{n} {rtl}");
            assert_eq!([first.1, last.1], [stop_first, !stop_first], "{n} {rtl}");
        }
    }
}

/// A part of the window with another theme has its tokens, its `dark`, and starts again with the window's values.
#[test]
fn parts_with_their_own_theme() {
    let mut world = World::new(200.0, 200.0);
    let colors = |all: [u32; 2]| all.map(Value::Color).to_vec();
    world
        .scene
        .set_theme(colors([0x1111_11ff, 0xaaaa_aaff]), false);
    let night = world
        .scene
        .define_theme(colors([0xeeee_eeff, 0x2222_22ff]), true);
    let own = column()
        .token(PropId::Color, 0)
        .p(PropId::TextAlign, Value::Enum(1))
        .style;
    let own = world.scene.define_style(own);
    world.scene.add_layer(world.scene.root(), own);
    let part = || {
        let inner = text("inner").when(Cond::Dark, &[(PropId::Opacity, Value::F32(0.5))]);
        column().token(PropId::Background, 1).with([inner])
    };
    let node = world.add(column().color(0xff00_00ff).with([part(), part()]));
    let [plain, themed] = [0, 1].map(|n| world.child(node, n));
    world.scene.use_theme(themed, Some(night));
    world.check();
    let all = |world: &World, part: NodeId| {
        let inner = world.child(part, 0);
        let s = &world.scene;
        [
            s.prop(part, PropId::Background),
            s.prop(inner, PropId::Color),
            s.prop(inner, PropId::Opacity),
            s.prop(inner, PropId::TextAlign),
        ]
    };
    let expected = |back, color, opacity| {
        [
            Value::Color(back),
            Value::Color(color),
            Value::F32(opacity),
            Value::Enum(1),
        ]
    };
    let plain_values = expected(0xaaaa_aaff, 0xff00_00ff, 1.0);
    let night_values = expected(0x2222_22ff, 0xeeee_eeff, 0.5);
    assert_eq!(all(&world, plain), plain_values);
    assert_eq!(all(&world, themed), night_values);
    // The window's theme means nothing to it.
    world
        .scene
        .set_theme(colors([0x3333_33ff, 0xbbbb_bbff]), true);
    world.check();
    assert_eq!(all(&world, plain), expected(0xbbbb_bbff, 0xff00_00ff, 0.5));
    assert_eq!(all(&world, themed), night_values);
    world
        .scene
        .set_theme(colors([0x1111_11ff, 0xaaaa_aaff]), false);
    // Views take the theme of the place they come to.
    let moved = world.child(plain, 0);
    world.scene.insert(themed, moved, None);
    world.check();
    assert_eq!(
        world.scene.prop(moved, PropId::Color),
        Value::Color(0xeeee_eeff)
    );
    // Other values of the window reach it too.
    let other = column().p(PropId::FocusRing, Value::Color(0x55)).style;
    let other = world.scene.define_style(other);
    world.scene.add_layer(world.scene.root(), other);
    world.check();
    assert_eq!(
        world.scene.prop(moved, PropId::FocusRing),
        Value::Color(0x55)
    );
    // And so do other values of its own theme, for the window's styles too.
    world
        .scene
        .change_theme(night, colors([0xdddd_ddff, 0x4444_44ff]), false);
    world.check();
    assert_eq!(all(&world, themed), expected(0x4444_44ff, 0xdddd_ddff, 1.0));
    let [back, ..] = &plain_values;
    assert_eq!(world.scene.prop(plain, PropId::Background), *back);
    world.scene.use_theme(themed, None);
    world.check();
    assert_eq!(all(&world, themed), plain_values);
    assert_eq!(
        world.scene.prop(moved, PropId::Color),
        Value::Color(0xff00_00ff)
    );
}

/// A theme on another one gives what the program has said that the two make together, wherever it comes to lie on it.
#[test]
fn themes_on_each_other() {
    let mut world = World::new(200.0, 200.0);
    let color = |n: u32| vec![Value::Color(n)];
    world.scene.set_theme(color(1), false);
    let [loud, roomy, both, moved] =
        [2, 3, 4, 5].map(|n| world.scene.define_theme(color(n), n == 4));
    let own = column().token(PropId::Color, 0).style;
    let own = world.scene.define_style(own);
    world.scene.add_layer(world.scene.root(), own);
    let inner = text("a").when(Cond::Dark, &[(PropId::Opacity, Value::F32(0.5))]);
    let node = world.add(column().with([column().with([inner])]));
    let part = world.child(node, 0);
    let inner = world.child(part, 0);
    let shown = |world: &mut World| {
        world.check();
        let of = |prop| world.scene.prop(inner, prop);
        let (Value::Color(color), Value::F32(opacity)) = (of(PropId::Color), of(PropId::Opacity))
        else {
            panic!("they are numbers");
        };
        (color, opacity < 1.0)
    };
    world.scene.use_theme(part, Some(roomy));
    assert_eq!(shown(&mut world), (3, false));
    // It can also be said later.
    let of_window = [ThemeId::WINDOW, loud, moved];
    world.scene.set_laid([[loud, roomy, both]]);
    assert_eq!(shown(&mut world), (3, false));
    world.scene.use_theme(node, Some(loud));
    assert_eq!(shown(&mut world), (4, true));
    world.scene.change_theme(both, color(6), false);
    assert_eq!(shown(&mut world), (6, false));
    // What a call gives the root of a component lies below what that has itself, whichever comes first.
    world.scene.use_theme(node, None);
    world.scene.use_theme_around(part, 1, Some(loud));
    assert_eq!(shown(&mut world), (6, false));
    world.scene.use_theme_around(part, 2, Some(roomy));
    assert_eq!(shown(&mut world), (6, false));
    world.scene.use_theme_around(part, 1, None);
    assert_eq!(shown(&mut world), (3, false));
    world.scene.use_theme(part, Some(loud));
    world.scene.use_theme_around(part, 2, None);
    assert_eq!(shown(&mut world), (2, false));
    // The window has a theme too, which is another one later.
    world.scene.set_laid([of_window]);
    assert_eq!(shown(&mut world), (5, false));
    world.scene.set_laid([]);
    assert_eq!(shown(&mut world), (2, false));
}
