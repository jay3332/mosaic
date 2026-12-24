//! Times typical questions about layouts, one by one. Each takes stating the goal, the search, and checking the proof.
//!
//! `cargo run --release --example bench -- [part of a name] [question]`

use std::time::{Duration, Instant};

use mosaic_solver::{Formula, Outcome, Rational, Solver, Term, Var};

/// A row of children in a container, following the layout model of the language.
struct Row {
    solver: Solver,
    /// Inner width of the container.
    available: Term,
    natural: Vec<Var>,
    lefts: Vec<Term>,
    widths: Vec<Term>,
}

const GAP: i64 = 8;
const PADDING: i64 = 16;

fn container() -> (Solver, Term) {
    let mut solver = Solver::new();
    let total = solver.declare(
        mosaic_solver::Sort::Real,
        "width",
        Some(320.into()),
        Some(7680.into()),
    );
    (solver, total - 2 * PADDING)
}

impl Row {
    /// Places children one after another.
    fn place(
        mut solver: Solver,
        available: Term,
        natural: Vec<Var>,
        widths: Vec<Term>,
        named: bool,
    ) -> Self {
        let mut left = Term::from(PADDING);
        let mut lefts = Vec::new();
        for (i, width) in widths.iter().enumerate() {
            if named {
                // A variable per position, as when every value of the program becomes a variable.
                let position = solver.real(&format!("left{i}"));
                solver.assert(position.eq(&left));
                left = position.into();
            }
            lefts.push(left.clone());
            left = left + width + GAP;
        }
        Self {
            solver,
            available,
            natural,
            lefts,
            widths,
        }
    }

    fn right(&self, i: usize) -> Term {
        &self.lefts[i] + &self.widths[i]
    }

    /// Every child is inside of the container.
    fn contained(&self) -> Formula {
        let end = &self.available + PADDING;
        Formula::and(
            (0..self.widths.len())
                .flat_map(|i| [self.lefts[i].ge(PADDING), self.right(i).le(&end)]),
        )
    }

    /// No two children overlap.
    fn separate(&self) -> Formula {
        let pairs = (0..self.widths.len()).flat_map(|j| (0..j).map(move |i| (i, j)));
        Formula::and(
            pairs.map(|(i, j)| self.right(i).le(&self.lefts[j]) | self.right(j).le(&self.lefts[i])),
        )
    }

    /// Every child ends before the next one starts.
    fn ordered(&self) -> Formula {
        Formula::and((1..self.widths.len()).map(|i| self.right(i - 1).le(&self.lefts[i])))
    }
}

fn naturals(solver: &mut Solver, count: usize) -> Vec<Var> {
    let mut natural = |i| {
        solver.declare(
            mosaic_solver::Sort::Real,
            &format!("natural{i}"),
            Some(0.into()),
            None,
        )
    };
    (0..count).map(&mut natural).collect()
}

fn gaps(count: usize) -> i64 {
    GAP * (count as i64 - 1)
}

/// Children with natural widths that fit.
fn natural_row(count: usize, named: bool) -> Row {
    let (mut solver, available) = container();
    let natural = naturals(&mut solver, count);
    let sum: Term = natural.iter().sum();
    solver.assert_named("fits", (sum + gaps(count)).le(&available));
    let widths = natural.iter().map(Term::from).collect();
    Row::place(solver, available, natural, widths, named)
}

/// Natural widths and one spacer that takes the rest, or nothing if there is none.
fn spacer_row(count: usize) -> Row {
    let (mut solver, available) = container();
    let natural = naturals(&mut solver, count - 1);
    let sum: Term = natural.iter().sum();
    let free = &available - sum - gaps(count);
    let spacer = solver.max([free, Term::zero()]);
    let mut widths: Vec<Term> = natural.iter().map(Term::from).collect();
    widths.insert(1, spacer);
    Row::place(solver, available, natural, widths, true)
}

/// Fixed and flexible children, where the free space is shared by weight and widths are clamped by minimum and
/// maximum. Clamping changes what is left for the others, so shares are only known up to the sum.
fn clamped_row(count: usize) -> Row {
    let (mut solver, available) = container();
    let natural = naturals(&mut solver, count);
    let mut widths = Vec::new();
    for (i, natural) in natural.iter().enumerate() {
        widths.push(solver.clamp(*natural, 24 + i as i64, 200 + 10 * i as i64));
    }
    let sum: Term = widths.iter().sum();
    solver.assert_named("fits", (sum + gaps(count)).le(&available));
    Row::place(solver, available, natural, widths, true)
}

/// All children share the free space by weight.
fn filled_row(count: usize) -> Row {
    let (mut solver, available) = container();
    let free = solver.max([&available - gaps(count), Term::zero()]);
    let weights: Vec<i64> = (0..count as i64).map(|i| 1 + i % 3).collect();
    let total: i64 = weights.iter().sum();
    let widths = weights
        .iter()
        .map(|weight| &free * Rational::new(*weight, total))
        .collect();
    Row::place(solver, available, Vec::new(), widths, true)
}

/// Children that shrink when they don't fit: how much each one gives up is only known to be between nothing and what
/// it can spare, and exactly what is missing in total.
fn shrinking_row(count: usize) -> Row {
    let (mut solver, available) = container();
    let natural = naturals(&mut solver, count);
    let least: Vec<Var> = (0..count)
        .map(|i| solver.real(&format!("least{i}")))
        .collect();
    let used: Vec<Var> = (0..count)
        .map(|i| solver.real(&format!("used{i}")))
        .collect();
    let sum: Term = natural.iter().sum();
    let fits = (&sum + gaps(count)).le(&available);
    for i in 0..count {
        solver.assert(
            least[i].ge(0)
                & least[i].le(natural[i])
                & used[i].ge(least[i])
                & used[i].le(natural[i]),
        );
        solver.assert(fits.clone().implies(used[i].eq(natural[i])));
    }
    let total = used.iter().sum::<Term>() + gaps(count);
    solver.assert((!fits).implies(total.eq(&available)));
    let widths = used.iter().map(Term::from).collect();
    Row::place(solver, available, natural, widths, true)
}

/// A row that becomes a column when it is narrow.
fn responsive_row(count: usize) -> Row {
    let (mut solver, available) = container();
    let natural = naturals(&mut solver, count);
    let narrow = available.lt(600);
    let sum: Term = natural.iter().sum();
    solver.assert(&narrow | (sum + gaps(count)).le(&available));
    let widths: Vec<Term> = natural
        .iter()
        .map(|natural| solver.ite(narrow.clone(), &available, *natural))
        .collect();
    let mut row = Row::place(solver, available, natural, widths, true);
    for left in &mut row.lefts {
        *left = row.solver.ite(narrow.clone(), PADDING, &*left);
    }
    row
}

/// A question, and whether the answer has to be that it holds.
#[derive(Clone, Copy)]
enum Question {
    Contained(bool),
    Separate,
    Ordered,
    /// The narrowest container, and then the smallest children, that don't fit.
    Smallest,
}

impl Question {
    fn name(self) -> &'static str {
        match self {
            Self::Contained(true) => "contained",
            Self::Contained(false) => "not contained",
            Self::Separate => "pairs apart",
            Self::Ordered => "in order",
            Self::Smallest => "smallest misfit",
        }
    }

    fn ask(self, row: &mut Row) {
        let (goal, provable) = match self {
            Self::Contained(provable) => (row.contained(), provable),
            Self::Separate => (row.separate(), true),
            Self::Ordered => (row.ordered(), true),
            Self::Smallest => {
                let objectives = [row.available.clone(), row.natural.iter().sum()];
                let outcome = row.solver.prove_or_minimize(&row.contained(), &objectives);
                assert!(matches!(outcome, Outcome::Sat(_)), "{outcome:?}");
                return;
            }
        };
        let outcome = row.solver.prove(&goal);
        assert_eq!(outcome.is_unsat(), provable, "{outcome:?}");
    }
}

type Case = (String, Box<dyn Fn() -> Row>, &'static [Question]);

fn cases() -> Vec<Case> {
    use Question::{Contained, Ordered, Separate, Smallest};
    let safe: &[Question] = &[Contained(true), Ordered, Separate];
    let mut cases: Vec<Case> = Vec::new();
    for count in [4, 8, 16] {
        cases.push((
            format!("natural {count}"),
            Box::new(move || natural_row(count, false)),
            safe,
        ));
        cases.push((
            format!("natural {count}, named"),
            Box::new(move || natural_row(count, true)),
            safe,
        ));
        cases.push((
            format!("clamped {count}"),
            Box::new(move || clamped_row(count)),
            safe,
        ));
        cases.push((
            format!("filled {count}"),
            Box::new(move || filled_row(count)),
            safe,
        ));
        cases.push((
            format!("shrinking {count}"),
            Box::new(move || shrinking_row(count)),
            safe,
        ));
        // Nothing says that these children fit.
        let overfull = &[Contained(false), Ordered, Separate, Smallest];
        cases.push((
            format!("spacer {count}"),
            Box::new(move || spacer_row(count)),
            overfull,
        ));
        cases.push((
            format!("responsive {count}"),
            Box::new(move || responsive_row(count)),
            &[Contained(true)],
        ));
    }
    cases
}

const ROUNDS: usize = 400;

fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    let only_question = std::env::args().nth(2).unwrap_or_default();
    println!(
        "{:18} {:18} {:>10} {:>10} {:>10}",
        "", "", "median", "90%", "worst"
    );
    let report = |case: &str, question: &str, mut times: Vec<Duration>| {
        times.sort_unstable();
        let at = |percent: usize| times[(times.len() - 1) * percent / 100];
        println!(
            "{case:18} {question:18} {:>10.1?} {:>10.1?} {:>10.1?}",
            at(50),
            at(90),
            at(100)
        );
    };
    for (name, build, questions) in cases() {
        if !name.contains(&only) {
            continue;
        }
        let time = |action: &mut dyn FnMut()| {
            let started = Instant::now();
            action();
            started.elapsed()
        };
        let building = (0..ROUNDS).map(|_| time(&mut || drop(std::hint::black_box(build()))));
        report(&name, "(facts)", building.collect());
        for question in questions
            .iter()
            .filter(|question| question.name().contains(&only_question))
        {
            let asking = (0..ROUNDS).map(|_| {
                let mut row = build();
                time(&mut || question.ask(&mut row))
            });
            report("", question.name(), asking.collect());
        }
    }
}
