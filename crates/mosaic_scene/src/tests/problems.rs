//! Dumps, and the problems found in interfaces: none in those that are made well, and in broken ones exactly what is
//! broken.

use std::rc::Rc;

use mosaic_abi::{
    Align, Anchor, Axis, EventId, Extent, Interaction, NodeKind, Overflow, PropId, Role, Tristate,
};

use super::interfaces::{DARK, LIGHT, PHOTO, all, gradient, icon, photo};
use super::{Spec, World, block, column, px, row, string, text, view};
use crate::{
    AccessActions, Called, Checks, Cond, NodeId, PixelFunction, Pixels, Point, Problem,
    ProblemKind, Scene, ShadowLayer, Size, Value,
};

type Kind = ProblemKind;

fn shown(spec: &Spec, width: f32, height: f32, scale: f32) -> World {
    let mut world = World::new(width, height);
    world.resize(width, height, scale);
    world.host.images.insert(PHOTO.0, photo());
    let node = spec.build(&mut world.scene);
    let root = world.scene.root();
    world.scene.insert(root, node, None);
    world.frame();
    world.frame();
    world
}

fn problems(world: &mut World) -> Vec<Problem> {
    world.scene.problems(Checks::default())
}

/// The first words in a view.
fn words(world: &World, node: NodeId) -> String {
    let tree = world.scene.access_tree();
    let label = |node| tree.get(node).map(|item| item.label.to_string());
    if let Some(label) = label(node).filter(|label| !label.is_empty()) {
        return label;
    }
    if let Value::Str(id) = world.scene.prop(node, PropId::Id)
        && !id.is_empty()
    {
        return id.to_string();
    }
    let mut work = vec![node];
    while let Some(node) = work.pop() {
        if let Value::Str(text) = world.scene.prop(node, PropId::Text)
            && !text.is_empty()
        {
            return text.to_string();
        }
        let children: Vec<NodeId> = world.scene.children(node).collect();
        work.extend(children.iter().rev());
    }
    String::new()
}

/// Checks that exactly these problems are found, given by their kinds and the words of the views.
#[track_caller]
fn expect(name: &str, world: &mut World, expected: &[(Kind, &str)]) {
    let found = problems(world);
    let short: Vec<(Kind, String)> = found
        .iter()
        .map(|problem| (problem.kind, words(world, problem.node)))
        .collect();
    let same = short.len() == expected.len()
        && short
            .iter()
            .zip(expected)
            .all(|((kind, words), (right, part))| kind == right && words.contains(part));
    if !same {
        world.save(&format!("problems-{name}"));
        let root = world.scene.root();
        panic!(
            "{name}: expected {expected:?}, found {short:?}\n{}{}",
            Problem::list(&found),
            world.scene.dump(root)
        );
    }
    for problem in &found {
        // A sentence about what is wrong, and one about what to do.
        assert!(problem.message.len() > 40, "{problem:?}");
        assert!(problem.message.ends_with(['.', ')']), "{problem:?}");
    }
}

#[test]
fn well_made_interfaces_have_no_problems() {
    for (theme, look) in [("light", LIGHT), ("dark", DARK)] {
        for (name, spec) in all(look) {
            let least = match name {
                "form" | "picker" => 360.0,
                _ => 760.0,
            };
            for (width, height, scale) in [
                (least, 640.0, 1.0),
                (1024.0, 600.0, 1.0),
                (900.0, 700.0, 1.5),
                (least + 40.0, 800.0, 2.0),
            ] {
                let mut world = shown(&spec, width, height, scale);
                expect(&format!("{theme}-{name}-{width}"), &mut world, &[]);
                world.save(&format!("{theme}-{name}-{width}"));
            }
            let mut world = shown(&spec, 900.0, 600.0, 1.0);
            world.scene.set_rtl(true);
            world.frame();
            expect(&format!("{theme}-{name}-rtl"), &mut world, &[]);
        }
    }
}

/// Whatever part of a page is on the screen, and wherever the focus is.
#[test]
fn well_made_interfaces_have_no_problems_while_used() {
    for (name, spec) in all(LIGHT) {
        let mut world = shown(&spec, 760.0, 420.0, 1.0);
        let tree = world.scene.access_tree();
        let stops = tree
            .items
            .iter()
            .filter(|item| item.actions.has(AccessActions::FOCUS));
        for item in stops {
            world.scene.focus(Some(item.node), true);
            world.frame();
            world.frame();
            expect(&format!("used-{name}"), &mut world, &[]);
        }
        // Looking for problems painted something else, but that changes nothing.
        world.check();
    }
}

/// Breaks one thing, and says what that is.
struct Case {
    name: &'static str,
    spec: Spec,
    expected: Vec<(Kind, &'static str)>,
}

fn case(name: &'static str, spec: Spec, kind: Kind, words: &'static str) -> Case {
    Case {
        name,
        spec,
        expected: vec![(kind, words)],
    }
}

fn clipped(spec: Spec) -> Spec {
    spec.p(PropId::Overflow, Value::Enum(Overflow::Clip as u8))
}

#[test]
fn broken_forms() {
    let form = || LIGHT.form();
    let cases = [
        case(
            "wide field",
            form().change("card", |card| {
                let mut card = card;
                card.children[1].children[1] = LIGHT
                    .button("Much wider than the card")
                    .p(PropId::Width, px(500.0));
                card
            }),
            Kind::Outside,
            "Much wider",
        ),
        case(
            "lines too close",
            form().change(
                "It takes a minute, and you can change everything later.",
                |t| t.f(PropId::OffsetY, -14.0),
            ),
            Kind::Overlap,
            "It takes a minute",
        ),
        case(
            "cut button",
            form().change("Create account", |t| clipped(t).p(PropId::Width, px(60.0))),
            Kind::CutText,
            "Create account",
        ),
        case(
            "pale text",
            form().change(
                "It takes a minute, and you can change everything later.",
                |t| t.color(0x9a9a_a4ff),
            ),
            Kind::Contrast,
            "It takes a minute",
        ),
        case(
            "pale link",
            form().change("the terms", |t| t.color(0x8fb2_ffff)),
            Kind::Contrast,
            "the terms",
        ),
        case(
            "pale border",
            form().change("card", |mut card| {
                card.children[4].children[1] = view(NodeKind::TextInput)
                    .called("Bio")
                    .high(84.0)
                    .pads(10.0, 8.0)
                    .radius(8.0)
                    .fill(0xffff_ffff)
                    .border(1.0, 0xdddd_e4ff);
                card
            }),
            Kind::Contrast,
            "Bio",
        ),
        case(
            "pale checkbox",
            form().change("card", |mut card| {
                let checkbox = &mut card.children[9];
                checkbox.children[0] = view(NodeKind::Box)
                    .size(18.0, 18.0)
                    .radius(5.0)
                    .border(1.0, 0xcfcf_d8ff);
                card
            }),
            Kind::Contrast,
            "Remember me",
        ),
        case(
            "pale mark",
            form().change("card", |mut card| {
                let checkbox = &mut card.children[8];
                checkbox.children[0].children[0] = icon("M5 12l5 5L20 7", 14.0, 0x5b86_f0ff);
                card
            }),
            Kind::Contrast,
            "",
        ),
        case(
            "no label",
            form().change("card", |mut card| {
                card.children[1] = column().with([field_without_name()]);
                card
            }),
            Kind::NoName,
            "",
        ),
        case(
            "no ring",
            // One that can't be seen on the card itself would only be for the card.
            form().change("card", |mut card| {
                let checkbox = card.children.remove(8);
                let checkbox = checkbox.p(PropId::FocusRing, Value::Color(0));
                card.children.insert(8, checkbox);
                card.p(PropId::FocusRing, Value::Color(0))
            }),
            Kind::FocusRing,
            "Send me news",
        ),
        case(
            "ring like the background",
            form().change("card", |card| {
                card.p(PropId::FocusRing, Value::Color(0xf8f8_f8ff))
            }),
            Kind::FocusRing,
            "",
        ),
        case(
            "cut rings",
            form().change("card", |card| {
                card.with([view(NodeKind::Scroll).wide().high(60.0).with([column()
                    .wide()
                    .with([LIGHT.button("Close to the edge").wide()])])])
            }),
            Kind::FocusRing,
            "Close to the edge",
        ),
    ];
    check(cases, 640.0, 900.0);
}

/// A row that draws its ring inside has no use for room around it.
#[test]
fn a_ring_inside_is_not_cut() {
    let list = |row: Spec| {
        let rows = column().wide().with([row.wide()]);
        view(NodeKind::Scroll).wide().high(60.0).with([rows])
    };
    let row = || LIGHT.button("Harbor");
    let mut world = shown(&column().wide().with([list(row())]), 300.0, 200.0, 1.0);
    expect("ring outside", &mut world, &[(Kind::FocusRing, "Harbor")]);
    let inside = row().when(
        Cond::Interaction(Interaction::FocusVisible),
        &[(PropId::FocusRing, Value::Color(0))],
    );
    let mut world = shown(&column().wide().with([list(inside)]), 300.0, 200.0, 1.0);
    expect("ring inside", &mut world, &[]);
}

/// A button in a box with an edge has its ring on that edge.
#[test]
fn a_ring_on_a_hairline_is_seen() {
    let edged = |edge: f32| {
        let around = |by: f32| view(NodeKind::Box).size(100.0 + by * 2.0, 36.0 + by * 2.0);
        let button = LIGHT.button("Harbor").size(100.0, 36.0);
        let inside = around(2.0).fill(0xffff_ffff).pad(2.0).with([button]);
        plain([around(2.0 + edge)
            .fill(LIGHT.accent)
            .pad(edge)
            .with([inside])])
    };
    expect("on a thin edge", &mut edged(1.0), &[]);
    let lost = [(Kind::FocusRing, "Harbor")];
    expect("all of it on a thick one", &mut edged(2.0), &lost);
}

/// A ring is where the view is, and not where it would be without its offset.
#[test]
fn a_ring_moves_with_its_view() {
    let moved = |pad: f32, by: f32| {
        let button = LIGHT.button("Harbor").size(100.0, 36.0);
        let button = button.f(PropId::OffsetX, by).f(PropId::OffsetY, by);
        let ring = column().p(PropId::FocusRing, Value::Color(LIGHT.accent));
        shown(&ring.wide().pad(pad).with([button]), 300.0, 200.0, 1.0)
    };
    let cut = [(Kind::FocusRing, "Harbor")];
    expect("at the edge", &mut moved(0.0, 0.0), &cut);
    expect("moved away from it", &mut moved(0.0, 40.0), &[]);
    expect("moved to it", &mut moved(20.0, -20.0), &cut);
}

/// The program puts the focus on a list after turning a page, so that Tab goes on from there.
#[test]
fn a_place_to_go_on_from_needs_no_ring() {
    let list = |step: i32| {
        let list = column().wide().pad(24.0).with([text("Harbor")]);
        list.role(Role::List)
            .p(PropId::Label, string("Places"))
            .p(PropId::Focusable, Value::Bool(true))
            .p(PropId::TabIndex, Value::I32(step))
            .p(PropId::FocusRing, Value::Color(0))
    };
    let mut world = shown(&list(-1), 300.0, 200.0, 1.0);
    expect("only the program goes there", &mut world, &[]);
    let mut world = shown(&list(0), 300.0, 200.0, 1.0);
    expect("Tab goes there", &mut world, &[(Kind::FocusRing, "Places")]);
}

/// Rows in a card reach to its edges on purpose, and one that is only moved doesn't.
#[test]
fn a_layout_may_reach_out_on_both_sides() {
    for (left, right, expected) in [
        (-16.0, 16.0, &[][..]),
        (-16.0, 0.0, &[(Kind::Outside, "Harbor")][..]),
    ] {
        let mut world = World::new(300.0, 200.0);
        world.host.arrange = Some(Box::new(move |host, cx, _, limits| {
            let width = limits.width - left + right;
            let size = cx.place(host, 0, left, 0.0, Some(width), None);
            Size::new(limits.width, size.height)
        }));
        let row = row().fill(LIGHT.surface).wide().with([text("Harbor")]);
        let layout = view(NodeKind::Custom).wide().with([row]);
        world.add(column().wide().pad(24.0).with([layout]));
        world.frame();
        world.frame();
        expect("reaching out", &mut world, expected);
    }
}

fn field_without_name() -> Spec {
    view(NodeKind::TextInput)
        .high(36.0)
        .pads(10.0, 8.0)
        .radius(8.0)
        .border(1.0, LIGHT.strong)
        .p(PropId::Placeholder, string("Ana de Vries"))
}

#[test]
fn broken_dashboards() {
    let dashboard = || LIGHT.dashboard();
    let cases = [
        case(
            "small button",
            dashboard().change("Add", |add| add.size(16.0, 16.0).pad(0.0)),
            Kind::Small,
            "Add",
        ),
        case(
            "no words for an icon",
            dashboard().change("Add", |add| add.called("")),
            Kind::NoName,
            "",
        ),
        case(
            "nothing in a list",
            dashboard().change("chart", |mut chart| {
                chart.children[1] = column().wide().high(120.0);
                chart
            }),
            Kind::Empty,
            "",
        ),
        case(
            "nothing in a card",
            dashboard().change("chart", |mut chart| {
                chart.children.clear();
                chart.high(120.0)
            }),
            Kind::Empty,
            "chart",
        ),
        case(
            "lines without an end",
            dashboard().change("Bogdan Ionescu-Constantinescu of the Danube", |t| {
                t.p(PropId::Overflow, Value::Enum(Overflow::Wrap as u8))
                    .p(PropId::MaxLines, Value::I32(1))
            }),
            Kind::CutText,
            "Bogdan",
        ),
        case(
            "large number",
            dashboard().change("€12,480", |t| {
                clipped(t.font(72.0, 80.0, 650))
                    .p(PropId::Overflow, Value::Enum(Overflow::Clip as u8))
            }),
            Kind::CutText,
            "€12,480",
        ),
        case(
            "white on a gradient",
            dashboard().change("chart", |chart| {
                chart.with([view(NodeKind::Box)
                    .wide()
                    .pad(12.0)
                    .paint(gradient(90.0, 0x1d3f_b0ff, 0xdfe7_ffff))
                    .with([
                        text("A line of white text that goes to the bright end of it")
                            .color(0xffff_ffff)
                            .short(),
                    ])])
            }),
            Kind::Contrast,
            "A line of white",
        ),
        case(
            "only for the mouse",
            dashboard().change("chart", |chart| {
                chart.with([block(120.0, 24.0, LIGHT.soft).on(EventId::Drag)])
            }),
            Kind::Keyboard,
            "",
        ),
        case(
            "too wide for the window",
            dashboard().change("chart", |chart| {
                chart.p(PropId::MinWidth, Value::F32(900.0))
            }),
            Kind::Outside,
            // It is as wide as what is inside needs.
            "Income",
        ),
    ];
    check(cases, 1000.0, 900.0);
}

#[test]
fn broken_dialogs() {
    let dialog = || LIGHT.dialog();
    let cases = [
        case(
            "wider than the window",
            dialog().change("dialog", |d| d.p(PropId::MinWidth, Value::F32(1200.0))),
            Kind::Outside,
            "Delete the project?",
        ),
        case(
            "pale button",
            dialog().change("Delete", |t| t.color(0xf0a0_a4ff)),
            Kind::Contrast,
            "Delete",
        ),
        case(
            "taller than itself",
            dialog().change("dialog", |d| d.high(150.0)),
            Kind::Outside,
            "Delete the project?",
        ),
    ];
    check(cases, 1000.0, 700.0);
}

#[test]
fn broken_chats() {
    let chat = || LIGHT.chat();
    let cases = [
        // The picture is bright there.
        case(
            "white on a picture",
            chat().change("shade", |shade| {
                shade.p(PropId::Background, Value::Color(0))
            }),
            Kind::Contrast,
            "The harbor",
        ),
        case(
            "time over the message",
            chat().change("Hi! Are you there already?", |t| t.f(PropId::OffsetY, 14.0)),
            Kind::Overlap,
            "10:21",
        ),
        case(
            "cut message",
            chat().change("shade", |shade| {
                shade.change("title", |t| {
                    t.p(PropId::Text, string("The harbor early in the morning"))
                        .p(PropId::Width, px(300.0))
                        .font(20.0, 26.0, 400)
                })
            }),
            Kind::CutText,
            "The harbor early",
        ),
        case(
            "menu for long presses",
            chat().change("shade", |shade| shade.on(EventId::LongPress)),
            Kind::Keyboard,
            "shade",
        ),
        case(
            "send without a name",
            chat().change("Send", |send| send.called("")),
            Kind::NoName,
            // That is its tooltip.
            "Send it",
        ),
    ];
    check(cases, 860.0, 640.0);
}

#[track_caller]
fn check<const N: usize>(cases: [Case; N], width: f32, height: f32) {
    let mut wrong = String::new();
    for case in cases {
        let mut world = shown(&case.spec, width, height, 1.0);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            expect(case.name, &mut world, &case.expected);
        }));
        if let Err(what) = result {
            let what = what.downcast_ref::<String>().cloned();
            wrong.push_str(&what.unwrap_or_default());
            wrong.push('\n');
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

// Single rules.

/// A window with these views on white, with a visible ring.
fn plain(views: impl IntoIterator<Item = Spec>) -> World {
    let spec = column()
        .wide()
        .p(PropId::Height, Value::Extent(Extent::Fill(1.0)))
        .pad(20.0)
        .gap(10.0)
        .fill(0xffff_ffff)
        .p(PropId::FocusRing, Value::Color(LIGHT.accent))
        .with(views);
    shown(&spec, 300.0, 300.0, 1.0)
}

#[test]
fn numbers_and_suggestions() {
    let mut world = plain([
        text("Pale").color(0x9999_99ff),
        row().with([text("Wide").p(PropId::Width, px(300.0)).fill(0xeeee_eeff)]),
        view(NodeKind::Box)
            .size(12.0, 20.0)
            .fill(LIGHT.accent)
            .called("Dot")
            .on(EventId::Click),
    ]);
    let found = problems(&mut world);
    let kinds: Vec<Kind> = found.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds,
        [Kind::Contrast, Kind::Outside, Kind::Small],
        "{found:?}"
    );
    let [pale, wide, small] = &found[..] else {
        unreachable!()
    };
    assert!((pale.found - 2.85).abs() < 0.01, "{pale:?}");
    assert_eq!((pale.needed, pale.other), (4.5, None));
    assert_eq!(
        pale.message,
        "Text \"Pale\" has a contrast of 2.84:1 (#999999 on #ffffff), less than 4.5:1. #767676 would be enough."
    );
    assert_eq!((wide.found, wide.needed), (40.0, 0.0));
    assert!(
        wide.message
            .contains("reaches 40px beyond the right edge of Row")
    );
    assert_eq!((small.found, small.needed), (12.0, 24.0));
    assert!(small.message.contains("Box button \"Dot\" is 12x20px"));
    let list = Problem::list(&found);
    assert_eq!(list.lines().count(), 4);
    assert!(
        list.starts_with("problems:\n  contrast: Text \"Pale\""),
        "{list}"
    );
    assert_eq!(Problem::list(&[]), "problems: none\n");
}

/// The size of text decides, and how strong it is.
#[test]
fn large_text_needs_less_contrast() {
    let gray = |size: f32, weight: u16| {
        text("Gray")
            .font(size, size * 1.4, weight)
            .color(0x8c8c_8cff)
    };
    let mut world = plain([
        gray(24.0, 400),
        gray(19.0, 700),
        gray(19.0, 400),
        gray(14.0, 700),
    ]);
    let found = problems(&mut world);
    // Both have the same colors, so that is one problem.
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].kind, found[0].more), (Kind::Contrast, 1));
}

/// What is painted counts, not what the style says.
#[test]
fn contrast_as_painted() {
    let on = |back: u32, front: u32| {
        view(NodeKind::Box)
            .pad(8.0)
            .fill(back)
            .with([text("Hello there").color(front)])
    };
    let mut world = plain([
        // Dark, but nearly nothing of it is left.
        text("Faded").f(PropId::Opacity, 0.3),
        // Both are half as strong.
        on(0x0000_00ff, 0xffff_ffff).f(PropId::Opacity, 0.4),
        on(0x0000_00ff, 0xffff_ffff).f(PropId::Opacity, 0.9),
        // Behind something, so nobody expects to read it.
        view(NodeKind::Box).with([
            text("Under it").color(0xfefe_feff),
            block(100.0, 24.0, 0x2222_22ff),
        ]),
    ]);
    let found: Vec<(Kind, String)> = problems(&mut world)
        .iter()
        .map(|p| (p.kind, words(&world, p.node)))
        .collect();
    let faded = (Kind::Contrast, "Faded".to_owned());
    let half = (Kind::Contrast, "Hello there".to_owned());
    assert_eq!(found, [faded, half]);
}

/// What is a little larger, as many controls are under the pointer, has edges between two pixels. Their color is nobody's.
#[test]
fn what_is_scaled_has_the_same_contrast() {
    for (color, expected) in [
        (0xd078_00ff, &[][..]),
        (
            0xf0d0_a0ff,
            &[(Kind::Contrast, ""), (Kind::Contrast, "Four")],
        ),
    ] {
        for scale in [1.0, 1.15, 0.97] {
            let star = icon("M4 4h16v16H4z", 16.0, color)
                .is(Role::Image)
                .called("Star");
            let words = text("Four").font(26.0, 34.0, 700).color(color);
            let both = row().f(PropId::Scale, scale).with([star, words]);
            expect(&format!("{scale}"), &mut plain([both]), expected);
        }
    }
}

/// Spaces have a color, and nobody sees it.
#[test]
fn blank_text_has_no_contrast() {
    for (words, expected) in [
        ("\u{a0}\u{a0}", &[][..]),
        ("  ", &[(Kind::Empty, "  ")]),
        ("\u{a0}a", &[(Kind::Contrast, "\u{a0}a")]),
    ] {
        let words = text(words).color(0xf0d0_a0ff);
        expect("blank", &mut plain([words]), expected);
    }
}

/// A drawing that nobody computes says nothing about what is on it. What hides it is known again.
#[test]
fn nothing_is_known_on_a_picture_that_is_not_computed() {
    let picture = || {
        let words = || text("Hello there").color(0x8080_80ff);
        let card = view(NodeKind::Box).pad(8.0).fill(0x7070_70ff);
        view(NodeKind::Box).with([
            view(NodeKind::Canvas).size(200.0, 100.0),
            column().with([words(), card.with([words()])]),
        ])
    };
    let mut world = World::new(200.0, 100.0);
    world.host.draw = Some(Box::new(|_, canvas, _| {
        canvas.pixels(Pixels {
            key: 1,
            values: Rc::default(),
            shader: None,
            pictures: Rc::default(),
            reference: PixelFunction::Unseen,
            is_effect: false,
        });
    }));
    let node = world.add(picture());
    world.frame();
    let found = problems(&mut world);
    let [on_card] = &found[..] else {
        panic!("{found:?}");
    };
    let column = world.child(node, 1);
    let card = world.child(column, 1);
    assert_eq!(
        (on_card.kind, on_card.node),
        (Kind::Contrast, world.child(card, 0))
    );
    assert_eq!(world.scene.unseen_pictures(), [world.child(node, 0)]);
}

/// Letters of a span are on the background that it has itself.
#[test]
fn contrast_on_the_background_of_a_span() {
    let on = |back: u32, front: u32| {
        let part = view(NodeKind::Span).p(PropId::Text, string("Hello there"));
        text("").with([part.color(front).fill(back)])
    };
    expect(
        "light on dark",
        &mut plain([on(0x2222_22ff, 0xffff_ffff)]),
        &[],
    );
    let found = problems(&mut plain([on(0x2222_22ff, 0x3333_33ff)]));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, Kind::Contrast);
}

#[test]
fn touch_needs_more_space() {
    let mut world = plain([
        LIGHT.button("Fine for a mouse"),
        LIGHT.button("Fine for all").high(44.0),
    ]);
    expect("touch", &mut world, &[]);
    let found = world.scene.problems(Checks {
        touch: true,
        ..Checks::default()
    });
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].kind, found[0].needed), (Kind::Small, 44.0));
    assert_eq!(words(&world, found[0].node), "Fine for a mouse");
}

/// A mistake in a component isn't told as often as the component is used.
#[test]
fn many_of_the_same_are_one_problem() {
    let mut world = plain([column().gap(10.0)]);
    let list = world.child(world.child(world.scene.root(), 0), 0);
    let scene = &mut world.scene;
    let define = |scene: &mut Scene, spec: Spec| scene.define_style(spec.style);
    let line = define(scene, row().gap(4.0));
    let word = text("").slot(PropId::Text, 0).slot(PropId::Color, 1);
    let word = define(scene, word);
    let dot = define(scene, block(14.0, 14.0, LIGHT.accent).called("Remove"));
    for n in 0..6 {
        let line = scene.create(NodeKind::Row, line);
        let word = scene.create(NodeKind::Text, word);
        let dot = scene.create(NodeKind::Box, dot);
        scene.listen(dot, EventId::Click);
        scene.insert(line, word, None);
        scene.insert(line, dot, None);
        scene.insert(list, line, None);
        scene.set(word, 0, 0, string(&format!("Number {n}")));
        // The fourth is the worst.
        let gray = 0xaaaa_aaff + if n == 3 { 0x1111_1100 } else { n << 8 };
        scene.set(word, 0, 1, Value::Color(gray));
    }
    world.frame();
    let found = problems(&mut world);
    let each: Vec<(Kind, u32)> = found.iter().map(|p| (p.kind, p.more)).collect();
    assert_eq!(each, [(Kind::Contrast, 5), (Kind::Small, 5)], "{found:?}");
    assert!(found[0].message.contains("\"Number 3\""));
    assert!(found[1].message.ends_with("(And 5 more like it.)"));
}

#[test]
fn what_is_scrolled_is_not_outside() {
    let long = || column().with((0..20).map(|_| text("One of many lines").short()));
    let mut world = plain([
        view(NodeKind::Scroll).size(200.0, 80.0).with([long()]),
        view(NodeKind::Scroll)
            .size(200.0, 40.0)
            .p(PropId::Axis, Value::Enum(Axis::Horizontal as u8))
            .with([row().with([text(
                "Much too long for that, but it can be scrolled to its end",
            )])]),
        // It only goes up and down.
        view(NodeKind::Scroll)
            .size(200.0, 40.0)
            .with([text("Much too long for that, and nobody can get there")
                .p(PropId::Width, px(400.0))]),
    ]);
    expect(
        "scrolls",
        &mut world,
        &[(Kind::CutText, "and nobody can get there")],
    );
    let list = world.child(world.scene.root(), 0);
    let scroll = world.child(list, 0);
    // Half of a line at the edge is fine.
    world.scene.scroll_to(scroll, Point::new(0.0, 33.0));
    world.frame();
    expect(
        "scrolled",
        &mut world,
        &[(Kind::CutText, "and nobody can get there")],
    );
}

/// Decoration may stick out, and pages may wait out of sight.
#[test]
fn outside_on_purpose() {
    let mut world = plain([
        // A dot at the corner of a picture.
        view(NodeKind::Box)
            .size(40.0, 40.0)
            .fill(LIGHT.soft)
            .with([block(60.0, 60.0, 0x2457_e022).radius(30.0)]),
        // Pages side by side.
        row()
            .size(200.0, 40.0)
            .p(PropId::Clip, Value::Bool(true))
            .with((0..3).map(|n| {
                row()
                    .size(200.0, 40.0)
                    .with([text(["One", "Two", "Three"][n])])
            })),
        // Nothing is there to see.
        row()
            .size(100.0, 30.0)
            .fill(LIGHT.soft)
            .with([text("Here"), view(NodeKind::Box).size(120.0, 6.0)]),
    ]);
    expect("on purpose", &mut world, &[]);
}

/// Rows that don't push anything away, in a box without a height.
fn rows_without_a_height(count: usize) -> Spec {
    let rows = (0..count).map(|_| text("One of many").font(14.0, 20.0, 400).short());
    column().wide().high(0.0).with(rows)
}

#[test]
fn what_stands_out_of_a_box_without_a_height() {
    let rows = rows_without_a_height;
    let clip = |spec: Spec| spec.p(PropId::Clip, Value::Bool(true));
    expect("there is room", &mut plain([rows(5)]), &[]);
    let cut = clip(column().size(200.0, 60.0)).with([rows(10)]);
    expect("a clip cuts it off", &mut plain([cut]), &[]);
    let outside = [(Kind::Outside, "One of many")];
    expect("out of the window", &mut plain([rows(20)]), &outside);
    let card = column()
        .size(200.0, 60.0)
        .border(1.0, LIGHT.strong)
        .with([rows(5)]);
    expect("out of a card", &mut plain([card]), &outside);
    let scroll = view(NodeKind::Scroll).size(200.0, 60.0).with([rows(5)]);
    expect("nobody can scroll there", &mut plain([scroll]), &outside);
    let below = || {
        let below = block(100.0, 40.0, LIGHT.soft).on(EventId::Click);
        below.called("Below")
    };
    expect("on others", &mut plain([rows(3), below()]), &outside);
    let raised = rows(3).p(PropId::Z, Value::I32(1));
    expect("in front of others", &mut plain([raised, below()]), &[]);
    // A box with a height is meant to be as high.
    expect("with a height", &mut plain([rows(5).high(10.0)]), &outside);
}

/// A text that is too high for its box can be read as long as nothing else is there.
#[test]
fn what_stands_out_and_lies_on_something() {
    let low = || rows_without_a_height(3).high(10.0);
    let white = 0xffff_ffff;
    let on = |views: Vec<Spec>| {
        let mut world = plain(views);
        let found = problems(&mut world).into_iter();
        let mut outside = found.filter(|problem| problem.kind == Kind::Outside);
        let problem = outside.next().expect("it stands out");
        assert_eq!(outside.next(), None);
        problem
            .over
            .map(|over| (words(&world, over), problem.wrong))
    };
    let (over, wrong) = on(vec![low(), text("Below")]).expect("a text is there");
    assert_eq!(over, "Below");
    assert!(wrong.ends_with(" and lies on Text \"Below\"."), "{wrong}");
    // It is said once, and the text below does nothing wrong.
    let mut both = plain([low(), text("Below")]);
    expect("once", &mut both, &[(Kind::Outside, "One of many")]);
    let button = || block(100.0, 40.0, LIGHT.soft).on(EventId::Click);
    let (over, _) = on(vec![low(), button().called("Add")]).expect("a button is there");
    assert_eq!(over, "Add");
    // What is painted later hides it.
    let card = block(200.0, 40.0, white).p(PropId::Id, string("card"));
    let (over, _) = on(vec![low(), card]).expect("a card is there");
    assert_eq!(over, "card");
    // Two texts in a view of their own, which are only as far apart as they should be.
    let in_card = |spec: Spec| column().wide().with([spec]);
    assert!(on(vec![in_card(low()), in_card(text("Below"))]).is_some());

    let free = [
        ("nothing is there", vec![low()]),
        (
            "it is further down",
            vec![low(), column().size(200.0, 60.0), text("Below")],
        ),
        (
            "it is beside",
            vec![
                low(),
                text("Below").p(PropId::AlignSelf, Value::Enum(Align::End as u8)),
            ],
        ),
        ("a badge", vec![low(), text("9").f(PropId::OffsetY, -4.0)]),
        (
            "in something moved",
            vec![low(), in_card(text("9")).f(PropId::OffsetY, -4.0)],
        ),
        (
            "raised",
            vec![low().p(PropId::Z, Value::I32(1)), text("Below")],
        ),
    ];
    for (name, views) in free {
        assert_eq!(on(views), None, "{name}");
    }
    // A field that takes what is typed can lie over the rows of an editor. All in a box have the same place.
    let one = view(NodeKind::Box).size(200.0, 100.0);
    assert_eq!(on(vec![one.with([low(), button().called("Keys")])]), None);
    // A color behind it is a picture for it.
    let ground = block(200.0, 100.0, white);
    let both = view(NodeKind::Box).size(200.0, 100.0);
    assert_eq!(on(vec![both.with([ground, low()])]), None);
}

/// What stands out of a control can be hit too.
#[test]
fn controls_without_a_height() {
    let list = |inside: Option<f32>| {
        let list = column().wide().high(0.0).on(EventId::Click).called("News");
        plain([list.with(inside.map(|height| block(100.0, height, LIGHT.soft)))])
    };
    expect("large enough", &mut list(Some(40.0)), &[]);
    expect("nothing there", &mut list(None), &[]);
    expect("small", &mut list(Some(10.0)), &[(Kind::Small, "News")]);
}

#[test]
fn texts_that_only_look_as_if_they_overlap() {
    let over = |a: Spec, b: Spec| view(NodeKind::Box).size(200.0, 30.0).with([a, b]);
    let end = |s: Spec| s.p(PropId::AlignSelf, Value::Enum(Align::End as u8));
    let card = view(NodeKind::Box).fill(0xffff_ffff).wide().high(30.0);
    let mut world = plain([
        over(text("Left"), end(text("Right"))),
        over(text("Below"), card.with([text("Above")])),
        over(text("Gone").f(PropId::Opacity, 0.0), text("There")),
        over(
            text("Seen"),
            text("Clear").p(PropId::Color, Value::Color(0)),
        ),
        over(
            text("This is read"),
            text("And this too").f(PropId::OffsetX, 30.0),
        ),
    ]);
    expect("overlap", &mut world, &[(Kind::Overlap, "And this too")]);
}

/// A number in two lines is read as another one, and a word is hard to read.
#[test]
fn words_that_break_inside() {
    let narrow = |words: &str| text(words).p(PropId::Width, px(60.0));
    for words in ["€99,999.99", "It is unbreakable", "Größenordnung"] {
        let name = format!("\"{words}\"");
        let mut world = plain([narrow(words)]);
        expect(&name, &mut world, &[(Kind::BrokenWord, words)]);
    }
    let found = problems(&mut plain([narrow("€99,999.99")]));
    let message = &found[0].message;
    assert!(
        message.starts_with("\"€99,999.99\" in Text \"€99,999.99\" has no room"),
        "{message}"
    );
    let fine = [
        // Between words, or where a word says that it may break.
        narrow("It is a day"),
        narrow("well-made or not"),
        narrow("un\u{ad}break\u{ad}able"),
        narrow("これは長い文章です"),
        // Nobody reads this as a word.
        narrow("0123456789abcdef0123456789abcdef"),
        // There is a sign that it goes on.
        narrow("€99,999.99").short(),
        text("€99,999.99"),
    ];
    for (n, spec) in fine.into_iter().enumerate() {
        expect(&format!("fine {n}"), &mut plain([spec]), &[]);
    }
}

/// What is in front of a control says nothing about how it looks when that is gone.
#[test]
fn what_a_layer_covers_is_not_faint() {
    // Its outline has enough contrast to the page, and less to the layer.
    let field = || {
        let field = LIGHT.input("Name", "", "").wide();
        field.fill(0xffff_ffff).border(1.0, 0x7070_70ff)
    };
    let page = |field: Spec, layers: Vec<Spec>| {
        let around = view(NodeKind::Box).size(260.0, 60.0).with([field]);
        plain([around.with(layers)])
    };
    let layer = |color: u32| {
        view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::Window as u8))
            .size(300.0, 300.0)
            .fill(color)
    };
    expect("open", &mut page(field(), Vec::new()), &[]);
    for color in [0xffff_ffff, 0x7070_70ff, 0x0000_00ff] {
        expect("covered", &mut page(field(), vec![layer(color)]), &[]);
    }
    // Its shadow takes contrast from what is beside it.
    let shadow = ShadowLayer {
        x: 0.0,
        y: 0.0,
        blur: 1.0,
        spread: 100.0,
        color: 0x0000_0080,
        inset: false,
    };
    let small = view(NodeKind::Layer)
        .p(PropId::Anchor, Value::Enum(Anchor::Window as u8))
        .size(200.0, 100.0)
        .fill(0xffff_ffff)
        .p(PropId::Shadow, Value::Shadow([shadow].into()));
    let weak = field().border(1.0, 0x8a8a_8aff);
    expect("shaded", &mut page(weak, vec![small]), &[]);
    // One that can be seen through hides nothing.
    let pale = field().border(1.0, 0xeeee_eeff);
    let mut seen = page(pale.clone(), vec![layer(0xffff_ff20)]);
    expect("seen", &mut seen, &[(Kind::Contrast, "Name")]);
    expect("pale", &mut page(pale, vec![layer(0xffff_ffff)]), &[]);
}

/// What is left of a word beside a panel is the edge of a letter in its shadow.
#[test]
fn a_word_that_a_panel_covers_is_not_faint() {
    let shadow = ShadowLayer {
        x: 0.0,
        y: 0.0,
        blur: 4.0,
        spread: 200.0,
        color: 0x0000_0080,
        inset: false,
    };
    let page = |x: f32, color: u32| {
        let word = text("Here and there").p(PropId::Color, Value::Color(color));
        let panel = view(NodeKind::Box).size(100.0, 60.0).fill(0xffff_ffff);
        let panel = panel.p(PropId::Shadow, Value::Shadow([shadow].into()));
        // Both are in the same box, the panel in front.
        let at = |x: f32, spec: Spec| column().f(PropId::PadStart, x).with([spec]);
        let both = view(NodeKind::Box).size(260.0, 100.0);
        plain([both.with([at(0.0, word), at(x, panel)])])
    };
    let weak = 0x7070_70ff;
    expect("covered", &mut page(12.0, weak), &[]);
    // One that covers nothing of it takes no reason away.
    let found = [(Kind::Contrast, "Here and there")];
    expect("beside", &mut page(150.0, weak), &found);
}

/// Small links in text are fine as long as nothing else is close.
#[test]
fn small_links() {
    let link = |words: &str| {
        text(words)
            .font(12.0, 16.0, 400)
            .p(PropId::Href, string("/"))
    };
    let mut world = plain([link("Alone")]);
    expect("link", &mut world, &[]);
    let mut world = plain([column().with([link("One"), link("Two")])]);
    let found = problems(&mut world);
    assert!(found.iter().all(|p| p.kind == Kind::Small), "{found:?}");
    assert_eq!(found.iter().map(|p| p.more + 1).sum::<u32>(), 2);
}

#[test]
fn links_that_lead_nowhere() {
    let link = |to: &str| {
        text("Read on")
            .font(12.0, 16.0, 400)
            .p(PropId::Href, string(to))
    };
    let mut world = plain([link("#")]);
    let found = problems(&mut world);
    assert!(found[0].message.starts_with("\"#\" in Text"), "{found:?}");
    expect("nowhere", &mut world, &[(Kind::Link, "Read on")]);
    let mut world = plain([link("https://example.org")]);
    expect("link", &mut world, &[]);
}

#[test]
fn reached_by_keyboard() {
    let hot = |event| block(60.0, 30.0, LIGHT.soft).on(event);
    let focusable = |s: Spec| s.p(PropId::Focusable, Value::Bool(true));
    let mut world = plain([
        focusable(hot(EventId::Drag)),
        hot(EventId::Drop)
            .with([LIGHT.button("Choose")])
            .wide()
            .high(50.0),
        row()
            .on(EventId::Key)
            .with([focusable(block(30.0, 30.0, 0xff)), hot(EventId::Drag)]),
        // Looking different is no use.
        hot(EventId::Hover),
        hot(EventId::DoubleClick).called("Twice"),
        LIGHT.button("Skipped").p(PropId::TabIndex, Value::I32(-1)),
    ]);
    expect(
        "keyboard",
        &mut world,
        &[(Kind::Keyboard, "Twice"), (Kind::Keyboard, "Skipped")],
    );
}

/// As a table without anything to press, which also wants to know when the pointer is used.
#[test]
fn a_group_that_hears_keys() {
    let table = |group: Option<u8>| {
        let table = block(60.0, 30.0, LIGHT.soft).called("Table");
        let table = table.on(EventId::PointerDown).on(EventId::Key);
        match group {
            Some(axis) => table.p(PropId::FocusGroup, Value::Enum(axis)),
            None => table,
        }
    };
    expect("a group", &mut plain([table(Some(0))]), &[]);
    let found = [(Kind::Keyboard, "Table")];
    expect("no group", &mut plain([table(None)]), &found);
}

#[test]
fn what_is_dropped_can_be_pasted() {
    let place = || {
        block(60.0, 30.0, LIGHT.soft)
            .on(EventId::Drop)
            .called("Files")
    };
    let found = [(Kind::Keyboard, "Files")];
    expect("dropped", &mut plain([place()]), &found);
    expect("pasted", &mut plain([place().on(EventId::Paste)]), &[]);
    let around = column().on(EventId::Paste).with([place()]);
    expect("pasted around it", &mut plain([around]), &[]);
}

/// Whether a button does the same as a drag can't be seen. Without any, nothing does.
#[test]
fn what_a_drag_does() {
    let sure = |events: &[EventId], others: Vec<Spec>| {
        let day = events
            .iter()
            .fold(block(60.0, 30.0, LIGHT.soft), |day, event| day.on(*event));
        let mut world = plain(std::iter::once(day.called("Day")).chain(others));
        expect("a day", &mut world, &[(Kind::Keyboard, "Day")]);
        problems(&mut world)[0].is_sure
    };
    let button = || vec![LIGHT.button("New event")];
    assert!(sure(&[EventId::Drag], Vec::new()));
    assert!(!sure(&[EventId::Drag], button()));
    let drawn = [EventId::PointerDown, EventId::PointerMove];
    assert!(!sure(&drawn, button()));
    assert!(sure(&drawn[..1], button()));
    assert!(sure(&[EventId::DoubleClick], button()));
    let off = LIGHT
        .button("New event")
        .p(PropId::Disabled, Value::Bool(true));
    assert!(sure(&[EventId::Drag], vec![off]));
}

/// WCAG 1.4.11 asks for what is needed to find a control, which can be its icon.
#[test]
fn a_radio_button_with_an_icon_needs_no_outline() {
    let radio = |checked: Tristate, color: Option<u32>| {
        let radio = view(NodeKind::Box).size(32.0, 32.0).fill(0xf4f4_f6ff);
        let radio = radio.middle().is(Role::Radio).called("Thin");
        let radio = radio.p(PropId::Checked, Value::Enum(checked as u8));
        let icon = color.map(|color| icon("M4 4h16v16H4z", 20.0, color));
        plain([row().with([radio.on(EventId::Click).with(icon)])])
    };
    let (off, on) = (Tristate::Off, Tristate::On);
    let faint = [(Kind::Contrast, "Thin")];
    expect("an icon", &mut radio(off, Some(LIGHT.ink)), &[]);
    expect("nothing in it", &mut radio(off, None), &faint);
    let both = [(Kind::Contrast, "Thin"), (Kind::Contrast, "")];
    expect("a faint icon", &mut radio(off, Some(0xe0e0_e0ff)), &both);
    // Here the icon may be the mark.
    expect("chosen", &mut radio(on, Some(LIGHT.ink)), &faint);
}

/// The same for one with a drawing, such as a line that is as thick as those it stands for.
#[test]
fn a_radio_button_with_a_drawing_needs_no_outline() {
    for (color, expected) in [
        (LIGHT.ink, &[][..]),
        (0xe0e0_e0ff, &[(Kind::Contrast, "Thin")][..]),
    ] {
        let radio = view(NodeKind::Box).size(32.0, 32.0).fill(0xf4f4_f6ff);
        let radio = radio.middle().is(Role::Radio).called("Thin");
        let radio = radio.p(PropId::Checked, Value::Enum(Tristate::Off as u8));
        let radio = radio.p(PropId::FocusRing, Value::Color(LIGHT.accent));
        let drawing = view(NodeKind::Canvas).size(20.0, 20.0);
        let mut world = World::new(300.0, 300.0);
        world.host.draw = Some(Box::new(move |_, canvas, _| {
            let line = crate::Rect {
                origin: Point::new(0.0, 9.0),
                size: Size::new(20.0, 2.0),
            };
            canvas.fill_rect(line, &crate::Paint::Solid(color), 0.0);
        }));
        let spec = column()
            .pad(20.0)
            .fill(0xffff_ffff)
            .p(PropId::FocusRing, Value::Color(LIGHT.accent));
        world.add(spec.with([radio.on(EventId::Click).with([drawing])]));
        world.frame();
        expect("a drawing", &mut world, expected);
    }
}

#[test]
fn commands_with_the_same_keys() {
    let button = |name: &str, keys: &str| {
        let button = LIGHT.button(name).on(EventId::Shortcut);
        button.p(PropId::CommandKeys, string(keys))
    };
    let mut world = plain([
        button("Save", "Mod+S"),
        button("Open", "Mod+O"),
        button("Without", ""),
        button("Also without", ""),
        button("Send", "Mod+S"),
    ]);
    expect("keys", &mut world, &[(Kind::Shortcut, "Send")]);
}

#[test]
fn space_that_is_empty() {
    let mut world = plain([
        // Between two others.
        row()
            .wide()
            .high(40.0)
            .with([text("Left"), view(NodeKind::Box).grow(), text("Right")]),
        // A mark that isn't there now.
        row().with([view(NodeKind::Box).size(16.0, 16.0), text("Option")]),
        // A color.
        block(60.0, 20.0, LIGHT.accent),
        // A picture that is still loading.
        block(60.0, 40.0, LIGHT.soft).is(Role::Image).called("Map"),
        column().size(120.0, 40.0).named("nothing"),
        // One problem, not three.
        column()
            .size(120.0, 40.0)
            .named("around")
            .with([row().size(100.0, 40.0).with([row().size(80.0, 40.0)])]),
    ]);
    // As high as all of it.
    world.resize(390.0, 400.0, 1.0);
    world.frame();
    expect(
        "empty",
        &mut world,
        &[(Kind::Empty, "nothing"), (Kind::Empty, "around")],
    );
}

/// What is just appearing isn't judged, and neither is what waits for a pointer.
#[test]
fn what_is_not_there_yet() {
    let hint = view(NodeKind::Layer)
        .p(PropId::Anchor, Value::Enum(Anchor::Below as u8))
        .p(PropId::HoverOnly, Value::Bool(true))
        .fill(0xffff_ffff)
        .with([text("Pale").color(0xeeee_eeff)]);
    let mut world = plain([LIGHT.button("Go").with([hint])]);
    expect("closed", &mut world, &[]);
    let button = world.child(world.child(world.scene.root(), 0), 0);
    let ix = world.scene.nodes.find(button).expect("it is there");
    world.scene.set_extra(
        ix,
        Some(crate::node::Extra {
            opacity: 0.2,
            ..Default::default()
        }),
    );
    world.frame();
    expect("appearing", &mut world, &[]);
}

#[test]
fn dumps() {
    let mut world = World::new(390.0, 200.0);
    let node = world.add(
        row()
            .wide()
            .pad(16.0)
            .gap(12.0)
            .p(PropId::Align, Value::Enum(Align::Center as u8))
            .with([
                view(NodeKind::Image)
                    .size(40.0, 40.0)
                    .called("Ana \"A\" de Vries"),
                text("Ana de Vries").grow(),
                LIGHT.button("Invite").size(88.0, 44.0).named("invite"),
                view(NodeKind::TextInput)
                    .size(20.0, 20.5)
                    .called("Code")
                    .p(PropId::Disabled, Value::Bool(true))
                    .p(PropId::Placeholder, string("123\n4")),
            ]),
    );
    world.frame();
    let expected = "\
Row 390x76 pad 16 gap 12
  Image image \"Ana \\\"A\\\" de Vries\" 16,18 40x40
  Text \"Ana de Vries\" 68,26 174x24
  Row button #invite 254,16 88x44 pad 0 14  on click
    Text \"Invite\" 279.4,28 37.2x20
  TextInput \"Code\" placeholder \"123\\n4\" 354,27.8 20x20.5 disabled
";
    let dump = world.scene.dump(node);
    assert_eq!(dump, expected);
    // The outermost component is known by its name, and nobody wants to know how a button is made.
    let button = world.child(node, 2);
    let named = world.scene.dump_with(node, &mut |id| {
        let called = |name: &str, closed| {
            Some(Called {
                name: name.into(),
                closed,
            })
        };
        match id {
            _ if id == node => called("InviteRow", false),
            _ if id == button => called("Button", true),
            _ => None,
        }
    });
    let expected = "\
InviteRow 390x76 pad 16 gap 12
  Image image \"Ana \\\"A\\\" de Vries\" 16,18 40x40
  Text \"Ana de Vries\" 68,26 174x24
  Button button #invite \"Invite\" 254,16 88x44 pad 0 14  on click
  TextInput \"Code\" placeholder \"123\\n4\" 354,27.8 20x20.5 disabled
";
    assert_eq!(named, expected);
}

/// A text that is only there to measure words is noise. One that lacks any of the three signs is not.
#[test]
fn dumps_leave_out_what_only_measures() {
    let mut world = World::new(390.0, 200.0);
    let words = |words: &str, height, opacity, is_hidden| {
        text(words)
            .size(40.0, height)
            .f(PropId::Opacity, opacity)
            .p(PropId::Hidden, Value::Bool(is_hidden))
    };
    let node = world.add(column().with([
        words("measures", 0.0, 0.0, true),
        words("heard", 0.0, 0.0, false),
        words("seen", 0.0, 1.0, true),
        words("fades", 20.0, 0.0, true),
    ]));
    world.frame();
    let dump = world.scene.dump(node);
    let has = |words: &str| dump.contains(words);
    assert!(!has("measures"), "{dump}");
    assert!(has("heard") && has("seen") && has("fades"), "{dump}");
}

/// The same scene gives the same text, however it came about.
#[test]
fn dumps_do_not_depend_on_the_past() {
    for (name, spec) in all(LIGHT) {
        let mut first = shown(&spec, 800.0, 600.0, 1.0);
        let mut second = World::new(300.0, 100.0);
        second.host.images.insert(PHOTO.0, photo());
        // Other views were in its slots before.
        let other = second.add(LIGHT.chat());
        second.frame();
        second.scene.remove(other);
        second.frame();
        second.add_to(second.scene.root(), spec);
        second.resize(800.0, 600.0, 1.0);
        second.frame();
        second.frame();
        let (a, b) = (first.scene.root(), second.scene.root());
        assert_eq!(first.scene.dump(a), second.scene.dump(b), "{name}");
        let list = |world: &mut World| Problem::list(&problems(world));
        assert_eq!(list(&mut first), list(&mut second), "{name}");
    }
}
