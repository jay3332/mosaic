//! How views look. `MOSAIC_PICTURES` gets a picture of each screen.

use std::rc::Rc;

use mosaic_abi::{Align, Anchor, Blend, EventId, LineStyle, NodeKind, PropId, TextAlign};
use mosaic_scene::{
    Cap, Font, ImageRef, Input, Join, Key, Modifiers, NamedKey, Paint, Path, Picture, Point, Rect,
    Size, Stroke, Value,
};

use mosaic_tui::{Capabilities, Depth, Graphics};

use super::emulator::{Abilities, Color};
use super::kit::{DARK, LIGHT, Look, View, boxed, column, gradient, icon, row, string, text, view};
use super::picture::{DARK as DARK_COLORS, LIGHT as LIGHT_COLORS};
use super::world::World;

fn color(c: u32) -> Value {
    Value::Color(c)
}

/// One of each control.
fn form(look: &Look) -> View {
    look.window().pad(16.0, 16.0).gap(16.0).with([
        row().gap(8.0).with([
            look.main_button("Save"),
            look.button("Cancel"),
            look.danger_button("Delete"),
            look.button("Disabled").off(true),
        ]),
        row().gap(16.0).align(Align::Start).with([
            look.field("name", "Name", "Ana de Vries", "").grow(),
            look.field("mail", "Mail", "", "ana@example.com").grow(),
        ]),
        look.divider(),
        look.checkbox("Remember me", true),
        look.checkbox("Send news", false),
        look.radio("Once a day", true),
        look.radio("Once a week", false),
        look.switch("Dark colors", true),
        look.switch("Sounds", false),
        look.slider(0.4),
        look.progress("progress", 0.63),
        row().gap(8.0).with([
            look.badge("New"),
            look.keys("Ctrl+S"),
            icon("star", 16.0),
            icon("nowhere", 16.0),
        ]),
        look.card().with([
            text("A card").font(600),
            text("With something in it.").color(look.muted),
        ]),
    ])
}

#[test]
fn controls() {
    let mut world = World::show(64, 38, &form(&DARK));
    let field = world.names["name"];
    world.scene.focus(Some(field), true);
    world.check();
    world.save("controls");
}

/// The same in terminals with fewer colors, and with light ones.
#[test]
fn other_colors() {
    let cases = [
        ("light", &LIGHT, Depth::True),
        ("indexed", &DARK, Depth::Indexed),
        ("light_indexed", &LIGHT, Depth::Indexed),
        ("ansi", &DARK, Depth::Ansi),
        ("light_ansi", &LIGHT, Depth::Ansi),
        ("none", &DARK, Depth::None),
    ];
    for (name, look, depth) in cases {
        let is_light = name.starts_with("light");
        let mut world = World::with(64, 38, Abilities::default(), |c| Capabilities {
            colors: depth,
            foreground: if is_light { 0x2425_2aff } else { 0xd6d6_dcff },
            background: if is_light { 0xfbfb_fcff } else { 0x1313_16ff },
            ..c
        });
        world.add(&form(look));
        world.check();
        let field = world.names["name"];
        world.scene.focus(Some(field), true);
        world.check();
        for _ in 0..5 {
            world.key(NamedKey::Left);
        }
        let words = Modifiers {
            shift: true,
            control: true,
            ..Modifiers::default()
        };
        world.input(Input::Key {
            time: 0.0,
            key: Key {
                named: NamedKey::Left,
                modifiers: words,
                ..Key::default()
            },
        });
        world.check();
        let palette = if is_light {
            &LIGHT_COLORS
        } else {
            &DARK_COLORS
        };
        world.save_with(&format!("controls_{name}"), palette);
        let (x, y) = world.terminal.find("Ana").expect("the name");
        // Blanks have no color of their own.
        let behind = |c: usize| {
            let pen = &world.terminal.cell(x + c, y).pen;
            (pen.bg, pen.reverse)
        };
        let selected: Vec<usize> = (0..12).filter(|c| behind(*c) != behind(0)).collect();
        let looks: Vec<_> = (0..12).map(behind).collect();
        assert_eq!(selected, [4, 5, 6], "{name}: {looks:?}");
        // What is on is not the same as what is off.
        let (_, on) = world.terminal.find("Dark colors").expect("a switch");
        let (_, off) = world.terminal.find("Sounds").expect("another");
        let thumb = |y| (58..62).map(move |x| (x, y));
        let looks = |(x, y)| {
            let cell = world.terminal.cell(x, y);
            (cell.text.clone(), cell.pen.bg, cell.pen.reverse)
        };
        assert_ne!(
            thumb(on).map(looks).collect::<Vec<_>>(),
            thumb(off).map(looks).collect::<Vec<_>>(),
            "{name}"
        );
    }
}

/// Everything that can have the focus shows it, in one way or another.
#[test]
fn focus() {
    let look = DARK;
    let rows = [
        look.main_button("Save").named("a"),
        look.button("Cancel").named("b"),
        look.checkbox("Remember me", true).named("c"),
        look.checkbox("Send news", false).named("d"),
        look.radio("Once a day", true).named("e"),
        look.switch("Dark colors", true).named("f"),
        look.slider(0.4).named("g"),
        look.option(true)
            .named("h")
            .with([text("An option that is chosen")]),
        look.option(false).named("i").with([text("Another option")]),
        look.card()
            .on(EventId::Click)
            .named("j")
            .with([text("A card that is a button")]),
        text("A link")
            .color(look.focus)
            .yes(PropId::Focusable)
            .named("k"),
        row().with([
            icon("x", 16.0).yes(PropId::Focusable).named("l"),
            text("after it"),
        ]),
    ];
    let columns = |name: &str| {
        let list = rows.iter().cloned().map(|mut view| {
            if view.name.as_deref() != Some(name) {
                view.name = None;
            }
            row().align(Align::Start).with([view.grow()])
        });
        column().pad(8.0, 8.0).gap(16.0).width(240.0).with(list)
    };
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
    let mut screens = Vec::new();
    for name in names {
        let mut world = World::show(30, 32, &look.window().with([columns(name)]));
        let plain = world.terminal.clone();
        let node = world.names[name];
        world.scene.focus(Some(node), true);
        world.check();
        assert!(
            world.terminal.difference(&plain).is_some(),
            "{name} shows nothing"
        );
        screens.push(world.terminal.clone());
        // And it goes away again.
        world.scene.focus(None, false);
        world.check();
        assert_eq!(world.terminal.difference(&plain), None);
    }
    // One of each, side by side.
    let mut world = World::show(30, 32, &look.window().with([columns("")]));
    let plain = world.terminal.clone();
    for screen in &screens {
        world.terminal.merge(screen, &plain);
    }
    world.save("focus");
}

#[test]
fn letters() {
    let look = DARK;
    let link = view(NodeKind::Text).with([
        view(NodeKind::Span).p(PropId::Text, string("A ")),
        view(NodeKind::Span)
            .p(PropId::Text, string("link"))
            .p(PropId::Href, string("https://example.com/a?b=c d"))
            .color(look.focus)
            .yes(PropId::Underline),
        view(NodeKind::Span).p(PropId::Text, string(" within a sentence.")),
    ]);
    let page = look.window().pad(16.0, 16.0).with([
        row().gap(16.0).with([
            text("Normal"),
            text("Bold").font(700),
            text("Underlined").yes(PropId::Underline),
            text("Gone").yes(PropId::Strikethrough),
            text("Muted").color(look.muted),
            text("Half").f(PropId::Opacity, 0.5),
        ]),
        link,
        text("日本語のテキスト、 한국어, 中文。 Mixed with Latin."),
        text("Cafe\u{301} nai\u{308}ve, नमस्ते, สวัสดี"),
        text("👍🏽 👩‍🚀 🇳🇱 ❤️ 1️⃣ 🎉 next to letters"),
        text("مرحبا بالعالم 123 (abc) שלום"),
        text("A long text that is broken into lines where it has to be, at the end of the box that it is in.")
            .width(240.0)
            .fill(look.raised),
        text("One that ends with a dot dot dot because it is too long").width(240.0).short(),
        text("In the middle").p(PropId::TextAlign, Value::Enum(TextAlign::Center as u8)).fill(look.sunken),
        text("At the end").p(PropId::TextAlign, Value::Enum(TextAlign::End as u8)).fill(look.sunken),
    ]);
    let mut world = World::show(60, 18, &page);
    world.check();
    let line = |n| world.terminal.line(n);
    assert_eq!(
        line(3),
        "  日本語のテキスト、 한국어, 中文。 Mixed with Latin."
    );
    assert_eq!(line(5), "  👍🏽 👩‍🚀 🇳🇱 ❤️ 1️⃣ 🎉 next to letters");
    let (x, y) = world.terminal.find("link").expect("no link");
    let to = world.terminal.cell(x, y).pen.link.as_deref();
    assert_eq!(to, Some("https://example.com/a?b=c%20d"));
    world.save("letters");
}

#[test]
fn borders() {
    let look = DARK;
    let frame = |name: &str, width: f32| {
        boxed()
            .size(112.0, 48.0)
            .align(Align::Center)
            .border(width, look.strong)
            .with([text(name)])
    };
    let styled = |name: &str, style: LineStyle| {
        let edges = PropId::BORDER_STYLES.into_iter();
        edges.fold(frame(name, 1.0), |s, p| s.p(p, Value::Enum(style as u8)))
    };
    let side = |name: &str, side: PropId, width: f32| {
        boxed()
            .size(112.0, 48.0)
            .fill(look.raised)
            .align(Align::Center)
            .f(side, width)
            .lines(look.focus)
            .with([text(name)])
    };
    let cell = |n: i32| {
        boxed()
            .size(64.0, 48.0)
            .align(Align::Center)
            .border(1.0, look.strong)
            .with([text(&n.to_string())])
    };
    let page = look.window().pad(16.0, 16.0).gap(16.0).with([
        row().gap(16.0).with([
            frame("light", 1.0),
            frame("rounded", 1.0).radius(8.0),
            frame("heavy", 2.0),
            frame("double", 3.0),
            frame("blocks", 6.0),
        ]),
        row().gap(16.0).with([
            styled("dashed", LineStyle::Dashed),
            styled("dotted", LineStyle::Dotted),
            frame("filled", 1.0).radius(8.0).fill(look.soft),
            frame("filled", 6.0).fill(look.soft),
            boxed()
                .size(112.0, 16.0)
                .border(1.0, look.strong)
                .with([text("one line")]),
        ]),
        row().gap(16.0).with([
            side("top", PropId::BorderTop, 1.0),
            side("bottom", PropId::BorderBottom, 1.0),
            side("start", PropId::BorderStart, 1.0),
            side("mark", PropId::BorderStart, 3.0),
            side("mark", PropId::BorderStart, 6.0),
        ]),
        // Neighbors with lines of their own, and lines that end at a frame.
        row().gap(16.0).align(Align::Start).with([
            row().with([cell(1), cell(2), cell(3)]),
            column().border(1.0, look.strong).width(160.0).with([
                text(" Title"),
                look.divider().fill(look.strong),
                row().with([
                    text(" left").grow(),
                    look.upright_divider().fill(look.strong),
                    text(" right").grow(),
                ]),
                look.divider().fill(look.strong),
                text(" End"),
            ]),
        ]),
    ]);
    let world = World::show(78, 22, &page);
    world.save("borders");
}

fn files(look: &Look) -> View {
    let names = [
        ("folder", "src", "12 items", "Tuesday"),
        ("folder", "tests", "4 items", "Yesterday"),
        ("file-text", "Cargo.toml", "1.2 KB", "Yesterday"),
        ("file-text", "README.md", "8.4 KB", "2 hours ago"),
        ("image", "logo.png", "214 KB", "Last week"),
        ("lock", "Cargo.lock", "96 KB", "Yesterday"),
    ];
    let rows = names
        .iter()
        .cycle()
        .take(40)
        .enumerate()
        .map(|(n, (mark, name, size, time))| {
            look.option(n == 3).with([
                icon(mark, 16.0).color(if n == 3 { look.on_soft } else { look.muted }),
                text(name).grow().short(),
                text(size)
                    .color(look.muted)
                    .width(72.0)
                    .p(PropId::TextAlign, Value::Enum(TextAlign::End as u8)),
                text(time).color(look.muted).width(96.0),
            ])
        });
    view(NodeKind::Scroll)
        .grow()
        .named("list")
        .with([column().with(rows)])
}

/// A program that is only light in a dark terminal gets a light background, and any other keeps the terminal's.
#[test]
fn surfaces() {
    let mut world = World::show(30, 6, &column().with([text("Dark on light")]));
    let behind = |world: &World| {
        let cells = world.terminal.cells().iter().map(|c| c.pen.bg);
        cells.collect::<std::collections::HashSet<_>>()
    };
    world.put_surface(Some(0x1010_12ff));
    world.check();
    assert_eq!(behind(&world), [Color::Own].into());
    world.put_surface(Some(0xfcfc_fdff));
    world.check();
    assert_eq!(behind(&world), [Color::Rgb(0xfc_fcfd)].into());
    world.add(&text("One more").fill(0xff00_00ff));
    world.check();
    assert_eq!(behind(&world).len(), 2);
    world.put_surface(None);
    world.check();
    assert!(behind(&world).contains(&Color::Own));
}

/// A page with a side panel, a list, a line of keys, and a dialog over it.
#[test]
fn page() {
    let look = DARK;
    let entry = |mark: &str, name: &str, on: bool| {
        row()
            .pad(8.0, 0.0)
            .gap(8.0)
            .fill(if on { look.soft } else { 0 })
            .color(if on { look.on_soft } else { look.text })
            .with([
                icon(mark, 16.0),
                text(name).grow(),
                text(if on { "12" } else { "" }).color(look.muted),
            ])
    };
    let side = column()
        .width(192.0)
        .full_height()
        .fill(look.sunken)
        .pad(0.0, 16.0)
        .with([
            text("PLACES").color(look.muted).pad(8.0, 0.0),
            entry("house", "Home", false),
            entry("inbox", "Inbox", true),
            entry("star", "Favorites", false),
            entry("trash-2", "Trash", false),
            boxed().grow(),
            look.progress("space", 0.72).pad(0.0, 0.0),
            text("72 of 100 GB").color(look.muted).pad(8.0, 0.0),
        ]);
    let keys = |key: &str, what: &str| {
        row()
            .gap(8.0)
            .with([text(key).color(look.focus), text(what).color(look.muted)])
    };
    let main = column().grow().full_height().with([
        row().pad(8.0, 0.0).gap(8.0).with([
            text("mosaic").font(700),
            icon("chevron-right", 16.0).color(look.muted),
            text("crates").grow(),
            icon("search", 16.0).color(look.muted),
        ]),
        look.divider(),
        files(&look),
        look.divider(),
        row().pad(8.0, 0.0).gap(16.0).with([
            keys("↑↓", "Choose"),
            keys("Enter", "Open"),
            keys("d", "Delete"),
            keys("?", "Help"),
        ]),
    ]);
    let page = look.window().with([row()
        .grow()
        .full_width()
        .align(Align::Stretch)
        .with([side, main])]);
    let mut world = World::show(90, 24, &page);
    world.save("page");
    world.point_at(60, 10);
    let list = world.names["list"];
    world.input(Input::Wheel {
        time: world.now,
        position: Point::new(480.0, 160.0),
        delta: Point::new(0.0, 48.0),
        precise: true,
        modifiers: Default::default(),
    });
    world.check();
    world.save("page_scrolled");
    let _ = list;
    let body = column().gap(16.0).with([
        text("It goes to the trash, where it stays for 30 days."),
        look.checkbox("Don't ask again", false),
    ]);
    let buttons = vec![
        look.button("Cancel"),
        look.danger_button("Delete").named("delete"),
    ];
    let dialog = world.add(&look.dialog("Delete “README.md”?", body, buttons));
    world.check();
    let node = world.names["delete"];
    world.scene.focus(Some(node), true);
    world.check();
    world.save("dialog");
    world.scene.remove(dialog);
    world.check();
    world.add(&look.window().height(16.0).with([look.menu(vec![
        look.menu_item("pencil", "Rename", "F2"),
        look.menu_item("copy", "Copy", "Ctrl+C"),
        look.menu_item("trash-2", "Move to the trash", "Del"),
    ])]));
    world.check();
    world.save("menu");
}

/// Lines of a grid take one row of dots, wherever they are.
#[test]
fn lines_of_a_grid() {
    let mut world = World::new(12, 9);
    world.host.draw = Some(Box::new(|_, canvas, size: Size| {
        let line = || Stroke {
            width: 1.0,
            color: 0xffff_ffff,
            cap: Cap::Butt,
            join: Join::Miter,
            dash: Vec::new(),
            dash_offset: 0.0,
        };
        // Every line of cells has one at another height, and the last columns have one upright.
        for n in 0..8 {
            let y = n as f32 * 17.0 + 2.0;
            canvas.line(Point::new(0.0, y), Point::new(64.0, y), line());
        }
        let x = size.width - 4.0;
        canvas.line(Point::new(x, 0.0), Point::new(x, size.height), line());
    }));
    world.add(&view(NodeKind::Canvas).size(96.0, 144.0));
    world.check();
    let dots = |x, y| {
        let letter = world.terminal.cell(x, y).text.chars().next();
        let letter = letter.map_or(0, u32::from);
        assert!((0x2800..0x2900).contains(&letter), "{letter:x} at {x}, {y}");
        (letter - 0x2800).count_ones()
    };
    for y in 0..8 {
        assert_eq!(dots(3, y), 2, "line {y}");
        assert_eq!(dots(11, y), 4, "the upright one in line {y}");
    }
}

#[test]
fn charts() {
    let look = DARK;
    let bars = |upright: bool| {
        let parts = [0.31, 0.52, 0.44, 0.78, 0.93, 0.66, 0.12];
        let bar = move |part: f32| {
            let size = Value::Extent(mosaic_abi::Extent::Ratio(part));
            match upright {
                true => boxed()
                    .p(PropId::Height, size)
                    .width(16.0)
                    .fill(look.accent),
                false => boxed()
                    .p(PropId::Width, size)
                    .height(16.0)
                    .fill(look.success),
            }
        };
        match upright {
            true => row()
                .height(128.0)
                .gap(8.0)
                .align(Align::End)
                .with(parts.map(bar)),
            false => column()
                .width(240.0)
                .align(Align::Start)
                .with(parts.map(bar)),
        }
    };
    let page = look.window().pad(16.0, 16.0).gap(16.0).with([
        row().gap(32.0).align(Align::End).with([
            bars(true),
            bars(false),
            boxed().size(160.0, 96.0).p(
                PropId::Background,
                gradient(90.0, &[0x1f6c_e0ff, 0xc051_c0ff, 0xf1b1_2eff]),
            ),
        ]),
        row().gap(32.0).with([
            view(NodeKind::Canvas).named("lines").size(320.0, 128.0),
            view(NodeKind::Canvas).named("circle").size(128.0, 128.0),
        ]),
    ]);
    let mut world = World::new(80, 24);
    world.host.draw = Some(Box::new(move |_, canvas, size: Size| {
        let stroke = |color: u32, width: f32| Stroke {
            width,
            color,
            cap: Cap::Round,
            join: Join::Miter,
            dash: Vec::new(),
            dash_offset: 0.0,
        };
        if size.width > 200.0 {
            let bottom = size.height - 1.0;
            canvas.line(
                Point::new(0.0, bottom),
                Point::new(size.width, bottom),
                stroke(look.strong, 1.0),
            );
            let wave = |x: f32, phase: f32| {
                size.height / 2.0 - (x / 28.0 + phase).sin() * size.height * 0.4
            };
            for (color, phase) in [(0x5ea8_ffff, 0.0), (0xf1b1_2eff, 2.0)] {
                let mut path = Path::new();
                path.move_to(mosaic_paint::Point::new(0.0, wave(0.0, phase)));
                for x in (1..=80).map(|n| n as f32 * 4.0) {
                    path.line_to(mosaic_paint::Point::new(x, wave(x, phase)));
                }
                canvas.stroke_path(path, stroke(color, 2.0));
            }
            let font = Rc::new(Font::default());
            canvas.text(
                &"sin".into(),
                Point::new(8.0, 0.0),
                &font,
                look.text,
                TextAlign::Start,
            );
        } else {
            let middle = Point::new(64.0, 64.0);
            canvas.fill_circle(middle, 56.0, &Paint::Solid(look.soft));
            canvas.stroke_circle(middle, 56.0, stroke(look.focus, 2.0));
            let inside = Rect {
                origin: Point::new(44.0, 44.0),
                size: Size::new(40.0, 40.0),
            };
            canvas.fill_rect(inside, &Paint::Solid(0xf1b1_2eff), 0.0);
        }
    }));
    world.add(&page);
    world.check();
    world.save("charts");
}

/// A picture with something to recognize.
pub fn photo() -> Picture {
    let (width, height) = (120, 80);
    let mut pixels = mosaic_paint::Pixmap::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let (dx, dy) = (x as f32 - 84.0, y as f32 - 26.0);
            let hill = 50.0 + (x as f32 / 18.0).sin() * 9.0;
            let (r, g, b) = if dx.hypot(dy) < 13.0 {
                (255, 220, 120)
            } else if y as f32 > hill {
                (30, 90 + x / 2, 60)
            } else {
                (60 + y * 2, 110 + y, 210)
            };
            pixels.pixels_mut()[(y * width + x) as usize] = 0xff00_0000 | b << 16 | g << 8 | r;
        }
    }
    Picture::new(mosaic_paint::Image::new(pixels))
}

#[test]
fn pictures() {
    let look = DARK;
    let photo_view = || view(NodeKind::Image).p(PropId::Source, Value::Image(ImageRef(3)));
    let page = look.window().pad(16.0, 16.0).gap(16.0).with([
        row().gap(16.0).align(Align::Start).with([
            photo_view().size(240.0, 160.0),
            photo_view().size(96.0, 96.0).radius(999.0),
            photo_view().size(240.0, 160.0).f(PropId::Opacity, 0.4),
        ]),
        text("Under the pictures"),
    ]);
    let mut world = World::new(80, 15);
    world.host.image = Some(photo());
    world.add(&page);
    world.check();
    world.save("pictures");
}

/// The pictures of a video come after each other in the same place of the terminal, which keeps only one of them.
#[test]
fn a_video() {
    let look = DARK;
    let film = view(NodeKind::Image).p(PropId::Source, Value::Image(ImageRef(3)));
    let page = look
        .window()
        .with([film.size(240.0, 160.0), text("Under the picture")]);
    let mut world = World::with(40, 12, Abilities::default(), |c| Capabilities {
        graphics: Graphics::Kitty,
        ..c
    });
    let frame = |light: u32| {
        let pixel = 0xff00_0000 | light << 16 | light << 8 | light;
        Picture::live(1, (24, 16), vec![pixel; 24 * 16])
    };
    world.host.image = frame(0);
    world.add(&page);
    world.check();
    for light in [40, 90, 200] {
        world.scene.set_image(ImageRef(3), frame(light));
        world.check();
        let images: Vec<_> = world.terminal.images.values().collect();
        assert_eq!(images.len(), 1);
        let light = light as u8;
        assert_eq!(images[0].pixels[..4], [light, light, light, 255]);
    }
}

/// Two halves of a cell that become the same of 16 colors stay the same. Something else in between would be stripes.
#[test]
fn pictures_in_few_colors() {
    for (foreground, background) in [(0xd6d6_dcff, 0x1313_16ff), (0x2425_2aff, 0xfbfb_fcff)] {
        let mut world = World::with(30, 10, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            foreground,
            background,
            ..c
        });
        world.host.image = Some(photo());
        world.add(
            &view(NodeKind::Image)
                .p(PropId::Source, Value::Image(ImageRef(3)))
                .size(240.0, 160.0),
        );
        world.check();
        for y in 0..10 {
            for x in 0..30 {
                let pen = &world.terminal.cell(x, y).pen;
                for color in [pen.fg, pen.bg] {
                    // Only what is pale is gray, and nothing is black, dark gray or white.
                    let is_known = matches!(color, Color::Number(n) if !matches!(n, 0 | 8 | 15));
                    assert!(is_known, "{color:?} at {x}, {y}");
                }
            }
        }
    }
}

/// A pale picture, with two stronger colors of nearly the same hue on it. With 16 colors, all three are still there.
#[test]
fn pale_pictures_in_few_colors() {
    let (width, height) = (120, 80);
    let mut pixels = mosaic_paint::Pixmap::new(width, height);
    for (n, pixel) in pixels.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (n as u32 % width, n as u32 / width);
        *pixel = match (x / 40, y / 40) {
            (0, 0) => 0xff5f_5500,
            (2, 1) => 0xffff_9d2a,
            _ => 0xffee_e4a9,
        };
    }
    let picture = Picture::new(mosaic_paint::Image::new(pixels));
    for (foreground, background) in [(0xd6d6_dcff, 0x1313_16ff), (0x2425_2aff, 0xfbfb_fcff)] {
        let mut world = World::with(15, 5, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            foreground,
            background,
            ..c
        });
        world.host.image = Some(picture.clone());
        world.add(
            &view(NodeKind::Image)
                .p(PropId::Source, Value::Image(ImageRef(3)))
                .size(120.0, 80.0),
        );
        world.check();
        let at = |x, y| world.terminal.cell(x, y).pen.bg;
        assert_eq!(at(7, 2), Color::Number(7), "what is pale");
        assert_eq!(at(1, 1), Color::Number(6), "what is dark");
        assert_eq!(at(13, 4), Color::Number(14), "what is bright");
    }
}

#[test]
fn layers_and_opacity() {
    let look = DARK;
    let page = look.window().pad(16.0, 16.0).gap(16.0).with([
        row().gap(16.0).with([
            look.card()
                .f(PropId::Opacity, 0.4)
                .with([text("All of it at 40%"), look.main_button("Save")]),
            boxed()
                .size(160.0, 80.0)
                .p(
                    PropId::Background,
                    gradient(180.0, &[0x2b2b_2bff, 0x1212_12ff]),
                )
                .p(PropId::BackdropBlur, Value::F32(4.0)),
        ]),
        row().height(96.0).with([
            text("Words that lie behind something else").yes(PropId::Hidden),
            boxed()
                .size(120.0, 48.0)
                .fill(0x1f6c_e080)
                .f(PropId::OffsetX, -200.0),
            boxed()
                .size(120.0, 48.0)
                .fill(0x1212_12ff)
                .f(PropId::OffsetX, -400.0),
        ]),
        row().with([look.button("Hint").with([view(NodeKind::Layer)
            .p(PropId::Anchor, Value::Enum(Anchor::AboveCenter as u8))
            .with([text("Above the button")
                .pad(8.0, 0.0)
                .fill(look.text)
                .color(look.surface)])])]),
    ]);
    let world = World::show(70, 20, &page);
    world.save("layers");
}

/// A box of one line has no room for a border above and below. A hairline around a button becomes its color, and the
/// stronger one of a field a part of its color. Its ends are only there when they say something: that it has the focus.
#[test]
fn borders_of_one_line() {
    for look in [DARK, LIGHT] {
        let page = look
            .window()
            .with([look.button("Go"), look.field("name", "Name", "Ana", "")]);
        let mut world = World::show(30, 6, &page);
        let screen = &world.terminal;
        let (x, y) = screen.find("Go").expect("the button");
        let (_, field) = screen.find("Ana").expect("the field");
        for y in [y, field] {
            let line = screen.line(y);
            assert!(!line.contains(['▏', '▕']), "{line}");
        }
        let behind = |x, y| screen.cell(x, y).pen.bg;
        let (button, input, page) = (behind(x, y), behind(1, field), behind(29, 5));
        assert_ne!(button, input, "a button in the color of a field");
        assert_ne!(button, page, "a button that nobody sees");
        assert_ne!(input, page, "a field that nobody sees");
        let input = world.names["name"];
        world.scene.focus(Some(input), true);
        world.check();
        let line = world.terminal.line(field);
        assert!(line.starts_with('▏'), "{line}");
        assert!(line.trim_end().ends_with('▕'), "{line}");
    }
}

/// With 16 colors nobody knows how well the color of a field is seen.
#[test]
fn fields_in_few_colors() {
    for (look, foreground, background) in [
        (DARK, 0xd6d6_dcff, 0x1313_16ff),
        (LIGHT, 0x2425_2aff, 0xfbfb_fcff),
    ] {
        let mut world = World::with(30, 6, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            foreground,
            background,
            ..c
        });
        world.add(&look.window().with([look.field("name", "Name", "Ana", "")]));
        world.check();
        let (_, field) = world.terminal.find("Ana").expect("the field");
        let line = world.terminal.line(field);
        assert!(line.starts_with('▏'), "{line}");
        assert_ne!(world.terminal.cell(1, field).pen.bg, Color::Own);
    }
}

/// Something disabled has the nearest of 16 colors in common with what is not, so it gets another one.
#[test]
fn disabled_in_few_colors() {
    for (look, is_dark) in [(DARK, true), (LIGHT, false)] {
        let mut world = World::with(30, 6, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            foreground: if is_dark { 0xd6d6_dcff } else { 0x2425_2aff },
            background: if is_dark { 0x1313_16ff } else { 0xfbfb_fcff },
            ..c
        });
        world.add(
            &look
                .window()
                .with([look.main_button("Yes"), look.main_button("Off").off(true)]),
        );
        world.check();
        let pen = |words: &str| {
            let (x, y) = world.terminal.find(words).expect("a button");
            world.terminal.cell(x, y).pen.clone()
        };
        let (yes, off) = (pen("Yes"), pen("Off"));
        assert_ne!(yes.bg, off.bg);
        assert_ne!(off.fg, off.bg);
        assert_ne!(off.bg, Color::Own);
    }
}

/// The ends of a square that is chosen are half cells, and not in another of the 16 colors than its middle.
#[test]
fn squares_in_few_colors() {
    for (look, is_dark) in [(DARK, true), (LIGHT, false)] {
        let mut world = World::with(30, 6, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            foreground: if is_dark { 0xd6d6_dcff } else { 0x2425_2aff },
            background: if is_dark { 0x1313_16ff } else { 0xfbfb_fcff },
            ..c
        });
        let square = boxed()
            .size(24.0, 18.0)
            .fill(look.accent)
            .border(1.0, look.accent)
            .with([text("x").color(0xffff_ffff)]);
        let faded = square.clone().f(PropId::Opacity, 0.5);
        let page = look.window().with([square, faded]);
        world.add(&page);
        world.check();
        for y in 0..2 {
            let cell = |x| world.terminal.cell(x, y);
            let ends = [cell(0), cell(2)].map(|c| (c.text.as_str(), c.pen.fg));
            let middle = cell(1).pen.bg;
            assert_eq!(
                ends,
                [("▐", middle), ("▌", middle)],
                "{}",
                world.terminal.text()
            );
        }
        let behind = |y| world.terminal.cell(1, y).pen.bg;
        assert_ne!(behind(0), behind(1), "one that is faded");
    }
}

/// A square that is off, in a row that is marked, can be the same gray as the row. Then it has brackets.
#[test]
fn squares_in_a_marked_row() {
    for (look, is_dark) in [(DARK, true), (LIGHT, false)] {
        let mut world = World::with(30, 6, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            foreground: if is_dark { 0xd6d6_dcff } else { 0x2425_2aff },
            background: if is_dark { 0x1313_16ff } else { 0xfbfb_fcff },
            ..c
        });
        let square = |opacity| {
            let square = boxed().size(24.0, 16.0).fill(look.accent);
            square
                .border(1.0, look.accent)
                .f(PropId::Opacity, opacity)
                .with([text("x").color(0xffff_ffff)])
        };
        let marked = |opacity| {
            let hover = if is_dark { 0xffff_ff18 } else { 0x0000_0018 };
            row()
                .size(80.0, 16.0)
                .pad(8.0, 0.0)
                .fill(hover)
                .with([square(opacity)])
        };
        world.add(&look.window().with([1.0, 0.7, 0.5, 0.3].map(marked)));
        world.check();
        for y in 0..4 {
            let cell = |x| world.terminal.cell(x, y);
            let row = cell(5).pen.bg;
            assert_eq!(cell(0).pen.bg, row);
            let ends = (cell(1).text.as_str(), cell(3).text.as_str());
            if ends == ("[", "]") {
                assert!([1, 2, 3].iter().all(|x| cell(*x).pen.bg == row));
                assert_ne!(cell(1).pen.fg, row);
            } else {
                assert_eq!(ends, ("▐", "▌"));
                assert_ne!(cell(2).pen.bg, row, "{}", world.terminal.text());
                assert_eq!([1, 3].map(|x| cell(x).pen.fg), [cell(2).pen.bg; 2]);
            }
        }
    }
}

/// Small things that can be moved or chosen are told from what they are on in dark and light.
#[test]
fn small_controls() {
    for look in [DARK, LIGHT] {
        let page = look.window().width(160.0).with([
            look.switch("On", true),
            look.switch("Off", false),
            look.checkbox("Sure", false),
            look.checkbox("Done", true),
            look.slider(0.0),
            look.slider(0.5),
            look.slider(1.0),
            look.slider_with(18.0, 0.0),
            look.slider_with(18.0, 0.31),
            look.slider_with(18.0, 1.0),
        ]);
        let world = World::show(20, 14, &page);
        let line = |y: usize| world.terminal.line(y);
        let (_, on) = world.terminal.find("On").expect("a switch");
        let (_, off) = world.terminal.find("Off").expect("a switch");
        assert!(line(on).ends_with("  ▐▌"), "{}", line(on));
        assert!(line(off).ends_with("▐▌"), "{}", line(off));
        let (_, sure) = world.terminal.find("Sure").expect("a checkbox");
        assert!(line(sure).starts_with("[ ] Sure"), "{}", line(sure));
        assert!(line(sure + 1).starts_with("▐✓▌ Done"), "{}", line(sure + 1));
        let sliders: Vec<_> = (sure + 2..14)
            .map(line)
            .filter(|line| line.contains('━'))
            .collect();
        assert_eq!(sliders.len(), 6, "{}", world.terminal.text());
        for (n, line) in sliders.iter().enumerate() {
            let thumb = if n < 3 { "●" } else { "▐▌" };
            let rest = line.replace(thumb, "");
            assert_ne!(rest, *line, "no {thumb} in {line}");
            assert!(
                rest.trim().chars().all(|c| matches!(c, '━' | '╸' | '╺')),
                "{line}"
            );
        }
    }
}

/// Icons with one character are in the middle of a button.
#[test]
fn icons_in_the_middle() {
    let square = |width: f32| {
        boxed()
            .size(width, 16.0)
            .align(Align::Center)
            .with([icon("star", 18.0)])
    };
    let page = column().with([square(16.0), square(24.0), square(40.0), square(48.0)]);
    let world = World::show(8, 4, &page);
    let lines: Vec<_> = (0..4).map(|y| world.terminal.line(y)).collect();
    assert_eq!(lines, ["★", " ★", "  ★", "  ★"]);
}

/// A border around something in one line, such as the chosen cell of a table, hides nothing of it.
#[test]
fn a_border_over_words() {
    let look = DARK;
    let chosen = |words: &str| {
        boxed().size(80.0, 16.0).with([
            text(words),
            boxed().size(80.0, 16.0).border(2.0, look.accent),
        ])
    };
    // Two lines leave no room between the lines of a frame either.
    let two = boxed().size(80.0, 32.0).with([
        text("0123456789"),
        boxed().size(80.0, 32.0).border(2.0, look.accent),
    ]);
    let page = look
        .window()
        .with([chosen("0123456789"), chosen("012"), text("0123456789"), two]);
    let world = World::show(20, 6, &page);
    let screen = &world.terminal;
    assert_eq!(screen.line(3), "0123456789");
    assert_eq!(screen.line(4), "");
    assert_eq!(screen.cell(9, 3).pen.bg, screen.cell(0, 4).pen.bg);
    assert_eq!(screen.line(0), "0123456789");
    assert!(screen.line(1).starts_with("012 "), "{}", screen.line(1));
    let behind = |y| screen.cell(1, y).pen.bg;
    assert_eq!(behind(0), behind(1));
    assert_ne!(behind(0), behind(2), "nothing says that it is chosen");
    assert_ne!(behind(4), behind(2), "nothing says that it is chosen");
}

/// A ring around the thumb of a slider leaves the thumb and its track, also if it is as small as a mark.
#[test]
fn a_ring_around_a_thumb() {
    let look = DARK;
    let track = || boxed().size(24.0, 4.0).fill(look.accent);
    let thumb = |ring: Option<View>| {
        let knob = boxed().size(8.0, 16.0).radius(999.0).fill(0xffff_ffff);
        let knob = knob.border(2.0, look.accent);
        let over = boxed().size(24.0, 16.0).align(Align::Center);
        over.with([track(), knob].into_iter().chain(ring))
    };
    let ring = boxed().size(24.0, 16.0).radius(999.0);
    let ring = ring.border(2.0, look.focus);
    let page = look.window().with([thumb(None), thumb(Some(ring))]);
    let world = World::show(8, 3, &page);
    let screen = &world.terminal;
    assert!(screen.line(0).contains('●'), "{}", screen.text());
    assert_eq!(screen.line(0), screen.line(1));
    let behind = |y| (0..3).map(|x| screen.cell(x, y).pen.bg).collect::<Vec<_>>();
    assert!(
        behind(0)
            .iter()
            .zip(behind(1))
            .all(|(without, with)| *without != with)
    );
    assert_eq!(behind(2)[0], behind(0)[0]);
}

/// The focus on something that starts with a small box leaves that whole, also if it has two lines.
#[test]
fn the_focus_at_a_small_box() {
    let look = DARK;
    let mut world = World::new(30, 4);
    let mark = boxed().size(24.0, 16.0).fill(look.accent).radius(4.0);
    let mark = mark.border(1.0, look.accent).with([icon("check", 14.0)]);
    let words = column().with([text("Send news"), text("Once a week")]);
    let choice = row().gap(8.0).p(PropId::Focusable, Value::Bool(true));
    let choice = choice
        .p(PropId::FocusRing, color(look.focus))
        .named("choice");
    world.add(&look.window().with([choice.with([mark, words])]));
    world.check();
    let before = world.terminal.line(0);
    assert!(before.starts_with("▐✓▌"), "{before}");
    let behind = |world: &World| world.terminal.cell(8, 0).pen.bg;
    let without = behind(&world);
    world.scene.focus(Some(world.names["choice"]), true);
    world.check();
    assert_eq!(world.terminal.line(0), before);
    assert_ne!(
        behind(&world),
        without,
        "nothing says that it has the focus"
    );
}

/// A choice that is done is faded, and can have the focus. With 16 colors its box is as gray as its line then, and isn't between
/// two strokes of another gray.
#[test]
fn the_focus_at_a_faded_box() {
    for (look, is_dark) in [(DARK, true), (LIGHT, false)] {
        let mut world = World::with(30, 4, Abilities::default(), |c| Capabilities {
            colors: Depth::Ansi,
            foreground: if is_dark { 0xd6d6_dcff } else { 0x2425_2aff },
            background: if is_dark { 0x1313_16ff } else { 0xfbfb_fcff },
            ..c
        });
        let mark = boxed().size(24.0, 16.0).fill(look.accent).radius(4.0);
        let mark = mark.border(1.0, look.accent).with([icon("check", 14.0)]);
        let choice = row().gap(8.0).p(PropId::Focusable, Value::Bool(true));
        let choice = choice
            .p(PropId::FocusRing, color(look.focus))
            .f(PropId::Opacity, 0.6)
            .named("choice")
            .with([mark, text("Call Ben")]);
        world.add(&look.window().with([choice]));
        world.check();
        world.scene.focus(Some(world.names["choice"]), true);
        world.check();
        let cell = |x| world.terminal.cell(x, 0);
        assert_eq!(cell(1).text, "✓");
        for x in [0, 2] {
            let end = cell(x);
            let is_whole = [cell(1).pen.bg, end.pen.bg].contains(&end.pen.fg);
            assert!(
                is_whole || end.text.trim().is_empty(),
                "{end:?} beside {:?}",
                cell(1)
            );
        }
    }
}

/// What the pointer is on is a little lighter, which few colors don't have.
#[test]
fn chosen_in_few_colors() {
    for depth in [Depth::None, Depth::Ansi, Depth::Indexed, Depth::True] {
        for (look, is_dark) in [(DARK, true), (LIGHT, false)] {
            let mut world = World::with(30, 6, Abilities::default(), |c| Capabilities {
                colors: depth,
                foreground: if is_dark { 0xd6d6_dcff } else { 0x2425_2aff },
                background: if is_dark { 0x1313_16ff } else { 0xfbfb_fcff },
                ..c
            });
            let line = |words: &str| row().size(160.0, 16.0).with([text(words)]);
            world.add(&look.window().with([
                line("one"),
                line("two").fill(look.hover),
                line("three"),
            ]));
            world.check();
            let pen = |y| {
                let pen = &world.terminal.cell(10, y).pen;
                (pen.bg, pen.reverse)
            };
            assert_eq!(pen(0), pen(2));
            assert_ne!(pen(0), pen(1), "{depth:?}");
        }
    }
}

/// A color in front of words that is combined with them, as for a title in two colors: it is seen in the letters where the page is
/// dark, and nothing of it is beside them.
#[test]
fn a_color_combined_with_words() {
    let look = DARK;
    let (white, red) = (0xffff_ffff, 0xc020_20ff);
    let over = |blend: Blend| {
        let cover = boxed().size(160.0, 16.0).fill(red);
        let cover = cover.p(PropId::Blend, Value::Enum(blend as u8));
        boxed().with([text("Title").color(white), cover])
    };
    let page = [over(Blend::Darken), over(Blend::Lighten), text("Title")];
    let world = World::show(20, 4, &look.window().with(page));
    let screen = &world.terminal;
    let pen = |x, y| screen.cell(x, y).pen.clone();
    for y in 0..2 {
        assert_eq!(screen.line(y), "Title");
    }
    assert_eq!(pen(0, 0).fg, Color::Rgb(0xc0_2020));
    let page = pen(19, 2).bg;
    for x in 0..20 {
        assert_eq!(pen(x, 0).bg, page, "{x}");
    }
    assert_eq!(pen(0, 1).fg, Color::Rgb(0xff_ffff));
    assert_eq!(pen(19, 1).bg, Color::Rgb(0xc0_2020));
}
