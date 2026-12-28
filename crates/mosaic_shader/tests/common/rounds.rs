//! Random functions that do little but loop, and count the rounds of their loops themselves.

use std::fmt::Write;

use mosaic_ir::Program;

use super::{Case, Rng, compile, with_arguments};

/// The limit for them. The first loop is one that nobody knows the number of, because where all loops together can't take too many, a shader doesn't
/// count any.
const MOST: u32 = 100;

/// Functions that others call, each with loops.
const HELPERS: usize = 6;

/// No loop takes more rounds than this in all, with the loops around it, so that the interpreter is done soon.
const MOST_IN_ALL: u32 = 2000;

const COMMON: &str = "const few: List<int> = [4, 1, 3]
struct Count {
  rounds: int
  x: int

  mutating func next(i: int) -> int {
    x = (x ^ i).wrapping_mul(1103515245).wrapping_add(12345)
    return (x >> 16) & 7
  }
";

struct Gen {
    rng: Rng,
    /// What a function gives where it ends early.
    result: &'static str,
    /// The functions with loops that it can call, by how many rounds they take at most.
    helpers: Vec<u32>,
    /// The loops around, by the names of their numbers.
    loops: Vec<String>,
    /// How often this place is reached at most.
    times: u32,
    /// How many rounds this function takes at most.
    rounds: u32,
    names: usize,
    out: String,
}

/// Functions made from a seed, with arguments. Each gives how many rounds there were.
pub fn random_loops(seed: u64, count: usize) -> (Program, Vec<Case>) {
    let mut g = Gen {
        rng: Rng::new(seed),
        result: "false",
        helpers: Vec::new(),
        loops: Vec::new(),
        times: 1,
        rounds: 0,
        names: 0,
        out: COMMON.into(),
    };
    for i in 0..HELPERS {
        writeln!(g.out, "  mutating func turns{i}(a: int) -> bool {{").unwrap();
        g.rounds = 0;
        g.block(2, 2);
        g.out += "    return x & 1 == 0\n  }\n";
        g.helpers.push(g.rounds);
    }
    g.out += "}\n";
    g.result = "s.rounds";
    let names: Vec<_> = (0..count).map(|i| format!("rounds{i}")).collect();
    for name in &names {
        writeln!(
            g.out,
            "export func {name}(a: int, b: uint8) -> int {{
  var s = Count(rounds: 0, x: a)
  for i in 0..<int(b & 3) {{ s.rounds += 1 }}"
        )
        .unwrap();
        g.block(3, 1);
        g.out += "  return s.rounds\n}\n";
    }
    // The methods of `Count` name its fields without it.
    let (helpers, functions) = g.out.split_once("\n}\n").expect("the end of `Count`");
    let source = format!("{}\n}}\n{functions}", helpers.replace("s.", ""));
    if let Ok(to) = std::env::var("MOSAIC_WRITE") {
        std::fs::write(format!("{to}/rounds.mos"), &source).expect("a folder");
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    with_arguments(compile(&source), &names, MOST)
}

impl Gen {
    fn line(&mut self, indent: usize, text: &str) {
        writeln!(self.out, "{}{text}", "  ".repeat(indent)).unwrap();
    }

    fn block(&mut self, depth: u32, indent: usize) {
        for _ in 0..1 + self.rng.below(3) {
            self.statement(depth, indent);
        }
    }

    fn number(&mut self) -> String {
        let around = self.loops.last().cloned().unwrap_or_else(|| "a".into());
        match self.rng.below(4) {
            0 => format!("s.next({around})"),
            1 => format!("(s.x & {})", self.rng.pick(&[1, 3, 15])),
            2 => format!("(s.rounds & {})", self.rng.pick(&[1, 3, 7])),
            _ => format!("({around} & 3)"),
        }
    }

    fn condition(&mut self) -> String {
        let number = self.number();
        let simple = format!(
            "{number} {} {}",
            self.rng.pick(&["==", "!=", "<", ">"]),
            self.rng.below(5)
        );
        let choice = self.rng.below(6);
        if choice > 1 || self.helpers.is_empty() {
            return simple;
        }
        let helper = self.rng.below(self.helpers.len());
        let all = self.times * self.helpers[helper];
        if all > MOST_IN_ALL {
            return simple;
        }
        self.rounds += all;
        let call = format!("s.turns{helper}({})", self.rng.below(9));
        match choice {
            0 => format!("{simple} {} {call}", self.rng.pick(&["&&", "||", "=="])),
            _ => call,
        }
    }

    fn statement(&mut self, depth: u32, indent: usize) {
        match self.rng.below(if depth == 0 { 3 } else { 9 }) {
            0 => {
                let number = self.number();
                self.line(indent, &format!("s.x = s.x ^ {number}"));
            }
            1 | 2 => {
                let mut ways = vec![format!("return {}", self.result)];
                if !self.loops.is_empty() {
                    ways.extend(["break".into(), "break".into(), "continue".into()]);
                }
                let (condition, way) = (self.condition(), self.rng.below(ways.len()));
                self.line(indent, &format!("if {condition} {{ {} }}", ways[way]));
            }
            3 | 4 => {
                let condition = self.condition();
                self.line(indent, &format!("if {condition} {{"));
                self.block(depth - 1, indent + 1);
                if self.rng.below(2) == 0 {
                    self.line(indent, "} else {");
                    self.block(depth - 1, indent + 1);
                }
                self.line(indent, "}");
            }
            _ => {
                let (range, most) = match self.rng.below(8) {
                    0 => ("few".into(), 3),
                    1 => (format!("0..<{}", self.number()), 15),
                    2 => (format!("-1..{}", self.number()), 17),
                    // From 1024 on, a loop is looked at in each round.
                    3 => {
                        let most = self.rng.pick(&[40, 1024, 1025]);
                        (format!("0..<{most}"), most)
                    }
                    _ => {
                        let most = self.rng.below(7) as u32;
                        (format!("0..<{most}"), most)
                    }
                };
                let around = self.times;
                if around * most > MOST_IN_ALL {
                    return;
                }
                self.times *= most;
                self.rounds += self.times;
                let name = format!("i{}", self.names);
                self.names += 1;
                self.line(indent, &format!("for {name} in {range} {{"));
                self.line(indent + 1, "s.rounds += 1");
                self.loops.push(name);
                self.block(depth - 1, indent + 1);
                self.loops.pop();
                self.line(indent, "}");
                self.times = around;
            }
        }
    }
}
