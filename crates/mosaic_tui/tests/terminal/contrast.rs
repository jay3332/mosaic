//! With 16 colors nobody knows which they are, as every terminal has others. Whatever a program shows has to be readable in
//! all of the usual ones.

use mosaic_tui::Depth;

use super::emulator::{Abilities, Color};
use super::kit::{DARK, LIGHT, column, row, text};
use super::random::Random;
use super::world::World;

/// The console of Linux, the old and the new one of Windows, xterm, PuTTY, GNOME's old and new one, Visual Studio Code
/// and macOS.
const PALETTES: [[u32; 16]; 9] = [
    [
        0x000000, 0xaa0000, 0x00aa00, 0xaa5500, 0x0000aa, 0xaa00aa, 0x00aaaa, 0xaaaaaa, 0x555555,
        0xff5555, 0x55ff55, 0xffff55, 0x5555ff, 0xff55ff, 0x55ffff, 0xffffff,
    ],
    [
        0x000000, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0xc0c0c0, 0x808080,
        0xff0000, 0x00ff00, 0xffff00, 0x0000ff, 0xff00ff, 0x00ffff, 0xffffff,
    ],
    [
        0x0c0c0c, 0xc50f1f, 0x13a10e, 0xc19c00, 0x0037da, 0x881798, 0x3a96dd, 0xcccccc, 0x767676,
        0xe74856, 0x16c60c, 0xf9f1a5, 0x3b78ff, 0xb4009e, 0x61d6d6, 0xf2f2f2,
    ],
    [
        0x000000, 0xcd0000, 0x00cd00, 0xcdcd00, 0x0000ee, 0xcd00cd, 0x00cdcd, 0xe5e5e5, 0x7f7f7f,
        0xff0000, 0x00ff00, 0xffff00, 0x5c5cff, 0xff00ff, 0x00ffff, 0xffffff,
    ],
    [
        0x000000, 0xbb0000, 0x00bb00, 0xbbbb00, 0x0000bb, 0xbb00bb, 0x00bbbb, 0xbbbbbb, 0x555555,
        0xff5555, 0x55ff55, 0xffff55, 0x5555ff, 0xff55ff, 0x55ffff, 0xffffff,
    ],
    [
        0x2e3436, 0xcc0000, 0x4e9a06, 0xc4a000, 0x3465a4, 0x75507b, 0x06989a, 0xd3d7cf, 0x555753,
        0xef2929, 0x8ae234, 0xfce94f, 0x729fcf, 0xad7fa8, 0x34e2e2, 0xeeeeec,
    ],
    [
        0x171421, 0xc01c28, 0x26a269, 0xa2734c, 0x12488b, 0xa347ba, 0x2aa1b3, 0xd0cfcc, 0x5e5c64,
        0xf66151, 0x33da7a, 0xe9ad0c, 0x2a7bde, 0xc061cb, 0x33c7de, 0xffffff,
    ],
    [
        0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, 0x666666,
        0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xe5e5e5,
    ],
    [
        0x000000, 0x990000, 0x00a600, 0x999900, 0x0000b2, 0xb200b2, 0x00a6b2, 0xbfbfbf, 0x666666,
        0xe50000, 0x00d900, 0xe5e500, 0x0000ff, 0xe500e5, 0x00e5e5, 0xe5e5e5,
    ],
];

fn light(color: u32) -> f32 {
    let channel = |shift: u32| {
        let c = (color >> shift & 0xff) as f32 / 255.0;
        match c <= 0.03928 {
            true => c / 12.92,
            false => ((c + 0.055) / 1.055).powf(2.4),
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// As the guidelines for accessible pages measure it: from 1 to 21.
fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The least contrast that letters have on a screen, over all palettes, and the letters.
fn least(world: &World, (width, height): (usize, usize), own: (usize, usize)) -> (f32, String) {
    let mut least = (21.0, String::new());
    for y in 0..height {
        for x in 0..width {
            let cell = world.terminal.cell(x, y);
            let is_text = cell.text.chars().any(char::is_alphanumeric);
            if !is_text {
                continue;
            }
            let number = |color, own| match color {
                Color::Own => own,
                Color::Number(n) => usize::from(n),
                other => panic!("{other:?} is none of 16"),
            };
            let (fg, bg) = (number(cell.pen.fg, own.0), number(cell.pen.bg, own.1));
            for palette in &PALETTES {
                let found = contrast(palette[fg], palette[bg]);
                if found < least.0 {
                    least = (
                        found,
                        format!("{} ({fg} on {bg}) in {}", cell.text, world.terminal.line(y)),
                    );
                }
            }
        }
    }
    least
}

fn sixteen(columns: i32, rows: i32, is_dark: bool) -> World {
    World::with(columns, rows, Abilities::default(), |mut c| {
        c.colors = Depth::Ansi;
        (c.foreground, c.background) = match is_dark {
            true => (0xe5e5_e5ff, 0x0000_00ff),
            false => (0x0000_00ff, 0xffff_ffff),
        };
        c
    })
}

/// Any color on any other one, if they can be told apart at all.
#[test]
fn letters_of_all_colors() {
    let mut random = Random::new(16);
    for is_dark in [true, false] {
        let mut world = sixteen(80, 100, is_dark);
        let mut any = || random.below(0x100_0000) as u32;
        let cell = |fg: u32, bg: u32| text("ab").color(fg << 8 | 0xff).fill(bg << 8 | 0xff);
        let mut pairs = Vec::new();
        while pairs.len() < 4000 {
            let (fg, bg) = (any(), any());
            if contrast(fg, bg) > 2.0 {
                pairs.push(cell(fg, bg));
            }
        }
        let mut pairs = pairs.into_iter();
        let rows = (0..100).map(|_| row().with(pairs.by_ref().take(40).collect::<Vec<_>>()));
        world.add(&column().with(rows));
        world.check();
        let own = if is_dark { (7, 0) } else { (0, 15) };
        let (found, what) = least(&world, (80, 100), own);
        assert!(found >= 1.9, "{found}: {what}");
    }
}

/// Everything that the usual designs are made of, and themes that aren't as the terminal is.
#[test]
fn designs() {
    for (name, look) in [("dark", DARK), ("light", LIGHT)] {
        for is_dark in [true, false] {
            let kinds = [
                look.text,
                look.muted,
                look.focus,
                look.accent,
                look.danger,
                look.success,
                look.warning,
            ];
            let behind = [
                look.surface,
                look.raised,
                look.sunken,
                look.soft,
                look.selection,
            ];
            let page = behind
                .into_iter()
                .map(|bg| {
                    let words = kinds.map(|fg| text("words").color(fg));
                    row().fill(bg).gap(8.0).with(words)
                })
                .chain([
                    row()
                        .fill(look.accent)
                        .with([text("on accent").color(look.on_accent)]),
                    row()
                        .fill(look.soft)
                        .with([text("on soft").color(look.on_soft)]),
                    row()
                        .gap(8.0)
                        .with([look.button("Cancel"), look.main_button("Save")]),
                    look.danger_button("Delete"),
                    look.option(true).with([text("chosen")]),
                    look.option(false).with([text("not chosen")]),
                    look.badge("12"),
                    look.checkbox("On", true),
                    look.switch("On", true),
                ]);
            let mut world = sixteen(60, 20, is_dark);
            world.put_surface(Some(look.surface));
            world.add(&look.window().with(page));
            world.check();
            let own = if is_dark { "dark" } else { "light" };
            world.save(&format!("sixteen_{name}_on_{own}"));
            let own = if is_dark { (7, 0) } else { (0, 15) };
            let (found, what) = least(&world, (60, 20), own);
            // Gray on black is quiet, but still there.
            assert!(found >= 1.65, "{found}: {what}\n{}", world.terminal.text());
        }
    }
}

/// What is chosen looks different, however few colors there are, and whether the terminal is as the design or not.
#[test]
fn what_is_chosen() {
    for colors in [Depth::True, Depth::Indexed, Depth::Ansi, Depth::None] {
        for look in [DARK, LIGHT] {
            for is_dark in [true, false] {
                let mut world = World::with(20, 6, Abilities::default(), |mut c| {
                    c.colors = colors;
                    if !is_dark {
                        (c.foreground, c.background) = (0x0000_00ff, 0xffff_ffff);
                    }
                    c
                });
                world.put_surface(Some(look.surface));
                let page = look.window().with([
                    look.option(true).with([text("this")]),
                    look.option(false).with([text("other")]),
                ]);
                world.add(&page);
                world.check();
                let pen = |words: &str| {
                    let (x, y) = world.terminal.find(words).expect("an option");
                    world.terminal.cell(x, y).pen.clone()
                };
                let (this, other) = (pen("this"), pen("other"));
                let what = format!("{colors:?}, {:08x} on {is_dark}", look.surface);
                assert_ne!((this.bg, this.reverse), (other.bg, other.reverse), "{what}");
            }
        }
    }
}
