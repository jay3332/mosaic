//! Random programs whose values have owners, given away and borrowed wherever [`mosaic_ir::uses`] allows it.

mod common;

use common::generate::{Rng, arguments, random};
use common::numbers::numbers;
use common::owners::Owners;
use common::reference::{Machine, V};
use mosaic_ir::{
    opt::{OptOptions, opt},
    print,
    uses::Calls,
    *,
};

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |s| s.parse().expect("a number"))
}

fn check(seed: u64, program: &Program, comp: CompId, starts: &[FuncId], counts: &mut [usize; 6]) {
    let calls = Calls::of(program);
    let owners = Owners::new(program, &calls);
    let blame = |name: &str| {
        if let Some(wrong) = owners.wrong.borrow().as_ref() {
            panic!(
                "seed {seed}, `{name}`: {wrong}\n{}",
                print::program(program)
            );
        }
    };
    let mut machine = Machine::watched(program, comp, &owners);
    blame("the first values");
    let mut rng = Rng::new(seed ^ 0x3333);
    for round in 0..3 {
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
            let args: Vec<V> = args
                .iter()
                .map(|e| plain.expr(e, &mut vec![]).unwrap())
                .collect();
            machine.run(*func, args);
            owners.forget();
            blame(f.name.as_str());
        }
        machine.render(round % 2 == 0);
        owners.forget();
        blame("the views");
    }
    for (all, more) in counts.iter_mut().zip(owners.counts()) {
        *all += more;
    }
}

#[test]
fn owners_are_right() {
    let (first, count) = (number("FIRST_SEED", 1), number("SEEDS", 600));
    let mut counts = [0; 6];
    for seed in first..first + count {
        let made = random(seed);
        let starts: Vec<FuncId> = made.funcs.iter().chain(&made.starts).copied().collect();
        let mut program = made.program;
        if seed % 3 == 0 {
            // Keeps the functions, as they are called from here.
            for func in &starts {
                program.tests.push(Test {
                    name: String::new(),
                    func: *func,
                    services: Vec::new(),
                    contexts: Vec::new(),
                    span: mosaic_base::Span::default(),
                });
            }
            program = opt(program, &OptOptions::default());
        }
        let starts = if seed % 3 == 0 {
            program.tests.iter().map(|t| t.func).collect()
        } else {
            starts
        };
        check(seed, &program, made.comp, &starts, &mut counts);
        let made = numbers(seed);
        check(seed, &made.program, made.comp, &made.starts, &mut counts);
    }
    let [reads, last, sets, borrowed, made, gone] = counts;
    println!(
        "{last} of {reads} reads are the last, {borrowed} of {sets} locals borrow, {gone} of {made} function values end early"
    );
    assert!(last * 10 > reads && borrowed * 10 > sets && gone * 5 > made);
}
