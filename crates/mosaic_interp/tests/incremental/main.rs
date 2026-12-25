//! Updates only what has to be updated, which must give the same as making everything anew from the same state.
//!
//! Random programs get random events. After them, the same program is started in the state that was reached, and both have to show the same.
//! When they don't, the program is made as small as possible, and printed.
//!
//! `INCREMENTAL_SEED=5 INCREMENTAL_COUNT=1000` tries other programs than the usual ones.

mod choices;
mod exprs;
mod make;
mod reload;
mod run;
mod views;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use choices::{Choices, smallest};
use make::{Made, Of};
use mosaic_interp::Value;
use mosaic_ir::Program;
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::validate::{Stage, validate};
use run::{Around, Running, Stop, difference, dump, state};

#[test]
fn updates_show_what_making_it_anew_does() {
    let first = number("INCREMENTAL_SEED", 1);
    let count = number("INCREMENTAL_COUNT", 150);
    let (mut compared, mut slow) = (0, 0);
    for seed in first..first + count {
        let level = [OptLevel::None, OptLevel::Release][(seed % 2) as usize];
        let mut choices = Choices::random(seed);
        match attempt(&mut choices, level) {
            Ok(done) => {
                compared += done.compared;
                slow += u64::from(done.is_slow);
            }
            Err(problem) => {
                let list = smallest(choices.into_list(), |list| {
                    attempt(&mut Choices::again(list), level).is_err()
                });
                let mut again = Choices::again(&list);
                let program = make::program(&mut again, true).program;
                let smaller = attempt(&mut Choices::again(&list), level).err();
                panic!(
                    "seed {seed}, optimized for {level:?}: {problem}\n\nThe smallest program that fails:\n{}\n{}",
                    mosaic_ir::print::program(&program),
                    smaller.unwrap_or_default(),
                );
            }
        }
    }
    println!("{count} programs, {slow} of them too slow, compared {compared} times");
    assert!(slow * 5 < count, "{slow} of {count} programs are too slow");
}

struct Done {
    compared: u64,
    is_slow: bool,
}

/// Makes a program, and tries it. A panic counts as a problem of the program.
fn attempt(choices: &mut Choices, level: OptLevel) -> Result<Done, String> {
    let tried = catch_unwind(AssertUnwindSafe(|| {
        let made = make::program(choices, true);
        let program = Rc::new(prepared(made.program.clone(), level));
        let mut done = Done {
            compared: 0,
            is_slow: false,
        };
        match compare(&program, &made, choices, &mut done.compared) {
            Ok(None) => Ok(done),
            Ok(Some(problem)) => Err(problem),
            Err(Stop::Slow) => {
                done.is_slow = true;
                Ok(done)
            }
            Err(Stop::Trap(trap)) => Err(format!("it stops: {trap}")),
        }
    }));
    tried.unwrap_or_else(|panic| Err(what(&*panic)))
}

fn prepared(mut program: Program, level: OptLevel) -> Program {
    mosaic_ir::text::record(&mut program);
    let check = |program: &Program, when: &str| {
        let errors = validate(program, Stage::Mono);
        assert!(errors.is_empty(), "{when}: {errors:#?}");
    };
    check(&program, "the program that was made is wrong");
    let program = mosaic_ir::mono::mono(program).expect("nothing is generic");
    let options = OptOptions {
        level,
        ..OptOptions::default()
    };
    let program = opt(program, &options);
    check(&program, "after optimizing");
    program
}

/// The first difference, if there is any.
fn compare(
    program: &Rc<Program>,
    made: &Made,
    choices: &mut Choices,
    compared: &mut u64,
) -> Result<Option<String>, Stop> {
    let start = made.start.iter().map(|(_, of)| match of {
        Of::Int => Value::Int(choices.below(6) as i64),
        Of::Bool => Value::Bool(choices.once_in(2)),
        Of::Str => Value::str(["a", "word"][choices.below(2)]),
        Of::Maybe => Value::option(choices.once_in(2).then_some(Value::Int(3))),
        _ => {
            let count = choices.below(5);
            let items = (0..count).map(|_| Value::Int(choices.below(4) as i64));
            Value::list(items.collect())
        }
    });
    let start = start.collect();
    let around = Around {
        width: 400.0,
        dark: false,
    };
    let mut running = Running::open(program, made, start, around)?;
    let events = 1 + choices.below(12);
    for event in 0..events {
        match choices.below(8) {
            0..=4 => running.click(|count| choices.below(count)),
            5 => running.resize([200.0, 300.0, 400.0, 600.0][choices.below(4)]),
            6 => running.set_dark(!running.around.dark),
            _ => running.frame(20.0)?,
        }
        if event + 1 < events {
            // The next one comes before anything was painted, or while this one still has effects.
            match choices.below(4) {
                0 => continue,
                1 => {
                    running.frame(0.0)?;
                    continue;
                }
                _ => {}
            }
        }
        running.settle()?;
        let state = state(running.scene(), made);
        let shown = format!("{state:?}");
        let mut fresh = Running::open(program, made, state, running.around)?;
        *compared += 1;
        if let Some(message) = difference(&dump(running.scene()), &dump(fresh.scene())) {
            let message = format!("after event {event}, with the state {shown}:\n{message}");
            return Ok(Some(message));
        }
        let left = running.rt.remains();
        if !left.is_empty() {
            let message = format!("after event {event}: {left:?} are still there");
            return Ok(Some(message));
        }
    }
    Ok(None)
}

#[test]
fn a_changed_program_goes_on_with_the_state() {
    let first = number("INCREMENTAL_SEED", 1);
    let count = number("INCREMENTAL_COUNT", 100);
    let mut slow = 0;
    for seed in first..first + count {
        let mut choices = Choices::random(seed);
        // The number of changes and where they are, the program, and what is done with it.
        let result = try_reload(&mut choices);
        match result {
            Ok(is_slow) => slow += u64::from(is_slow),
            Err(problem) => {
                let list = smallest(choices.into_list(), |list| {
                    try_reload(&mut Choices::again(list)).is_err()
                });
                let [old, new] = versions(&mut Choices::again(&list));
                let smaller = try_reload(&mut Choices::again(&list)).err();
                panic!(
                    "seed {seed}: {problem}\n\nThe smallest program that fails:\n{}\nand what it is changed to:\n{}\n{}",
                    mosaic_ir::print::program(&old.program),
                    mosaic_ir::print::program(&new.program),
                    smaller.unwrap_or_default(),
                );
            }
        }
    }
    println!("{count} programs, {slow} of them too slow");
    assert!(slow * 5 < count, "{slow} of {count} programs are too slow");
}

/// A program, and the same after a few changes.
fn versions(choices: &mut Choices) -> [Made; 2] {
    let changes: Vec<(usize, usize)> = (0..choices.below(5))
        .map(|_| (choices.below(400), choices.below(20)))
        .collect();
    let start = choices.made();
    let old = make::program(choices, false);
    let mut list = choices.list_from(start);
    for (at, value) in changes {
        if !list.is_empty() {
            let at = at % list.len();
            list[at] = value as u32;
        }
    }
    [old, make::program(&mut Choices::again(&list), false)]
}

/// True if it takes too long.
fn try_reload(choices: &mut Choices) -> Result<bool, String> {
    let tried = catch_unwind(AssertUnwindSafe(|| {
        let made = versions(choices);
        let programs = [&made[0], &made[1]]
            .map(|made| Rc::new(prepared(made.program.clone(), OptLevel::None)));
        match reload::reload([&programs[0], &programs[1]], [&made[0], &made[1]], choices) {
            Ok(None) => Ok(false),
            Ok(Some(problem)) => Err(problem),
            Err(Stop::Slow) => Ok(true),
            Err(Stop::Trap(trap)) => Err(format!("it stops: {trap}")),
        }
    }));
    tried.unwrap_or_else(|panic| Err(what(&*panic)))
}

/// What a panic says.
fn what(panic: &(dyn std::any::Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().cloned();
    let text = text.or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()));
    format!("a panic: {}", text.unwrap_or_default())
}

/// A number that can be given from outside.
fn number(name: &str, usual: u64) -> u64 {
    std::env::var(name).map_or(usual, |text| text.parse().expect("a number"))
}
