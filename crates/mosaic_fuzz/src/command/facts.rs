//! Programs about what is known.

use std::time::Instant;

use super::run::Tally;
use super::{Options, chosen};
use crate::caught::quietly;
use crate::facts::judge::{Count, Judge, TOGETHER, shrunk};
use crate::facts::{Written, program};

/// Writes many programs, checks them and runs them. Says whether all is well.
pub(super) fn run(o: &Options) -> Result<bool, String> {
    let start = Instant::now();
    let mut judge = Judge::default();
    let mut tally = Tally::default();
    let mut count = Count::default();
    let seeds: Vec<u64> = (o.from..o.from + o.count).collect();
    quietly(|| {
        for seeds in seeds.chunks(TOGETHER) {
            let programs: Vec<Written> = seeds.iter().map(|s| program(*s, o.ways)).collect();
            for (seed, written) in seeds.iter().zip(&programs) {
                o.write(&format!("{seed}.mos"), &written.text)?;
            }
            let judged = judge.judge(&programs);
            for ((seed, written), judged) in seeds.iter().zip(&programs).zip(judged) {
                count.add(written, &judged);
                (judged.findings.into_iter()).for_each(|finding| tally.add(*seed, finding));
            }
        }
        Ok::<(), String>(())
    })?;
    println!("{count}in {:.1?}\n", start.elapsed());
    tally.show(o, |_, seed| {
        if o.shrink {
            println!("{}", small(seed, o));
        }
    });
    Ok(tally.is_empty())
}

/// Shows one program with what is wrong about it.
pub(super) fn show(o: &Options) -> Result<(), String> {
    let (_, seed) = chosen(o)?;
    let written = program(seed, o.ways);
    println!("{}", written.text);
    for ask in &written.asks {
        let line = written.text[..ask.at.start].matches('\n').count() + 1;
        let known = match ask.doubt {
            Some(ways) => format!("may have changed: {ways}"),
            None => "known".to_string(),
        };
        println!(
            "// line {line}: `{}`: {known}",
            &written.text[ask.at.clone()]
        );
    }
    let judged = Judge::default().judge(&[written]).remove(0);
    println!("// accepted: {}", judged.is_accepted);
    for finding in judged.findings {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(())
}

/// Makes one program small that has a wrong value.
pub(super) fn shrink(o: &Options) -> Result<(), String> {
    let (_, seed) = chosen(o)?;
    println!("{}", small(seed, o));
    Ok(())
}

/// The smallest program that still goes wrong like that of a seed.
fn small(seed: u64, o: &Options) -> String {
    let small = quietly(|| shrunk(&program(seed, o.ways).text));
    small.unwrap_or_else(|| "// no value in this program is wrong".to_string())
}
