//! Functions that only look at a list get a part of one without a copy. Here random functions read lists, hand them and their parts on, keep them and
//! change them, and do the same as in the interpreter. `MOSAIC_PROGRAMS` and `MOSAIC_SEED` ask for others.

mod common;

use std::fmt::Write;
use std::rc::Rc;

use common::interp::expected;
use common::{End, Ran, difference, keep_source, run, setting, ways};
use mosaic_base::SourceMap;
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncId, Optimize, Program};

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }
    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

/// Types of items: with and without owners, small and large.
const ITEMS: [&str; 5] = ["int", "string", "float", "Note", "List<int>"];
const CASES: usize = 8;

/// A number for an item in `x`.
fn score(item: usize, x: &str) -> String {
    match item {
        0 => format!("{x} % 100"),
        1 => format!("{x}.count"),
        2 => format!("(if {x} > 2.0 {{ 3 }} else {{ 1 }})"),
        3 => format!("({x}.n + {x}.name.count)"),
        _ => format!("{x}.count"),
    }
}

fn value(rng: &mut Rng, item: usize) -> String {
    let n = rng.below(9);
    match item {
        0 => n.to_string(),
        1 => format!("\"{}$start\"", "abcdefghij".split_at(n).0),
        2 => format!("{n}.5"),
        3 => format!("Note({n}, name: \"n$start\")"),
        _ => format!("[{}]", vec!["start"; n % 4].join(", ")),
    }
}

/// A list literal, which nobody can work out before the program runs.
fn list(rng: &mut Rng, item: usize) -> String {
    let count = rng.below(7);
    let items: Vec<String> = (0..count).map(|_| value(rng, item)).collect();
    format!("[{}]", items.join(", "))
}

/// What a function has: its lists, and whether they can change.
struct Func {
    item: usize,
    /// It has a second list.
    has_other: bool,
    /// It changes a third one.
    changes: bool,
}

struct Body<'a> {
    rng: &'a mut Rng,
    funcs: &'a [Func],
    /// The function that this is, if it can call itself.
    own: Option<usize>,
    item: usize,
    /// Lists that can be read here.
    lists: Vec<String>,
    /// A list that changes.
    into: Option<String>,
    names: usize,
    text: String,
}

impl Body<'_> {
    fn name(&mut self, of: &str) -> String {
        self.names += 1;
        format!("{of}{}", self.names)
    }

    fn number(&mut self) -> String {
        match self.rng.below(5) {
            0 => "n".to_owned(),
            1 => format!("n - {}", 1 + self.rng.below(3)),
            2 => format!("n + {}", 1 + self.rng.below(2)),
            _ => self.rng.below(5).to_string(),
        }
    }

    fn whole(&mut self) -> String {
        let at = self.rng.below(self.lists.len());
        self.lists[at].clone()
    }

    /// A list or a part of one.
    fn list(&mut self) -> String {
        let mut text = self.whole();
        while self.rng.chance(45) {
            let (a, b) = (self.number(), self.number());
            text += &match self.rng.below(4) {
                0 => format!(".take({a})"),
                1 => format!(".drop({a})"),
                2 => format!(".slice({a}, {b})"),
                _ => format!(".slice({a})"),
            };
        }
        text
    }

    fn line(&mut self, text: &str) {
        _ = writeln!(self.text, "  {text}");
    }

    /// A call of a function with lists of the same type, as a number.
    fn call(&mut self) -> Option<String> {
        let mut able: Vec<usize> = (0..self.funcs.len())
            .filter(|f| self.funcs[*f].item == self.item)
            .filter(|f| !self.funcs[*f].changes || self.into.is_some())
            .collect();
        able.extend(self.own);
        if able.is_empty() {
            return None;
        }
        let func = self.rng.pick(&able);
        let of = if Some(func) == self.own {
            Func {
                item: self.item,
                has_other: self.lists.iter().any(|list| list == "ys"),
                changes: self.into.is_some(),
            }
        } else {
            let Func {
                item,
                has_other,
                changes,
            } = self.funcs[func];
            Func {
                item,
                has_other,
                changes,
            }
        };
        let n = if Some(func) == self.own {
            "n - 1".to_owned()
        } else {
            self.rng.below(4).to_string()
        };
        let mut args = vec![self.list(), n];
        if of.has_other {
            args.push(format!("ys: {}", self.list()));
        }
        if of.changes {
            let into = self.into.clone().expect("only then");
            args.push(format!("into: &{into}"));
        }
        let call = format!("read{func}({})", args.join(", "));
        Some(call)
    }

    fn stmt(&mut self) {
        let item = self.item;
        match self.rng.below(12) {
            0 | 1 => {
                let (list, x) = (self.list(), self.name("x"));
                let score = score(item, &x);
                self.line(&format!("for {x} in {list} {{ sum += {score} }}"));
            }
            2 => {
                let (list, x, at) = (self.whole(), self.name("x"), self.number());
                let score = score(item, &x);
                self.line(&format!(
                    "if let {x} = {list}.get({at}) {{ sum += {score} }}"
                ));
            }
            3 => {
                let (list, i) = (self.whole(), self.name("i"));
                let score = score(item, &format!("{list}[{i}]"));
                self.line(&format!(
                    "for {i} in 0..<{list}.count {{ sum += {score} * {i} }}"
                ));
            }
            4 | 5 => {
                let (part, name) = (self.list(), self.name("part"));
                self.line(&format!("let {name} = {part}"));
                self.line(&format!("sum += {name}.count"));
                self.lists.push(name);
            }
            6 | 7 | 8 => {
                if let Some(call) = self.call() {
                    if call.starts_with(&format!("read{}(", self.own.unwrap_or(99))) {
                        self.line(&format!("if n > 0 {{ sum += {call} }}"));
                    } else {
                        self.line(&format!("sum += {call}"));
                    }
                }
            }
            9 => {
                let (list, name) = (self.list(), self.name("own"));
                let value = value(self.rng, item);
                self.line(&format!("var {name}: List<{}> = {list}", ITEMS[item]));
                self.line(&format!("{name}.push({value})"));
                self.line(&format!("sum += {name}.count"));
                self.lists.push(name);
            }
            10 => match self.into.clone() {
                Some(into) => {
                    let value = value(self.rng, item);
                    let line = match self.rng.below(3) {
                        0 => format!("if {into}.count < 20 {{ {into}.push({value}) }}"),
                        1 => format!("if {into}.count > 0 {{ {into}[0] = {value} }}"),
                        _ => format!("if {into}.count > 3 {{ {into} = {into}.drop(1) }}"),
                    };
                    self.line(&line);
                }
                None => {
                    let (list, at) = (self.whole(), self.number());
                    let score = score(item, &format!("{list}[{at}]"));
                    self.line(&format!("if {list}.count > 4 {{ sum += {score} }}"));
                }
            },
            _ => {
                // A function value has the list with it.
                let (list, f) = (self.whole(), self.name("f"));
                self.line(&format!("let {f} = (i: int) => {list}.count * i"));
                self.line(&format!("sum += {f}(n) % 7"));
            }
        }
    }
}

fn source(seed: u64) -> String {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    for _ in 0..4 {
        rng.below(2);
    }
    let mut text =
        "struct Note { n: int, name: string }\nstruct Held { small: int[4], all: List<int> }\n"
            .to_owned();
    let mut funcs: Vec<Func> = Vec::new();
    // Few types, so that they call each other.
    let types = [rng.below(ITEMS.len()), rng.below(ITEMS.len())];
    for i in 0..8 {
        let func = Func {
            item: rng.pick(&types),
            has_other: rng.chance(35),
            changes: rng.chance(30),
        };
        let mut lists = vec!["xs".to_owned()];
        let mut params = format!("xs: List<{0}>, n: int", ITEMS[func.item]);
        if func.has_other {
            _ = write!(params, ", ys: List<{}>", ITEMS[func.item]);
            lists.push("ys".to_owned());
        }
        if func.changes {
            _ = write!(params, ", mutating into: List<{}>", ITEMS[func.item]);
        }
        let mut body = Body {
            rng: &mut rng,
            funcs: &funcs,
            own: Some(i),
            item: func.item,
            lists,
            into: func.changes.then(|| "into".to_owned()),
            names: 0,
            text: "  let start = n + 1\n  var sum = start\n".to_owned(),
        };
        if body.rng.chance(12) {
            body.line("defer { print(\"end of $n with ${xs.count}\") }");
        }
        for _ in 0..2 + body.rng.below(5) {
            body.stmt();
        }
        let body = body.text;
        _ = writeln!(
            text,
            "func read{i}({params}) -> int {{\n{body}  return sum % 1000\n}}"
        );
        funcs.push(func);
    }
    for case in 0..CASES {
        let item = rng.pick(&types);
        let mut body = Body {
            funcs: &funcs,
            own: None,
            item,
            lists: vec!["all".to_owned(), "some".to_owned()],
            into: Some("some".to_owned()),
            names: 0,
            text: String::new(),
            rng: &mut rng,
        };
        let (all, some) = (list(body.rng, item), list(body.rng, item));
        body.line(&format!("let start = {case}"));
        body.line(&format!("let n = start % 3\n  var sum = 0\n  var all: List<{0}> = {all}\n  var some: List<{0}> = {some}", ITEMS[item]));
        if item == 0 {
            body.line("let held = Held([n, 2, 3, start], all: all.drop(1))");
            body.lists
                .extend(["held.small".to_owned(), "held.all".to_owned()]);
        }
        for _ in 0..3 + body.rng.below(4) {
            body.stmt();
        }
        if body.rng.chance(50) {
            let value = value(body.rng, item);
            body.line(&format!("all.push({value})"));
        }
        for _ in 0..2 {
            body.stmt();
        }
        let score = score(item, "x");
        body.line(&format!("return \"$sum ${{some.map(x => {score}).fold(0, (a, b) => (a * 3 + b) % 1000)}} ${{all.count}}\""));
        _ = writeln!(
            text,
            "export func case{case}() -> string {{\n{}}}",
            body.text
        );
    }
    text
}

fn checked(source: &str) -> Program {
    let project = Project::single("lent.mos", source);
    let checked = mosaic_check::check(&project);
    let errors: Vec<_> = (checked.diagnostics.iter())
        .filter(|d| d.is_error())
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert!(checked.is_ok(), "{errors:#?}\n{}", keep_source(source));
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    mono_with(checked.program, &options).expect("no endless types")
}

#[test]
fn functions_that_get_parts() {
    let count = setting("MOSAIC_PROGRAMS", 12);
    let start = setting("MOSAIC_SEED", 1) as u64;
    let (mut done, mut stopped) = (0, 0);
    for seed in start..start + count as u64 {
        let text = source(seed);
        let program = checked(&text);
        // Every second one as it is, because `opt` puts short functions into their callers.
        let program = if seed % 2 == 0 {
            program
        } else {
            let options = OptOptions::release(Optimize::Size);
            opt(
                program,
                &OptOptions {
                    keep_unused: true,
                    ..options
                },
            )
        };
        let program = Rc::new(program);
        let funcs: Vec<FuncId> = (0..CASES)
            .map(|i| {
                let mut all = program.funcs.iter_enumerated();
                let found = all.find(|(_, f)| f.name.as_str() == format!("case{i}"));
                found.expect("a function").0
            })
            .collect();
        let right: Vec<Option<Ran>> = expected(&program, &funcs);
        for way in ways(2) {
            let ran = run(&program, &SourceMap::default(), &funcs, &way).unwrap_or_else(|e| {
                panic!("{}: seed {seed}: {e}\n{}", way.name, keep_source(&text))
            });
            for (i, (ran, right)) in ran.into_iter().zip(&right).enumerate() {
                let Some(right) = right else { continue };
                let ran = ran.comparable();
                assert!(
                    ran == *right,
                    "{}: seed {seed}, case {i}: {}\n{}",
                    way.name,
                    keep_source(&text),
                    difference(&ran, right)
                );
                done += 1;
                stopped += usize::from(matches!(right.end, End::Stop { .. }));
            }
        }
    }
    println!("{done} calls, {stopped} of them stopped");
    assert!(done > 0);
}
