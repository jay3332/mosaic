//! Random functions, as source, that a graphics card can run: what they do in which order, and where they stop.

use std::fmt::Write;

use mosaic_ir::Program;
use mosaic_shader::MOST_ROUNDS;

use super::{Case, Rng, compile, setting, with_arguments};

/// What all functions can use. `take` and `put` change their value in the middle of whatever calls them.
const COMMON: &str = "struct Box {
  a: int
  b: uint8
  c: bool
  xs: List<int>

  mutating func take(x: int) -> int {
    a = a.wrapping_add(x)
    c = !c
    return a >> 1
  }
  mutating func put(x: uint8) { b = x }
}
enum Way { case left  case right  case around }
const table: List<int> = [3, -1, 2147483647, 0]
const no_byte: uint8 = 0
const one: uint8 = 1
const full: uint8 = 255
const no_bits: uint32 = 0
const bit: uint32 = 1
const bits: uint32 = 4294967295
const half: float32 = 0.5
const least: float32 = -3.25
const nothing: float32 = 0.0
const whole: float32 = 1.0
const nan: float32 = nothing / nothing

func helper(a: int, b: int) -> int {
  if b > 1000 { return a - b }
  var t = a
  for i in 0..<(b & 3) { t += i }
  return t
}
func way(a: int) -> Way = if a < 0 { .left } else if a % 3 == 0 { .around } else { .right }
";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Int,
    Small,
    Bits,
    Bool,
    Float,
}

struct Gen {
    rng: Rng,
    /// Whether to compute with `float32`. If not, functions only compare such numbers and choose between them.
    computes: bool,
    /// Constant names in scope, all `int`.
    lets: Vec<String>,
    names: usize,
    loops: usize,
    out: String,
}

/// Functions made from a seed, with arguments. All compare numbers of the type `float32` and choose between them, NaN too. With `computes` they
/// also add and multiply them, which is only exact in some languages.
pub fn random_cases(seed: u64, count: usize, computes: bool) -> (Program, Vec<Case>) {
    let mut g = Gen {
        rng: Rng::new(seed),
        computes,
        lets: Vec::new(),
        names: 0,
        loops: 0,
        out: COMMON.into(),
    };
    let names: Vec<_> = (0..count).map(|i| format!("small_random{i}")).collect();
    for name in &names {
        g.function(name);
    }
    if let Ok(to) = std::env::var("MOSAIC_WRITE") {
        std::fs::write(format!("{to}/random.mos"), &g.out).expect("a folder");
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    with_arguments(compile(&g.out), &names, MOST_ROUNDS)
}

/// The seeds that a test runs: `MOSAIC_SEEDS` of them, from `MOSAIC_SEED` on.
pub fn seeds() -> std::ops::Range<u64> {
    let first = setting("MOSAIC_SEED", 1) as u64;
    first..first + setting("MOSAIC_SEEDS", 1) as u64
}

impl Gen {
    fn function(&mut self, name: &str) {
        self.lets.clear();
        // Some give everything back that short branches or products change, so that nothing wrong is lost.
        let gives_all = self.rng.below(3) == 0;
        let result = self.rng.pick(&[
            Kind::Int,
            Kind::Int,
            Kind::Bits,
            Kind::Small,
            Kind::Bool,
            Kind::Bool,
            Kind::Float,
        ]);
        writeln!(
            self.out,
            "export func {name}(a: int, b: int, q: uint8, d: bool, u: uint32, e: (float32, float32)) -> {} {{",
            match result {
                _ if gives_all => "int",
                Kind::Int => "int",
                Kind::Small => "uint8",
                Kind::Bits => "uint32",
                Kind::Bool => "bool",
                Kind::Float => "float32",
            }
        )
        .unwrap();
        self.out += "  var x = a\n  var y = b >> 16\n  var k = q\n  var w = u\n  var z = e.0\n";
        self.out += "  var s = Box(a: b & 255, b: q, c: d, xs: [a, 2, b])\n";
        for _ in 0..2 + self.rng.below(5) {
            self.statement(2, 1);
        }
        if gives_all {
            match self.rng.below(2) {
                0 => self.short(1),
                _ => self.products(1),
            }
            self.out += "  return (y.wrapping_mul(4) ^ x).wrapping_add(s.a)\n}\n";
            return;
        }
        let value = self.value(result, 3);
        writeln!(self.out, "  return {value}\n}}").unwrap();
    }

    fn line(&mut self, indent: usize, text: &str) {
        writeln!(self.out, "{}{text}", "  ".repeat(indent)).unwrap();
    }

    fn block(&mut self, depth: u32, indent: usize) {
        let lets = self.lets.len();
        for _ in 0..1 + self.rng.below(3) {
            self.statement(depth, indent);
        }
        self.lets.truncate(lets);
    }

    /// Gives a whole number a value from others without a check, so compilers can join it with what is around it.
    fn wrapping(&mut self, indent: usize) {
        let [to, from, other] = [(); 3].map(|()| self.rng.pick(&["x", "y", "s.a"]));
        let number = self.rng.pick(&["1", "3", "5", "8"]);
        let value = match self.rng.below(7) {
            0..=2 => format!("{from}.wrapping_add({other})"),
            3 => format!("{from}.wrapping_add({number})"),
            4 => format!("{from} ^ {other}"),
            5 => format!("{from} & 255"),
            _ => format!("{from} >> 2"),
        };
        self.line(indent, &format!("{to} = {value}"));
    }

    /// Products of numbers that are products and sums themselves, often with an even constant, and sums of products with a common factor. NVIDIA's
    /// compiler for Vulkan took some of them for 0.
    fn products(&mut self, indent: usize) {
        for _ in 0..5 {
            let to = self.rng.pick(&["x", "y", "s.a"]);
            // The first two are as they came from outside.
            let [a, b, c] = [(); 3].map(|()| self.rng.pick(&["a", "b", "x", "x", "y", "s.a"]));
            let even = self.rng.pick(&["8", "64", "256", "65536"]);
            let value = match self.rng.below(8) {
                0 | 1 => format!("{a}.wrapping_mul({b}).wrapping_add({even})"),
                2 => format!("{a}.wrapping_mul(5).wrapping_add({even})"),
                3 | 4 => format!("{a}.wrapping_mul({b}).wrapping_add({c})"),
                5 => format!("({a}.wrapping_mul({b}) & 255).wrapping_add({c})"),
                _ => {
                    let sum =
                        format!("{a}.wrapping_mul({b}).wrapping_add({a}.wrapping_mul({even}))");
                    format!("({sum} & 255).wrapping_add({c})")
                }
            };
            self.line(indent, &format!("{to} = {value}"));
        }
    }

    /// Short branches whose values come from each other, sometimes two that ask the same, or one that leaves a loop. NVIDIA's compiler for
    /// Vulkan mixed up what was before them and what is after.
    fn short(&mut self, indent: usize) {
        let condition = self.rng.pick(&["d", "!d", "k > 99", "a < b", "s.c"]);
        for _ in 0..1 + self.rng.below(2) {
            self.line(indent, &format!("if {condition} {{"));
            for _ in 0..1 + self.rng.below(3) {
                self.wrapping(indent + 1);
            }
            if self.loops > 0 && self.rng.below(4) == 0 {
                self.line(indent + 1, "break");
            } else if self.rng.below(3) == 0 {
                self.line(indent, "} else {");
                self.wrapping(indent + 1);
            }
            self.line(indent, "}");
            if self.rng.below(2) == 0 {
                self.wrapping(indent);
            }
        }
    }

    fn statement(&mut self, depth: u32, indent: usize) {
        let choice = self.rng.below(if depth == 0 { 9 } else { 19 });
        let text = match choice {
            0 => format!("x = {}", self.value(Kind::Int, 2)),
            1 => {
                let op = self.rng.pick(&["+=", "-=", "*=", "/=", "%="]);
                format!("y {op} {}", self.value(Kind::Int, 2))
            }
            2 => format!("k = {}", self.value(Kind::Small, 2)),
            3 => format!("w = {}", self.value(Kind::Bits, 2)),
            4 => format!("s.xs[{}] = {}", self.position(), self.value(Kind::Int, 2)),
            5 => format!("s.xs[{}] += {}", self.position(), self.value(Kind::Int, 1)),
            6 => format!("s.put({})", self.value(Kind::Small, 1)),
            7 => format!("z = {}", self.value(Kind::Float, 2)),
            8 => {
                let name = format!("n{}", self.names);
                self.names += 1;
                let text = format!("let {name} = {}", self.value(Kind::Int, 2));
                self.lets.push(name);
                text
            }
            9..=11 => {
                let condition = self.value(Kind::Bool, 2);
                self.line(indent, &format!("if {condition} {{"));
                // Compilers like to turn the condition around if there is only the other case.
                let is_empty = self.rng.below(4) == 0;
                if !is_empty {
                    self.block(depth - 1, indent + 1);
                }
                if is_empty || self.rng.below(2) == 0 {
                    self.line(indent, "} else {");
                    self.block(depth - 1, indent + 1);
                }
                "}".into()
            }
            12 | 13 => {
                let name = format!("i{}", self.names);
                self.names += 1;
                let range = match self.rng.below(4) {
                    0 => "s.xs".into(),
                    1 => format!("0..<{}", self.rng.below(4)),
                    2 => format!("-1..({} & 3)", self.value(Kind::Int, 1)),
                    _ => format!("({} & 7)..<6", self.value(Kind::Int, 1)),
                };
                self.line(indent, &format!("for {name} in {range} {{"));
                let lets = self.lets.len();
                self.lets.push(name);
                self.loops += 1;
                self.block(depth - 1, indent + 1);
                self.loops -= 1;
                self.lets.truncate(lets);
                "}".into()
            }
            15..=17 => {
                self.short(indent);
                return;
            }
            18 => {
                self.products(indent);
                return;
            }
            _ => {
                let condition = self.value(Kind::Bool, 2);
                let leave = if self.loops > 0 { self.rng.below(3) } else { 2 };
                let what = match leave {
                    0 => "break",
                    1 => "continue",
                    _ => "panic(\"enough\")",
                };
                format!("if {condition} && x > 7 {{ {what} }}")
            }
        };
        self.line(indent, &text);
    }

    /// Of three items, and sometimes not one of them.
    fn position(&mut self) -> String {
        if self.rng.below(2) == 0 {
            return self.rng.below(3).to_string();
        }
        let value = self.value(Kind::Int, 1);
        let mask = self.rng.pick(&[1, 2, 2, 3]);
        format!("{value} & {mask}")
    }

    fn value(&mut self, kind: Kind, depth: u32) -> String {
        if depth == 0 || self.rng.below(6) == 0 {
            return self.simple(kind);
        }
        let depth = depth - 1;
        let choice = self.rng.below(16);
        match kind {
            Kind::Int => match choice {
                0 | 1 => {
                    let op = self.rng.pick(&["+", "-", "*", "/", "%"]);
                    self.binary(Kind::Int, op, depth)
                }
                2 => {
                    let op = self.rng.pick(&["&", "|", "^"]);
                    self.binary(Kind::Int, op, depth)
                }
                3 => {
                    let op = self.rng.pick(&["<<", ">>"]);
                    let by = self.value(Kind::Int, depth);
                    format!("({} {op} ({by} & 31))", self.value(Kind::Int, depth))
                }
                4 => {
                    let name = self.rng.pick(&[
                        "wrapping_add",
                        "wrapping_mul",
                        "saturating_sub",
                        "helper",
                        "min",
                    ]);
                    let (a, b) = (self.value(Kind::Int, depth), self.value(Kind::Int, depth));
                    match name {
                        "helper" | "min" => format!("{name}({a}, {b})"),
                        _ => format!("({a}).{name}({b})"),
                    }
                }
                5 | 6 => format!("s.take({})", self.value(Kind::Int, depth)),
                7 => format!("s.xs[{}]", self.position()),
                8 => format!("int({})", self.value(Kind::Small, depth)),
                9 => format!(
                    "(if {} {{ {} }} else {{ {} }})",
                    self.value(Kind::Bool, depth),
                    self.value(Kind::Int, depth),
                    self.value(Kind::Int, depth)
                ),
                10 => format!(
                    "(match way({}) {{ case left => {}, case right if {} => {}, case _ => {} }})",
                    self.value(Kind::Int, depth),
                    self.value(Kind::Int, depth),
                    self.value(Kind::Bool, depth),
                    self.value(Kind::Int, depth),
                    self.value(Kind::Int, depth)
                )
                .replace(", case", "\n case"),
                11 => format!("table[{} & 3]", self.value(Kind::Int, depth)),
                12 | 13 => self.chosen(["0", "1", "7"], depth),
                _ => format!(
                    "(match {} {{ case 0.0..<1.0 => {}, case 1.0..1000.1 => {}, case -3.25 => {}, case _ => {} }})",
                    self.value(Kind::Float, depth),
                    self.value(Kind::Int, depth),
                    self.value(Kind::Int, depth),
                    self.value(Kind::Int, depth),
                    self.value(Kind::Int, depth)
                )
                .replace(", case", "\n case"),
            },
            Kind::Small => match choice {
                0..=2 => {
                    let op = self.rng.pick(&["+", "-", "*", "/", "%"]);
                    self.binary(kind, op, depth)
                }
                3..=6 => {
                    let op = self.rng.pick(&["&", "|", "^"]);
                    self.binary(kind, op, depth)
                }
                7 | 8 => format!("(!{})", self.value(kind, depth)),
                9 => self.chosen(["no_byte", "one", "full"], depth),
                _ => format!("uint8.clamped({})", self.value(Kind::Int, depth)),
            },
            Kind::Bits => match choice {
                0 | 1 => {
                    let op = self.rng.pick(&["+", "-", "*", "/", "%"]);
                    self.binary(kind, op, depth)
                }
                2..=5 => {
                    let op = self.rng.pick(&["&", "|", "^"]);
                    self.binary(kind, op, depth)
                }
                6 | 7 => format!("(!{})", self.value(kind, depth)),
                8 => self.chosen(["no_bits", "bit", "bits"], depth),
                _ => {
                    let op = self.rng.pick(&["<<", ">>"]);
                    let by = self.value(Kind::Int, depth);
                    format!("({} {op} ({by} & 31))", self.value(kind, depth))
                }
            },
            Kind::Bool => match choice {
                0..=5 => {
                    let op = self.rng.pick(&["<", "<=", ">", ">=", "==", "!="]);
                    let of = self.rng.pick(&[
                        Kind::Int,
                        Kind::Bits,
                        Kind::Small,
                        Kind::Float,
                        Kind::Float,
                        Kind::Float,
                    ]);
                    self.binary(of, op, depth)
                }
                6..=8 => {
                    let op = self.rng.pick(&["&&", "||", "==", "!="]);
                    self.binary(kind, op, depth)
                }
                9 | 10 => format!("(!{})", self.value(kind, depth)),
                11 | 12 => self.chosen(["false", "true", "d"], depth),
                13 => {
                    let op = self.rng.pick(&["<", "<=", ">", ">="]);
                    let of = self.rng.pick(&[Kind::Small, Kind::Float]);
                    format!(
                        "(({}, {}) {op} ({}, {}))",
                        self.value(Kind::Int, depth),
                        self.value(of, depth),
                        self.value(Kind::Int, depth),
                        self.value(of, depth)
                    )
                }
                14 => {
                    let what = self.rng.pick(&["is 0.0..1.0", "is 0.5", "!= 0.0"]);
                    format!("({} {what})", self.value(Kind::Float, depth))
                }
                _ => format!("(way({}) == .right)", self.value(Kind::Int, depth)),
            },
            Kind::Float => match choice {
                0..=4 if self.computes => {
                    let op = self.rng.pick(&["+", "-", "*", "%"]);
                    self.binary(kind, op, depth)
                }
                // Both are exact everywhere, and dividing by 0 leaves NaN.
                5 => format!("({} % {})", self.value(kind, depth), self.rng.pick(&["0.0", "half"])),
                6 => format!("(-{})", self.value(kind, depth)),
                7 => format!(
                    "float(({}).wrapping_add(0)).to_float32()",
                    self.value(Kind::Int, depth)
                ),
                0 | 1 | 8 => {
                    let name = self.rng.pick(&["min", "max"]);
                    format!("{name}({}, {})", self.value(kind, depth), self.value(kind, depth))
                }
                2 | 9 => format!("({}).clamp(least, half)", self.value(kind, depth)),
                3 | 10 => format!("({}).abs()", self.value(kind, depth)),
                4 | 11 => self.chosen(["nothing", "whole", "half"], depth),
                _ => format!(
                    "(if {} {{ {} }} else {{ {} }})",
                    self.value(Kind::Bool, depth),
                    self.value(kind, depth),
                    self.value(kind, depth)
                ),
            },
        }
    }

    /// A choice between two constants, which compilers like to compute without one.
    fn chosen(&mut self, constants: [&str; 3], depth: u32) -> String {
        let [first, second] = [(); 2].map(|()| self.rng.pick(&constants));
        let condition = self.value(Kind::Bool, depth);
        format!("(if {condition} {{ {first} }} else {{ {second} }})")
    }

    fn binary(&mut self, kind: Kind, op: &str, depth: u32) -> String {
        format!(
            "({} {op} {})",
            self.value(kind, depth),
            self.value(kind, depth)
        )
    }

    fn simple(&mut self, kind: Kind) -> String {
        if kind == Kind::Int && !self.lets.is_empty() && self.rng.below(3) == 0 {
            let i = self.rng.below(self.lets.len());
            return self.lets[i].clone();
        }
        self.rng
            .pick::<&str>(match kind {
                Kind::Int => &[
                    "x",
                    "x",
                    "y",
                    "y",
                    "s.a",
                    "a",
                    "b",
                    "0",
                    "1",
                    "-3",
                    "7",
                    "2147483647",
                ],
                Kind::Small => &["k", "k", "s.b", "q", "one", "full"],
                Kind::Bits => &["w", "w", "u", "bit", "bits"],
                Kind::Bool => &["d", "s.c", "true", "(x > y)"],
                Kind::Float => &["z", "z", "e.0", "e.1", "e.1", "half", "least", "nan"],
            })
            .into()
    }
}
