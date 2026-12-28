//! Generates random programs from the grammar.
//!
//! The result is correct for the parser, but makes no sense: names aren't declared and types don't fit.

mod values;

use crate::common::Random;

const NAMES: &[&str] = &[
    "a",
    "b",
    "x",
    "item",
    "count",
    "value",
    "items",
    "is_open",
    "selected_track",
    "key",
    "on",
    "raw",
    "state",
    "when",
    "set",
    "type",
    "self",
    "expect",
    "a_rather_long_name_for_a_value",
];
const TYPES: &[&str] = &["int", "string", "View", "Track", "float", "a.b.Thing", "T"];
const VIEWS: &[&str] = &[
    "Row",
    "Column",
    "Text",
    "Button",
    "ui.Panel",
    "List",
    "ALongNameForAView",
];
const SIMPLE: &[&str] = &[
    "0",
    "1",
    "42",
    "3.5",
    "0xFF",
    "0b101",
    "1E5",
    "16px",
    "50%",
    "1.5s",
    "true",
    "false",
    "none",
    "'a'",
    "'\\n'",
    "#FF00aa",
    "#0b0c0e80",
    "\"\"",
    "\"text\"",
    "\"a longer text with \\\"quotes\\\"\"",
    ".start",
    ".a_case",
];

/// What can stand between fields, cases, arms and the values of a theme.
const PARTS: &[&str] = &[", ", ",", "; ", ";", " ", "  "];

pub struct Generator<'a> {
    random: &'a mut Random,
    out: String,
    indent: usize,
}

/// One random program with a few items.
pub fn program(random: &mut Random) -> String {
    let mut g = Generator {
        random,
        out: String::new(),
        indent: 0,
    };
    for _ in 0..=g.random.below(3) {
        g.item();
        g.line();
        if g.one_in(3) {
            g.line();
        }
    }
    g.out
}

impl Generator<'_> {
    fn one_in(&mut self, n: usize) -> bool {
        self.random.below(n) == 0
    }

    fn put(&mut self, text: &str) {
        self.out.push_str(text);
    }

    fn pick(&mut self, from: &[&str]) {
        let text = *self.random.pick(from);
        self.put(text);
    }

    fn name(&mut self) {
        self.pick(NAMES);
    }

    fn line(&mut self) {
        self.out.push('\n');
        for _ in 0..self.indent {
            self.out.push_str("  ");
        }
    }

    /// Up to `max` parts with `separator` between them.
    fn some(&mut self, max: usize, separator: &str, mut part: impl FnMut(&mut Self)) {
        for i in 0..self.random.below(max + 1) {
            if i > 0 {
                self.put(separator);
            }
            part(self);
        }
    }

    fn one_or_more(&mut self, max: usize, separator: &str, mut part: impl FnMut(&mut Self)) {
        part(self);
        for _ in 0..self.random.below(max) {
            self.put(separator);
            part(self);
        }
    }

    /// Braces around parts on lines of their own, or on one line. Between them is any of `separators`, which can also
    /// stand at the ends of lines and after the last part.
    fn braces(&mut self, max: usize, separators: &[&str], mut part: impl FnMut(&mut Self)) {
        self.put("{");
        self.indent += 1;
        let one_line = !separators.is_empty() && self.one_in(3);
        let count = self.random.below(max + 1);
        for i in 0..count {
            if !one_line {
                self.line();
            } else if i > 0 {
                self.pick(separators);
            }
            part(self);
            let ends_line = !one_line || i + 1 == count;
            if ends_line && !separators.is_empty() && self.one_in(8) {
                self.put(separators[0].trim_end());
            }
        }
        self.indent -= 1;
        if one_line {
            self.put(" }");
        } else {
            self.line();
            self.put("}");
        }
    }

    // Types and patterns.

    fn ty(&mut self, depth: usize) {
        if depth == 0 {
            return self.pick(TYPES);
        }
        match self.random.below(9) {
            0..=3 => self.pick(TYPES),
            4 => {
                self.pick(&["List<", "Set<", "a.Box<"]);
                self.ty(depth - 1);
                self.put(">");
            }
            5 => {
                self.put("Map<");
                self.ty(depth - 1);
                self.put(", ");
                self.ty(depth - 1);
                self.put(">");
            }
            6 => {
                self.put("(");
                self.ty(depth - 1);
                self.put(")");
                self.pick(&["", "?", "??"]);
            }
            7 => {
                self.put("(");
                self.ty(depth - 1);
                self.put(", ");
                self.one_or_more(3, ", ", |g| g.ty(depth - 1));
                self.put(")");
            }
            _ => {
                self.pick(&["", "async "]);
                self.put("(");
                self.some(3, ", ", |g| g.ty(depth - 1));
                self.put(") -> ");
                self.ty(depth - 1);
            }
        }
        if self.one_in(4) {
            self.pick(&["?", "??"]);
        }
    }

    fn note(&mut self) {
        if self.one_in(2) {
            self.put(": ");
            self.ty(2);
        }
    }

    fn pattern(&mut self, depth: usize) {
        if depth == 0 {
            return self.pick(&["_", "x", ".some", "1", "\"a\"", "Kind.a", "none", "'c'"]);
        }
        match self.random.below(9) {
            0..=2 => self.pattern(0),
            3 => self.one_or_more(5, " | ", |g| g.pattern(depth - 1)),
            4 => {
                self.pick(&["Some.thing", ".ready", ".failed", "a.b.Kind.long_name"]);
                self.put("(");
                self.one_or_more(3, ", ", |g| g.pattern(depth - 1));
                self.put(")");
            }
            5 => {
                self.put("(");
                self.pattern(depth - 1);
                self.put(", ");
                self.one_or_more(2, ", ", |g| g.pattern(depth - 1));
                self.put(")");
            }
            6 => {
                self.put("(");
                self.pattern(depth - 1);
                self.put(")");
            }
            _ => self.pick(&["1..5", "'a'..'z'", "0..<10", "-1", "-5..-1"]),
        }
    }

    // Expressions.

    fn view(&mut self, depth: usize) {
        self.pick(VIEWS);
        if self.one_in(5) {
            self.put("<int>");
            self.args(depth);
        } else if !self.one_in(3) {
            self.args(depth);
        }
        if depth > 0 && self.one_in(2) {
            self.put(" ");
            self.block(depth);
        }
    }

    // Statements.

    fn block(&mut self, depth: usize) {
        if depth == 0 {
            return self.pick(&[
                "{}",
                "{ a }",
                "{ return }",
                "{ save(b); x }",
                "{\n  \"text\"\n}",
            ]);
        }
        self.braces(3, &["; "], |g| g.stmt(depth - 1));
    }

    fn stmt(&mut self, depth: usize) {
        match self.random.below(8) {
            0 => self.if_expr(depth.saturating_sub(1)),
            1 => self.match_expr(depth.saturating_sub(1)),
            2 => {
                self.pick(&["provide a.b = ", "provide clock = "]);
                self.name();
                self.put(" ");
                self.block(depth.saturating_sub(1));
            }
            3 | 4 => self.view(depth),
            _ => self.simple_stmt(depth),
        }
    }

    fn simple_stmt(&mut self, depth: usize) {
        let inner = depth.saturating_sub(1);
        match self.random.below(14) {
            0..=2 => {
                self.pick(&["let ", "var "]);
                self.pattern(1);
                self.note();
                self.put(" = ");
                self.expr(depth);
                if self.one_in(5) {
                    self.put(" else ");
                    self.block(inner);
                }
            }
            3 => {
                self.put("return");
                if !self.one_in(4) {
                    self.put(" ");
                    self.expr(depth);
                }
            }
            4 => self.pick(&["break", "continue", "go home", "expect (a) == b"]),
            5 => {
                self.put("while ");
                self.condition(inner);
                self.put(" ");
                self.block(inner);
            }
            6 => {
                self.put("for ");
                self.pattern(1);
                self.put(" in ");
                self.name();
                self.suffixes(0);
                if self.one_in(2) {
                    self.put(" key x.id");
                }
                self.put(" ");
                self.block(inner);
            }
            7 => {
                self.put("defer ");
                if depth == 0 || self.one_in(2) {
                    self.block(inner);
                } else {
                    self.simple_stmt(inner);
                }
            }
            8 => {
                self.put("expect ");
                self.expr(depth);
            }
            9 | 10 => {
                self.pick(&["a", "self.b", "item[0].c"]);
                self.pick(&[" = ", " += ", " -= ", " *= ", " /= ", " %= "]);
                self.expr(depth);
            }
            _ => self.expr(depth),
        }
    }

    // Styles.

    fn styles(&mut self, depth: usize) {
        self.braces(3, &["; ", ";", " "], |g| g.style(depth));
    }

    fn style(&mut self, depth: usize) {
        match self.random.below(5) {
            0 if depth > 0 => {
                self.put("when ");
                self.expr(1);
                self.put(" ");
                self.styles(depth - 1);
            }
            1 => {
                self.put("use Large");
                if self.one_in(2) {
                    self.args(0);
                }
            }
            _ => {
                self.pick(&["set background = ", "set pad = raw ", "set key = "]);
                self.expr(1);
            }
        }
    }

    // Declarations.

    fn generics(&mut self) {
        if self.one_in(3) {
            self.pick(&["<T>", "<T: Equal, U>", "<T: Equal + a.Hash<int>>"]);
        }
    }

    fn params(&mut self) {
        self.put("(");
        self.some(5, ", ", |g| {
            g.name();
            g.put(": ");
            g.ty(2);
            if g.one_in(3) {
                g.put(" = ");
                g.expr(1);
            }
        });
        self.put(")");
    }

    fn result(&mut self) {
        let needs = self.one_in(3);
        let first = self.one_in(3);
        if needs && first {
            self.put(" needs { http, clock }");
        }
        if self.one_in(2) {
            self.put(" -> ");
            self.ty(2);
        }
        if needs && !first {
            self.pick(&[" needs { http }", " needs { a.b, c }", " needs {}"]);
        }
    }

    fn method(&mut self) {
        if self.one_in(4) {
            self.pick(&[
                "static ",
                "const static ",
                "mutating ",
                "static async ",
                "pure static async ",
                "pure mutating ",
            ]);
        }
        self.func();
    }

    fn func(&mut self) {
        let has_modifier = ["static ", "mutating ", "async ", "pure ", "const "]
            .iter()
            .any(|word| self.out.ends_with(word));
        if !has_modifier && self.one_in(6) {
            self.pick(&["async ", "pure ", "const "]);
        }
        self.put("func ");
        self.name();
        self.generics();
        self.params();
        self.result();
        if self.one_in(2) {
            self.put(" = ");
            self.expr(3);
        } else {
            self.put(" ");
            self.block(3);
        }
    }

    fn type_member(&mut self) {
        match self.random.below(4) {
            0 => {
                self.put("const a: T = ");
                self.expr(1);
            }
            1 => {
                self.put("computed b: ");
                self.ty(1);
                self.put(" = ");
                self.expr(2);
            }
            _ => self.method(),
        }
    }

    fn member(&mut self) {
        match self.random.below(14) {
            0 => {
                self.put("property ");
                self.name();
                self.put(": ");
                self.ty(2);
                if self.one_in(2) {
                    self.put(" = ");
                    self.expr(1);
                }
            }
            1 => {
                self.pick(&["event click", "event done?"]);
                self.params();
            }
            2 => {
                self.put("state x");
                self.note();
                self.put(" = ");
                self.expr(2);
            }
            3 => {
                self.pick(&["computed y", "async computed y"]);
                self.note();
                self.put(" = ");
                self.expr(3);
            }
            4 => self.pick(&["consume http", "consume a, b, c"]),
            5 => {
                self.put("watch ");
                self.name();
                self.pick(&["", " needs { clock }"]);
                self.put(" ");
                self.block(2);
            }
            6 => {
                self.pick(&["mount ", "mount needs { a, b } "]);
                self.block(2);
            }
            7 => {
                self.pick(&["semantics", "page"]);
                self.args(1);
            }
            8 => {
                self.put("spec ");
                self.braces(3, &[], |g| {
                    g.pick(&["given ", "assert ", "budget "]);
                    g.expr(2);
                });
            }
            9 => self.func(),
            10 => self.if_expr(2),
            _ => self.view(3),
        }
    }

    fn item(&mut self) {
        let kind = self.random.below(16);
        if kind != 11 && self.one_in(4) {
            self.put("export ");
        }
        match kind {
            0 => {
                self.put("const x");
                self.note();
                self.put(" = ");
                self.expr(3);
            }
            1 | 2 => self.func(),
            3 => {
                self.put("struct S");
                self.generics();
                self.put(" ");
                self.braces(4, PARTS, |g| {
                    g.name();
                    g.put(": ");
                    g.ty(1);
                    if g.one_in(3) {
                        g.put(" = ");
                        g.expr(1);
                    }
                });
            }
            4 => {
                self.put("enum E");
                self.generics();
                if self.one_in(4) {
                    self.put(": uint8");
                }
                self.put(" ");
                self.braces(5, PARTS, |g| {
                    g.pick(&[
                        "case a",
                        "case long_name(int, name: string?)",
                        "case c(x: T)",
                        "case d = 1",
                        "case e = -0x51",
                    ]);
                });
            }
            5 => {
                self.pick(&["type A = ", "type A<T> = "]);
                self.ty(3);
                if self.one_in(2) {
                    self.put(" where ");
                    self.expr(1);
                }
            }
            6 => {
                self.pick(&[
                    "extend T ",
                    "extend<T: Equal> List<T>: Equal ",
                    "extend a.B? ",
                ]);
                self.braces(3, &[], Self::type_member);
            }
            7 => {
                self.pick(&["trait Shape ", "trait Shape<T> "]);
                self.braces(3, &[], |g| {
                    g.put("func a");
                    g.params();
                    g.result();
                });
            }
            8 => {
                self.pick(&[
                    "template Big for Row ",
                    "template Big(size: px = 1px) for ui.Text ",
                ]);
                self.styles(2);
            }
            9 => {
                self.pick(&["theme Dark ", "theme Dark: a.Base "]);
                self.braces(3, &[], |g| match g.random.below(4) {
                    0 => g.func(),
                    1 => g.pick(&["use Large for Row", "use Big(size: 1px) for a.B"]),
                    _ => {
                        g.pick(&["color ", "space "]);
                        g.braces(3, PARTS, |g| {
                            g.pick(&["sm = ", "md: px = "]);
                            g.expr(1);
                        });
                    }
                });
            }
            10 => {
                self.put("gesture Swipe");
                self.params();
                self.put(" ");
                self.braces(3, &[], |g| {
                    if g.one_in(2) {
                        g.put("state x = ");
                        return g.expr(1);
                    }
                    g.put("when idle ");
                    g.braces(2, &[], |g| {
                        g.put("on down(p) => ");
                        g.simple_stmt(1);
                    });
                });
            }
            11 => {
                self.put("test \"a test\" ");
                self.pick(&["", "with { clock: a, b } "]);
                self.block(3);
            }
            _ => {
                self.put("component C");
                self.generics();
                self.put(" ");
                self.braces(6, &[], Self::member);
            }
        }
    }
}
