//! Random functions with short branches, in which the new value of one variable makes that of another.
//!
//! Compilers for graphics cards like to give each instruction of such a branch its condition instead of jumping over all of them. That of NVIDIA for
//! Vulkan (580.159.04) then takes new values for old ones: see `BARRIER` in `mosaic_spirv`. Other random functions hardly ever have this shape.

use std::fmt::Write;

use mosaic_ir::Program;
use mosaic_shader::MOST_ROUNDS;

use super::shader::{Case, Rng, compile, with_arguments};

struct Gen {
    rng: Rng,
    /// Whether the variables are numbers with a point. They never have more digits than fit, so no language rounds them in its own way.
    floats: bool,
    loops: usize,
    out: String,
}

/// So many functions, with arguments. `MOSAIC_WRITE` is a folder for their source.
pub fn branches(seed: u64, count: usize) -> (Program, Vec<Case>) {
    let mut g = Gen {
        rng: Rng::new(seed),
        floats: false,
        loops: 0,
        out: String::new(),
    };
    let names: Vec<_> = (0..count).map(|i| format!("branch{i}")).collect();
    for (i, name) in names.iter().enumerate() {
        g.floats = i % 2 == 1;
        g.function(name);
    }
    if let Ok(to) = std::env::var("MOSAIC_WRITE") {
        std::fs::write(format!("{to}/branches.mos"), &g.out).expect("a folder");
    }
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    with_arguments(compile(&g.out), &names, MOST_ROUNDS)
}

impl Gen {
    fn function(&mut self, name: &str) {
        let start = if self.floats {
            "float {
  var s = float(a & 31)
  var y = float((a >> 8) & 31)
  var z = float((a >> 16) & 31)
"
        } else {
            "int {
  var s = a & 65535
  var y = a >> 16
  var z = a ^ 7
"
        };
        write!(self.out, "export func {name}(a: int, d: bool) -> {start}").unwrap();
        // Most are as simple as can be.
        let depth = self.rng.pick(&[0, 0, 0, 1, 2]);
        self.branch("  ", depth);
        self.steps("  ", 1);
        let end = self.end();
        writeln!(self.out, "  return {end}\n}}").unwrap();
    }

    /// Something in which each variable counts.
    fn end(&self) -> &'static str {
        if self.floats {
            "(y * 4.0 - s) + z * 7.0"
        } else {
            "(y.wrapping_mul(4) ^ s).wrapping_add(z.wrapping_mul(7))"
        }
    }

    /// Up to three steps more than this.
    fn steps(&mut self, indent: &str, least: usize) {
        for _ in 0..least + self.rng.below(4) {
            let to = self.rng.pick(&["s", "s", "y", "z"]);
            let from = self.rng.pick(&["s", "s", "s", "y", "z"]);
            let other = self.rng.pick(&["s", "y", "z"]);
            let step = self.rng.pick(if self.floats {
                &["F + 3.0", "F + 0.5", "F * 0.5", "F * 3.0", "F + O", "F - O"]
            } else {
                &[
                    "F.wrapping_add(5)",
                    "F.wrapping_add(-3)",
                    "F >> 1",
                    "F & 3",
                    "F ^ O",
                    "F.wrapping_mul(3)",
                    "F.wrapping_add(O)",
                ]
            });
            let value = step.replace('F', from).replace('O', other);
            writeln!(self.out, "{indent}{to} = {value}").unwrap();
        }
    }

    /// A branch, or a loop with few rounds, in which there are others up to this depth.
    fn branch(&mut self, indent: &str, depth: usize) {
        let test = self
            .rng
            .pick(&["d", "!d", "(a & 32) != 0", "s < y", "d || y > z"]);
        let inside = format!("{indent}  ");
        let is_loop = self.rng.below(4) == 0;
        if is_loop {
            self.loops += 1;
            let rounds = self.rng.pick(&["a & 1", "a & 3", "2"]);
            writeln!(self.out, "{indent}for i{} in 0..<({rounds}) {{", self.loops).unwrap();
            let leave = self.rng.pick(&["break", "continue", "return s", ""]);
            if !leave.is_empty() {
                writeln!(self.out, "{inside}if {test} {{ {leave} }}").unwrap();
            }
        } else {
            writeln!(self.out, "{indent}if {test} {{").unwrap();
        }
        self.steps(&inside, 2);
        if depth > 0 {
            self.branch(&inside, depth - 1);
            self.steps(&inside, 0);
        }
        if !is_loop && self.rng.below(3) == 0 {
            writeln!(self.out, "{indent}}} else {{").unwrap();
            self.steps(&inside, 1);
        }
        writeln!(self.out, "{indent}}}").unwrap();
    }
}
