//! Tables of keys and what they lead to.

use mosaic_abi::{EventId, PropId};

use super::*;

/// Runs keys in fields: the text before, the keys, and the text after.
fn table(system: System, spec: impl Fn() -> Spec, rows: &[(&str, &str, &str)]) {
    for (before, keys, after) in rows {
        let mut desk = Desk::new(before, spec()).system(system);
        desk.run(keys);
        assert_eq!(desk.state(), *after, "{before:?} {keys} on {system:?}");
        assert_eq!(desk.value(), after.replace(['|', '^'], ""));
        desk.world.check();
        assert_eq!(desk.state(), *after, "a frame changed it");
    }
}

const EVERYWHERE: &[(&str, &str, &str)] = &[
    ("ab|cd", "Left", "a|bcd"),
    ("ab|cd", "Right", "abc|d"),
    ("|abc", "Left", "|abc"),
    ("abc|", "Right", "abc|"),
    ("ab|cd", "'xy'", "abxy|cd"),
    ("ab|cd", "Backspace", "a|cd"),
    ("ab|cd", "Delete", "ab|d"),
    ("|abc", "Backspace", "|abc"),
    ("abc|", "Delete", "abc|"),
    ("|", "Left Right Up Down Backspace Delete", "|"),
    // Selecting.
    ("ab|cd", "Shift-Left", "a|b^cd"),
    ("ab|cd", "Shift-Left Shift-Left Shift-Right", "a|b^cd"),
    ("ab|cd", "Shift-Right Shift-Right", "ab^cd|"),
    ("ab|cd", "Shift-Right Shift-Left Shift-Left", "a|b^cd"),
    ("a^bc|d", "Left", "a|bcd"),
    ("a^bc|d", "Right", "abc|d"),
    ("a|bc^d", "Left", "a|bcd"),
    ("a|bc^d", "Right", "abc|d"),
    ("a^bc|d", "'x'", "ax|d"),
    ("a^bc|d", "Backspace", "a|d"),
    ("a|bc^d", "Delete", "a|d"),
    // Whole characters as people see them.
    ("a👍🏽|b", "Left", "a|👍🏽b"),
    ("a|👍🏽b", "Right", "a👍🏽|b"),
    ("a👨‍👩‍👧|b", "Backspace", "a|b"),
    ("e\u{301}|x", "Backspace", "|x"),
    ("|e\u{301}x", "Shift-Right", "^e\u{301}|x"),
    ("🇩🇪🇫🇷|", "Left", "🇩🇪|🇫🇷"),
    ("a|\u{301}b", "Right", "a\u{301}b|"),
    // One line: up is the start, down is the end.
    ("ab|cd", "Up", "|abcd"),
    ("ab|cd", "Down", "abcd|"),
    ("ab|cd", "Shift-Down", "ab^cd|"),
    ("a^bc|d", "Up", "|abcd"),
    ("a^bc|d", "Down", "abcd|"),
];

#[test]
fn keys_that_are_the_same_everywhere() {
    for system in [System::Apple, System::Windows, System::Other] {
        table(system, field, EVERYWHERE);
        table(system, area, EVERYWHERE);
    }
}

#[test]
fn keys_on_apple_systems() {
    table(
        System::Apple,
        field,
        &[
            ("one two| three", "Alt-Left", "one |two three"),
            ("one t|wo three", "Alt-Left Alt-Left", "|one two three"),
            ("one t|wo three", "Alt-Right", "one two| three"),
            ("one two| three", "Alt-Right", "one two three|"),
            ("one| two", "Shift-Alt-Right", "one^ two|"),
            ("one t|wo", "Command-Left", "|one two"),
            ("one t|wo", "Command-Right", "one two|"),
            ("one t|wo", "Shift-Command-Left", "|one t^wo"),
            ("one t|wo", "Command-Up", "|one two"),
            ("one t|wo", "Command-Down", "one two|"),
            ("one two| three", "Alt-Backspace", "one | three"),
            ("one t|wo three", "Alt-Delete", "one t| three"),
            ("one t|wo", "Command-Backspace", "|wo"),
            ("one t|wo", "Command-a", "^one two|"),
            // Emacs, as in every Apple text field.
            ("one t|wo", "Control-a", "|one two"),
            ("one t|wo", "Control-e", "one two|"),
            ("one t|wo", "Control-b", "one |two"),
            ("one t|wo", "Control-f", "one tw|o"),
            ("one t|wo", "Control-h", "one |wo"),
            ("one t|wo", "Control-d", "one t|o"),
            ("one t|wo", "Control-k", "one t|"),
            // What Control does elsewhere is nothing here.
            ("one t|wo", "Control-z", "one t|wo"),
            ("one t|wo", "Control-y", "one t|wo"),
            ("on^e tw|o", "Alt-Left", "|one two"),
            ("on^e tw|o", "Alt-Right", "one two|"),
            ("one t|wo", "Shift-Home", "|one t^wo"),
            ("one t|wo", "Home", "one t|wo"),
        ],
    );
}

#[test]
fn keys_elsewhere() {
    for system in [System::Windows, System::Other] {
        table(
            system,
            field,
            &[
                ("one two| three", "Control-Left", "one |two three"),
                ("one t|wo", "Home", "|one two"),
                ("one t|wo", "End", "one two|"),
                ("one t|wo", "Shift-Home", "|one t^wo"),
                ("one t|wo", "Shift-End", "one t^wo|"),
                ("one t|wo", "Control-Home", "|one two"),
                ("one t|wo", "Control-End", "one two|"),
                ("one two| three", "Control-Backspace", "one | three"),
                ("one t|wo x", "Shift-Control-Backspace", "|wo x"),
                ("one t|wo x", "Shift-Control-Delete", "one t|"),
                ("one t|wo", "Control-a", "^one two|"),
                ("one t|wo", "Alt-Left", "one t|wo"),
                ("one t|wo", "Command-a", "one t|wo"),
            ],
        );
    }
    table(
        System::Other,
        field,
        &[
            ("|one two three", "Control-Right", "one| two three"),
            ("one| two three", "Control-Right", "one two| three"),
            ("one| two three", "Control-Delete", "one| three"),
            ("|one, two", "Control-Right Control-Right", "one, two|"),
        ],
    );
    table(
        System::Windows,
        field,
        &[
            ("|one two three", "Control-Right", "one |two three"),
            ("one |two three", "Control-Right", "one two |three"),
            ("one |two three", "Control-Delete", "one |three"),
            ("|one, two", "Control-Right", "one|, two"),
        ],
    );
}

#[test]
fn lines_and_paragraphs() {
    let text = "first line\nab\nthird |line";
    table(
        System::Other,
        area,
        &[
            // The column comes back after a short line.
            (text, "Up", "first line\nab|\nthird line"),
            (text, "Up Down", text),
            (text, "Down", "first line\nab\nthird line|"),
            (
                "first |line\nab",
                "Up Down",
                // From the start of the text now, as the column is still that of before.
                "first line\nab|",
            ),
            (text, "Home", "first line\nab\n|third line"),
            (text, "Control-Home", "|first line\nab\nthird line"),
            (text, "Control-Up", "first line\nab\n|third line"),
            (text, "Control-Up Control-Up", "first line\n|ab\nthird line"),
            ("a|b\ncd\n", "Control-Down", "ab|\ncd\n"),
            ("a|b\ncd\n", "Control-Down Control-Down", "ab\ncd|\n"),
            ("ab|\ncd", "Right", "ab\n|cd"),
            ("ab\n|cd", "Left", "ab|\ncd"),
            ("ab|\ncd", "Delete", "ab|cd"),
            ("ab\n|cd", "Backspace", "ab|cd"),
            ("ab|cd", "Enter", "ab\n|cd"),
            ("ab|", "Enter 'x'", "ab\nx|"),
            ("ab\n\n|cd", "Up", "ab\n|\ncd"),
            ("ab\n|\ncd", "Shift-Up", "|ab\n^\ncd"),
            ("ab\n\n|", "Up Up", "|ab\n\n"),
        ],
    );
}

#[test]
fn enter_submits() {
    let mut desk = Desk::new("ab|", field().on(EventId::Submit));
    assert!(desk.key("Enter"));
    assert_eq!((*desk.submits.borrow(), desk.state().as_str()), (1, "ab|"));

    // Someone else may want it.
    let mut desk = Desk::new("ab|", field());
    assert!(!desk.key("Enter"));

    let mut desk = Desk::new("ab|", area().on(EventId::Submit));
    assert!(desk.key("Enter"));
    assert_eq!(*desk.submits.borrow(), 0);
    assert!(desk.key("Control-Enter"));
    assert_eq!(
        (*desk.submits.borrow(), desk.state().as_str()),
        (1, "ab\n|")
    );
}

/// Characters that go the other way. Left is left on the screen.
#[test]
fn from_right_to_left() {
    table(
        System::Other,
        field,
        &[
            ("אבג|", "Left", "אבג|"),
            ("אבג|", "Right", "אב|ג"),
            ("|אבג", "Left", "א|בג"),
            ("|אבג", "Right", "|אבג"),
            ("א^ב|ג", "Left", "אב|ג"),
            ("א^ב|ג", "Right", "א|בג"),
            ("|שלום עולם", "Control-Left", "שלום| עולם"),
            ("שלום עולם|", "Control-Right", "שלום |עולם"),
            ("של|ום", "Home", "|שלום"),
            ("של|ום", "End", "שלום|"),
            ("של|ום", "Backspace", "ש|ום"),
            ("של|ום", "'א'", "שלא|ום"),
        ],
    );
}

/// Going all the way through a text with both directions visits every place once, and comes back the same way.
#[test]
fn both_directions_in_a_line() {
    for text in ["abc אבג def", "אבג abc דהו", "a1אב2ג", "(אב) x"] {
        let mut desk = Desk::new(&format!("|{text}"), field());
        let mut x = Vec::new();
        let steps = text.chars().count() * 2 + 2;
        for (key, towards) in [("Right", 1.0f32), ("Left", -1.0)] {
            for _ in 0..steps {
                desk.key(key);
            }
            x.clear();
            for _ in 0..steps {
                let input = crate::edit::field::field(&desk.world.scene, desk.ix()).unwrap();
                x.push(input.caret().x);
                desk.key(if key == "Right" { "Left" } else { "Right" });
            }
            let moves: Vec<f32> = x.windows(2).map(|w| w[1] - w[0]).collect();
            let still = moves
                .iter()
                .skip_while(|m| **m * towards < 0.0)
                .all(|m| *m == 0.0);
            assert!(still, "{text}: {x:?}");
            let count = moves.iter().filter(|m| **m != 0.0).count();
            assert!(count >= text.chars().count(), "{text}: {x:?}");
        }
    }
}

#[test]
fn copying_and_pasting() {
    let mut desk = Desk::new("one ^two| three", field());
    assert!(desk.key("Control-c"));
    assert_eq!(desk.copied().as_deref(), Some("two"));
    assert!(desk.key("Control-x"));
    assert_eq!(desk.copied().as_deref(), Some("two"));
    assert_eq!(desk.state(), "one | three");
    // Nothing is selected, so the clipboard stays as it is.
    assert!(!desk.key("Control-c"));
    assert!(desk.key("Control-x"));
    assert_eq!(desk.copied(), None);
    desk.key("Control-v");
    assert_eq!(desk.asks(), [Ask::Paste { items: false }]);
    desk.insert("1\r\n2\n3");
    assert_eq!(desk.state(), "one 123| three");
    desk.run("Control-z Control-z");
    assert_eq!(desk.state(), "one ^two| three");

    let mut desk = Desk::new("a|b", area());
    desk.insert("1\r\n2\u{2028}3\r4");
    assert_eq!(desk.state(), "a1\n2\n3\n4|b");
    desk.run("Shift-Left Shift-Delete");
    assert_eq!(desk.copied().as_deref(), Some("4"));
    desk.run("Shift-Left Control-Insert");
    assert_eq!(desk.copied().as_deref(), Some("\n"));
    desk.key("Shift-Insert");
    assert_eq!(desk.asks(), [Ask::Paste { items: false }]);

    let mut desk = Desk::new("a^b|c", field()).system(System::Apple);
    desk.key("Control-c");
    assert_eq!(desk.copied(), None);
    desk.key("Command-c");
    assert_eq!(desk.copied().as_deref(), Some("b"));
}

#[test]
fn undo_and_redo() {
    let mut desk = Desk::new("|", field());
    desk.run("'one two' Backspace Backspace 'x'");
    let mut seen = vec![desk.state()];
    for _ in 0..5 {
        desk.key("Control-z");
        seen.push(desk.state());
    }
    assert_eq!(seen, ["one tx|", "one t|", "one two|", "one |", "|", "|"]);
    let mut seen = Vec::new();
    for key in [
        "Control-y",
        "Shift-Control-z",
        "Control-y",
        "Control-y",
        "Control-y",
    ] {
        desk.key(key);
        seen.push(desk.state());
    }
    assert_eq!(seen, ["one |", "one two|", "one t|", "one tx|", "one tx|"]);
    // The program hears of all of it.
    assert_eq!(desk.value(), "one tx");

    // Something new takes the place of what was undone.
    desk.run("Control-z 'y' Control-y");
    assert_eq!(desk.state(), "one ty|");

    // Moving the caret begins a step, and what was selected comes back.
    let mut desk = Desk::new("a|b", field()).system(System::Apple);
    desk.run("'x' Left Right 'y' Shift-Left Shift-Left 'z' Command-z");
    assert_eq!(desk.state(), "a|xy^b");
    desk.run("Command-z");
    assert_eq!(desk.state(), "ax|b");
    desk.run("Command-z");
    assert_eq!(desk.state(), "a|b");
    desk.run("Shift-Command-z Shift-Command-z Shift-Command-z Shift-Command-z");
    assert_eq!(desk.state(), "az|b");
}

/// The caret stays where people expect it when the program wants another text.
#[test]
fn programs_that_change_what_is_typed() {
    let mut desk = Desk::with("AB|CD", field(), |text| Some(text.to_uppercase()));
    desk.run("'xy' Delete");
    assert_eq!(desk.state(), "ABXY|D");
    desk.run("Control-z Control-z");
    assert_eq!(desk.state(), "ABX|CD");

    // Digits in groups of three.
    let mut desk = Desk::with("|", field(), |text| {
        let digits: Vec<char> = text.chars().filter(char::is_ascii_digit).collect();
        let mut out = String::new();
        for (at, c) in digits.iter().enumerate() {
            if at > 0 && (digits.len() - at).is_multiple_of(3) {
                out.push(' ');
            }
            out.push(*c);
        }
        Some(out)
    });
    desk.run("'1234x567'");
    assert_eq!(desk.state(), "1 234 567|");
    desk.run("Left Left Left Left Backspace");
    assert_eq!(desk.state(), "123| 567");
    desk.run("'9'");
    assert_eq!(desk.state(), "1 239| 567");
    desk.world.check();

    // A program that takes nothing.
    let mut desk = Desk::with("ab|cd", field(), |_| None);
    desk.run("'x' Backspace");
    assert_eq!(desk.state(), "ab|cd");
    assert_eq!(*desk.changes.borrow(), ["abxcd", "acd"]);
    desk.key("Control-z");
    assert_eq!(desk.changes.borrow().len(), 2, "there is nothing to undo");
    assert_eq!(desk.world.check().damage.len(), 1);

    // One that says something shorter than the caret is far from the end.
    let mut desk = Desk::with("|abcd", field(), |_| Some("z".into()));
    desk.run("'x'");
    assert_eq!(desk.state(), "|z");
}

/// A program that asks someone else first, and takes the text later.
#[test]
fn programs_that_take_their_time() {
    let mut desk = Desk::with("ab|cd", field(), |_| None);
    desk.run("'x'");
    assert_eq!(desk.state(), "ab|cd");
    desk.world.set(desk.field, 0, string("abxcd"));
    desk.world.check();
    assert_eq!(desk.state(), "abx|cd");
}

/// The program can change the text at any time.
#[test]
fn values_from_the_program() {
    let rows = [
        // What is before the caret stays before it, as long as it is there.
        ("ab|cd", "abcdef", "ab|cdef"),
        ("ab|cd", "xxabcd", "xxab|cd"),
        ("abcd|", "abcdef", "abcd|ef"),
        ("ab|cd", "", "|"),
        ("a^bc|d", "a1bcd", "a1^bc|d"),
        ("ab|cd", "xy", "xy|"),
        ("e|x", "e\u{301}x", "e\u{301}|x"),
    ];
    for (before, value, after) in rows {
        let mut desk = Desk::new(before, field());
        desk.run("Shift-Left Shift-Right");
        desk.world
            .scene
            .select(desk.field, marks(before).1, marks(before).2);
        desk.world.set(desk.field, 0, string(value));
        desk.world.check();
        assert_eq!(desk.state(), after, "{before} to {value}");
        // Undoing would bring back a mixture.
        desk.key("Control-z");
        assert_eq!(desk.value(), value);
        assert!(desk.changes.borrow().is_empty());
    }
}

#[test]
fn no_more_than_fits() {
    let most = |n| Value::I32(n);
    let spec = || field().p(PropId::MaxLength, most(5));
    table(
        System::Other,
        spec,
        &[
            ("abc|", "'defg'", "abcde|"),
            ("ab|cde", "'x'", "ab|cde"),
            ("a^bc|de", "'x'", "ax|de"),
        ],
    );
    let mut desk = Desk::new("ab|c", spec());
    desk.insert("12345");
    assert_eq!(desk.state(), "ab12|c");
    // Half a character is none.
    let mut desk = Desk::new("abc|", spec());
    desk.insert("👨‍👩‍👧");
    assert_eq!(desk.state(), "abc|");
    assert!(desk.changes.borrow().is_empty());
    desk.insert("x👍🏽");
    assert_eq!(desk.state(), "abcx|");
    // The program may set more. Then it can only get shorter.
    let mut desk = Desk::new("1234567|8", spec());
    desk.run("'x' Backspace 'x'");
    assert_eq!(desk.state(), "123456|8");
    desk.run("Shift-Left 'y'");
    assert_eq!(desk.state(), "12345|8");
}

#[test]
fn secrets() {
    let spec = || field().p(PropId::Secure, Value::Bool(true));
    table(
        System::Other,
        spec,
        &[
            ("one two| three", "Control-Left", "|one two three"),
            ("one two| three", "Control-Right", "one two three|"),
            ("one two| three", "Control-Backspace", "| three"),
            ("one two| three", "Control-Delete", "one two|"),
            ("a👍🏽b|c", "Left Left", "a|👍🏽bc"),
            ("a👍🏽|bc", "Backspace", "a|bc"),
            ("a👍🏽|bc", "Home Right Right 'x'", "a👍🏽x|bc"),
        ],
    );
    let mut desk = Desk::new("one ^two| three", spec());
    desk.run("Control-c Control-x");
    assert_eq!(desk.copied(), None);
    assert_eq!(desk.state(), "one ^two| three");
    let told = desk.world.scene.edit.told.clone().unwrap();
    assert_eq!((&*told.text, told.selection), ("", (0, 0)));
    let input = crate::edit::field::field(&desk.world.scene, desk.ix()).unwrap();
    assert_eq!(input.shown(), "•".repeat(13));
}

#[test]
fn texts_that_only_can_be_read() {
    for prop in [PropId::ReadOnly, PropId::Disabled] {
        let mut desk = Desk::new("one ^two| three", field().p(prop, Value::Bool(true)));
        desk.run("'x' Backspace Control-x Control-v");
        desk.insert("abc");
        desk.compose("abc", None);
        assert_eq!(desk.state(), "one ^two| three");
        let asks = desk.asks();
        assert!(asks.contains(&Ask::Copy("two".into())), "{asks:?}");
        assert!(!asks.contains(&Ask::Paste { items: false }));
        assert!(
            !asks
                .iter()
                .any(|ask| matches!(ask, Ask::TextInput(Some(_))))
        );
        desk.run("End Shift-Home");
        assert_eq!(desk.state(), "|one two three^");
        assert!(desk.changes.borrow().is_empty());
        desk.world.check();
    }
}

/// At a wrap there are two places on the screen for one in the text.
#[test]
fn ends_of_wrapped_lines() {
    let words = "aaaa bbbb cccc dddd eeee ffff";
    let mut desk = Desk::new(&format!("aa|{}", &words[2..]), area().size(80.0, 100.0));
    let lines: Vec<std::ops::Range<usize>> = {
        let input = crate::edit::field::field(&desk.world.scene, desk.ix()).unwrap();
        let paragraph = input.block.paragraph.borrow();
        paragraph.lines().iter().map(|l| l.range()).collect()
    };
    assert!(lines.len() >= 3, "{lines:?}");
    let line = |desk: &Desk| {
        let input = crate::edit::field::field(&desk.world.scene, desk.ix()).unwrap();
        let caret = input.shown_selection().caret;
        (caret.index, input.block.paragraph.borrow().line_of(caret))
    };
    desk.key("End");
    assert_eq!(line(&desk), (lines[0].end, 0));
    desk.world.check();
    desk.key("End");
    assert_eq!(line(&desk), (lines[0].end, 0), "it is there already");
    desk.key("Down");
    assert_eq!(line(&desk).1, 1);
    desk.key("Up");
    // The space at the end has no room, so both sides of it are in the same place.
    assert!(line(&desk).0 + 1 >= lines[0].end && line(&desk).1 == 0);
    desk.run("End Right");
    assert_eq!(line(&desk).1, 1);
    desk.key("Home");
    assert_eq!(line(&desk), (lines[1].start, 1));
    desk.key("Home");
    assert_eq!(line(&desk), (lines[1].start, 1));
    desk.run("Shift-End Delete");
    let mut left = words.to_string();
    left.replace_range(lines[1].clone(), "");
    assert_eq!(desk.value(), left);
}

/// Keys that belong to nobody here go on to others.
#[test]
fn keys_for_others() {
    let mut desk = Desk::new("ab|", field());
    for key in ["Control-b", "Alt-Up", "Alt-x", "x"] {
        assert!(!desk.key(key), "{key}");
    }
    let mut desk = desk.system(System::Apple);
    for key in ["Home", "PageDown", "Command-b", "Control-Left", "Control-c"] {
        assert!(!desk.key(key), "{key}");
    }
    assert_eq!(desk.state(), "ab|");
}
