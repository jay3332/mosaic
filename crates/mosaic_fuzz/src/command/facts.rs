//! Programs about what is known.

use std::collections::BTreeMap;
use std::time::Instant;

use super::run::{Tally, quietly};
use super::{Options, chosen};
use crate::facts::judge::{Judge, TOGETHER, shrunk};
use crate::facts::{Written, program};

/// Writes many programs, checks them and runs them. Says whether all is well.
pub(super) fn run(o: &Options) -> Result<bool, String> {
    let start = Instant::now();
    let mut judge = Judge::default();
    let mut tally = Tally::default();
    let (mut accepted, mut known) = (0, 0);
    // How many values are asked for after something may have changed them, for each of the ways.
    let mut doubtful: BTreeMap<String, u64> = BTreeMap::new();
    let seeds: Vec<u64> = (o.from..o.from + o.count).collect();
    quietly(|| {
        for seeds in seeds.chunks(TOGETHER) {
            let programs: Vec<Written> = seeds.iter().map(|s| program(*s, o.ways)).collect();
            for ask in programs.iter().flat_map(|written| &written.asks) {
                match ask.doubt {
                    None => known += 1,
                    Some(ways) => *doubtful.entry(ways.to_string()).or_default() += 1,
                }
            }
            for (seed, judged) in seeds.iter().zip(judge.judge(&programs)) {
                accepted += u64::from(judged.is_accepted);
                (judged.findings.into_iter()).for_each(|finding| tally.add(*seed, finding));
            }
        }
    });
    println!(
        "{} programs in {:.1?}: {accepted} accepted; {known} values are asked for that are known, and these after a change:",
        o.count,
        start.elapsed()
    );
    for (ways, count) in doubtful {
        println!("{count:8} {ways}");
    }
    println!();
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
