//! Makes random components.

use std::fmt::Write;

use super::super::stage::random::Random;

/// Cells that code writes, and what they can be.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Truth,
    Number,
    Step,
    Maybe,
}

const CELLS: [(&str, Kind); 6] = [
    ("a", Kind::Truth),
    ("b", Kind::Truth),
    ("n", Kind::Number),
    ("m", Kind::Number),
    ("s", Kind::Step),
    ("o", Kind::Maybe),
];

struct Writer<'r> {
    random: &'r mut Random,
    out: String,
    /// Numbers that can be used where the code stands.
    numbers: Vec<String>,
    names: usize,
    depth: usize,
    /// How long sleeps take: each has a time of its own, so that no two end together.
    times: usize,
    is_async: bool,
    /// Functions that may be called: only later ones, so that they end.
    funcs: Vec<(&'static str, bool)>,
}

/// A component with the name `C`.
pub fn component(random: &mut Random) -> String {
    let mut w = Writer {
        random,
        out: String::new(),
        numbers: vec!["n".into(), "m".into(), "start".into()],
        names: 0,
        depth: 0,
        times: 0,
        is_async: false,
        funcs: Vec::new(),
    };
    w.out.push_str(
        "enum Step { case idle, case busy(int), case done(int?) }\n\
         service api { func size(n: int) -> int async func get(n: int) -> int async func ask(b: bool) -> bool async func step() -> Step }\n\
         component C {\n  property start: int\n  consume api\n  consume clock\n",
    );
    w.out.push_str("  state a = false\n  state b = start > 2\n");
    w.out.push_str("  state n = 0\n  state m = start\n");
    w.out
        .push_str("  state s: Step = .idle\n  state o: int? = none\n");
    let has_load = w.random.one_in(4);
    if has_load {
        w.out
            .push_str("  async func load(n: int) -> int = await api.get(n)\n");
        w.out.push_str("  async computed l = load(n)\n");
    }
    for name in ["h", "g", "f"] {
        let is_async = name != "h" && !w.random.one_in(3);
        w.is_async = is_async;
        let start = if is_async { "async func" } else { "func" };
        write!(w.out, "  {start} {name}() ").unwrap();
        w.block();
        w.out.push('\n');
        w.funcs.push((name, is_async));
    }
    if w.random.one_in(2) {
        let cell = *w.random.pick(&["a", "n", "s", "b"]);
        write!(w.out, "  watch {cell} ").unwrap();
        w.is_async = w.random.one_in(2);
        w.block();
        w.out.push('\n');
    }
    if w.random.one_in(3) {
        w.out.push_str("  mount ");
        w.is_async = w.random.one_in(2);
        w.block();
        w.out.push('\n');
    }
    w.out.push_str("  Column {\n");
    for _ in 0..2 + w.random.below(3) {
        w.view();
    }
    if has_load {
        w.out.push_str("    match l { case loading => \"Loading\", case failed(e) => \"No\", case ready(x) => Button(on click => n = x) { \"Take\" } }\n");
    }
    w.out
        .push_str("    Button(on click => f()) { \"F\" }\n  }\n");
    w.out.push_str("  spec { given start in 0..5 }\n}\n");
    w.out.push_str("import std.ui.{Button}\n");
    w.out
}

impl Writer<'_> {
    fn view(&mut self) {
        let what = self.random.below(5);
        self.out.push_str("    ");
        match what {
            0 | 1 => {
                let truth = self.truth(1);
                write!(self.out, "if {truth} {{ ").unwrap();
                self.button();
                self.out.push_str(" }\n");
            }
            2 => {
                self.out
                    .push_str("match s { case idle => \"Idle\", case busy(x) => ");
                self.numbers.push("x".into());
                self.button();
                self.numbers.pop();
                self.out.push_str(" case done(x) => \"Done\" }\n");
            }
            3 => {
                let truth = self.truth(1);
                write!(self.out, "if {truth} {{ Layer(modal: true) {{ ").unwrap();
                self.button();
                self.out.push_str(" } }\n");
            }
            _ => {
                self.button();
                self.out.push('\n');
            }
        }
    }

    fn button(&mut self) {
        self.out.push_str("Button(");
        if self.random.one_in(3) {
            let truth = self.truth(1);
            write!(self.out, "disabled: {truth}, ").unwrap();
        }
        self.out.push_str("on click ");
        self.is_async = self.random.one_in(4);
        self.block();
        self.out.push_str(") { \"B\" }");
    }

    fn block(&mut self) {
        self.out.push_str("{ ");
        let known = self.numbers.len();
        self.depth += 1;
        let count = 1 + self.random.below(if self.depth > 1 { 2 } else { 3 });
        for _ in 0..count {
            self.stmt();
            self.out.push_str("; ");
        }
        self.depth -= 1;
        self.numbers.truncate(known);
        self.out.push('}');
    }

    fn name(&mut self) -> String {
        self.names += 1;
        format!("v{}", self.names)
    }

    fn stmt(&mut self) {
        let can_nest = self.depth < 3;
        match self.random.below(if self.is_async { 14 } else { 9 }) {
            0..=3 => {
                let (name, kind) = *self.random.pick(&CELLS);
                let value = match kind {
                    Kind::Truth => self.truth(1),
                    Kind::Number => self.number(1),
                    Kind::Step => self.step(),
                    Kind::Maybe => {
                        if self.random.one_in(2) {
                            "none".into()
                        } else {
                            self.number(0)
                        }
                    }
                };
                write!(self.out, "{name} = {value}").unwrap();
            }
            4 if can_nest => {
                let truth = self.truth(1);
                write!(self.out, "if {truth} ").unwrap();
                self.block();
                if self.random.one_in(2) {
                    self.out.push_str(" else ");
                    self.block();
                }
            }
            5 if can_nest => {
                let name = self.name();
                write!(self.out, "match s {{ case busy({name}) ").unwrap();
                self.numbers.push(name);
                self.block();
                self.numbers.pop();
                self.out.push_str(" case idle ");
                self.block();
                self.out.push_str(" case done(_) { b = !b } }");
            }
            6 => {
                let name = self.name();
                let number = self.number(0);
                write!(self.out, "let {name} = api.size({number})").unwrap();
                self.numbers.push(name);
            }
            7 if !self.funcs.is_empty() => {
                let (name, is_async) = *self.random.pick(&self.funcs);
                let waits = is_async && self.is_async && !self.random.one_in(4);
                let start = match (is_async, waits) {
                    (true, true) => "await ",
                    (true, false) => "spawn ",
                    _ => "",
                };
                // The last value of a block counts, and that of `spawn` is a task.
                let end = if start == "spawn " { "; o = o" } else { "" };
                write!(self.out, "{start}{name}(){end}").unwrap();
            }
            8 if self.random.one_in(3) => self.out.push_str("return"),
            9 => {
                self.times += 1;
                write!(self.out, "await clock.sleep({}ms)", 1000 + 137 * self.times).unwrap();
            }
            10 | 11 => {
                let name = self.name();
                let number = self.number(1);
                write!(self.out, "let {name} = await api.get({number})").unwrap();
                self.numbers.push(name);
            }
            12 => {
                let truth = self.truth(0);
                write!(self.out, "a = await api.ask({truth})").unwrap();
            }
            13 => self.out.push_str("s = await api.step()"),
            _ => self.out.push_str("n = if n < 4 { n + 1 } else { 0 }"),
        }
    }

    fn number(&mut self, depth: usize) -> String {
        match self.random.below(if depth > 0 { 5 } else { 3 }) {
            0 => self.random.below(5).to_string(),
            1 | 2 => self.random.pick(&self.numbers.clone()).clone(),
            3 => format!("({} % 4 + 1)", self.number(depth - 1)),
            _ => {
                let truth = self.truth(depth - 1);
                let (a, b) = (self.number(depth - 1), self.number(depth - 1));
                format!("(if {truth} {{ {a} }} else {{ {b} }})")
            }
        }
    }

    fn truth(&mut self, depth: usize) -> String {
        match self.random.below(if depth > 0 { 8 } else { 6 }) {
            0 => "a".into(),
            1 => "!b".into(),
            2 => "s is idle".into(),
            3 => "s is busy(_)".into(),
            4 => "(o == none)".into(),
            5 => {
                let op = *self.random.pick(&["<", ">=", "=="]);
                format!("({} {op} {})", self.number(0), self.random.below(5))
            }
            6 => format!("({} && {})", self.truth(depth - 1), self.truth(depth - 1)),
            _ => format!("({} || {})", self.truth(depth - 1), self.truth(depth - 1)),
        }
    }

    fn step(&mut self) -> String {
        match self.random.below(4) {
            0 => ".idle".into(),
            1 => format!(".busy({})", self.number(0)),
            2 => ".done(none)".into(),
            _ => format!(".done({})", self.number(0)),
        }
    }
}
