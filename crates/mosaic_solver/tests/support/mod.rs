//! Random problems, in a form that can be given to this solver, printed for others, and evaluated directly.
//!
//! Used by the tests and by `examples/fuzz.rs`.
#![allow(dead_code)]

use std::fmt::Write;

use mosaic_solver::{BoolVar, Formula, Rational, Solver, Sort, Term, Var};

/// SplitMix64.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ z >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    pub fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    pub fn between(&mut self, low: i64, high: i64) -> i64 {
        low + (self.next() % (high - low + 1) as u64) as i64
    }

    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

#[derive(Clone, Debug)]
pub enum Num {
    Const(Rational),
    Var(usize),
    Add(Box<Num>, Box<Num>),
    Sub(Box<Num>, Box<Num>),
    Scale(Rational, Box<Num>),
    Max(Vec<Num>),
    Min(Vec<Num>),
    Abs(Box<Num>),
    Clamp(Box<[Num; 3]>),
    Ite(Box<Prop>, Box<Num>, Box<Num>),
}

#[derive(Clone, Copy, Debug)]
pub enum Compare {
    Le,
    Lt,
    Ge,
    Gt,
    Eq,
    Ne,
}

#[derive(Clone, Debug)]
pub enum Prop {
    Const(bool),
    Bool(usize),
    Compare(Compare, Num, Num),
    Not(Box<Prop>),
    And(Vec<Prop>),
    Or(Vec<Prop>),
    Implies(Box<Prop>, Box<Prop>),
    Iff(Box<Prop>, Box<Prop>),
    Ite(Box<Prop>, Box<Prop>, Box<Prop>),
}

#[derive(Clone, Debug)]
pub struct Decl {
    pub int: bool,
    pub min: Option<Rational>,
    pub max: Option<Rational>,
}

#[derive(Clone, Debug)]
pub struct Problem {
    pub shape: &'static str,
    pub numbers: Vec<Decl>,
    pub bools: usize,
    pub facts: Vec<Prop>,
}

/// The same variables in a solver.
pub struct Names {
    pub numbers: Vec<Var>,
    pub bools: Vec<BoolVar>,
}

impl Problem {
    pub fn declare(&self, solver: &mut Solver) -> Names {
        let numbers = self.numbers.iter().enumerate().map(|(i, decl)| {
            let sort = if decl.int { Sort::Int } else { Sort::Real };
            solver.declare(sort, &format!("x{i}"), decl.min.clone(), decl.max.clone())
        });
        let numbers = numbers.collect();
        let bools = (0..self.bools)
            .map(|i| solver.boolean(&format!("p{i}")))
            .collect();
        Names { numbers, bools }
    }

    /// Declarations and facts as SMT-LIB, for solvers that read it.
    pub fn to_smtlib(&self, facts: &[Prop], out: &mut String) {
        for (i, decl) in self.numbers.iter().enumerate() {
            let sort = if decl.int { "Int" } else { "Real" };
            writeln!(out, "(declare-const x{i} {sort})").unwrap();
            for (bound, operator) in [(&decl.min, ">="), (&decl.max, "<=")] {
                if let Some(bound) = bound {
                    writeln!(
                        out,
                        "(assert ({operator} (to_real x{i}) {}))",
                        smt_number(bound)
                    )
                    .unwrap();
                }
            }
        }
        for i in 0..self.bools {
            writeln!(out, "(declare-const p{i} Bool)").unwrap();
        }
        for fact in facts {
            writeln!(out, "(assert {})", self.smt_prop(fact)).unwrap();
        }
    }

    pub fn smt_num(&self, num: &Num) -> String {
        let list = |name: &str, parts: &[Num]| {
            // Nested conditionals: SMT-LIB has no minimum or maximum.
            let mut parts = parts.iter().map(|part| self.smt_num(part));
            let first = parts.next().unwrap();
            parts.fold(first, |best, part| {
                format!("(ite ({name} {best} {part}) {best} {part})")
            })
        };
        match num {
            Num::Const(value) => smt_number(value),
            Num::Var(i) if self.numbers[*i].int => format!("(to_real x{i})"),
            Num::Var(i) => format!("x{i}"),
            Num::Add(a, b) => format!("(+ {} {})", self.smt_num(a), self.smt_num(b)),
            Num::Sub(a, b) => format!("(- {} {})", self.smt_num(a), self.smt_num(b)),
            Num::Scale(factor, a) => format!("(* {} {})", smt_number(factor), self.smt_num(a)),
            Num::Max(parts) => list(">=", parts),
            Num::Min(parts) => list("<=", parts),
            Num::Abs(a) => {
                let a = self.smt_num(a);
                format!("(ite (>= {a} 0.0) {a} (- {a}))")
            }
            Num::Clamp(parts) => {
                let [value, min, max] = &**parts;
                self.smt_num(&Num::Max(vec![
                    Num::Min(vec![value.clone(), max.clone()]),
                    min.clone(),
                ]))
            }
            Num::Ite(when, a, b) => {
                format!(
                    "(ite {} {} {})",
                    self.smt_prop(when),
                    self.smt_num(a),
                    self.smt_num(b)
                )
            }
        }
    }

    pub fn smt_prop(&self, prop: &Prop) -> String {
        let list = |name: &str, parts: &[Prop]| {
            let parts: Vec<String> = parts.iter().map(|part| self.smt_prop(part)).collect();
            match parts.len() {
                0 => (name == "and").to_string(),
                _ => format!("({name} {})", parts.join(" ")),
            }
        };
        match prop {
            Prop::Const(value) => value.to_string(),
            Prop::Bool(i) => format!("p{i}"),
            Prop::Compare(compare, a, b) => {
                let (a, b) = (self.smt_num(a), self.smt_num(b));
                match compare {
                    Compare::Le => format!("(<= {a} {b})"),
                    Compare::Lt => format!("(< {a} {b})"),
                    Compare::Ge => format!("(>= {a} {b})"),
                    Compare::Gt => format!("(> {a} {b})"),
                    Compare::Eq => format!("(= {a} {b})"),
                    Compare::Ne => format!("(not (= {a} {b}))"),
                }
            }
            Prop::Not(a) => format!("(not {})", self.smt_prop(a)),
            Prop::And(parts) => list("and", parts),
            Prop::Or(parts) => list("or", parts),
            Prop::Implies(a, b) => format!("(=> {} {})", self.smt_prop(a), self.smt_prop(b)),
            Prop::Iff(a, b) => format!("(= {} {})", self.smt_prop(a), self.smt_prop(b)),
            Prop::Ite(when, a, b) => {
                format!(
                    "(ite {} {} {})",
                    self.smt_prop(when),
                    self.smt_prop(a),
                    self.smt_prop(b)
                )
            }
        }
    }
}

fn smt_number(value: &Rational) -> String {
    let size = value.abs().to_string();
    let (num, den) = size.split_once('/').unwrap_or((&size, "1"));
    let size = if den == "1" {
        format!("{num}.0")
    } else {
        format!("(/ {num}.0 {den}.0)")
    };
    if value.is_negative() {
        format!("(- {size})")
    } else {
        size
    }
}

impl Names {
    pub fn num(&self, solver: &mut Solver, num: &Num) -> Term {
        let mut all = |parts: &[Num]| -> Vec<Term> {
            parts.iter().map(|part| self.num(solver, part)).collect()
        };
        match num {
            Num::Const(value) => value.into(),
            Num::Var(i) => self.numbers[*i].into(),
            Num::Add(a, b) => self.num(solver, a) + self.num(solver, b),
            Num::Sub(a, b) => self.num(solver, a) - self.num(solver, b),
            Num::Scale(factor, a) => self.num(solver, a) * factor,
            Num::Max(parts) => {
                let parts = all(parts);
                solver.max(parts)
            }
            Num::Min(parts) => {
                let parts = all(parts);
                solver.min(parts)
            }
            Num::Abs(a) => {
                let a = self.num(solver, a);
                solver.abs(a)
            }
            Num::Clamp(parts) => {
                let [value, min, max] = <[Term; 3]>::try_from(all(&**parts)).unwrap();
                solver.clamp(value, min, max)
            }
            Num::Ite(when, a, b) => {
                let when = self.prop(solver, when);
                let (a, b) = (self.num(solver, a), self.num(solver, b));
                solver.ite(when, a, b)
            }
        }
    }

    pub fn prop(&self, solver: &mut Solver, prop: &Prop) -> Formula {
        let mut all = |parts: &[Prop]| -> Vec<Formula> {
            parts.iter().map(|part| self.prop(solver, part)).collect()
        };
        match prop {
            Prop::Const(value) => Formula::Const(*value),
            Prop::Bool(i) => self.bools[*i].into(),
            Prop::Compare(compare, a, b) => {
                let (a, b) = (self.num(solver, a), self.num(solver, b));
                match compare {
                    Compare::Le => a.le(b),
                    Compare::Lt => a.lt(b),
                    Compare::Ge => a.ge(b),
                    Compare::Gt => a.gt(b),
                    Compare::Eq => a.eq(b),
                    Compare::Ne => a.ne(b),
                }
            }
            Prop::Not(a) => !self.prop(solver, a),
            Prop::And(parts) => Formula::and(all(parts)),
            Prop::Or(parts) => Formula::or(all(parts)),
            Prop::Implies(a, b) => {
                let (a, b) = (self.prop(solver, a), self.prop(solver, b));
                a.implies(b)
            }
            Prop::Iff(a, b) => {
                let (a, b) = (self.prop(solver, a), self.prop(solver, b));
                a.iff(b)
            }
            Prop::Ite(when, a, b) => {
                let when = self.prop(solver, when);
                let (a, b) = (self.prop(solver, a), self.prop(solver, b));
                when.ite(a, b)
            }
        }
    }
}

/// Values to evaluate a problem with, independently of the solver's models.
pub struct Values<'a> {
    pub numbers: &'a [Rational],
    pub bools: &'a [bool],
}

impl Values<'_> {
    pub fn num(&self, num: &Num) -> Rational {
        match num {
            Num::Const(value) => value.clone(),
            Num::Var(i) => self.numbers[*i].clone(),
            Num::Add(a, b) => self.num(a) + self.num(b),
            Num::Sub(a, b) => self.num(a) - self.num(b),
            Num::Scale(factor, a) => self.num(a) * factor,
            Num::Max(parts) => parts.iter().map(|part| self.num(part)).max().unwrap(),
            Num::Min(parts) => parts.iter().map(|part| self.num(part)).min().unwrap(),
            Num::Abs(a) => self.num(a).abs(),
            Num::Clamp(parts) => self
                .num(&parts[0])
                .min(self.num(&parts[2]))
                .max(self.num(&parts[1])),
            Num::Ite(when, a, b) => self.num(if self.prop(when) { a } else { b }),
        }
    }

    pub fn prop(&self, prop: &Prop) -> bool {
        match prop {
            Prop::Const(value) => *value,
            Prop::Bool(i) => self.bools[*i],
            Prop::Compare(compare, a, b) => {
                let (a, b) = (self.num(a), self.num(b));
                match compare {
                    Compare::Le => a <= b,
                    Compare::Lt => a < b,
                    Compare::Ge => a >= b,
                    Compare::Gt => a > b,
                    Compare::Eq => a == b,
                    Compare::Ne => a != b,
                }
            }
            Prop::Not(a) => !self.prop(a),
            Prop::And(parts) => parts.iter().all(|part| self.prop(part)),
            Prop::Or(parts) => parts.iter().any(|part| self.prop(part)),
            Prop::Implies(a, b) => !self.prop(a) || self.prop(b),
            Prop::Iff(a, b) => self.prop(a) == self.prop(b),
            Prop::Ite(when, a, b) => self.prop(if self.prop(when) { a } else { b }),
        }
    }
}

/// What kind of problem to make up.
pub struct Style {
    pub shape: &'static str,
    pub numbers: (i64, i64),
    pub bools: i64,
    pub facts: (i64, i64),
    /// Percentage of integer variables.
    pub ints: usize,
    /// Percentage of variables with declared bounds on each side.
    pub bounded: usize,
    pub coefficient: i64,
    pub constant: i64,
    /// Percentage of coefficients and constants that are fractions.
    pub fractions: usize,
    /// Variables per comparison.
    pub width: i64,
    /// Nesting of connectives.
    pub depth: usize,
    /// Percentage of terms that contain minimum, maximum, absolute value or conditional.
    pub extremes: usize,
    /// Percentage of comparisons that are equalities.
    pub equalities: usize,
}

const PLAIN: Style = Style {
    shape: "plain",
    numbers: (2, 4),
    bools: 1,
    facts: (2, 6),
    ints: 0,
    bounded: 20,
    coefficient: 3,
    constant: 6,
    fractions: 10,
    width: 3,
    depth: 2,
    extremes: 0,
    equalities: 15,
};

/// Every shape the fuzzer goes through.
pub const STYLES: &[Style] = &[
    PLAIN,
    Style {
        shape: "integers",
        ints: 100,
        bounded: 60,
        ..PLAIN
    },
    Style {
        shape: "unbounded-integers",
        ints: 100,
        bounded: 0,
        fractions: 0,
        depth: 1,
        ..PLAIN
    },
    Style {
        shape: "mixed",
        ints: 50,
        bounded: 40,
        ..PLAIN
    },
    Style {
        shape: "extremes",
        extremes: 45,
        depth: 1,
        ..PLAIN
    },
    Style {
        shape: "integer-extremes",
        ints: 80,
        bounded: 70,
        extremes: 40,
        depth: 1,
        ..PLAIN
    },
    Style {
        shape: "equations",
        numbers: (3, 7),
        facts: (3, 8),
        depth: 0,
        equalities: 75,
        ..PLAIN
    },
    Style {
        shape: "integer-equations",
        numbers: (3, 6),
        facts: (2, 5),
        ints: 100,
        bounded: 0,
        fractions: 0,
        coefficient: 6,
        constant: 10,
        depth: 0,
        equalities: 80,
        ..PLAIN
    },
    Style {
        shape: "polytope",
        numbers: (4, 9),
        facts: (10, 24),
        bounded: 30,
        depth: 0,
        equalities: 5,
        ..PLAIN
    },
    Style {
        // Many constraints through the same point: every pivot is degenerate.
        shape: "degenerate",
        numbers: (4, 8),
        facts: (10, 20),
        bounded: 0,
        constant: 0,
        depth: 0,
        equalities: 5,
        ..PLAIN
    },
    Style {
        shape: "large-numbers",
        coefficient: i64::MAX / 3,
        constant: i64::MAX / 2,
        ints: 20,
        bounded: 50,
        fractions: 40,
        ..PLAIN
    },
    Style {
        shape: "booleans",
        numbers: (2, 3),
        bools: 5,
        facts: (4, 10),
        width: 2,
        depth: 3,
        ..PLAIN
    },
    Style {
        shape: "differences",
        numbers: (4, 10),
        facts: (8, 24),
        coefficient: 1,
        width: 2,
        fractions: 0,
        depth: 1,
        ..PLAIN
    },
    Style {
        shape: "large-integers",
        numbers: (3, 8),
        facts: (6, 14),
        ints: 100,
        bounded: 80,
        coefficient: 9,
        constant: 60,
        fractions: 0,
        width: 4,
        depth: 1,
        ..PLAIN
    },
];

impl Style {
    pub fn problem(&self, random: &mut Random) -> Problem {
        let count = random.between(self.numbers.0, self.numbers.1) as usize;
        let numbers = (0..count)
            .map(|_| {
                let int = random.chance(self.ints);
                let mut bound = |low, high| {
                    let bounded = random.chance(self.bounded);
                    bounded.then(|| Rational::from(random.between(low, high)))
                };
                Decl {
                    int,
                    min: bound(-5, 1),
                    max: bound(0, 6),
                }
            })
            .collect();
        let mut problem = Problem {
            shape: self.shape,
            numbers,
            bools: random.between(0, self.bools) as usize,
            facts: Vec::new(),
        };
        for _ in 0..random.between(self.facts.0, self.facts.1) {
            let fact = self.prop(random, &problem, self.depth);
            problem.facts.push(fact);
        }
        problem
    }

    fn number(&self, random: &mut Random, limit: i64) -> Rational {
        // Mostly small numbers, even where large ones are allowed.
        let limit = if random.chance(30) {
            limit.min(8)
        } else {
            limit
        };
        let value = random.between(-limit, limit);
        if random.chance(self.fractions) {
            Rational::new(value, random.between(1, limit.clamp(4, 1 << 40)))
        } else {
            value.into()
        }
    }

    pub fn num(&self, random: &mut Random, problem: &Problem, depth: usize) -> Num {
        if depth > 0 && random.chance(self.extremes) {
            let mut part = || Box::new(self.num(random, problem, depth - 1));
            let (a, b, c) = (part(), part(), part());
            return match random.below(5) {
                0 => Num::Max(if random.chance(50) {
                    vec![*a, *b]
                } else {
                    vec![*a, *b, *c]
                }),
                1 => Num::Min(if random.chance(50) {
                    vec![*a, *b]
                } else {
                    vec![*a, *b, *c]
                }),
                2 => Num::Abs(a),
                3 => Num::Clamp(Box::new([*a, *b, *c])),
                _ => Num::Ite(Box::new(self.prop(random, problem, 0)), a, b),
            };
        }
        let mut sum = Num::Const(self.number(random, self.constant));
        for _ in 0..random.between(1, self.width) {
            let var = Num::Var(random.below(problem.numbers.len()));
            sum = match random.below(4) {
                0 => Num::Add(Box::new(sum), Box::new(var)),
                1 => Num::Sub(Box::new(sum), Box::new(var)),
                _ => {
                    let factor = self.number(random, self.coefficient);
                    Num::Add(Box::new(sum), Box::new(Num::Scale(factor, Box::new(var))))
                }
            };
        }
        sum
    }

    pub fn prop(&self, random: &mut Random, problem: &Problem, depth: usize) -> Prop {
        let mut part = |depth| Box::new(self.prop(random, problem, depth));
        if depth > 0 {
            let (a, b, c) = (part(depth - 1), part(depth - 1), part(depth - 1));
            return match random.below(10) {
                0 | 1 => Prop::And(vec![*a, *b, *c]),
                2..=4 => Prop::Or(vec![*a, *b, *c]),
                5 => Prop::Not(a),
                6 => Prop::Implies(a, b),
                7 => Prop::Iff(a, b),
                8 => Prop::Ite(a, b, c),
                _ => *a,
            };
        }
        if problem.bools > 0 && random.chance(25) {
            return Prop::Bool(random.below(problem.bools));
        }
        if random.chance(1) {
            return Prop::Const(random.chance(50));
        }
        let compare = if random.chance(self.equalities) {
            if random.chance(75) {
                Compare::Eq
            } else {
                Compare::Ne
            }
        } else {
            [Compare::Le, Compare::Lt, Compare::Ge, Compare::Gt][random.below(4)]
        };
        let left = self.num(random, problem, 2);
        let right = if random.chance(60) {
            Num::Const(self.number(random, self.constant))
        } else {
            self.num(random, problem, 1)
        };
        Prop::Compare(compare, left, right)
    }
}
