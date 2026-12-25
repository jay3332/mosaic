//! Random programs print what the executable model of the specification says. `random_programs.py` makes them.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};

use mosaic_ir::opt::OptLevel;

/// The programs of a file and their numbers.
fn programs(text: &str) -> Vec<(&str, &str)> {
    text.split("=== ")
        .skip(1)
        .map(|part| part.split_once('\n').expect("a number"))
        .collect()
}

/// What is different first, if anything.
fn difference(source: &str, level: OptLevel) -> Option<String> {
    // The model has no line for a window without text.
    let wanted: Vec<String> = common::expected(source)
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect();
    let made = catch_unwind(AssertUnwindSafe(|| {
        common::run(&common::optimized(&common::lower(source), level))
    }));
    let Ok((lines, result)) = made else {
        return Some("it panics".into());
    };
    let mut lines: Vec<String> = lines
        .iter()
        .flat_map(|text| text.split('\n'))
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    if let Err(trap) = &result {
        lines.push(format!("stops: {}", trap.code().name()));
    }
    let at = lines
        .iter()
        .zip(&wanted)
        .take_while(|(a, b)| a == b)
        .count();
    if at == lines.len() && at == wanted.len() {
        return None;
    }
    let near = |all: &[String]| {
        all[at.saturating_sub(4).min(all.len())..(at + 6).min(all.len())].join("\n    ")
    };
    Some(format!(
        "line {}:\n    {}\n  instead of\n    {}\n  {result:?}",
        at + 1,
        near(&lines),
        near(&wanted)
    ))
}

/// Set `PROGRAMS` to the path of a file to try others.
#[test]
fn random_programs_do_what_the_model_does() {
    let other = std::env::var("PROGRAMS")
        .ok()
        .map(|path| std::fs::read_to_string(path).expect("the programs"));
    let programs = programs(
        other
            .as_deref()
            .unwrap_or(include_str!("random_programs.txt")),
    );
    let mut wrong = 0;
    for (seed, source) in &programs {
        for level in [OptLevel::None, OptLevel::Dev, OptLevel::Release] {
            if let Some(difference) = difference(source, level) {
                println!("program {seed}, optimized for {level:?}, {difference}\n");
                wrong += 1;
                break;
            }
        }
    }
    assert!(
        wrong == 0,
        "{wrong} of {} programs are wrong",
        programs.len()
    );
}
