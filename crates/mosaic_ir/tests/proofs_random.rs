//! What is proved about random programs holds whenever they run.

mod common;

use std::cell::{Cell, RefCell};

use common::generate::{Rng, arguments, random};
use common::numbers::numbers;
use common::reference::{Machine, V, Watcher};
use mosaic_ir::{
    opt::{OptOptions, opt},
    print,
    proofs::{Proofs, Range},
    validate::{Stage, validate},
    *,
};

/// Compares everything that happens with what was proved.
struct Judge<'p> {
    program: &'p Program,
    proofs: Proofs<'p>,
    wrong: RefCell<Option<String>>,
    /// How often an operation that can stop was run, and how often it was proved that it can't.
    checked: Cell<usize>,
    proved: Cell<usize>,
}

impl<'p> Judge<'p> {
    fn new(program: &'p Program) -> Self {
        Self {
            program,
            proofs: Proofs::of(program),
            wrong: RefCell::new(None),
            checked: Cell::new(0),
            proved: Cell::new(0),
        }
    }

    fn say(&self, what: String) {
        self.wrong.borrow_mut().get_or_insert(what);
    }

    fn count(&self, is_proved: bool) {
        self.checked.set(self.checked.get() + 1);
        self.proved.set(self.proved.get() + usize::from(is_proved));
    }

    fn show(&self, e: &Expr) -> String {
        for f in &self.program.funcs {
            let mut is_here = false;
            if let FuncBody::Expr(body) = &f.body {
                visit::each_expr(body, &mut |one| is_here |= std::ptr::eq(one, e));
            }
            if is_here {
                let comp = f.owner.map(|(comp, _)| comp);
                let text = print::expr(self.program, comp, &f.locals, e);
                return format!("{text}` in `{}", f.name);
            }
        }
        format!("{:?}", e.kind)
    }
}

fn is_arithmetic(e: &Expr) -> bool {
    use BinaryOp::*;
    let is_int = e.ty == TypeTable::INT;
    is_int
        && matches!(
            &e.kind,
            ExprKind::Binary(Add | Sub | Mul | Div | Rem | Shl | Shr, ..)
        )
}

fn is_inside(range: Option<Range>, value: i128) -> bool {
    range.is_none_or(|r| r.least <= value && value <= r.greatest)
}

impl Watcher<'_> for Judge<'_> {
    fn value(&self, e: &Expr, value: &V) {
        if !self.proofs.runs(e) {
            self.say(format!("`{}` ran", self.show(e)));
        }
        let is_right = match value {
            V::Int(x) => is_inside(self.proofs.range(e), i128::from(*x)),
            V::Bool(b) => self.proofs.truth(e).is_none_or(|t| t == *b),
            V::None => self.proofs.is_some(e) != Some(true),
            V::Some(_) => self.proofs.is_some(e) != Some(false),
            V::List(items) => is_inside(self.proofs.count(e), items.len() as i128),
            V::Str(s) => is_inside(self.proofs.count(e), s.chars().count() as i128),
            _ => true,
        };
        if !is_right {
            let known = (
                self.proofs.range(e),
                self.proofs.count(e),
                self.proofs.truth(e),
                self.proofs.is_some(e),
            );
            self.say(format!("`{}` gave {value:?}, not {known:?}", self.show(e)));
        }
        let is_index = matches!(&e.kind, ExprKind::Call(f, ..) | ExprKind::CallMut(f, ..)
            if matches!(&self.program.funcs[*f].body, FuncBody::Intrinsic(name)
                if ["list.at", "list.remove", "list.insert"].contains(&name.as_str())));
        if is_index || is_arithmetic(e) {
            self.count(self.proofs.is_safe(e));
        }
    }

    fn stop(&self, e: &Expr) {
        if self.proofs.is_safe(e) {
            self.say(format!("`{}` stopped", self.show(e)));
        }
    }

    fn index(&self, e: &Expr, is_inside: bool) {
        self.count(self.proofs.is_index_safe(e));
        if !is_inside && self.proofs.is_index_safe(e) {
            self.say(format!("`{}` isn't an index", self.show(e)));
        }
    }

    fn update(&self, s: &Stmt, value: Option<&V>) {
        self.count(self.proofs.is_update_safe(s));
        let is_right = match value {
            Some(V::Int(x)) => is_inside(self.proofs.updated(s), i128::from(*x)),
            Some(_) => true,
            None => !self.proofs.is_update_safe(s),
        };
        if !is_right {
            let known = self.proofs.updated(s);
            self.say(format!("`+=` stored {value:?}, not {known:?}"));
        }
    }
}

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |s| s.parse().expect("a number"))
}

/// Says that functions are called from outside, with anything.
fn open(program: &mut Program, funcs: impl IntoIterator<Item = FuncId>) {
    for func in funcs {
        program.tests.push(Test {
            name: String::new(),
            func,
            services: Vec::new(),
            contexts: Vec::new(),
            span: mosaic_base::Span::default(),
        });
    }
}

/// Runs the functions with several arguments. Gives how many operations were run and proved.
fn check(seed: u64, program: &Program, comp: CompId, starts: &[FuncId]) -> (usize, usize) {
    let judge = Judge::new(program);
    let mut machine = Machine::watched(program, comp, &judge);
    let mut rng = Rng::new(seed ^ 0x5555);
    for _ in 0..4 {
        for func in starts {
            let f = &program.funcs[*func];
            let params: Vec<TyId> = f
                .locals
                .iter()
                .take(f.params as usize)
                .map(|l| l.ty)
                .collect();
            let args = arguments(rng.next(), program, &params);
            let mut plain = Machine::new(program, None);
            let args = args.iter().map(|e| plain.expr(e, &mut vec![]).unwrap());
            // Numbers near zero go through more of the code.
            let args = args.zip(&params).map(|(v, ty)| match v {
                V::Int(_) if *ty == TypeTable::INT && rng.chance(60) => {
                    V::Int(rng.below(6) as i64 - 1)
                }
                v => v,
            });
            machine.run(*func, args.collect());
            if let Some(wrong) = judge.wrong.borrow().as_ref() {
                panic!(
                    "seed {seed}, `{}`: {wrong}\n{}",
                    f.name,
                    print::program(program)
                );
            }
        }
    }
    (judge.checked.get(), judge.proved.get())
}

#[test]
fn holds_for_programs_about_numbers() {
    let (first, count) = (number("FIRST_SEED", 1), number("SEEDS", 300));
    // For these, a loop once went on with the same guess forever.
    let endless = [200_616, 200_875];
    let mut all = (0, 0);
    for seed in endless.into_iter().chain(first..first + count) {
        let made = numbers(seed);
        let problems = validate(&made.program, Stage::Mono);
        assert!(
            problems.is_empty(),
            "seed {seed}: {problems:?}\n{}",
            print::program(&made.program)
        );
        let mut program = made.program;
        open(&mut program, made.starts);
        if seed % 2 == 0 {
            program = opt(program, &OptOptions::default());
        }
        let starts: Vec<FuncId> = program.tests.iter().map(|t| t.func).collect();
        let (checked, proved) = check(seed, &program, made.comp, &starts);
        all = (all.0 + checked, all.1 + proved);
    }
    println!("{} of {} operations proved", all.1, all.0);
    assert!(all.1 * 10 > all.0 * 3, "{} of {}", all.1, all.0);
}

#[test]
fn holds_for_programs_of_all_kinds() {
    let (first, count) = (number("FIRST_SEED", 1), number("SEEDS", 600));
    for seed in first..first + count {
        let mut made = random(seed);
        let funcs: Vec<FuncId> = made.funcs.iter().chain(&made.starts).copied().collect();
        open(&mut made.program, funcs);
        let starts: Vec<FuncId> = made.program.tests.iter().map(|t| t.func).collect();
        check(seed, &made.program, made.comp, &starts);
    }
}
