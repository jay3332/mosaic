//! Expressions of random programs.

use super::{Generator, PARTS, SIMPLE, VIEWS};

impl Generator<'_> {
    pub(super) fn expr(&mut self, depth: usize) {
        if depth == 0 {
            return self.operand(0);
        }
        match self.random.below(16) {
            0..=6 => self.operand(depth),
            7 | 8 => self.chain_of(depth, &[" + ", " - ", " + "]),
            9 => self.chain_of(depth, &[" * ", " / ", " % "]),
            10 => self.chain_of(depth, &[" && "]),
            11 => self.chain_of(depth, &[" || "]),
            12 => self.chain_of(depth, &[" ?? "]),
            13 => {
                self.operand(depth - 1);
                self.pick(&[
                    " == ", " != ", " < ", " > ", " <= ", " >= ", " in ", "..", "..<",
                ]);
                self.operand(depth - 1);
            }
            14 => {
                self.operand(depth - 1);
                self.put(" is ");
                self.pattern(1);
            }
            _ => self.chain_of(depth, &[" | ", " & ", " ^ ", " << ", " >> "]),
        }
    }

    pub(super) fn chain_of(&mut self, depth: usize, operators: &[&str]) {
        self.operand(depth - 1);
        for _ in 0..=self.random.below(5) {
            self.pick(operators);
            self.operand(depth - 1);
        }
    }

    pub(super) fn operand(&mut self, depth: usize) {
        if depth == 0 {
            if self.one_in(2) {
                self.name();
            } else {
                self.pick(SIMPLE);
            }
            return;
        }
        match self.random.below(22) {
            0..=2 => self.operand(0),
            3 | 4 => {
                self.put("(");
                self.expr(depth - 1);
                self.put(")");
            }
            5 => {
                self.put("(");
                self.expr(depth - 1);
                self.put(", ");
                self.one_or_more(2, ", ", |g| g.expr(depth - 1));
                self.put(")");
            }
            6 => {
                self.put("[");
                self.some(6, ", ", |g| g.expr(depth - 1));
                self.put("]");
            }
            7 => {
                self.put("[");
                let element = *self
                    .random
                    .pick(&["1", "-2.5", "#FFF000", "'x'", "\"word\""]);
                self.some(60, ", ", |g| g.put(element));
                self.put("]");
            }
            8 => {
                if self.one_in(4) {
                    return self.put("[:]");
                }
                self.put("[");
                self.one_or_more(4, ", ", |g| {
                    g.operand(0);
                    g.put(": ");
                    g.expr(depth - 1);
                });
                self.put("]");
            }
            9 => {
                self.pick(&["!", "-", "await ", "spawn "]);
                self.name();
                self.suffixes(depth - 1);
            }
            10 => self.string(depth),
            11 => {
                self.put("(");
                self.lambda(depth - 1);
                self.put(")");
            }
            12 => self.if_expr(depth - 1),
            13 => self.match_expr(depth - 1),
            14 => {
                self.pick(&["(forall x in ", "(exists x, y in "]);
                self.name();
                if self.one_in(2) {
                    self.put(" where ");
                    self.name();
                }
                self.put(" { ");
                self.expr(depth - 1);
                self.put(" })");
            }
            15 => {
                self.put("render ");
                self.pick(VIEWS);
                self.args(depth - 1);
                if self.one_in(2) {
                    self.put(" with { a: ");
                    self.expr(depth - 1);
                    self.put(", b }");
                }
                if self.one_in(3) {
                    self.put(" at (100px, 200px)");
                }
            }
            16 => {
                self.pick(&["", "", ".some", "Color"]);
                if self.out.ends_with([' ', '(', '\n', '[']) || self.out.is_empty() {
                    self.name();
                }
                self.suffixes(depth - 1);
            }
            _ => {
                self.name();
                self.suffixes(depth - 1);
            }
        }
    }

    pub(super) fn suffixes(&mut self, depth: usize) {
        let depth = depth.saturating_sub(1);
        for _ in 0..self.random.below(6) {
            match self.random.below(8) {
                0..=3 => {
                    self.pick(&[".", ".", ".", "?."]);
                    self.pick(&["map", "filter", "a", "with_a_longer_name", "raw", "0"]);
                    self.args(depth);
                }
                4 => self.pick(&[".b", ".count", "?.name", ".1"]),
                5 => {
                    self.put("[");
                    self.expr(depth);
                    self.put("]");
                }
                6 => self.put("?"),
                _ => {
                    self.put(".to<");
                    self.ty(1);
                    self.put(">");
                    self.args(depth);
                }
            }
        }
    }

    /// A `"""` string, whose lines have any indentation.
    pub(super) fn long_string(&mut self, depth: usize) {
        self.put("\"\"\"");
        let indent = " ".repeat(self.random.below(9));
        for _ in 0..self.random.below(4) {
            self.put("\n");
            if self.one_in(5) {
                continue;
            }
            let indent = indent.clone();
            self.put(&indent);
            self.pick(&[
                "",
                "  ",
                "one two",
                "$name ",
                "\\n\\\" \"quoted\"",
                "\\u{e9} ",
            ]);
            if self.one_in(3) {
                self.put("${");
                self.expr(depth - 1);
                self.put("}");
            }
            self.pick(&["", " end", "  "]);
        }
        self.put("\n");
        self.put(&indent);
        self.put("\"\"\"");
    }

    pub(super) fn string(&mut self, depth: usize) {
        if self.one_in(8) {
            return self.long_string(depth);
        }
        self.put("\"");
        for _ in 0..self.random.below(4) {
            self.pick(&["some text ", "$name", "$$", "\\n", " ", "é→"]);
            if self.one_in(2) {
                self.put("${");
                self.expr(depth - 1);
                self.put("}");
            }
        }
        self.put("\"");
    }

    pub(super) fn lambda(&mut self, depth: usize) {
        self.pick(&[
            "x => ",
            "(x) => ",
            "() => ",
            "(a, _) => ",
            "(a: int, b: T?) => ",
            "async () => ",
        ]);
        match self.random.below(4) {
            0 => self.block(depth),
            1 => self.simple_stmt(depth),
            _ => self.expr(depth),
        }
    }

    pub(super) fn if_expr(&mut self, depth: usize) {
        self.put("if ");
        self.condition(depth);
        self.put(" ");
        self.block(depth);
        while self.one_in(3) {
            self.put(" else if ");
            self.condition(depth);
            self.put(" ");
            self.block(depth);
        }
        if self.one_in(2) {
            self.put(" else ");
            self.block(depth);
        }
    }

    pub(super) fn condition(&mut self, depth: usize) {
        self.one_or_more(3, ", ", |g| {
            if g.one_in(4) {
                g.put("let ");
                g.pattern(1);
                g.put(" = ");
            }
            g.expr(depth.min(1));
        });
    }

    pub(super) fn match_expr(&mut self, depth: usize) {
        self.put("match ");
        self.name();
        self.put(" ");
        if depth == 0 {
            return self.pick(&["{ case a => 1 }", "{ case .b => x, case _ {} }"]);
        }
        self.braces(4, PARTS, |g| {
            g.put("case ");
            g.pattern(2);
            if g.one_in(4) {
                g.put(" if ");
                g.name();
            }
            match g.random.below(4) {
                0 => {
                    g.pick(&[" ", " => "]);
                    g.block(depth);
                }
                1 => {
                    g.put(" => ");
                    g.simple_stmt(depth);
                }
                _ => {
                    g.put(" => ");
                    g.expr(depth);
                }
            }
        });
    }

    pub(super) fn args(&mut self, depth: usize) {
        self.put("(");
        self.some(5, ", ", |g| match g.random.below(12) {
            0..=3 => g.expr(depth.saturating_sub(1)),
            4..=6 => {
                g.pick(&["a: ", "on: ", "use: ", "a_longer_label: "]);
                g.pick(&["", "", "", "raw ", "bind "]);
                g.name();
            }
            7 => {
                g.pick(&["on click ", "on change(x) ", "on drag(_, b) "]);
                if g.one_in(2) {
                    g.pick(&["", "=> "]);
                    g.block(depth);
                } else {
                    g.put("=> ");
                    g.simple_stmt(depth);
                }
            }
            8 => {
                g.put("use Primary");
                if g.one_in(2) {
                    g.args(0);
                }
            }
            9 => {
                g.put("when ");
                g.name();
                g.put(" ");
                g.styles(1);
            }
            _ if depth == 0 => g.pick(&["x => x", "a: () => {}", "(x) => f(x)"]),
            _ => {
                g.pick(&["", "a: "]);
                g.lambda(depth - 1);
            }
        });
        self.put(")");
    }
}
