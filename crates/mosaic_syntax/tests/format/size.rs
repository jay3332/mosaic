//! Programs that are deep, wide or long. They need no more stack than a thread has by default, and time that grows
//! with the text.

use std::time::Duration;

use mosaic_syntax::{MAX_DEPTH, format};

use crate::check::must_hold;
use crate::common::{parse_text, thread_time};

/// What comes before, what is repeated on the way in, what is in the middle, what is repeated on the way out, and
/// what comes after.
const NESTED: &[[&str; 5]] = &[
    ["const a = ", "(", "1", ")", ""],
    ["const a = ", "[", "1", "]", ""],
    ["const a = ", "[1, ", "2", ", 3]", ""],
    ["const a = ", "f(", "1", ")", ""],
    ["const a = ", "f(a: 1, b: ", "2", ", c: 3)", ""],
    ["const a = ", "x.map(x => ", "x", ")", ""],
    ["const a = ", "x.map(x => { ", "x", " })", ""],
    ["const a = ", "-", "1", "", ""],
    ["const a = ", "!", "b", "", ""],
    ["const a = ", "x => ", "x", "", ""],
    ["const a = ", "1 + (2 * ", "3", ")", ""],
    ["const a = ", "b ?? ", "c", "", ""],
    ["const a = ", "\"a ${", "b", "}\"", ""],
    ["const a = ", "if b { ", "c", " } else { d }", ""],
    ["const a = ", "if b { c } else { ", "d", " }", ""],
    ["const a = ", "if b { c } else ", "{ d }", "", ""],
    ["const a = ", "match b { case c => ", "d", " }", ""],
    ["const a = ", "b[", "1", "]", ""],
    ["const a: ", "List<", "int", ">", " = []"],
    ["const a: ", "(int, ", "int", ")", " = b"],
    ["const a: ", "(int) -> ", "int", "", " = b"],
    ["func f() { ", "if a { ", "b()", " }", " }"],
    ["func f() { ", "for a in b { ", "c()", " }", " }"],
    ["func f() { ", "match a { case b { ", "c()", " } }", " }"],
    ["component A { ", "Box(a: 1) { ", "\"a\"", " }", " }"],
    ["component A { ", "if a { ", "b", " } else { c }", " }"],
    ["component A { ", "Box(on click { ", "f()", " })", " }"],
];

/// The program and how deep it is: as deep as the parser takes it, up to `most`.
fn nested([before, open, middle, close, after]: [&str; 5], most: usize) -> (String, usize) {
    let program = |count: usize| {
        let (open, close) = (open.repeat(count), close.repeat(count));
        format!("{before}{open}{middle}{close}{after}\n")
    };
    let (mut right, mut wrong) = (0, most + 1);
    while right + 1 < wrong {
        let count = usize::midpoint(right, wrong);
        if parse_text(&program(count)).is_ok() {
            right = count;
        } else {
            wrong = count;
        }
    }
    (program(right), right)
}

#[test]
fn deep() {
    for parts in NESTED {
        let (text, depth) = nested(*parts, MAX_DEPTH as usize);
        assert!(depth > 40, "{parts:?} only goes {depth} deep");
        must_hold(parts[1], &text);
    }
}

/// Some of what is long. `{}` is what repeats.
const LONG: &[(&str, &str)] = &[
    ("{}", "const a = 1\n"),
    ("{}", "import a.{b}\n"),
    ("{}", "// a\n"),
    ("{}const a = 1\n", "/// a\n"),
    ("{}const a = 1\n", "\n"),
    ("const a = 1{}\n", " /* a */"),
    ("const a = f({})\n", "a,"),
    ("const a = f({})\n", "abc: 1 + 2, "),
    ("const a = f(\n{})\n", "a, // b\n"),
    ("const a = [{}]\n", "1, "),
    ("const a = [{}]\n", "[1, 2],\n"),
    ("const a = [{}]\n", "\"a\": 1, "),
    ("const a = \"{}\"\n", "a ${b} "),
    ("const a = \"{}\"\n", "a"),
    ("const a = \"\"\"\n{}\"\"\"\n", "a ${b}\n"),
    ("const a = [{}]\n", "f(x => x + 1), "),
    ("func f() {\n{}}\n", "a(b)\n"),
    ("func f() {\n{}}\n", "a = b;\n\n\n"),
    ("func f() {\n{}}\n", "if a { b() }\n"),
    ("func f() { match a {\n{}} }\n", "case 1 => b()\n"),
    ("enum E { {} }\n", "case a "),
    ("struct S {\n{}}\n", "a: int = 1\n"),
    ("component C {\n{}}\n", "property a: int = 1\n"),
    ("component C {\n{}}\n", "Text(\"a\", font: b)\n"),
];

#[test]
fn long() {
    let mut slow = Vec::new();
    for (around, piece) in LONG {
        let program = |count: usize| around.replacen("{}", &piece.repeat(count), 1);
        must_hold(piece, &program(1_000));
        let time = |count: usize| {
            let text = program(count);
            let start = thread_time();
            let formatted = format(&text);
            let time = thread_time() - start;
            assert!(formatted.is_ok(), "{around}: {piece}");
            time
        };
        // What grows with the square takes far longer than this.
        if time(40_000) < Duration::from_millis(400) {
            continue;
        }
        let shortest = |count| (0..5).map(|_| time(count)).min().unwrap();
        let (once, twice) = (shortest(20_000), shortest(40_000));
        if twice > once * 3 {
            slow.push(format!("{around}: {piece}: {once:?}, then {twice:?}"));
        }
    }
    assert!(slow.is_empty(), "{}", slow.join("\n"));
}

/// Nested things that are looked at again at every level would take time that doubles with each of them.
#[test]
fn deep_is_not_slow() {
    for parts in NESTED {
        let (text, depth) = nested(*parts, MAX_DEPTH as usize);
        let start = thread_time();
        format(&text).unwrap();
        let time = thread_time() - start;
        assert!(
            time < Duration::from_millis(100),
            "{parts:?} × {depth}: {time:?}"
        );
    }
}
