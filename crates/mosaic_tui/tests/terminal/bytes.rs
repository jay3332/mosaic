//! Only what changed is sent, with few bytes.

use mosaic_abi::{NodeKind, PropId};
use mosaic_scene::{Input, NamedKey, Point};
use mosaic_tui::{CELL_HEIGHT, Screen};

use super::emulator::Abilities;
use super::kit::{DARK, View, column, row, string, text, view};
use super::world::World;

fn lines(count: usize, wide: usize) -> impl Iterator<Item = View> {
    (0..count).map(move |n| {
        let words = [
            "amber", "birch", "cedar", "delta", "ember", "fjord", "grove",
        ];
        let line: Vec<&str> = (0..wide)
            .map(|w| words[(n * 5 + w * 3 + n * w) % 7])
            .collect();
        text(&format!("{n:3} {}", line.join(" ")))
    })
}

fn wheel(world: &mut World, lines: f32) {
    world.input(Input::Wheel {
        time: world.now,
        position: Point::new(400.0, 200.0),
        delta: Point::new(0.0, lines * CELL_HEIGHT),
        precise: true,
        modifiers: Default::default(),
    });
}

/// A side and a list, or only the list.
fn list(can: Abilities, has_side: bool) -> World {
    let mut world = World::with(100, 30, can, |c| c);
    let side = column().width(160.0).full_height().with(lines(30, 1));
    let list = view(NodeKind::Scroll).grow().full_height().named("list");
    let list = list.with([column().with(lines(200, 11))]);
    let all = row().full_width().full_height();
    world.add(&match has_side {
        true => all.with([side, list]),
        false => all.with([list]),
    });
    world.check();
    // The bar comes and stays.
    wheel(&mut world, 1.0);
    world.check();
    world
}

#[test]
fn nothing_is_sent_if_nothing_changed() {
    let mut world = list(Abilities::default(), true);
    world.now += 5000.0;
    world.check();
    world.check();
    assert!(
        world.sent.is_empty(),
        "{:?}",
        String::from_utf8_lossy(&world.sent)
    );
}

#[test]
fn the_terminal_scrolls() {
    let sent = |can: Abilities, has_side: bool| {
        let mut world = list(can, has_side);
        wheel(&mut world, 3.0);
        world.check();
        world.sent.len()
    };
    let can = Abilities::default();
    let without = Abilities {
        margins: false,
        ..can
    };
    let whole = sent(can, false);
    let part = sent(can, true);
    let all_rows = sent(without, true);
    // Three lines of about 76 letters are new, and the bar is somewhere else.
    assert!(whole < 500, "{whole}");
    assert!(part < 500, "{part}");
    assert!(all_rows < 1000, "{all_rows}");
    let everything = {
        let mut world = list(can, true);
        world.screen.forget();
        world.check();
        world.sent.len()
    };
    assert!(everything > part * 4, "{everything}");
}

#[test]
fn a_changed_line_is_all_that_is_sent() {
    let mut world = World::new(200, 60);
    let page = column().with(lines(30, 20)).with([text("")
        .set(PropId::Text, 1, string("Before"))
        .named("line")]);
    world.add(&page.with(lines(20, 20)));
    world.check();
    let node = world.names["line"];
    let all = "Something else, and as long as a line can be before it is too long. ".repeat(2);
    world.scene.set(node, 0, 1, string(&all));
    world.check();
    assert!(
        world.sent.len() < all.len() + 24,
        "{}",
        String::from_utf8_lossy(&world.sent)
    );
    // One letter of it: only that, and how to get there.
    let changed = all.replacen("else", "elks", 1);
    world.scene.set(node, 0, 1, string(&changed));
    world.check();
    assert!(
        world.sent.len() < 28,
        "{}",
        String::from_utf8_lossy(&world.sent)
    );
}

#[test]
fn typing_sends_what_was_typed() {
    let mut world = World::show(
        60,
        10,
        &DARK
            .window()
            .with([DARK.field("name", "Name", "", "Your name")]),
    );
    let node = world.names["name"];
    world.scene.focus(Some(node), true);
    world.check();
    world.put_cursor(2, 1);
    world.check();
    world.input(Input::Text("A".into()));
    world.check();
    for (n, letter) in "nna".chars().enumerate() {
        world.input(Input::Text(letter.to_string().into()));
        world.put_cursor(4 + n as i32, 1);
        world.check();
        assert!(
            world.sent.len() < 48,
            "{:?}",
            String::from_utf8_lossy(&world.sent)
        );
    }
    world.key(NamedKey::Left);
    world.check();
    assert!(world.sent.is_empty(), "the cursor is moved by the window");
}

#[test]
fn many_equal_cells_are_short() {
    let sent = |can: Abilities| {
        let mut world = World::with(200, 60, can, |c| c);
        let filled = column().full_width().full_height().fill(DARK.accent);
        world.add(&filled.with([
            DARK.divider(),
            text("x").p(PropId::Text, string(&"=".repeat(190))),
        ]));
        world.check();
        world.sent.len()
    };
    let most = sent(Abilities::default());
    assert!(most < 1500, "{most}");
}

#[test]
fn as_plain_text() {
    let page = DARK.window().with([
        DARK.card()
            .with([text("A card").font(700), text("漢字 and more")]),
        row()
            .gap(16.0)
            .with([DARK.button("Save"), text("done").color(DARK.muted)]),
    ]);
    let world = World::show(40, 12, &page);
    let plain = world.screen.plain_text();
    assert!(!plain.contains('\x1b'), "{plain}");
    assert!(
        plain.lines().all(|line| line == line.trim_end()),
        "{plain:?}"
    );
    assert!(
        plain.contains("A card") && plain.contains("漢字 and more") && plain.contains('╭'),
        "{plain}"
    );
    assert_eq!(plain.trim_end().to_owned() + "\n", plain);
}

#[test]
fn no_size_at_all() {
    let mut world = World::show(40, 12, &DARK.window().with([DARK.button("Save")]));
    for (columns, rows) in [(0, 0), (1, 1), (0, 5), (5, 0), (2, 1), (40, 12)] {
        world.screen.resize(columns, rows);
        let frame = world.scene.frame(world.now, &mut world.host);
        world.screen.show(&world.scene, &frame);
        world.screen.flush(&mut Vec::new());
    }
    let mut screen = Screen::new(Default::default(), true);
    screen.show(&world.scene, &Default::default());
    let mut bytes = Vec::new();
    screen.flush(&mut bytes);
    screen.leave(&mut bytes);
}
