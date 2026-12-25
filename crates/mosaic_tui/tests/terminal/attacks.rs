//! Text that wants to talk to the terminal: nothing in the content of a program may reach it as anything but letters.

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_tui::{Depth, Graphics};

use super::emulator::{Abilities, Emulator};
use super::kit::{DARK, View, boxed, column, row, string, text, view};
use super::world::World;

/// What would change the terminal, ask it something, or write somewhere else.
const HOSTILE: &[&str] = &[
    "\x1b]2;owned\x07",
    "\x1b]2;owned\x1b\\",
    "\x1b]52;c;b3duZWQ=\x07",
    "\x1b]8;;http://evil.example\x1b\\",
    "\x1b[2J\x1b[H",
    "\x1b[?1049l",
    "\x1b[31mred",
    "\x1b[6n\x1b[c",
    "\x1bP$qm\x1b\\",
    "\x1b_Ga=d\x1b\\",
    "\x1bc",
    "\u{9b}31mred",
    "\u{9d}2;owned\u{9c}",
    "\u{90}$qm\u{9c}",
    "\x07\x07\x07",
    "\x08\x08\x08over",
    "\r over",
    "\x0e\x0f",
    "\x7f\x00\x01\x02\x05",
    "a\x1b\u{301}]2;owned\x07",
    "👩\u{200D}\x1b]2;owned\x07",
    "a\u{301}\x1b[31m",
    "\u{202E}abc\u{2066}def",
    "\u{85}next\u{2028}line\u{2029}s",
];

/// Whether a character is one that only letters are made of.
fn is_letter(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{200E}' | '\u{200F}' | '\u{61C}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}'
            | '\u{FFF9}'..='\u{FFFB}' | '\u{10EEEE}')
}

/// Checks bytes on their own, without what the emulator thinks of them: this crate only sends control sequences with
/// numbers, and a few kinds of strings.
#[track_caller]
fn check_bytes(bytes: &[u8], about: &str) {
    let sent = std::str::from_utf8(bytes).expect("UTF-8");
    let mut rest = sent;
    while let Some(c) = rest.chars().next() {
        let skipped = if let Some(body) = rest.strip_prefix("\x1b[") {
            let end = body
                .find(|c: char| ('@'..='~').contains(&c))
                .expect("its end");
            let letter = &body[end..=end];
            assert!(
                "ABCDHJKXbrsSTmhlqu".contains(letter),
                "{about}: {:?}",
                &body[..=end]
            );
            2 + end + 1
        } else if let Some(body) = rest.strip_prefix("\x1b]8;") {
            let end = body.find("\x1b\\").expect("its end");
            assert!(
                body[..end].chars().all(|c| ('!'..='~').contains(&c)),
                "{about}"
            );
            4 + end + 2
        } else {
            let is_move = matches!(c, '\r' | '\n' | '\x08');
            assert!(
                is_move || is_letter(c),
                "{about}: {:?}",
                &sent[..sent.len() - rest.len() + 1]
            );
            c.len_utf8()
        };
        rest = &rest[skipped..];
    }
}

/// The terminal is as before, apart from its cells.
#[track_caller]
fn check_terminal(terminal: &Emulator, about: &str) {
    assert_eq!(terminal.title, "", "{about}");
    assert_eq!(terminal.bells, 0, "{about}");
    assert!(
        terminal.clipboard.is_empty() && terminal.asked.is_empty(),
        "{about}"
    );
    assert!(
        terminal.pictures.is_empty() && terminal.images.is_empty(),
        "{about}"
    );
}

fn everywhere(words: &str) -> View {
    let look = DARK;
    look.window().with([
        text(words),
        text(words).font(700).yes(PropId::Underline),
        text(&format!("before {words} after")).width(80.0),
        text(words).width(40.0).short(),
        view(NodeKind::Text).with([
            view(NodeKind::Span).p(PropId::Text, string("x")),
            view(NodeKind::Span)
                .p(PropId::Text, string(words))
                .p(PropId::Href, string(&format!("https://a/{words}"))),
        ]),
        view(NodeKind::TextInput).p(PropId::Value, string(words)),
        view(NodeKind::TextInput)
            .p(PropId::Value, string(words))
            .yes(PropId::Multiline)
            .on(EventId::Change),
        view(NodeKind::TextInput).p(PropId::Placeholder, string(words)),
        look.button(words),
    ])
}

#[test]
fn hostile_text() {
    for depth in [Depth::True, Depth::Ansi, Depth::None] {
        for joins in [true, false] {
            for words in HOSTILE {
                let can = Abilities {
                    joins,
                    ..Abilities::default()
                };
                let mut world = World::with(30, 40, can, |mut c| {
                    c.colors = depth;
                    c
                });
                world.add(&everywhere(words));
                world.check();
                check_bytes(&world.all, words);
                check_terminal(&world.terminal, words);
                let plain = world.screen.plain_text();
                assert!(
                    plain.chars().all(|c| c == '\n' || is_letter(c)),
                    "{plain:?}"
                );
            }
        }
    }
}

/// Every character that there is, alone and after another one.
#[test]
fn every_character() {
    const COLUMNS: usize = 200;
    const ROWS: usize = 100;
    let mut world = World::new(COLUMNS as i32, ROWS as i32);
    let page = column().with((0..ROWS).map(|n| text("").named(&n.to_string())));
    world.add(&page);
    let nodes: Vec<_> = (0..ROWS).map(|n| world.names[&*n.to_string()]).collect();
    let all: Vec<char> = ('\0'..=char::MAX).collect();
    for part in all.chunks(ROWS * 40) {
        for (node, some) in nodes.iter().zip(part.chunks(40)) {
            let words: String = some.iter().flat_map(|c| ['a', *c, 'b']).collect();
            world.scene.set(*node, 0, 0, string(&words));
        }
        world.frame();
        let about = format!("{:x}…", part[0] as u32);
        check_bytes(&world.sent, &about);
        check_terminal(&world.terminal, &about);
    }
}

/// Marks at the start of a line belong to nothing, so they must not go to the letter before it.
#[test]
fn marks_without_letters() {
    for words in [
        "\u{301}b",
        "\u{301}\u{301}b",
        "\u{200B}b",
        "\u{200D}b",
        "\u{FE0F}b",
        "\u{200D}\u{1F680}b",
        "\u{20E3}b",
        "\u{FEFF}b",
        "\u{E0067}\u{E007F}b",
    ] {
        for joins in [true, false] {
            let can = Abilities {
                joins,
                ..Abilities::default()
            };
            let mut world = World::with(12, 3, can, |c| c);
            world.add(&row().with([text("x"), text(words)]));
            world.add(&row().with([text("👩"), text(words)]));
            world.check();
            assert_eq!(world.terminal.cell(0, 0).text, "x", "{words:?}");
            assert_eq!(world.terminal.cell(0, 1).text, "👩", "{words:?}");
            assert!(world.terminal.line(0).ends_with('b'), "{words:?}");
        }
    }
}

/// What only says how the character before it is meant, or joins it with the next one, changes nothing where that makes no
/// sense: some terminals would take another number of cells then.
#[test]
fn marks_that_mean_nothing() {
    for (words, letters) in [
        (" \u{200D}\u{FE0F}漢b", " 漢b"),
        ("a\u{FE0F}漢", "a漢"),
        ("漢\u{FE0E}b", "漢b"),
        ("⚡\u{FE0E}b", "⚡b"),
        ("a\u{200D}漢b", "a漢b"),
        ("👩\u{200D}b", "👩b"),
        ("☺\u{FE0E}b", "☺\u{FE0E}b"),
        ("❤\u{FE0F}b", "❤\u{FE0F}b"),
        ("1\u{FE0F}\u{20E3}b", "1\u{FE0F}\u{20E3}b"),
        ("👩\u{200D}🚀b", "👩\u{200D}🚀b"),
        ("क\u{94D}\u{200D}b", "क\u{94D}b"),
    ] {
        let world = World::show(12, 2, &row().with([text("("), text(words), text(")")]));
        assert_eq!(world.terminal.line(0), format!("({letters})"), "{words:?}");
    }
}

/// The flag of a region has seven characters. Tmux, which has no room for them, gets the first.
#[test]
fn flags_of_regions() {
    let england = "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}";
    for (joins, shown) in [(true, england), (false, "🏴")] {
        let can = Abilities {
            joins,
            ..Abilities::default()
        };
        let mut world = World::with(12, 1, can, |c| c);
        world.add(&row().with([text(england), text(")")]));
        world.check();
        assert_eq!(world.terminal.line(0), format!("{shown})"));
    }
}

/// A letter with a thousand accents is one with a few.
#[test]
fn piles_of_marks() {
    let pile = format!("a{}b", "\u{301}\u{302}\u{303}".repeat(2000));
    let world = World::show(12, 3, &text(&pile));
    let first = &world.terminal.cell(0, 0).text;
    assert!(first.starts_with("a\u{301}\u{302}"));
    assert!(first.chars().count() <= 32, "{}", first.chars().count());
    assert!(world.terminal.line(0).ends_with('b'));
}

/// Addresses are sent in the form in which they are meant: anything but plain letters as `%` and two digits.
#[test]
fn addresses() {
    let to = |href: &str| {
        let link = view(NodeKind::Text).with([view(NodeKind::Span)
            .p(PropId::Text, string("link"))
            .p(PropId::Href, string(href))]);
        let world = World::show(10, 1, &link);
        check_bytes(&world.all, href);
        world
            .terminal
            .cell(0, 0)
            .pen
            .link
            .clone()
            .unwrap_or_default()
    };
    assert_eq!(to("https://a/b?c=d&e;f#g%20h"), "https://a/b?c=d&e;f#g%20h");
    assert_eq!(to("https://a/one two"), "https://a/one%20two");
    assert_eq!(to("https://a/é漢"), "https://a/%C3%A9%E6%BC%A2");
    // Neither what opens something else than a page, nor what isn't an address.
    for none in [
        "file:///etc/passwd",
        "javascript:x",
        "/page",
        "https://a/\x1b\\\x07x",
        "",
    ] {
        assert_eq!(to(none), "", "{none:?}");
    }
    // Longer ones than any terminal takes are no links, rather than others.
    assert_eq!(to(&format!("https://a/{}", "x".repeat(5000))), "");
}

/// A character that stands for a part of a picture shows none of it.
#[test]
fn no_pictures_from_text() {
    let mut world = World::with(20, 6, Abilities::default(), |mut c| {
        c.graphics = Graphics::Kitty;
        c
    });
    let words = "\u{10EEEE}\u{305}\u{305}";
    world.add(&column().with([
        text(words).color(0x0000_01ff),
        boxed().with([text("\u{10EEEE}")]),
    ]));
    world.check();
    check_bytes(&world.all, "a placeholder");
}
