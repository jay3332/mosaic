//! Whole windows, to look at. With `MOSAIC_PICTURES=<folder>` they are written there as PNG files. The tests check some
//! points of them, and that painting a part gives the same as painting everything.

use std::rc::Rc;

use mosaic_abi::{
    Align, Anchor, Blend, Extent, Fit, Interaction, Justify, NodeKind, Overflow, PropId, TextAlign,
};
use mosaic_paint::{IRect, Pixmap};

use super::{Spec, World, block, column, row, text, view};
use crate::{
    Cond, FillRule, Icon, ImageRef, Input, Paint, Path, Picture, Point, Rect, ShadowLayer, Size,
    Stop, Str, Stroke, Tracks, Value,
};

const WHITE: u32 = 0xffff_ffff;
const INK: u32 = 0x1a1a_24ff;
const MUTED: u32 = 0x6b6b_7aff;
const LINE: u32 = 0xe2e2_eaff;
const ACCENT: u32 = 0x3b5b_fdff;

fn centered(spec: Spec) -> Spec {
    spec.p(PropId::Align, Value::Enum(Align::Center as u8))
}

fn gap(spec: Spec, by: f32) -> Spec {
    spec.f(PropId::Gap, by)
}

fn shadow(spec: Spec, layers: &[(f32, f32, f32, u32, bool)]) -> Spec {
    let layers = layers
        .iter()
        .map(|&(y, blur, spread, color, inset)| ShadowLayer {
            x: 0.0,
            y,
            blur,
            spread,
            color,
            inset,
        });
    spec.p(PropId::Shadow, Value::Shadow(layers.collect()))
}

fn paint(spec: Spec, paint: Paint) -> Spec {
    spec.p(PropId::Background, Value::Paint(Rc::new(paint)))
}

fn stops(colors: &[u32]) -> Vec<Stop> {
    let last = (colors.len() - 1).max(1) as f32;
    let each = colors.iter().enumerate();
    each.map(|(n, &color)| Stop {
        color,
        at: n as f32 / last,
    })
    .collect()
}

fn icon(path: &str, side: f32, color: u32) -> Spec {
    let icon = Icon {
        name: "test".into(),
        size: 24.0,
        path: path.into(),
        stroke: 2.0,
        fill_rule: FillRule::NonZero,
        mirrored: false,
    };
    view(NodeKind::Icon)
        .size(side, side)
        .p(PropId::Data, Value::Icon(Rc::new(icon)))
        .color(color)
}

const CHECK: &str = "M5 12l5 5L20 7";
const SEARCH: &str = "M11 4a7 7 0 1 0 0 14a7 7 0 0 0 0-14zM16 16l4.5 4.5";
const HOUSE: &str = "M4 11l8-7l8 7v9h-5v-6h-6v6H4z";

fn button(label: &str, main: bool) -> Spec {
    let (back, front) = if main { (ACCENT, WHITE) } else { (WHITE, INK) };
    let spec = centered(row())
        .f(PropId::PadStart, 14.0)
        .f(PropId::PadEnd, 14.0)
        .f(PropId::Height, 0.0)
        .p(PropId::Height, Value::Extent(Extent::Px(34.0)))
        .fill(back)
        .radius(8.0)
        .p(PropId::Focusable, Value::Bool(true))
        .p(PropId::FocusRing, Value::Color(ACCENT))
        .when(
            Cond::Interaction(Interaction::Hovered),
            &[(PropId::Background, Value::Color(0xf0f0_f6ff))],
        )
        .with([text(label).font(14.0, 20.0, 600).color(front)]);
    if main { spec } else { spec.border(1.0, LINE) }
}

fn photo() -> Picture {
    let mut pixels = Pixmap::new(96, 64);
    for (n, pixel) in pixels.pixels_mut().iter_mut().enumerate() {
        let (x, y) = ((n % 96) as i32, (n / 96) as i32);
        let sun = (x - 70).pow(2) + (y - 18).pow(2) < 100;
        let hill = y > 40 + (x - 30) * (x - 30) / 120;
        let color = match (sun, hill) {
            (_, true) => [40, 120 - y as u8, 60, 255],
            (true, _) => [255, 220, 90, 255],
            _ => [110 + y as u8, 170 + y as u8, 240, 255],
        };
        *pixel = u32::from_ne_bytes(color);
    }
    Picture::new(mosaic_paint::Image::new(pixels))
}

fn app() -> Spec {
    let entry = |name: &str, path: &str, on: bool| {
        let color = if on { ACCENT } else { MUTED };
        let spec = gap(centered(row()), 10.0).wide().pad(8.0).radius(8.0);
        let spec = if on { spec.fill(0xe6ea_ffff) } else { spec };
        spec.with([
            icon(path, 18.0, color),
            text(name).font(14.0, 20.0, 500).color(color),
        ])
    };
    let side = gap(column(), 4.0)
        .p(PropId::Width, Value::Extent(Extent::Px(180.0)))
        .pad(12.0)
        .fill(0xf7f7_fbff)
        .f(PropId::BorderEnd, 1.0)
        .lines(LINE)
        .with([
            text("Workspace").font(12.0, 24.0, 600).color(MUTED),
            entry("Home", HOUSE, true),
            entry("Search", SEARCH, false),
            entry("Done", CHECK, false),
        ]);
    let top = gap(centered(row()), 8.0)
        .wide()
        .f(PropId::BorderBottom, 1.0)
        .lines(LINE)
        .pad(12.0)
        .with([
            text("Projects").font(20.0, 28.0, 700).f(PropId::Fill, 1.0),
            button("Import", false),
            button("New project", true),
        ]);
    let card = |title: &str, words: &str, colors: [u32; 2]| {
        let back = Paint::Linear {
            angle: 135.0,
            stops: stops(&colors),
        };
        let picture = view(NodeKind::Image)
            .p(PropId::Source, Value::Image(crate::ImageRef(1)))
            .p(PropId::Fit, Value::Enum(Fit::Cover as u8))
            .wide()
            .p(PropId::Height, Value::Extent(Extent::Px(70.0)));
        let badge = paint(centered(row()).pad(3.0).radius(10.0), back)
            .f(PropId::PadStart, 8.0)
            .f(PropId::PadEnd, 8.0)
            .with([text("New").font(11.0, 14.0, 600).color(WHITE)]);
        let body = gap(column(), 6.0).pad(12.0).wide().with([
            gap(centered(row()), 8.0).wide().with([
                text(title).font(15.0, 20.0, 600).f(PropId::Fill, 1.0),
                badge,
            ]),
            text(words)
                .font(13.0, 18.0, 400)
                .color(MUTED)
                .p(PropId::Overflow, Value::Enum(Overflow::Ellipsis as u8))
                .p(PropId::MaxLines, Value::I32(2)),
        ]);
        let card = column()
            .fill(WHITE)
            .radius(12.0)
            .p(PropId::Clip, Value::Bool(true))
            .border(1.0, LINE)
            .with([picture, body]);
        shadow(
            card,
            &[
                (1.0, 2.0, 0.0, 0x0000_0014, false),
                (8.0, 24.0, -4.0, 0x0000_0020, false),
            ],
        )
    };
    let cards = gap(view(NodeKind::Grid), 16.0)
        .p(
            PropId::Columns,
            Value::Tracks(Rc::new(Tracks::Fit {
                min: 170.0,
                most: 0,
                fills: false,
            })),
        )
        .wide()
        .pad(16.0)
        .with([
            card(
                "Garden",
                "Everything that has to be done before the winter comes, and after it.",
                [0xff7a_59ff, 0xff3d_81ff],
            ),
            card("Kitchen", "Recipes", [0x36d1_dcff, 0x5b86_e5ff]),
            card(
                "A long name that needs more lines",
                "Notes about the trip to the sea with everyone from the office.",
                [0x11998eff, 0x38ef_7dff],
            ),
            card("Music", "Songs to learn", [0xf795_1eff, 0xffd2_00ff]),
        ]);
    let scroll = view(NodeKind::Scroll)
        .wide()
        .f(PropId::Fill, 1.0)
        .with([cards]);
    row()
        .wide()
        .grow()
        .color(INK)
        .font(14.0, 20.0, 400)
        .fill(WHITE)
        .with([
            side.p(PropId::Height, Value::Extent(Extent::Fill(1.0))),
            column()
                .f(PropId::Fill, 1.0)
                .p(PropId::Height, Value::Extent(Extent::Fill(1.0)))
                .with([top, scroll]),
        ])
}

/// The color of a pixel as `0xRRGGBB`.
fn pixel(world: &World, x: i32, y: i32) -> u32 {
    let [r, g, b, _] = world.pixels.get(x, y).to_ne_bytes();
    u32::from_be_bytes([0, r, g, b])
}

#[test]
fn application() {
    for (scale, name) in [(1.0, "app"), (2.0, "app-2x")] {
        let mut world = World::new(640.0, 420.0);
        world.resize(640.0, 420.0, scale);
        world.host.images.insert(1, photo());
        let node = world.add(app());
        world.check();
        let part = world.child(node, 1);
        let top = world.child(part, 0);
        let import = world.child(top, 1);
        let [x, y, w, h] = world.at(import);
        assert_eq!(h, 34.0);
        world.point_at(x + w / 2.0, y + h / 2.0);
        world.scene.focus(Some(import), true);
        world.check();
        let k = |v: f32| (v * scale) as i32;
        assert_eq!(pixel(&world, k(x + 6.0), k(y + 6.0)), 0xf0f0f6);
        // The ring is around it.
        assert_eq!(pixel(&world, k(x + w / 2.0), k(y - 3.0)), 0x3b5bfd);
        world.save(name);
        let scroll = world.child(part, 1);
        world.scene.scroll_to(scroll, Point::new(0.0, 90.0));
        let frame = world.check();
        assert_eq!(frame.moves.len(), 1);
        world.save(&format!("{name}-scrolled"));
    }
}

/// Rings lie over siblings that come later, but not over those with a higher `z`.
#[test]
fn rings_over_siblings() {
    const RING: u32 = 0x3b5bfd;
    let tile = |color| {
        block(40.0, 40.0, color)
            .p(PropId::Focusable, Value::Bool(true))
            .slot(PropId::Z, 0)
            .slot(PropId::Rotate, 1)
            .p(PropId::Focusable, Value::Bool(true))
    };
    let mut world = World::new(200.0, 80.0);
    let node = world.add(
        row()
            .pad(20.0)
            .p(PropId::FocusRing, Value::Color(RING << 8 | 0xff))
            .with([tile(0xff00_00ff), tile(0x00ff_00ff), tile(0x0000_ffff)]),
    );
    let tiles = [0, 1, 2].map(|n| world.child(node, n));
    let sides = |world: &World| [57, 102].map(|x| pixel(world, x, 40));
    world.scene.focus(Some(tiles[1]), true);
    world.check();
    assert_eq!(sides(&world), [RING, RING]);
    // Turned by a half, it is the same from outside.
    world.set(tiles[1], 1, Value::F32(180.0));
    world.check();
    assert_eq!(sides(&world), [RING, RING]);
    world.set(tiles[2], 0, Value::I32(1));
    world.check();
    assert_eq!(sides(&world), [RING, 0x0000ff]);
    world.set(tiles[1], 0, Value::I32(1));
    world.check();
    assert_eq!(sides(&world), [RING, RING]);
    world.set(tiles[0], 0, Value::I32(2));
    world.check();
    assert_eq!(sides(&world), [0xff0000, RING]);
}

#[test]
fn effects() {
    let mut world = World::new(620.0, 470.0);
    world.host.images.insert(1, photo());
    let tile = |spec: Spec, name: &str| {
        gap(centered(column()), 8.0).with([spec, text(name).font(11.0, 14.0, 400).color(MUTED)])
    };
    let sample = || block(80.0, 60.0, 0xd8de_ffff);
    let gradient = |fill: Paint| paint(sample().radius(10.0), fill);
    let rainbow = [0xff3b_30ff, 0xffcc_00ff, 0x34c7_59ff, 0x007a_ffff];
    let stripes = |spec: Spec| {
        let bars = [0xff3b_30ff, 0x34c7_59ff, 0x007a_ffff].map(|c| block(20.0, 60.0, c));
        spec.with([row().with(bars)])
    };
    let front = |spec: Spec| {
        view(NodeKind::Box).with([
            stripes(sample()),
            spec.size(60.0, 40.0)
                .f(PropId::OffsetX, 10.0)
                .f(PropId::OffsetY, 10.0),
        ])
    };
    let blend = |mode: Blend| {
        let spec = block(60.0, 40.0, 0xff95_00ff).p(PropId::Blend, Value::Enum(mode as u8));
        front(spec)
    };
    let tiles = [
        tile(
            gradient(Paint::Linear {
                angle: 90.0,
                stops: stops(&rainbow),
            }),
            "linear 90",
        ),
        tile(
            gradient(Paint::Linear {
                angle: 135.0,
                stops: stops(&[0xff3b_30ff, 0x007a_ff00]),
            }),
            "to clear",
        ),
        tile(
            gradient(Paint::Radial {
                x: 0.3,
                y: 0.3,
                radius: 0.8,
                stops: stops(&rainbow),
            }),
            "radial",
        ),
        tile(
            gradient(Paint::Conic {
                x: 0.5,
                y: 0.5,
                angle: 0.0,
                stops: stops(&rainbow),
            }),
            "conic",
        ),
        tile(
            gradient(Paint::Layers(vec![
                Paint::Linear {
                    angle: 180.0,
                    stops: stops(&[0x0000_0000, 0x0000_00c0]),
                },
                Paint::Picture(crate::ImageRef(1)),
            ])),
            "picture, shade",
        ),
        tile(gradient(Paint::Solid(0xffcc_0080)), "half clear"),
        tile(
            sample()
                .f(PropId::RadiusTopStart, 30.0)
                .f(PropId::RadiusBottomEnd, 14.0),
            "two corners",
        ),
        tile(sample().radius(500.0).border(3.0, ACCENT), "round, border"),
        tile(
            sample()
                .f(PropId::BorderStart, 6.0)
                .f(PropId::BorderBottom, 2.0)
                .lines(ACCENT)
                .radius(12.0),
            "two edges",
        ),
        tile(
            shadow(
                sample().fill(WHITE).radius(10.0),
                &[(6.0, 16.0, 0.0, 0x0000_0040, false)],
            ),
            "shadow",
        ),
        tile(
            shadow(
                sample().fill(WHITE).radius(10.0),
                &[(3.0, 8.0, 0.0, 0x0000_0070, true)],
            ),
            "inset",
        ),
        tile(
            shadow(
                sample().fill(WHITE).radius(10.0),
                &[(0.0, 0.0, 4.0, 0x007a_ff80, false)],
            ),
            "spread",
        ),
        tile(stripes(sample()).f(PropId::Blur, 4.0), "blur"),
        tile(
            front(
                block(0.0, 0.0, 0xffff_ff40)
                    .f(PropId::BackdropBlur, 12.0)
                    .radius(8.0),
            ),
            "backdrop blur",
        ),
        tile(blend(Blend::Multiply), "multiply"),
        tile(blend(Blend::Screen), "screen"),
        tile(
            front(stripes(view(NodeKind::Box)).f(PropId::Opacity, 0.5)),
            "opacity",
        ),
        tile(
            stripes(sample())
                .p(PropId::Clip, Value::Bool(true))
                .radius(20.0),
            "clip",
        ),
        tile(
            stripes(sample())
                .f(PropId::Rotate, 20.0)
                .f(PropId::Scale, 0.8),
            "rotate, scale",
        ),
        tile(
            stripes(sample().radius(20.0).p(PropId::Clip, Value::Bool(true)))
                .f(PropId::Rotate, -15.0),
            "clip, rotate",
        ),
        tile(
            row().with([
                icon(HOUSE, 30.0, ACCENT),
                icon(SEARCH, 24.0, INK),
                icon(CHECK, 16.0, 0x34c7_59ff),
            ]),
            "icons",
        ),
        tile(
            view(NodeKind::Image)
                .size(80.0, 60.0)
                .fill(LINE)
                .p(PropId::Source, Value::Image(crate::ImageRef(1)))
                .p(PropId::Fit, Value::Enum(Fit::Contain as u8)),
            "contain",
        ),
        tile(
            view(NodeKind::Canvas).size(80.0, 60.0).fill(0xf7f7_fbff),
            "canvas",
        ),
    ];
    world.host.draw = Some(Box::new(|_, canvas, size| {
        let stroke = |width: f32, dash: Vec<f32>| Stroke {
            width,
            color: ACCENT,
            cap: crate::Cap::Round,
            join: crate::Join::Miter,
            dash,
            dash_offset: 0.0,
        };
        let middle = Point::new(size.width / 2.0, size.height / 2.0);
        canvas.fill_circle(middle, 14.0, &Paint::Solid(0xffcc_00ff));
        canvas.arc(middle, 22.0, 0.0, 270.0, stroke(3.0, vec![]));
        canvas.line(
            Point::new(4.0, 56.0),
            Point::new(76.0, 56.0),
            stroke(2.0, vec![6.0, 5.0]),
        );
        canvas.save();
        canvas.translate(Point::new(66.0, 12.0));
        canvas.rotate(45.0);
        canvas.stroke_rect(Rect::new(-5.0, -5.0, 10.0, 10.0), stroke(1.5, vec![]), 2.0);
        canvas.restore();
        let path = Path::from_svg("M4 40L14 20L24 34").expect("a path");
        canvas.stroke_path(path, stroke(2.0, vec![]));
    }));
    let grid = view(NodeKind::Grid)
        .p(PropId::Columns, Value::Tracks(Rc::new(Tracks::Count(6))))
        .f(PropId::Gap, 16.0)
        .wide()
        .with(tiles);
    world.add(column().wide().grow().pad(16.0).fill(WHITE).with([grid]));
    world.check();
    world.save("effects");
    // Parts are painted like the whole wherever they are cut. Only what is blurred behind something has to be painted at
    // once, which `frame` sees to.
    let backdrop = IRect::new(119, 212, 80, 60);
    let all = world.pixels.clone();
    for n in 0..60 {
        let (x, y) = (n * 97 % 560, n * 61 % 400);
        let area = IRect::new(x, y, 23 + n, 17 + n);
        if !area.intersect(&backdrop).is_empty() {
            continue;
        }
        for y in area.top..area.bottom.min(470) {
            for x in area.left..area.right.min(620) {
                let at = (y * 620 + x) as usize;
                world.pixels.pixels_mut()[at] = 0;
            }
        }
        world.paint(area.intersect(&all.bounds()));
        assert_eq!(super::difference(&world.pixels, &all), None, "{area:?}");
    }
}

/// It covers everything, also after a view that has it is turned or gets another size.
#[test]
fn a_shadow_without_an_end() {
    let shadow = ShadowLayer {
        x: 0.0,
        y: 0.0,
        blur: f32::MAX,
        spread: 0.0,
        color: 0x0000_00ff,
        inset: false,
    };
    let mut world = World::new(100.0, 100.0);
    world.add(block(100.0, 40.0, WHITE));
    world.check();
    let turned = block(20.0, 20.0, INK).f(PropId::Scale, 1.25);
    world.add(turned.p(PropId::Shadow, Value::Shadow([shadow].into())));
    world.check();
}

/// The ring of a link goes around its letters, on each line that they are on, and nowhere else.
#[test]
fn rings_around_letters() {
    const RING: u32 = 0x3b5bfd;
    let [mut before, mut link] = ["See the ", "terms that go on over"].map(text);
    before.kind = NodeKind::Span;
    link.kind = NodeKind::Span;
    let link = link.p(PropId::Href, Value::Str("/terms".into()));
    let mut world = World::new(140.0, 100.0);
    let node = world.add(
        text("")
            .pad(12.0)
            .p(PropId::Width, Value::Extent(Extent::Px(130.0)))
            .p(PropId::FocusRing, Value::Color(RING << 8 | 0xff))
            .slot(PropId::Height, 0)
            .slot(PropId::Opacity, 1)
            .with([before, link]),
    );
    let span = world.child(node, 1);
    let ringed = |world: &World| {
        let rows = (0..100).filter(|&y| (0..140).any(|x| pixel(world, x, y) == RING));
        rows.collect::<Vec<i32>>()
    };
    world.check();
    assert!(ringed(&world).is_empty());
    world.scene.focus(Some(span), true);
    world.check();
    world.save("rings-around-letters");
    let rows = ringed(&world);
    assert!(rows.len() > 30, "two lines: {rows:?}");
    // It begins behind the words before it.
    let first = (0..140).find(|&x| pixel(&world, x, rows[0] + 8) == RING);
    assert!(first.is_some_and(|x| x > 30), "{first:?}");
    // In a box that is lower than its letters, they are painted again with it all the same.
    world.set(node, 0, Value::Extent(Extent::Px(4.0)));
    world.set(node, 1, Value::F32(0.5));
    world.check();
    world.set(node, 1, Value::F32(1.0));
    world.check();
    assert_eq!(ringed(&world), rows);
    world.scene.focus(None, true);
    world.check();
    assert!(ringed(&world).is_empty());
}

/// What is behind a part of a text is behind its letters, on each line that they are on, and changes without anything else.
#[test]
fn marks_behind_letters() {
    const MARK: u32 = 0xffd84a;
    const OTHER: u32 = 0x4affd8;
    let span = |words: &str| view(NodeKind::Span).p(PropId::Text, super::string(words));
    let mut world = World::new(140.0, 100.0);
    let node = world.add(
        text("")
            .pad(12.0)
            .p(PropId::Width, Value::Extent(Extent::Px(130.0)))
            .with([
                span("See the "),
                span("terms that go on over").slot(PropId::Background, 0),
                span("!"),
            ]),
    );
    let part = world.child(node, 1);
    let marked = |world: &World, color: u32| {
        let all = (0..100).flat_map(|y| (0..140).map(move |x| (x, y)));
        all.filter(|&(x, y)| pixel(world, x, y) == color)
            .collect::<Vec<(i32, i32)>>()
    };
    world.check();
    assert!(marked(&world, MARK).is_empty());
    for color in [MARK, OTHER] {
        world.set(part, 0, Value::Color(color << 8 | 0xff));
        world.check();
        world.save("marks-behind-letters");
        let all = marked(&world, color);
        let (first, last) = (all[0], all[all.len() - 1]);
        // It begins behind the words before it, and the second line at the edge of the text.
        assert!(first.0 > 40 && last.1 - first.1 > 30, "{first:?} {last:?}");
        assert!(all.iter().any(|&(x, _)| x == 12), "{color:x}");
        assert!(
            all.iter().all(|&(x, _)| (12..130).contains(&x)),
            "{color:x}"
        );
    }
    assert!(marked(&world, MARK).is_empty());
    world.set(part, 0, Value::Unset);
    world.check();
    assert!(marked(&world, OTHER).is_empty());
    // A picture is there when it has come.
    world.set(part, 0, Value::Paint(Paint::Picture(ImageRef(7)).into()));
    world.check();
    let before = world.pixels.clone();
    world.scene.set_image(ImageRef(7), Some(photo()));
    world.check();
    assert!(before != world.pixels);
}

fn texts() -> Spec {
    const WORDS: &str =
        "The quick brown fox jumps over the lazy dog, and then it sleeps in the sun.";
    let aligned = |align: TextAlign| {
        text(WORDS)
            .p(PropId::TextAlign, Value::Enum(align as u8))
            .p(PropId::Width, Value::Extent(Extent::Px(170.0)))
            .fill(0xf3f3_f8ff)
            .pad(6.0)
    };
    let cut = |how: Overflow, lines: i32| {
        text(WORDS)
            .p(PropId::Overflow, Value::Enum(how as u8))
            .p(PropId::MaxLines, Value::I32(lines))
            .p(PropId::Width, Value::Extent(Extent::Px(170.0)))
    };
    let span = |words: &str| {
        let mut spec = text(words);
        spec.kind = NodeKind::Span;
        spec
    };
    let sizes = [11.0, 14.0, 20.0, 32.0].map(|size| text("Size").font(size, size * 1.3, 400));
    gap(column(), 12.0).wide().grow().pad(16.0).fill(WHITE).color(INK).with([
        gap(row(), 10.0).p(PropId::Align, Value::Enum(Align::Baseline as u8)).with(sizes),
        gap(row(), 10.0).with([300, 400, 600, 800].map(|w| text("Weight").font(16.0, 22.0, w))),
        gap(row(), 10.0).with([TextAlign::Start, TextAlign::Center, TextAlign::End, TextAlign::Justify].map(aligned))
            .p(PropId::Align, Value::Enum(Align::Start as u8)),
        gap(row(), 10.0).p(PropId::Align, Value::Enum(Align::Start as u8))
            .with([cut(Overflow::Ellipsis, 1), cut(Overflow::Ellipsis, 2), cut(Overflow::Clip, 1)]),
        text("A paragraph with ").with([
            span("other colors").color(ACCENT),
            span(", "),
            span("bold words").font(14.0, 20.0, 700),
            span(", "),
            span("a link").color(ACCENT).p(PropId::Underline, Value::Bool(true)),
            span(", "),
            span("what is gone").p(PropId::Strikethrough, Value::Bool(true)),
            span(" and "),
            span("larger parts").font(22.0, 28.0, 400),
            span(" that all flow together over the lines as one text does, until it ends."),
        ]),
        text("\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} 123 mixed \u{5d0}\u{5d1}\u{5d2}").font(18.0, 26.0, 400),
        row().p(PropId::Justify, Value::Enum(Justify::Between as u8)).wide().with([
            text("start"),
            text("middle"),
            text("end"),
        ]),
        text("(1)"),
    ])
}

#[test]
fn text_of_all_kinds() {
    // Each line starts at the side its first letter tells, and what isn't text at that of the window.
    for (rtl, scale, name) in [
        (false, 1.0, "text"),
        (false, 2.0, "text-2x"),
        (true, 1.0, "text-rtl"),
    ] {
        let mut world = World::new(780.0, 460.0);
        world.scene.set_rtl(rtl);
        world.resize(780.0, 460.0, scale);
        world.add(texts());
        world.check();
        world.save(name);
    }
}

#[test]
fn a_dialog_over_the_application() {
    let mut world = World::new(640.0, 420.0);
    world.host.images.insert(1, photo());
    let node = world.add(app());
    world.check();
    let behind = pixel(&world, 20, 400);
    let menu = shadow(
        gap(column(), 2.0)
            .pad(6.0)
            .fill(WHITE)
            .radius(10.0)
            .border(1.0, LINE),
        &[(8.0, 24.0, 0.0, 0x0000_0030, false)],
    )
    .with(["Open", "Rename", "Delete"].map(|name| {
        let row = row().pad(6.0).radius(6.0).when(
            Cond::Interaction(Interaction::Hovered),
            &[(PropId::Background, Value::Color(0xeef0_ffff))],
        );
        row.with([text(name)])
    }));
    let top = world.child(world.child(node, 1), 0);
    let new = world.child(top, 2);
    world.add_to(
        new,
        view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::BelowEnd as u8))
            .f(PropId::Gap, 6.0)
            .with([menu]),
    );
    world.check();
    let [x, y, w, h] = world.at(new);
    world.point_at(x + w - 30.0, y + h + 6.0 + 22.0);
    world.check();
    world.save("menu");
    assert_eq!(
        pixel(&world, (x + w) as i32 - 14, (y + h) as i32 + 6 + 22),
        0xeef0ff
    );

    let content = shadow(
        gap(column(), 10.0)
            .p(PropId::Width, Value::Extent(Extent::Px(300.0)))
            .pad(20.0)
            .fill(WHITE)
            .radius(16.0),
        &[(20.0, 50.0, 0.0, 0x0000_0050, false)],
    )
    .with([
        text("Delete this project?").font(17.0, 24.0, 700),
        text("All of its 28 files are gone after that. This can't be undone.").color(MUTED),
        gap(row(), 8.0)
            .wide()
            .p(PropId::Justify, Value::Enum(Justify::End as u8))
            .with([button("Cancel", false), button("Delete", true)]),
    ]);
    world.add(
        view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::Window as u8))
            .p(PropId::Modal, Value::Bool(true))
            .p(PropId::Scrim, Value::Color(0x1010_2066))
            .font(14.0, 20.0, 400)
            .color(INK)
            .with([content]),
    );
    world.check();
    world.save("dialog");
    assert!(pixel(&world, 20, 400) < behind);
    let insets = Input::Resize {
        size: Size::new(640.0, 420.0),
        scale: 1.0,
        insets: [40.0, 0.0, 0.0, 200.0],
    };
    world.input(insets);
    world.check();
    world.save("dialog-insets");
}

/// What points to the end and is turned to point down does so in both directions, as the arrow of an open folder.
#[test]
fn turned_icons_are_mirrored_then() {
    // A triangle whose point is on the right.
    let arrow = |mirrored: bool| {
        Value::Icon(Rc::new(Icon {
            name: "test".into(),
            size: 24.0,
            path: "M2 2L22 12L2 22z".into(),
            stroke: 0.0,
            fill_rule: FillRule::NonZero,
            mirrored,
        }))
    };
    let turned = |turn: f32| {
        view(NodeKind::Icon)
            .size(24.0, 24.0)
            .f(PropId::Rotate, turn)
            .slot(PropId::Data, 0)
            .color(0x0000_00ff)
    };
    let mut world = World::new(200.0, 60.0);
    let icons = [(true, 0.0), (true, 90.0), (false, 90.0), (true, 30.0)];
    let row = world.add(row().fill(WHITE).with(icons.map(|(_, turn)| turned(turn))));
    for (n, (mirrored, _)) in icons.into_iter().enumerate() {
        world.set(world.child(row, n), 0, arrow(mirrored));
    }
    // Which of the corners at the top left, the top right and the bottom left are in it.
    let corners = |world: &World, n: usize| {
        let [x, y, w, h] = world.at(world.child(row, n));
        let (left, right, top, bottom) = (x + 4.0, x + w - 5.0, y + 5.0, y + h - 6.0);
        [(left, top), (right, top), (left, bottom)]
            .map(|(x, y)| pixel(world, x as i32, y as i32) == 0)
    };
    let (right, left, down) = (
        [true, false, true],
        [false, true, false],
        [true, true, false],
    );
    world.check();
    assert_eq!([0, 1, 2].map(|n| corners(&world, n)), [right, down, down]);
    world.scene.set_rtl(true);
    world.check();
    assert_eq!([0, 1, 2].map(|n| corners(&world, n)), [left, down, down]);
    // It turns when it shows an icon that isn't mirrored, and `check` finds what stays behind.
    let last = world.child(row, 3);
    world.set(last, 0, arrow(false));
    world.check();
}

/// A square in a square that is drawn the same way round: small ones are kept as masks, large and turned ones are painted.
#[test]
fn holes_of_icons() {
    // All have the same path data, so that only the rule tells them apart.
    let path = Str::from("M2 2h20v20h-20zM8 8h8v8h-8z");
    let filled = |side: f32, turn: f32, fill_rule: FillRule| {
        let icon = Icon {
            name: "test".into(),
            size: 24.0,
            path: path.clone(),
            stroke: 0.0,
            fill_rule,
            mirrored: false,
        };
        view(NodeKind::Icon)
            .size(side, side)
            .f(PropId::Rotate, turn)
            .p(PropId::Data, Value::Icon(Rc::new(icon)))
            .color(0x0000_00ff)
    };
    let mut world = World::new(700.0, 320.0);
    let kinds = [(24.0, 0.0), (24.0, 45.0), (300.0, 0.0)];
    let icons = kinds.map(|(side, turn)| {
        [FillRule::NonZero, FillRule::EvenOdd].map(|rule| filled(side, turn, rule))
    });
    let row = world.add(row().fill(WHITE).with(icons.into_iter().flatten()));
    world.check();
    world.save("holes");
    let middle = |world: &World, n: usize| {
        let [x, y, w, h] = world.at(world.child(row, n));
        pixel(world, (x + w / 2.0) as i32, (y + h / 2.0) as i32)
    };
    let all = [0, 1, 2, 3, 4, 5].map(|n| middle(&world, n));
    assert_eq!(all, [0, 0xffffff, 0, 0xffffff, 0, 0xffffff]);
}
