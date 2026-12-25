//! Deep nesting is reported, never a stack overflow, and nothing takes time that grows with the square of the input.

mod common;

use std::time::Duration;

use common::{Random, check_invariants, parse_text, thread_time};
use mosaic_base::FileId;
use mosaic_syntax::tree::Tree;
use mosaic_syntax::{MAX_DEPTH, parse_expr, parse_type};

/// Pieces that put something inside something else, or could be read that way.
const PIECES: &[&str] = &[
    // Each operator that binds tighter goes one level down.
    "f(a ?? b || c && d == e .. f | g ^ h & i << j + k * ",
    "a ?? b || c && d == e + f * if a { ",
    "{a && b <",
    "(",
    "[",
    "{",
    "<",
    "((",
    "([",
    "(a, ",
    "[a, ",
    "[\"a\": ",
    "{ a ",
    "{ a: ",
    "f(",
    "f(a: ",
    "a[",
    "a<",
    "f<f<",
    "f<int>(",
    "List<",
    "List<List<",
    "(int, ",
    "a, ",
    "a.",
    ".a",
    ".a(",
    "a?.",
    "a?",
    "a ?? ",
    "a + ",
    "a - ",
    "a ** ",
    "a == ",
    "a ? ",
    "a ? b : ",
    "a : ",
    "a..",
    "a is ",
    "a in ",
    "a not in ",
    "!",
    "-",
    "- ",
    "+",
    "&",
    "*",
    "$",
    "@",
    "~",
    "not ",
    "await ",
    "spawn ",
    "raw ",
    "bind ",
    "async ",
    "new ",
    "typeof ",
    "x => ",
    "(x) => ",
    "x => { ",
    "() => { ",
    "|x| ",
    "|| ",
    "x -> ",
    "lambda x: ",
    "func() { ",
    "function() { ",
    "forall x in a ",
    "forall x in a { ",
    "if ",
    "if a ",
    "if a { ",
    "if a { } else ",
    "if a { } else if ",
    "if (",
    "if a: ",
    "(if a { ",
    "match ",
    "match a { case b => ",
    "match a { case ",
    "case ",
    "case (",
    "| ",
    "for x in ",
    "for x in a { ",
    "for (",
    "while ",
    "while a { ",
    "do { ",
    "try { ",
    "defer ",
    "defer { ",
    "return ",
    "return (",
    "let a = ",
    "let (",
    "let a: ",
    "let a = if b { ",
    "a = ",
    "a += ",
    "A { ",
    "A(",
    "A(a: ",
    "A(on click => ",
    "A(on click { ",
    "A(when a { ",
    "A(use ",
    "A(b: raw ",
    "on click => ",
    "a: 1 ",
    "Some(",
    "\"${",
    "\"${ \"",
    "\"\"\"${",
    "\"",
    "f\"{",
    "'",
    "/*",
    "/* ",
    "#",
    "`",
    "<a>",
    "<A b={",
    "<A>{",
    "<a",
    "<A ",
    "</a>",
    "<></",
    "{/* ",
    "render ",
    "render A(",
    "render A with { a: ",
    "component A { ",
    "component A(",
    "func f() { ",
    "func f(",
    "func f(a: ",
    "struct A { ",
    "struct A { x: ",
    "enum A { case ",
    "class A: ",
    "class A:\n",
    "namespace A { ",
    "theme A { a { ",
    "theme A { ",
    "template A for B { when c { ",
    "extern c \"a\" { ",
    "spec { ",
    "type A = ",
    "async () -> ",
    "(int) -> ",
    "int?",
    "int ",
    "import a.",
    "import a.{",
    "import ",
    "static ",
    "export ",
    "extend A { ",
    "gesture A { when a { ",
    "app A { ",
    "test \"a\" { ",
    "with ",
    "at (",
    "provide a = ",
    "provide a = 1, ",
    "watch ",
    "mount { ",
    "range(",
    "range(1, ",
    "for i in range(",
    "print(",
    "a.map(",
    "a.map(x => ",
    "x\n",
    "\n",
    ";",
    ",",
    ": ",
    ":\n",
    "=",
    "=>",
    "…",
    "_ ",
    "::",
    "A::",
    "int x, ",
    "f(int x, ",
    "```\n",
    "<div style={{ ",
    "&& ",
    "|| ",
    "a.map { x in ",
    "a.map { x -> ",
    "a { x in ",
    "a.map { ",
    "f(a) { ",
    "switch a { case b: ",
    "match a { case .b(",
    "a is (",
    "a is .b(",
    "if let a = b, ",
    "if let a = if ",
    "if let a = ",
    "let a = b else { ",
    "let [",
    "kernel a { impl x { ",
    "kernel a(a: int) { ",
    "@a(",
    "@a ",
    "#[",
    "x: { ",
    "a: { ",
    "provide a = 1 { ",
    "provide a = 1\n",
    "platform web { ",
    "platform \"a\" { ",
    "draw a { ",
    "layout a { ",
    "explore a { ",
    "explore a { vary b in ",
    "trait A { ",
    "trait A { func f() { ",
    "service A { ",
    "service A for B { ",
    "context a: ",
    "context a: int = ",
    "computed a = ",
    "computed a: int { ",
    "state a: ",
    "state a = ",
    "state a = 1, ",
    "property a: ",
    "event a(",
    "event a(b: ",
    "consume a: ",
    "semantics(",
    "needs { ",
    "func f() needs { ",
    "func f<",
    "func f<T: ",
    "app A { route \"a\" { ",
    "if let (",
    "for (a, ",
    "for a, ",
    "let a, ",
    "{ x in ",
    "budget ",
    "given ",
    "given a in ",
    "assert ",
    "a is not ",
    "elif a { ",
    "else { ",
    "else ",
    "a if b else ",
    "[x for x in ",
    "{ ...a, ",
    "...",
    "a!",
    "a!.",
    "a->",
    "a => { ",
    "case a if ",
    "case a => ",
    "case a { ",
    "go ",
    "expect ",
    "expect(",
    "(a, b) => (",
    "\"$a",
    "'a",
    "'\"",
    "\"\"\"",
    "$\"{",
    "r\"",
    "impl A for A { ",
    "impl A { ",
    "A.B { ",
    "A<B> { ",
    "A<",
    "int[]",
    "[int]",
    "Map<string, ",
    "(a: ",
    "&mut ",
    "*",
    "a if a else ",
    "a if ",
    "a ?: ",
    "when(a){a->",
    "case a, ",
    "do{a}while a ",
    "repeat{",
    "where T: A + ",
    "needs{a}",
    "a.b{it ",
    "a>>=",
    "a|=",
];

/// What nests in the middle of something that is open.
const PREFIXES: &[&str] = &[
    "",
    "func f() { ",
    "component A { ",
    "const a: int = ",
    "const a: ",
];

/// Says how long the text for a number of pieces takes, if twice as many take much more than twice as long.
fn slow_growth(name: &str, text: impl Fn(usize) -> String) -> Option<String> {
    let time = |count: usize| {
        let text = text(count);
        if std::env::var_os("SHOW").is_some() {
            eprintln!("{name} × {count}");
        }
        let start = thread_time();
        let parsed = parse_text(&text);
        let time = thread_time() - start;
        if let Err(problem) = check_invariants(&text, &parsed) {
            panic!("{name} × {count}: {problem}");
        }
        time
    };
    time(300);
    // What grows with the square takes at least this long for 16,000 pieces.
    if time(16_000) < Duration::from_millis(250) {
        return None;
    }
    // Twice the input may take twice the time, with a margin. Other programs share the caches with this one, so the
    // shortest of several runs counts.
    let shortest = |count| (0..5).map(|_| time(count)).min().unwrap();
    let (once, twice) = (shortest(8_000), shortest(16_000));
    (twice > once * 3).then(|| format!("{name}: {once:?}, then {twice:?}"))
}

/// Long lines and long lists of what other languages write: a beginning, then each piece many times, one after the
/// other. Each of them once took time that grew with the square.
const LONG: &[&[&str]] = &[
    &["", "#[] "],
    &["", "#[a b "],
    &["const a = ", "`${ ", "", "\n"],
    &["const a = ", "\"\"\"${ ", "", "\n"],
    &["const a = \"", "\\u{"],
    &["func f() { match x { ", "1: a "],
    &["component A { ", "<a/> "],
    &["component A { ", "<a b=\"\\q\"/>\n"],
    &["func f() {\n", "fn(a\n"],
    &["", "func A() {\n"],
    &["const a: L = [", "{\"a\": 1}, "],
    &["const a = f(", "{a: 1, b}, "],
    &["const a: L = [", "a for a in b, "],
    &["func f() {\n", "f\"{a}\"\n"],
    &["", "interface A\n"],
    &["func f() {", " { }", " {\n", "}\n{\n"],
    &["", "  ", "func f() {\n", "func a\n"],
    &["func f() { ", "for (a b c : "],
    &["const a = [", "r\"\\\" "],
    &["const a = [", "#\"a\"# "],
    &["const a = [", "##\"a\", "],
    &["const a = \"\"\"", "${ \"\"\"", "", "#\"\"\"a\"\"\"# "],
    &["const a = f\"{", ":"],
    &["struct A {\n", "if: int\n"],
    &["const a = f(", "if: 1, "],
    &["", "state for = 1\n"],
    &["", "const a = #\"\"\"b\"\"\"\n"],
    &["const a = [", "#\"b\", "],
];

/// Forms with a beginning that is written once.
#[test]
fn long_lines_and_lists() {
    let mut slow = Vec::new();
    for parts in LONG {
        slow.extend(slow_growth(&parts.join("|"), |count| {
            let part = |(i, part): (usize, &&str)| part.repeat(if i % 2 == 0 { 1 } else { count });
            parts.iter().enumerate().map(part).collect()
        }));
    }
    // Each has another name.
    slow.extend(slow_growth("impl a0 = 1 impl a1 = 1", |count| {
        let impls = (0..count).map(|i| format!("impl a{i} = 1 "));
        format!("kernel k() -> int {{ {} }}", impls.collect::<String>())
    }));
    assert!(slow.is_empty(), "{}", slow.join("\n"));
}

#[test]
fn repeated_pieces() {
    let mut slow = Vec::new();
    for piece in PIECES {
        for prefix in PREFIXES {
            let text = |count: usize| format!("{prefix}{}", piece.repeat(count));
            slow.extend(slow_growth(&format!("{prefix}{piece}"), text));
        }
    }
    assert!(slow.is_empty(), "{}", slow.join("\n"));
}

/// Two or three different pieces in turn, on the stack that threads have by default.
#[test]
fn mixed_pieces() {
    let mut random = Random::new(7);
    let mut failed = Vec::new();
    let count = std::env::var("MIXED").map_or(3_000, |n| n.parse().unwrap());
    for _ in 0..count {
        let mut text = random.pick(PREFIXES).to_string();
        let unit: String = (0..2 + random.below(2))
            .map(|_| *random.pick(PIECES))
            .collect();
        text.push_str(&unit.repeat(MAX_DEPTH as usize * 4));
        let parsed = parse_text(&text);
        if let Err(problem) = check_invariants(&text, &parsed) {
            failed.push(format!("{unit:?}: {problem}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn a_hundred_thousand() {
    let count = 100_000;
    for (open, close) in [
        ("(", ")"),
        ("{", "}"),
        ("[", "]"),
        ("(", ""),
        ("{", ""),
        ("", ")"),
    ] {
        for prefix in PREFIXES {
            let text = format!("{prefix}{}{}", open.repeat(count), close.repeat(count));
            let parsed = parse_text(&text);
            check_invariants(&text, &parsed).unwrap();
            assert!(!parsed.diagnostics.is_empty());
            // One mistake, not a hundred thousand.
            assert!(
                parsed.diagnostics.len() <= 5 || close == ")" && open.is_empty(),
                "{} diagnostics for {prefix}{open}",
                parsed.diagnostics.len()
            );
        }
        let text = format!("{}{}", open.repeat(count), close.repeat(count));
        parse_expr(FileId(0), &text);
        parse_type(FileId(0), &text);
    }
    for piece in PIECES {
        for prefix in PREFIXES {
            parse_text(&format!("{prefix}{}", piece.repeat(count / piece.len())));
        }
    }
}

/// The specification promises a depth of 250. Each form has the number of things in it that count, in one level.
#[test]
fn what_is_promised() {
    let value = [
        (1, "1 + ", "1", ""),
        (1, "a ?? ", "1", ""),
        (1, "(", "1", ")"),
        (1, "[1: ", "1", "]"),
        (1, "!", "a", ""),
        (1, "x => ", "1", ""),
        (1, "\"${", "1", "}\""),
        (2, "f(", "1", ")"),
        (2, "f(a: ", "1", ")"),
        (2, "a[", "1", "]"),
        (2, "1 + (", "1", ")"),
        (2, "x => y = ", "1", ""),
        (2, "forall x in a { ", "true", " }"),
        (2, "if a { ", "1", " } else { 2 }"),
        (3, "match a { case _ => ", "1", " }"),
        (3, "f(1 + ", "1", ")"),
        (3, "f(x => ", "1", ")"),
        (3, "\"${f(", "1", ")}\""),
        (3, "x => { ", "f(1)", " }"),
        (3, "x => { return ", "1", " }"),
        (3, "x => { let a = ", "1", " }"),
        (5, "f(() => { ", "f()", " })"),
        (1, "", "a", ".b"),
        (2, "", "a", ".b()"),
        (3, "", "a", ".b[0](1)"),
    ];
    let stmt = [
        (2, "if a { ", "f()", " }"),
        (2, "while a { ", "f()", " }"),
        (2, "for x in a { ", "f()", " }"),
        (2, "defer { ", "f()", " }"),
        (2, "let a = if b { ", "1", " } else { 2 }"),
        (2, "let a = b else { ", "return", " }"),
        (4, "match a { case _ { ", "f()", " } }"),
    ];
    let view = [
        (2, "Row { ", "Text(\"a\")", " }"),
        (2, "Row(gap: 1px) { ", "Text(\"a\")", " }"),
        (3, "Row(on click { ", "f()", " })"),
        (4, "Row { if a { ", "Text(\"a\")", " } }"),
    ];
    let ty = [
        (1, "List<", "int", ">"),
        (1, "(int, ", "int", ")"),
        (1, "(int) -> ", "int", ""),
        (1, "", "int", "?"),
    ];
    let pattern = [(1, ".a(", "1", ")")];
    let mut refused = Vec::new();
    for (before, forms, after) in [
        ("const a = ", &value[..], ""),
        ("func f() { ", &stmt, " }"),
        ("component A { ", &view, " }"),
        ("const a: ", &ty, " = 1"),
        ("const a = b is ", &pattern, ""),
    ] {
        for (each, open, inner, close) in forms {
            let count = 250 / each - 2;
            let text = format!(
                "{before}{}{inner}{}{after}\n",
                open.repeat(count),
                close.repeat(count)
            );
            if !parse_text(&text).diagnostics.is_empty() {
                refused.push(format!("{open}{inner}{close}"));
            }
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn the_limit() {
    let nested =
        |depth: usize| format!("const a: int = {}1{}", "(".repeat(depth), ")".repeat(depth));
    let fine = parse_text(&nested(MAX_DEPTH as usize / 2));
    assert!(fine.diagnostics.is_empty());
    let deep = parse_text(&nested(MAX_DEPTH as usize * 2));
    let codes: Vec<_> = deep.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, ["syntax.too_deep"]);
    // What follows is read as usual.
    let text = format!("{}\nfunc f() {{ a b }}\n", nested(MAX_DEPTH as usize * 2));
    let codes: Vec<_> = parse_text(&text)
        .diagnostics
        .iter()
        .map(|d| d.code)
        .collect();
    assert_eq!(codes, ["syntax.too_deep", "syntax.same_line"]);
}

/// Things around something else, with what comes after it.
const AROUND: &[(&str, &str)] = &[
    ("(", ") + 1"),
    ("[", "][0]"),
    ("{ a: ", " }.b"),
    ("a[() => { ", " }] ??= 1"),
    ("a[() => { ", " }] ||= 1"),
    ("a[() => { ", " }] <<= 1"),
    ("a[() => { ", " }] += 1"),
    ("a[() => { ", " }]++"),
    ("a[() => { ", " }] = b = 1"),
    ("a[() => { ", " }] := 1"),
    ("a[() => { ", " }]: int = 1"),
    ("f(() => { ", " }) { b }"),
    ("f(() => { ", " }) { x in b }"),
    ("f(() => { ", " }) ?? return 1"),
    ("f { x in ", " }"),
    ("f { x in ", " } { x in b }"),
    ("let a = f { x in ", " } ?? return 1"),
    ("Some(() => { ", " })"),
    ("(() => { ", " }).await"),
    ("(() => { ", " }) ** 2"),
    ("(() => { ", " })!.b"),
    ("(() => { ", " }) ? 1 : 2"),
    ("a ? (() => { ", " }) : 2"),
    ("a ? 1 : (() => { ", " })"),
    ("throw () => { ", " }"),
    ("guard (() => { ", " }) else { b }"),
    ("if (() => { ", " }) { b }"),
    ("if a { ", " } else { b }"),
    ("if a { b } elif (() => { ", " }) { b }"),
    ("while (() => { ", " }) { b }"),
    ("for x in range(() => { ", " }, 2) { b }"),
    ("for x in enumerate(() => { ", " }) { b }"),
    ("for (let i = (() => { ", " }); i < 1; i++) { b }"),
    ("for (x of (() => { ", " })) { b }"),
    ("match (() => { ", " }) { case a: b; c }"),
    ("match a { case b: ", "; c }"),
    ("match a { b => { ", " } default: c }"),
    ("[(() => { ", " }) for x in a]"),
    ("[b for x in (() => { ", " })]"),
    ("func f(a: int) { ", " }"),
    ("function f(a) { ", " }"),
    ("func(x) { ", " }"),
    ("|x| { ", " }"),
    ("lambda x: (() => { ", " })"),
    ("A(b) { c: () => { ", " } }"),
    ("A { b: () => { ", " }, d }"),
    ("A { on click => { ", " }, d }"),
    ("A { set b = () => { ", " } }"),
    ("try { ", " } catch (e) { b }"),
    ("\"${(() => { ", " })}\""),
    ("f\"{(() => { ", " })}\""),
    ("<A b={() => { ", " }}/>"),
    ("{a && <A>{() => { ", " }}</A>}"),
    ("return (() => { ", " })"),
    ("_ = (() => { ", " })"),
    ("provide a = 1, b = (() => { ", " }) { c }"),
    ("render (() => { ", " }) with { }"),
];

/// How many nodes a tree has.
fn size(tree: &Tree) -> usize {
    1 + tree.children.iter().map(size).sum::<usize>()
}

/// Nothing is in the tree twice, which would double it with every level.
#[test]
fn trees_grow_with_their_source() {
    let mut grown = Vec::new();
    for (open, close) in AROUND {
        let measure = |levels: usize| {
            let text = format!(
                "func f() {{\n{}a{}\n}}",
                open.repeat(levels),
                close.repeat(levels)
            );
            let parsed = parse_text(&text);
            if let Err(problem) = check_invariants(&text, &parsed) {
                panic!("{text}: {problem}");
            }
            size(&Tree::from(&parsed.module))
        };
        let few = measure(6);
        let more = measure(12);
        if more > few * 3 {
            grown.push(format!("{open}…{close}: {few}, then {more}"));
            continue;
        }
        let many = measure(48);
        if many > few * 12 {
            grown.push(format!("{open}…{close}: {few}, then {many}"));
        }
    }
    assert!(grown.is_empty(), "{}", grown.join("\n"));
}

/// What goes on and on: the beginning, what is repeated, and the end.
const CHAINS: &[(&str, &str, &str)] = &[
    ("func f() { provide a = 1", ", a = 1", " { b } }"),
    (
        "func f() { provide a = 1",
        ", a = 1",
        " { if a { if b { c } } } }",
    ),
    ("const a = b", " + b", ""),
    ("const a = b", " ** b", ""),
    ("const a = b", " ?? b", ""),
    ("const a = b", " and b", ""),
    ("const a = b", " as b", ""),
    ("const a = b", " is b", ""),
    ("const a = b", " ? b : b", ""),
    ("const a = b", ".b", ""),
    ("const a = b", "?.b(1)", ""),
    ("const a = b", "->b", ""),
    ("const a = b", "::b", ""),
    ("const a = b", ".await", ""),
    ("const a = b", "!", ""),
    ("const a = b", "?", ""),
    ("const a = b", "[0]", ""),
    ("const a = b", "(0)", ""),
    ("const a = b", " { x in c }", ""),
    ("const a = b", " with { c: 1 }", ""),
    ("const a: b", "?", " = c"),
    ("const a: b", "[]", " = c"),
    ("const a: b", " | none", " = c"),
    ("const a: ", "(b) -> ", "c = d"),
    ("func f() { if a { b }", " else if a { b }", " }"),
    ("func f() { if a { b }", " elif a { b }", " }"),
    ("func f() { a", " = a", " }"),
    ("func f() { let a = 1", ", a = 1", " }"),
    ("func f() { match a { case b", " | b", " => c } }"),
    ("component A { B()", " { b: 1 }", " }"),
    ("component A { B()", "\n{ b }", " }"),
    ("component A { ", "watch a => ", "b }"),
];

/// How many nodes are inside one another.
fn depth(tree: &Tree) -> usize {
    1 + tree.children.iter().map(depth).max().unwrap_or(0)
}

/// Whoever goes through a tree relies on the limit, because a stack that overflows can't be caught.
#[test]
fn long_chains_are_no_deeper_than_the_limit() {
    // One level of nesting is up to four nodes of the printed tree.
    let deepest = MAX_DEPTH as usize * 4 + 16;
    let around = AROUND.iter().map(|(open, close)| {
        let count = MAX_DEPTH as usize * 2;
        format!(
            "func f() {{ {}a{} }}",
            open.repeat(count),
            close.repeat(count)
        )
    });
    let chains = CHAINS
        .iter()
        .map(|(start, piece, end)| format!("{start}{}{end}", piece.repeat(3_000)));
    let texts: Vec<String> = chains.chain(around).collect();
    let walk = move || {
        for text in &texts {
            let shown = &text[..text.len().min(60)];
            let parsed = parse_text(text);
            check_invariants(text, &parsed).unwrap_or_else(|e| panic!("{shown}: {e}"));
            let tree = Tree::from(&parsed.module);
            let depth = depth(&tree);
            assert!(depth <= deepest, "{shown}: {depth} levels");
            let copy = parsed.module.clone();
            assert!(!format!("{copy:?}{tree}").is_empty());
        }
    };
    let thread = std::thread::Builder::new().stack_size(8 << 20);
    thread.spawn(walk).unwrap().join().unwrap();
}
