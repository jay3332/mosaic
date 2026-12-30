//! What is proved also holds in every run: each statement of `cases/` that the prover says is always true is checked in many random runs, with
//! the boxes that `mosaic_layout` computes.
//!
//! `MOSAIC_PROVE_RUNS` says how many runs each `spec` gets, and `MOSAIC_PROVE_FROM` where random numbers start.

#![allow(missing_docs)]

mod small;

use std::rc::Rc;

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Code, CompId, Const, Expr, ExprKind, Program};
use mosaic_prove::answer::Verdict;
use mosaic_prove::exec::{Ask, Leaf, Leaves};
use mosaic_prove::prove::{Prover, SpecAnswer};
use mosaic_prove::replay::{Example, Replay};
use mosaic_prove::scene::Names;
use mosaic_prove::text::widest;
use mosaic_solver::Rational;
use small::cases::{FILES, own_comps};

/// Random numbers, and strings that conditions ask for.
struct Dice(u64, Vec<String>);

impl Dice {
    fn below(&mut self, count: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) % count
    }

    fn one_in(&mut self, count: u64) -> bool {
        self.below(count) == 0
    }

    /// A length as they are in practice, sometimes with a fraction.
    fn length(&mut self) -> Rational {
        let most = [4, 30, 120, 400, 1000, 2100, 8000][self.below(7) as usize];
        let whole = Rational::from(self.below(most) as i64);
        if self.one_in(3) {
            whole + Rational::new(self.below(64) as i64, 64)
        } else {
            whole
        }
    }

    fn number(&mut self, whole: bool) -> Rational {
        let size = match self.below(6) {
            0 => Rational::ZERO,
            1 => Rational::ONE,
            2 => Rational::from(self.below(5) as i64),
            3 => Rational::new(self.below(1 << 20) as i64, 1 << 20),
            4 => Rational::from(self.below(200) as i64),
            _ => self.length(),
        };
        let size = if whole { size.floor() } else { size };
        if self.one_in(4) { -size } else { size }
    }

    fn text(&mut self) -> String {
        if !self.1.is_empty() && self.one_in(2) {
            let index = self.below(self.1.len() as u64) as usize;
            return self.1[index].clone();
        }
        let words = [
            "",
            "a",
            "word",
            "two words",
            "Save",
            "a\nb",
            "x\n\ny z",
            "99+",
            "  ",
            "long long long",
        ];
        words[self.below(words.len() as u64) as usize].into()
    }

    fn leaf(&mut self, ask: &Ask) -> Leaf {
        match ask {
            Ask::Truth => Leaf::Truth(self.one_in(2)),
            Ask::Case(count) => Leaf::Case(self.below(u64::from(*count)) as u32),
            Ask::Text => Leaf::Text(self.text()),
            Ask::Count => Leaf::Count([0, 1, 2, 3, 4, 7, 12][self.below(7) as usize]),
            Ask::Number { whole, range } => {
                let mut value = self.number(*whole);
                if let Some(lo) = &range.lo {
                    value = value.max(lo.clone());
                }
                if let Some(hi) = &range.hi {
                    value = value.min(hi.clone());
                }
                Leaf::Number(value)
            }
        }
    }

    /// How wide a string is without wrapping, and its widest part. `most` says how wide a part of it can be, if that is limited.
    fn widths(
        &mut self,
        text: &str,
        most: &dyn Fn(&str) -> Option<Rational>,
    ) -> (Rational, Rational) {
        let count = |text: &str| Rational::from(text.chars().count() as i64);
        let natural = match self.below(3) {
            0 => count(text) * Rational::from(8),
            _ => self.length(),
        };
        let limit = |width: Rational, parts: &mut dyn Iterator<Item = &str>| {
            let most: Option<Vec<_>> = parts.map(most).collect();
            match most {
                Some(all) => width.min(all.into_iter().max().unwrap_or(Rational::ZERO)),
                None => width,
            }
        };
        let natural = limit(natural, &mut text.lines());
        let is_word = text.bytes().all(|b| b.is_ascii_alphanumeric());
        let least = match self.below(3) {
            0 | 1 if is_word => natural.clone(),
            0 => Rational::ZERO,
            1 => natural.clone(),
            _ => self.length().min(natural.clone()),
        };
        let least = limit(least, &mut text.split_whitespace());
        let least = if is_word { natural.clone() } else { least };
        (natural, least)
    }
}

/// How wide a part of a text can be. Strings from outside can have any characters, so there is no limit if they are in it.
/// Except for `known`, which conditions name.
fn widest_part(
    text: &str,
    font: &str,
    leaves: &Leaves,
    known: &[String],
    part: &str,
) -> Option<Rational> {
    let from_outside = |leaf: &Leaf| match leaf {
        Leaf::Text(part) if known.contains(part) => false,
        Leaf::Text(part) => !part.is_empty() && text.contains(part.as_str()),
        _ => false,
    };
    if leaves.values().any(from_outside) {
        return None;
    }
    let size = font.rsplit(' ').nth(5)?.parse::<Rational>().ok()?;
    let widths = part.chars().map(|c| Some(widest(c)? * &size));
    let widths: Option<Vec<_>> = widths.collect();
    Some(
        widths?
            .into_iter()
            .fold(Rational::ZERO, |sum, one| sum + one),
    )
}

/// Runs a component with random values for everything that it and the statements ask for. `None` if they aren't possible or not allowed.
fn random_run<'p>(
    program: &'p Program,
    comp: CompId,
    givens: &[Code],
    proved: &[&Code],
    names: &Rc<Names>,
    fixed: &Leaves,
    dice: &mut Dice,
) -> Option<Replay<'p>> {
    let mut example = Example {
        leaves: fixed.clone(),
        ..Example::default()
    };
    let size = |dice: &mut Dice| dice.length().min(Rational::from(16384));
    example.window = [size(dice), size(dice)];
    example.given = if dice.one_in(3) {
        [size(dice), size(dice)]
    } else {
        example.window.clone()
    };
    for theme in &program.themes {
        let is_it = Leaf::Truth(dice.one_in(2));
        example
            .leaves
            .insert(format!("theme {}", theme.name), is_it);
    }
    loop {
        let mut run = Replay::new(program, comp, example.clone(), None, names).ok()?;
        let mut is_allowed = true;
        for given in givens {
            is_allowed &= run.holds(given, &Rational::ZERO, true).ok()?;
        }
        for statement in proved {
            // Only for what it asks.
            run.holds(statement, &Rational::ZERO, false).ok();
        }
        let mut is_complete = true;
        for (path, ask) in run.asked() {
            if !example.leaves.contains_key(path) {
                example.leaves.insert(path.clone(), dice.leaf(ask));
                is_complete = false;
            }
        }
        let known = dice.1.clone();
        for id in run.measured() {
            example.widths.entry(id).or_insert_with_key(|id| {
                is_complete = false;
                dice.widths(&id.0, &|part| {
                    widest_part(&id.0, &id.1, &example.leaves, &known, part)
                })
            });
        }
        if is_complete {
            return is_allowed.then_some(run);
        }
    }
}

/// The strings in conditions, if one of them says that something is equal to one.
fn strings_in(givens: &[Code], statements: &[Code]) -> Vec<String> {
    #[derive(Default)]
    struct Strings(Vec<String>);
    impl Visitor for Strings {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Const(Const::Str(text)) = &e.kind {
                self.0.push(text.to_string());
            }
            read::walk_expr(self, e);
        }
    }
    let mut strings = Strings::default();
    for code in givens {
        strings.expr(&code.expr);
    }
    if !strings.0.is_empty() {
        for code in statements {
            strings.expr(&code.expr);
        }
    }
    strings.0
}

fn from_env(name: &str, otherwise: u64) -> u64 {
    let value = std::env::var(name).ok();
    value.map_or(otherwise, |v| v.parse().expect("a number"))
}

/// They are proved because nothing changes the state. The runs here start in any state.
const OF_STATES: [&str; 2] = ["!open", "count < 100"];

/// What was looked at.
#[derive(Default)]
struct Tally {
    statements: usize,
    checks: u64,
    tried: u64,
    rare: Vec<String>,
}

impl Tally {
    /// Checks everything that is proved about these components.
    fn look_at(&mut self, file: &str, source: &str, program: &Program, comps: &[CompId]) {
        let runs = from_env("MOSAIC_PROVE_RUNS", 150);
        let from = from_env("MOSAIC_PROVE_FROM", 1);
        let prover = Prover::new(program);
        let names = Rc::new(Names::new(program));
        for &comp in comps {
            let name = program.comps[comp].name;
            for (index, spec) in program.comps[comp].specs.iter().enumerate() {
                let SpecAnswer::Answers(answers) = prover.spec(comp, index) else {
                    continue;
                };
                let proved = answers.iter().zip(&spec.asserts);
                let proved = proved.filter(|(a, _)| matches!(a.verdict, Verdict::Proved(_)));
                let proved = proved.map(|(_, code)| code);
                let is_of_states = |code: &&Code| {
                    let span = code.expr.span;
                    let statement = &source[span.start as usize..span.end as usize];
                    file == "states" && OF_STATES.contains(&statement)
                };
                let proved: Vec<&Code> = proved.filter(|code| !is_of_states(code)).collect();
                if proved.is_empty() {
                    continue;
                }
                self.statements += proved.len();
                let seed = (from * 0x9e37_79b9_7f4a_7c15) ^ comp.0 as u64 ^ 0x5bd1_e995;
                let mut dice = Dice(seed, strings_in(&spec.givens, &spec.asserts));
                // Few random runs would meet `action == "Play"`.
                let fixed = prover.case(comp, &spec.givens, 1).machine.stated;
                let mut done = 0;
                for _ in 0..runs * 20 {
                    self.tried += 1;
                    let run = random_run(
                        program,
                        comp,
                        &spec.givens,
                        &proved,
                        &names,
                        &fixed,
                        &mut dice,
                    );
                    let Some(mut run) = run else { continue };
                    for code in &proved {
                        // What the model doesn't follow in a run, it doesn't follow in a proof either.
                        match run.holds(code, &Rational::new(1, 16), false) {
                            Ok(true) => self.checks += 1,
                            other => {
                                let span = code.expr.span;
                                let statement = &source[span.start as usize..span.end as usize];
                                panic!(
                                    "{file}.{name}: {statement}\nis proved, but {other:?} in\n{:#?}\n{:#?}",
                                    run.example, run.boxes
                                );
                            }
                        }
                    }
                    done += 1;
                    if done == runs {
                        break;
                    }
                }
                if done < runs / 4 {
                    self.rare.push(format!(
                        "{file}.{name}: only {done} runs meet its conditions"
                    ));
                }
            }
        }
    }

    fn done(self) {
        let Self {
            statements,
            checks,
            tried,
            rare,
        } = self;
        println!("{statements} proved statements, {checks} checks, {tried} runs tried");
        assert!(rare.is_empty(), "{}", rare.join("\n"));
    }
}

#[test]
fn what_is_proved_holds_in_random_runs() {
    let mut tally = Tally::default();
    for (file, source) in FILES {
        let program = small::compile(source);
        tally.look_at(file, source, &program, &own_comps(&program));
    }
    tally.done();
}

/// The small language of the other cases has no `layout`, so these are compiled with the real library.
#[cfg(feature = "check")]
#[test]
fn what_is_proved_about_layouts_holds_in_random_runs() {
    use mosaic_check::Project;
    use mosaic_ir::mono::{MonoOptions, mono_with};
    let (file, source) = ("layouts.mos", include_str!("honest/layouts.mos"));
    let project = Project::single(file, source);
    let checked = mosaic_check::check(&project);
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).expect("a program that ends");
    let is_own = |comp: &CompId| {
        let comp = &program.comps[*comp];
        project.sources().file(comp.span.file).path == file && !comp.specs.is_empty()
    };
    let comps: Vec<_> = program.comps.iter_enumerated().map(|(id, _)| id).collect();
    let own: Vec<_> = comps.into_iter().filter(is_own).collect();
    let mut tally = Tally::default();
    tally.look_at(file, source, &program, &own);
    assert!(tally.statements > 15, "only {}", tally.statements);
    tally.done();
}
