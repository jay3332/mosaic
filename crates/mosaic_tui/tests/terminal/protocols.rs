//! Every example of the documents that terminals follow: the keyboard protocol of Kitty and the control sequences of
//! xterm. Whole, cut into two at every byte, one byte at a time, and with things between them that nobody knows.

use mosaic_tui::{Item, Missing, Parser, Reply};

use super::input::{parse, parse_in, told};

/// Keys as Kitty's document has them, and what they are.
const KITTY: &[(&str, &str)] = &[
    // The key codes: what a key types without Shift, and what it is when there is nothing it could type.
    ("\x1b[97u", "a"),
    ("\x1b[97;5u", "ctrl+a"),
    ("\x1b[97;6u", "ctrl+shift+a"),
    ("\x1b[97:65;6u", "ctrl+shift+a"),
    ("\x1b[97:65;2u", "shift+A"),
    ("\x1b[97;2;65u", "shift+A"),
    ("\x1b[97;;229u", "å"),
    ("\x1b[97;3;229u", "alt+å"),
    ("\x1b[0;;229u", "å"),
    // On a Cyrillic layout, with the letter at the same place of a US one.
    ("\x1b[1089::99;5u", "ctrl+c"),
    ("\x1b[1089:1057:99;6u", "ctrl+shift+c"),
    ("\x1b[1089:1057:99;2u", "shift+С"),
    // Every kind of key that is held.
    ("\x1b[97;1u", "a"),
    ("\x1b[97;3u", "alt+a"),
    ("\x1b[97;9u", "meta+a"),
    ("\x1b[97;17u", "meta+a"),
    ("\x1b[97;33u", "meta+a"),
    ("\x1b[97;16u", "ctrl+alt+shift+meta+a"),
    // Locks aren't held. Caps Lock makes letters large, and small again with Shift.
    ("\x1b[97;65u", "A"),
    ("\x1b[97;66u", "shift+a"),
    ("\x1b[97:65;66u", "shift+a"),
    ("\x1b[97;69u", "ctrl+a"),
    ("\x1b[49;65u", "1"),
    ("\x1b[49:33;66u", "shift+!"),
    ("\x1b[97;129u", "a"),
    ("\x1b[97;193u", "A"),
    ("\x1b[97;65:2u", "A*"),
    // Pressed, held and released.
    ("\x1b[97;1:1u", "a"),
    ("\x1b[97;1:2u", "a*"),
    ("\x1b[97;1:3u", "-a"),
    ("\x1b[97;5:3u", "-ctrl+a"),
    // Functional keys.
    ("\x1b[27u", "escape"),
    ("\x1b[27;1:3u", "-escape"),
    ("\x1b[13u", "enter"),
    ("\x1b[13;2u", "shift+enter"),
    ("\x1b[9u", "tab"),
    ("\x1b[9;2u", "shift+tab"),
    ("\x1b[127u", "backspace"),
    ("\x1b[127;5u", "ctrl+backspace"),
    ("\x1b[32;5u", "ctrl+space"),
    ("\x1b[2~", "insert"),
    ("\x1b[3~", "delete"),
    ("\x1b[3;1:2~", "delete*"),
    ("\x1b[1D", "left"),
    ("\x1b[1C", "right"),
    ("\x1b[1A", "up"),
    ("\x1b[1B", "down"),
    ("\x1b[D", "left"),
    ("\x1b[1;1:1A", "up"),
    ("\x1b[1;1:2A", "up*"),
    ("\x1b[1;5:3A", "-ctrl+up"),
    ("\x1b[5~", "pageup"),
    ("\x1b[6~", "pagedown"),
    ("\x1b[1H", "home"),
    ("\x1b[7~", "home"),
    ("\x1b[1F", "end"),
    ("\x1b[8~", "end"),
    ("\x1b[1P", "f1"),
    ("\x1b[11~", "f1"),
    ("\x1b[1Q", "f2"),
    ("\x1b[12~", "f2"),
    ("\x1b[13~", "f3"),
    ("\x1b[13;5~", "ctrl+f3"),
    ("\x1b[1S", "f4"),
    ("\x1b[14~", "f4"),
    ("\x1b[15~", "f5"),
    ("\x1b[17~", "f6"),
    ("\x1b[18~", "f7"),
    ("\x1b[19~", "f8"),
    ("\x1b[20~", "f9"),
    ("\x1b[21~", "f10"),
    ("\x1b[23~", "f11"),
    ("\x1b[24~", "f12"),
    ("\x1b[57363u", "menu"),
    ("\x1b[57376u", "other"),
    ("\x1b[57399u", "0"),
    ("\x1b[57408u", "9"),
    ("\x1b[57413u", "+"),
    ("\x1b[57414u", "enter"),
    ("\x1b[57417u", "left"),
    ("\x1b[57420;5u", "ctrl+down"),
    ("\x1b[57426u", "delete"),
    ("\x1b[1E", "other"),
    // Keys that are only held do nothing, whether they go down or up.
    ("\x1b[57441;2u", ""),
    ("\x1b[57441;1:3u", ""),
    ("\x1b[57442;5u", ""),
    ("\x1b[57444;9u", ""),
    ("\x1b[57453u", ""),
    ("\x1b[57358;65u", ""),
    // Text of any length, from an input method.
    (
        "\x1b[0;;104:101:108:108:111:32:119:111:114:108:100:33u",
        "hello world!",
    ),
    // Control characters are never text.
    ("\x1b[97;;27u", "a"),
    ("\x1b[0;;27:133u", ""),
    ("\x1b[27;;27u", "escape"),
];

/// The same for xterm, in all the modes that its document describes.
const XTERM: &[(&str, &str)] = &[
    // Cursor keys, normal and application.
    (
        "\x1b[A\x1b[B\x1b[C\x1b[D\x1b[H\x1b[F",
        "up down right left home end",
    ),
    (
        "\x1bOA\x1bOB\x1bOC\x1bOD\x1bOH\x1bOF",
        "up down right left home end",
    ),
    // The keypad.
    ("\x1bO \x1bOI", "space tab"),
    (
        "\x1bOM\x1bOj\x1bOk\x1bOl\x1bOm\x1bOn\x1bOo",
        "enter * + , - . /",
    ),
    ("\x1bOp\x1bOq\x1bOy\x1bOX", "0 1 9 ="),
    // Function keys.
    ("\x1bOP\x1bOQ\x1bOR\x1bOS", "f1 f2 f3 f4"),
    ("\x1b[11~\x1b[12~\x1b[13~\x1b[14~", "f1 f2 f3 f4"),
    ("\x1b[15~\x1b[17~\x1b[18~\x1b[19~", "f5 f6 f7 f8"),
    ("\x1b[20~\x1b[21~\x1b[23~\x1b[24~", "f9 f10 f11 f12"),
    ("\x1b[1~\x1b[4~\x1b[29~", "home end menu"),
    // Every modifier, with every kind of key.
    ("\x1b[1;2A", "shift+up"),
    ("\x1b[1;3A", "alt+up"),
    ("\x1b[1;4A", "alt+shift+up"),
    ("\x1b[1;5A", "ctrl+up"),
    ("\x1b[1;6A", "ctrl+shift+up"),
    ("\x1b[1;7A", "ctrl+alt+up"),
    ("\x1b[1;8A", "ctrl+alt+shift+up"),
    ("\x1b[1;9A", "meta+up"),
    (
        "\x1b[1;2P\x1b[1;2Q\x1b[1;2R\x1b[1;2S",
        "shift+f1 shift+f2 shift+f3 shift+f4",
    ),
    ("\x1b[1;5R\x1b[1;6R", "ctrl+f3 ctrl+shift+f3"),
    ("\x1b[15;5~\x1b[3;3~", "ctrl+f5 alt+delete"),
    ("\x1b[Z", "shift+tab"),
    // Other keys, in both formats.
    ("\x1b[27;5;9~", "ctrl+tab"),
    ("\x1b[27;2;13~", "shift+enter"),
    ("\x1b[27;6;65~", "ctrl+shift+a"),
    ("\x1b[27;5;49~", "ctrl+1"),
    (
        "\x1b[27;5;8~\x1b[27;5;127~",
        "ctrl+backspace ctrl+backspace",
    ),
    (
        "\x1b[9;5u\x1b[65;6u\x1b[49;5u",
        "ctrl+tab ctrl+shift+a ctrl+1",
    ),
    // Alt sends Escape first.
    (
        "\x1ba\x1b1\x1b\x7f\x1b ",
        "alt+a alt+1 alt+backspace alt+space",
    ),
    ("\x1bé", "alt+é"),
];

/// Complete things that mean nothing here. Most are answers to questions that nobody asked.
const GARBAGE: &[&str] = &[
    // Other attributes, the state of the printer, parameters, and what the window is like.
    "\x1b[>41;354;0c",
    "\x1b[=1;2c",
    "\x1b[3n",
    "\x1b[0;1n",
    "\x1b[?13n",
    "\x1b[?27;1;0;0n",
    "\x1b[2;1;1;120;120;1;0x",
    "\x1b[1t",
    "\x1b[3;10;20t",
    "\x1b[4;600;800t",
    "\x1b[8;24;80t",
    "\x1b[?24;80;1R",
    "\x1b[12;2$y",
    "\x1b[1;2;1;2;1;2*y",
    "\x1b[1;1;0;0&w",
    "\x1b[?1;0;256S",
    "\x1b[1#S",
    // Numbers where there should be none, and signs that nobody uses.
    "\x1b[1-2;3x",
    "\x1b[ 1;2 3~",
    "\x1b[<-1;-2~",
    "\x1b[?=1u",
    // Strings.
    "\x1b]l a title\x1b\\",
    "\x1b]L icon\x1b\\",
    "\x1b]4;1;rgb:cdcd/0000/0000\x07",
    "\x1b]12;rgb:cdcd/0000/0000\x1b\\",
    "\x1b]7;file://host/dir\x07",
    "\x1b]99;i=1:p=close;\x1b\\",
    "\x1bP1+r544e=787465726d\x1b\\",
    "\x1bP0$r\x1b\\",
    "\x1bP!|00000000\x1b\\",
    "\x1b_other\x1b\\",
    // C1 control characters, as terminals send them that are asked to use 8 bits.
    "\u{85}",
    "\u{9b}",
    "\u{80}\u{9f}",
];

fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    KITTY.iter().chain(XTERM).copied()
}

#[test]
fn every_example_is_understood() {
    let mut wrong = Vec::new();
    for (bytes, wanted) in all() {
        let got = told(&parse(bytes.as_bytes()));
        if got != wanted {
            wrong.push(format!(
                "{}: {got:?} instead of {wanted:?}",
                bytes.escape_debug()
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_example_in_two_pieces() {
    for (bytes, _) in all() {
        let bytes = bytes.as_bytes();
        let whole = parse(bytes);
        for at in 1..bytes.len() {
            let got = parse_in(&[&bytes[..at], &bytes[at..]]);
            assert_eq!(got, whole, "{} at {at}", bytes.escape_ascii());
        }
        let pieces: Vec<&[u8]> = bytes.chunks(1).collect();
        assert_eq!(parse_in(&pieces), whole, "{}", bytes.escape_ascii());
    }
}

/// Garbage between two examples is dropped, however the bytes arrive, and nothing of it is typed.
#[test]
fn garbage_between_examples() {
    for (n, (bytes, _)) in all().enumerate() {
        let wanted = parse(bytes.as_bytes());
        for garbage in GARBAGE {
            let all = [garbage.as_bytes(), bytes.as_bytes(), garbage.as_bytes()].concat();
            assert_eq!(parse(&all), wanted, "{}", all.escape_ascii());
            for at in (1 + n % 3..all.len()).step_by(3) {
                let got = parse_in(&[&all[..at], &all[at..]]);
                assert_eq!(got, wanted, "{} at {at}", all.escape_ascii());
            }
        }
    }
}

/// Something that is broken off, by a lost connection for example, takes nothing with it that comes after it.
#[test]
fn broken_off_garbage() {
    for garbage in GARBAGE.iter().filter(|g| g.starts_with('\x1b')) {
        for at in 3..garbage.len() - 1 {
            let mut bytes = garbage.as_bytes()[..at].to_vec();
            if bytes.ends_with(b"\x1b") {
                continue;
            }
            bytes.extend_from_slice(b"\x1b[Ax");
            assert_eq!(told(&parse(&bytes)), "up x", "{}", bytes.escape_ascii());
        }
    }
    // Half of an answer is none.
    assert_eq!(told(&parse(b"\x1b]11;rgb:1212/1212/1\x1b[A")), "up");
    assert_eq!(told(&parse(b"\x1b]52;c;aGk=\x1b[A")), "up");
}

/// Sequences that are longer than any real one are dropped as a whole, in one piece and in many.
#[test]
fn endless_sequences() {
    for count in [100, 255, 256, 257, 1000, 2000, 5000, 100_000] {
        let mut bytes = b"\x1b[".to_vec();
        bytes.resize(2 + count, b'1');
        bytes.extend_from_slice(b";5zabc");
        for size in [1, 7, 100, 256, 4096, bytes.len()] {
            let pieces: Vec<&[u8]> = bytes.chunks(size).collect();
            assert_eq!(told(&parse_in(&pieces)), "a b c", "{count} in {size}");
        }
    }
}

/// F3 with keys held looks like a position of the cursor, which programs ask for.
#[test]
fn positions_are_not_keys() {
    let mut parser = Parser::new();
    // Nobody asked.
    parser.feed(b"\x1b[1;2R\x1b[2;5R\x1b[10;3Rx");
    let all: Vec<Item> = std::iter::from_fn(|| parser.next()).collect();
    assert_eq!(told(&all), "shift+f3 x");
}

/// The mouse, in every encoding of xterm's document. Positions beyond the window can be negative when a button is held.
#[test]
fn mouse_in_every_encoding() {
    let place = |bytes: &[u8]| -> Vec<(i32, i32)> {
        let one = |item: &Item| match item {
            Item::Mouse(mosaic_tui::Mouse::Pointer { x, y, .. }) => (*x, *y),
            Item::Mouse(mosaic_tui::Mouse::Wheel { x, y, .. }) => (*x, *y),
            other => panic!("{other:?}"),
        };
        parse(bytes).iter().map(one).collect()
    };
    assert_eq!(place(b"\x1b[<0;1;1M"), [(0, 0)]);
    assert_eq!(
        place(b"\x1b[<32;-3;7M\x1b[<0;-12;-1m"),
        [(-4, 6), (-13, -2)]
    );
    assert_eq!(place(b"\x1b[<32;0;0M"), [(-1, -1)]);
    assert_eq!(place(b"\x1b[M !!\x1b[M#%'"), [(0, 0), (4, 6)]);
    let bytes = b"\x1b[<32;-3;7M";
    for at in 1..bytes.len() {
        let got = parse_in(&[&bytes[..at], &bytes[at..]]);
        assert_eq!(got, parse(bytes), "{at}");
    }
    // The mouse left the window, as Kitty tells it.
    assert_eq!(parse(b"\x1b[<291;1;1M"), []);
    assert_eq!(parse(b"\x1b[<0;-;--5M\x1b[<0;1M"), []);
}

/// A slow connection stops in the middle of pasted text for as long as it likes. What comes after that is still pasted,
/// as a line of it would be carried out by whoever takes keys.
#[test]
fn a_paste_that_pauses() {
    let paste = |text: &str| Item::Paste(text.into());
    let mut parser = Parser::new();
    let mut items = Vec::new();
    let mut feed = |parser: &mut Parser, bytes: &[u8], pause: bool| {
        parser.feed(bytes);
        items.extend(std::iter::from_fn(|| parser.next()));
        if pause {
            for _ in 0..4 {
                items.extend(parser.give_up());
                items.extend(std::iter::from_fn(|| parser.next()));
            }
            assert!(!parser.is_waiting(), "nothing to wait for");
        }
        std::mem::take(&mut items)
    };
    assert_eq!(
        feed(&mut parser, b"\x1b[200~rm a\r", true),
        [paste("rm a\n")]
    );
    assert_eq!(feed(&mut parser, b"rm b\r", true), [paste("rm b\n")]);
    assert_eq!(feed(&mut parser, b"end\x1b[201~", false), [paste("end")]);
    assert_eq!(told(&feed(&mut parser, b"x\r", false)), "x enter");
    // Cut within its end.
    assert_eq!(
        feed(&mut parser, b"\x1b[200~abc\x1b[20", true),
        [paste("abc")]
    );
    assert_eq!(feed(&mut parser, b"1~", false), []);
    assert_eq!(told(&feed(&mut parser, b"y", false)), "y");
    // If its end never comes, the keys that people press then help.
    for key in ["\x03", "\x1b", "\x1b[A"] {
        feed(&mut parser, b"\x1b[200~abc", true);
        assert_eq!(
            feed(&mut parser, key.as_bytes(), true),
            parse(key.as_bytes())
        );
        assert_eq!(told(&feed(&mut parser, b"y", false)), "y");
    }
}

/// How long the rest of something is worth waiting for: a key that is ambiguous, not long. What can only be a sequence,
/// for as long as a connection may stop, or its rest would be typed.
#[test]
fn what_is_worth_waiting_for() {
    let missing = |bytes: &[u8]| {
        let mut parser = Parser::new();
        parser.feed(bytes);
        while parser.next().is_some() {}
        parser.is_waiting().then(|| parser.missing())
    };
    assert_eq!(missing(b"\x1b"), Some(Missing::First));
    for short in ["\x1b[", "\x1bO", "\x1b]", "\x1bP", "\x1b\x1b"] {
        assert_eq!(
            missing(short.as_bytes()),
            Some(Missing::Second),
            "{short:?}"
        );
    }
    for long in [
        "\x1b[<",
        "\x1b[<35;1",
        "\x1b[1;",
        "\x1b[200~a",
        "\x1b\x1b[1",
    ] {
        assert_eq!(missing(long.as_bytes()), Some(Missing::Rest), "{long:?}");
    }
    for answer in [
        "\x1b[?1",
        "\x1b]11;rgb",
        "\x1b]52;c;YW",
        "\x1bP1$r0",
        "\x1bP>|XT",
        "\x1b_Gi=1",
    ] {
        assert_eq!(
            missing(answer.as_bytes()),
            Some(Missing::Answer),
            "{answer:?}"
        );
    }
    assert_eq!((missing(b""), missing(b"abc")), (None, None));
}

/// Answers of real terminals.
#[test]
fn answers_of_real_terminals() {
    let reply = |bytes: &[u8]| match parse(bytes).as_slice() {
        [Item::Reply(reply)] => reply.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(reply(b"\x1b[0n"), Reply::Ready);
    // xterm, tmux, foot, Ghostty.
    let name = |name: &str| Reply::Name(name.into());
    assert_eq!(reply(b"\x1bP>|XTerm(390)\x1b\\"), name("XTerm(390)"));
    assert_eq!(reply(b"\x1bP>|tmux 3.4\x1b\\"), name("tmux 3.4"));
    assert_eq!(reply(b"\x1bP>|foot(1.16.2)\x1b\\"), name("foot(1.16.2)"));
    // A color with opacity, as rxvt has them.
    assert_eq!(
        reply(b"\x1b]11;rgba:0000/8080/ffff/cccc\x1b\\"),
        Reply::Color(11, 0x0080_ffff)
    );
    assert_eq!(
        reply(b"\x1b[?64;1;2;4;22c"),
        Reply::Attributes(vec![64, 1, 2, 4, 22])
    );
    assert_eq!(reply(b"\x1b[?1;2c"), Reply::Attributes(vec![1, 2]));
}
