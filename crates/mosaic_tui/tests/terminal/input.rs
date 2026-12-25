//! What terminals send, whole and in pieces, and what nobody should send.

use mosaic_scene::NamedKey::{self, *};
use mosaic_scene::{Button, Key, Modifiers, PointerAction};
use mosaic_tui::{Item, Mouse, Parser, Reply};

use super::random::Random;

/// Everything in some bytes, the last of which was followed by a pause.
pub fn parse(bytes: &[u8]) -> Vec<Item> {
    parse_in(&[bytes])
}

pub fn parse_in(pieces: &[&[u8]]) -> Vec<Item> {
    let mut parser = Parser::new();
    let mut out = Vec::new();
    for piece in pieces {
        parser.feed(piece);
        out.extend(std::iter::from_fn(|| parser.next()));
    }
    while parser.is_waiting() {
        out.extend(parser.give_up());
        out.extend(std::iter::from_fn(|| parser.next()));
    }
    out
}

/// Short words for keys, `ctrl+alt+x`.
pub fn told(items: &[Item]) -> String {
    let key = |key: &Key| {
        let m = key.modifiers;
        let held = [
            (m.control, "ctrl+"),
            (m.alt, "alt+"),
            (m.shift, "shift+"),
            (m.meta, "meta+"),
        ];
        let mut out: String = held.iter().filter(|h| h.0).map(|h| h.1).collect();
        match key.named {
            // What shortcuts are compared with, and what is typed.
            Character if m.control || m.meta => out.push_str(&key.base),
            Character => out.push_str(&key.text),
            Other => out.push_str("other"),
            named => out.push_str(&format!("{named:?}").to_lowercase()),
        }
        assert!(!m.control || key.command, "{out} is a shortcut");
        out + if key.repeated { "*" } else { "" }
    };
    let all = items.iter().map(|item| match item {
        Item::Key(k) => key(k),
        Item::Released(k) => format!("-{}", key(k)),
        other => format!("{other:?}"),
    });
    all.collect::<Vec<_>>().join(" ")
}

#[track_caller]
fn keys(bytes: &str, wanted: &str) {
    assert_eq!(told(&parse(bytes.as_bytes())), wanted, "{:?}", bytes);
}

#[test]
fn typed_text() {
    keys("aB é漢👍", "a shift+B space é 漢 👍");
    let Item::Key(key) = &parse(b" ")[0] else {
        panic!()
    };
    assert_eq!((key.named, &*key.text), (NamedKey::Space, " "));
}

#[test]
fn control_characters() {
    keys(
        "\r\t\x7f\x01\x1a\0",
        "enter tab backspace ctrl+a ctrl+z ctrl+space",
    );
    keys(
        "\x08\n\x1f\x1c",
        "ctrl+backspace shift+enter ctrl+/ ctrl+\\",
    );
    keys("\x1b", "escape");
    keys(
        "\x1bx\x1bX\x1b\r\x1b\x01",
        "alt+x alt+shift+X alt+enter ctrl+alt+a",
    );
}

#[test]
fn old_sequences() {
    keys(
        "\x1b[A\x1bOB\x1b[1;5C\x1b[1;2D",
        "up down ctrl+right shift+left",
    );
    keys(
        "\x1b[H\x1b[4~\x1b[5~\x1b[6;3~\x1b[3~\x1b[2~",
        "home end pageup alt+pagedown delete insert",
    );
    keys(
        "\x1bOP\x1b[15~\x1b[24~\x1b[1;2R\x1b[[E",
        "f1 f5 f12 shift+f3 f5",
    );
    keys("\x1b[Z\x1b[1;5I", "shift+tab");
    // With Escape for Alt, as some do.
    keys("\x1b\x1b[A\x1b\x1bOH", "alt+up alt+home");
    // What rxvt sends.
    keys(
        "\x1b[a\x1bOd\x1b[3^\x1b[5$",
        "shift+up ctrl+left ctrl+delete shift+pageup",
    );
    // The keypad.
    keys("\x1bOj\x1bOM\x1bOy", "* enter 9");
}

/// What starts like a sequence and is none, after a pause.
#[test]
fn alt_with_brackets() {
    keys("\x1b[", "alt+[");
    keys("\x1bO", "alt+shift+O");
    keys("\x1b]", "alt+]");
    keys("\x1b\x1b", "escape escape");
    // Even when another key comes at once.
    keys("\x1bP\x1b[A\x1b]\r", "alt+shift+P up alt+] enter");
}

#[test]
fn kitty() {
    keys(
        "\x1b[97u\x1b[97;5u\x1b[97;1:2u\x1b[97;1:3u",
        "a ctrl+a a* -a",
    );
    keys("\x1b[97:65;2u", "shift+A");
    keys("\x1b[97:65;2;65u\x1b[97;65;65u", "shift+A A");
    keys(
        "\x1b[27u\x1b[13;5u\x1b[9;2u\x1b[127;3u",
        "escape ctrl+enter shift+tab alt+backspace",
    );
    // The key at the place of C on a Russian keyboard, for a shortcut and typed.
    keys("\x1b[1089::99;5u\x1b[1089::99;;1089u", "ctrl+c с");
    // Shift alone is not a key. The keypad types.
    keys(
        "\x1b[57441;2u\x1b[57401u\x1b[57417;5u\x1b[1;1:3A",
        "2 ctrl+left -up",
    );
    // Text from an input method.
    keys("\x1b[0;;26085:26412u", "日本");
    // Caps Lock and Num Lock are not held.
    keys("\x1b[99;133u", "ctrl+c");
}

#[test]
fn other_keys_of_xterm() {
    keys(
        "\x1b[27;5;105~\x1b[27;6;73~\x1b[27;5;13~",
        "ctrl+i ctrl+shift+i ctrl+enter",
    );
}

fn pointer(action: PointerAction, button: Button, held: bool, x: i32, y: i32) -> Item {
    Item::Mouse(Mouse::Pointer {
        action,
        button,
        held,
        x,
        y,
        modifiers: Modifiers::default(),
    })
}

#[test]
fn mouse() {
    let (down, up, moved) = (PointerAction::Down, PointerAction::Up, PointerAction::Move);
    let bytes = b"\x1b[<0;1;1M\x1b[<32;5;2M\x1b[<0;5;2m\x1b[<35;200;300M\x1b[<2;3;4M";
    let wanted = [
        pointer(down, Button::Primary, true, 0, 0),
        pointer(moved, Button::Primary, true, 4, 1),
        pointer(up, Button::Primary, false, 4, 1),
        pointer(moved, Button::Primary, false, 199, 299),
        pointer(down, Button::Secondary, true, 2, 3),
    ];
    assert_eq!(parse(bytes), wanted);
    let wheel = |right, down, control| {
        let modifiers = Modifiers {
            control,
            ..Modifiers::default()
        };
        Item::Mouse(Mouse::Wheel {
            right,
            down,
            x: 1,
            y: 2,
            modifiers,
        })
    };
    let bytes = b"\x1b[<64;2;3M\x1b[<65;2;3M\x1b[<66;2;3M\x1b[<83;2;3M";
    assert_eq!(
        parse(bytes),
        [
            wheel(0, -1, false),
            wheel(0, 1, false),
            wheel(-1, 0, false),
            wheel(1, 0, true)
        ]
    );
    // The old way, where the last bytes can look like anything.
    assert_eq!(
        parse(b"\x1b[M \x1b!"),
        [pointer(down, Button::Primary, true, 0, 0)]
    );
    assert_eq!(parse(b"\x1b[M##$x").len(), 2);
    // Buttons at the side do nothing.
    assert_eq!(parse(b"\x1b[<128;1;1M\x1b[<;1M\x1b[<1M"), []);
}

#[test]
fn pasted_text() {
    let paste = |text: &str| Item::Paste(text.into());
    assert_eq!(
        parse(b"\x1b[200~a\r\nb\rc\td\x1b[201~x"),
        [paste("a\nb\nc\td"), parse(b"x")[0].clone()]
    );
    // Nothing in it is a key, and nothing in it is a sequence for whoever shows it.
    assert_eq!(
        parse(b"\x1b[200~\x03\x1b[A\x1b[20\x1b[201~"),
        [paste("[A[20")]
    );
    assert_eq!(parse(b"\x1b[200~\x1b[201~"), [paste("")]);
    // Its end never comes.
    assert_eq!(parse(b"\x1b[200~abc"), [paste("abc")]);
    for at in 1..18 {
        let bytes = b"\x1b[200~a\xc3\xa9\x1b[201~";
        assert_eq!(
            parse_in(&[&bytes[..at.min(bytes.len())], &bytes[at.min(bytes.len())..]]),
            [paste("aé")],
            "{at}"
        );
    }
}

#[test]
fn answers() {
    let reply = |bytes: &[u8]| match parse(bytes).as_slice() {
        [Item::Reply(reply)] => reply.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(reply(b"\x1b[?62;4;52c"), Reply::Attributes(vec![62, 4, 52]));
    assert_eq!(reply(b"\x1b[?2026;2$y"), Reply::Mode(2026, 2));
    assert_eq!(reply(b"\x1b[?31u"), Reply::Keyboard(31));
    assert_eq!(
        reply(b"\x1b]11;rgb:1e1e/2020/ffff\x1b\\"),
        Reply::Color(11, 0x1e20_ffff)
    );
    assert_eq!(
        reply(b"\x1b]10;rgb:f/0/8\x07"),
        Reply::Color(10, 0xff00_88ff)
    );
    assert_eq!(reply(b"\x1b]11;#123456\x07"), Reply::Color(11, 0x1234_56ff));
    assert_eq!(
        reply(b"\x1bP>|kitty(0.39)\x1b\\"),
        Reply::Name("kitty(0.39)".into())
    );
    assert_eq!(
        reply(b"\x1bP1$r48:2:1:2:3m\x1b\\"),
        Reply::Style("48:2:1:2:3m".into())
    );
    assert_eq!(reply(b"\x1b_Gi=1;OK\x1b\\"), Reply::Graphics(true));
    assert_eq!(
        reply(b"\x1b_Gi=1;ENOTSUPPORTED:x\x1b\\"),
        Reply::Graphics(false)
    );
    assert_eq!(
        reply(b"\x1b]52;c;aMOpIQ==\x07"),
        Reply::Clipboard("hé!".into())
    );
    assert_eq!(reply(b"\x1b[?997;1n"), Reply::Dark(true));
    assert_eq!(reply(b"\x1b[6;32;16t"), Reply::Cell(16, 32));
    // Not asked for, or broken.
    for nothing in [
        "\x1b]11;rgb:xx/1/2\x07",
        "\x1b]52;c;***\x07",
        "\x1b]7;file:///\x07",
        "\x1bPabc\x1b\\",
        "\x1b[?1;2x",
        "\x1b]11;rgb:\x07",
    ] {
        assert_eq!(parse(nothing.as_bytes()), [], "{nothing:?}");
    }
}

/// What nobody understands leaves nothing behind, and doesn't take away what comes after it.
#[test]
fn unknown_and_broken() {
    for nothing in [
        "\x1b[99~",
        "\x1b[1;2;3;4w",
        "\x1b[>1;2;3x",
        "\x1b[!p",
        "\x1b[1 q",
        "\x1b]1337;ReportCellSize=1\x07",
        "\x1b_whatever\x1b\\",
        "\x1b[57358u",
        "\u{85}",
    ] {
        let mut bytes = nothing.as_bytes().to_vec();
        bytes.extend_from_slice(b"ok");
        let got = told(&parse(&bytes));
        assert!(
            got.ends_with("o k") && got.split(' ').count() <= 3,
            "{nothing:?}: {got}"
        );
    }
    // Broken off by another one.
    keys("\x1b[1;5\x1b[A", "up");
    keys("\x1b]11;rgb:\x1b[Bx", "down x");
    keys("\x1b[1;\u{e9}x", "é x");
    // Not UTF-8.
    assert_eq!(told(&parse(b"a\xffb\xc3(\xe2\x82x\xc0\x80")), "a b ( x");
    // Numbers that are too large for anything.
    keys("\x1b[99999999999999999999;99999999999u", "");
    assert_eq!(parse(b"\x1b[<0;99999999999;0M").len(), 1);
}

/// A string can be very long, and arrive in very many pieces.
#[test]
fn long_strings() {
    let text = "0123456789abcdef".repeat(1 << 16);
    let mut bytes = b"\x1b]52;c;".to_vec();
    bytes.extend_from_slice(encode(text.as_bytes()).as_bytes());
    bytes.extend_from_slice(b"\x1b\\x");
    let mut parser = Parser::new();
    let mut items = Vec::new();
    let start = std::time::Instant::now();
    for piece in bytes.chunks(64) {
        parser.feed(piece);
        items.extend(std::iter::from_fn(|| parser.next()));
    }
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    assert_eq!(items.len(), 2);
    assert!(items[0] == Item::Reply(Reply::Clipboard(text)));
    // One without an end is dropped at some time, and typing works again.
    let mut parser = Parser::new();
    parser.feed(b"\x1b]52;c;");
    for _ in 0..10 {
        parser.feed(&vec![b'A'; 1 << 20]);
        assert_eq!(parser.next(), None);
    }
    parser.give_up();
    assert!(!parser.is_waiting());
    parser.feed(b"x");
    assert!(parser.next().is_some());
}

fn encode(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let n = (0..3).fold(0, |n, i| n << 8 | u32::from(*three.get(i).unwrap_or(&0)));
        for i in 0..4 {
            let letter = char::from(LETTERS[(n >> (18 - 6 * i) & 63) as usize]);
            out.push(if i <= three.len() { letter } else { '=' });
        }
    }
    out
}

const PIECES: &[&[u8]] = &[
    b"a",
    b"\x1b",
    b"\x1b[A",
    b"\x1b[1;5C",
    b"\x1b[<0;10;20M",
    b"\x1b[<65;1;1m",
    b"\x1b[200~",
    b"\x1b[201~",
    b"\x1b[97;5:2u",
    b"\x1b]11;rgb:12/34/56\x07",
    b"\x1b]52;c;aGk=\x1b\\",
    b"\x1bP>|x(1)\x1b\\",
    b"\x1b_Gi=1;OK\x1b\\",
    b"\x1b[?1;2c",
    b"\x1b[M abc",
    b"\x1bOP",
    b"\x1b[[A",
    b"\xe6\xbc\xa2",
    b"\xf0\x9f\x91\x8d",
    b"\xff",
    b"\x1b[",
    b"\x1b]",
    b";",
    b":",
    b"~",
    b"\\",
    b"\x07",
    b"\r",
    b"\x1b[I",
    b"\x1b[O",
    b"0",
    b"\x9b",
    b"\x1b[12;",
    b"[",
    b"O",
    b"M",
    b"\x1b\x1b[A",
];

/// Whatever arrives, in whatever pieces: it ends, it is the same, and it never crashes.
#[test]
fn any_bytes_in_any_pieces() {
    let mut random = Random::new(7);
    for round in 0..20_000 {
        let mut bytes = Vec::new();
        for _ in 0..random.below(12) {
            match random.below(6) {
                0 => bytes.push(random.below(256) as u8),
                _ => bytes.extend_from_slice(PIECES[random.below(PIECES.len())]),
            }
        }
        let whole = parse(&bytes);
        let mut pieces = Vec::new();
        let mut rest = &bytes[..];
        while !rest.is_empty() {
            let (piece, more) = rest.split_at(1 + random.below(rest.len().min(5)));
            pieces.push(piece);
            rest = more;
        }
        assert_eq!(
            parse_in(&pieces),
            whole,
            "round {round}: {:?}",
            bytes.escape_ascii().to_string()
        );
        // Three keys that are typed after it arrive at the latest when nothing else is missing. If the end of a paste is,
        // they are pasted.
        let mut parser = Parser::new();
        parser.feed(&bytes);
        while parser.next().is_some() {}
        while parser.is_waiting() {
            parser.give_up();
            while parser.next().is_some() {}
        }
        parser.feed(b"xyz");
        let mut typed: Vec<Item> = std::iter::from_fn(|| parser.next()).collect();
        typed.extend(parser.give_up());
        let is_pasted = matches!(&typed[..], [Item::Paste(text)] if text.ends_with("xyz"));
        assert!(
            is_pasted || told(&typed) == "x y z",
            "round {round}: {typed:?}"
        );
    }
}
