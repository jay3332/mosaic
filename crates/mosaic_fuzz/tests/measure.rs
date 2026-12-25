//! Numbers about the random programs of `facts`: after how many programs each kind of mistake is found, and how many are accepted.
#![cfg(feature = "interp")]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::facts::judge::{Count, Judge, TOGETHER, shrunk};
use mosaic_fuzz::facts::{Ways, Written, program};

const OPEN: [&str; 14] = [
    "same_expression",
    "conditions",
    "hidden_in_loops",
    "function_values",
    "same_names",
    "ends_of_loops",
    "own_index",
    "arguments",
    "traits",
    "clamps",
    "quantifiers",
    "rules",
    "exits",
    "view_names",
];

/// Judges programs from the first seed on, and says what was found how often, and in which program first.
fn measured(ways: Ways, most: u64, is_shrunk: bool) -> String {
    let mut out = String::new();
    let mut judge = Judge::default();
    let mut count = Count::default();
    let mut found: BTreeMap<String, Vec<(u64, String)>> = BTreeMap::new();
    let seeds: Vec<u64> = (0..most).collect();
    for seeds in seeds.chunks(TOGETHER) {
        let programs: Vec<Written> = seeds.iter().map(|seed| program(*seed, ways)).collect();
        let judged = judge.judge(&programs);
        for ((seed, written), judged) in seeds.iter().zip(&programs).zip(judged) {
            count.add(written, &judged);
            for finding in judged.findings {
                let of_kind = found.entry(finding.kind).or_default();
                of_kind.push((*seed, finding.detail));
            }
            if *seed == 1023 {
                writeln!(out, "after 1024 programs: {count}").unwrap();
            }
        }
    }
    writeln!(out, "after {most} programs: {count}").unwrap();
    for (kind, programs) in &found {
        let seeds: Vec<u64> = programs.iter().map(|(seed, _)| *seed).take(6).collect();
        writeln!(
            out,
            "FOUND {} times: {kind}: first {seeds:?}",
            programs.len()
        )
        .unwrap();
    }
    if is_shrunk {
        for (kind, programs) in &found {
            let is_single = !kind.contains(" + ");
            for (seed, detail) in programs.iter().take(if is_single { 2 } else { 1 }) {
                writeln!(out, "\nSMALL {kind}: program {seed}: {detail}").unwrap();
                let whole = program(*seed, ways).text;
                writeln!(out, "{}", shrunk(&whole).unwrap_or(whole)).unwrap();
            }
        }
    }
    out
}

#[test]
fn with_all_ways() {
    on_large_stack(|| panic!("ALL\n{}", measured(Ways::ALL, 16384, true)));
}

#[test]
fn without_the_open_ways() {
    on_large_stack(|| {
        let mut ways = Ways::ALL;
        for way in OPEN.iter().chain(&["during_updates"]) {
            assert!(ways.set(way, false), "{way}");
        }
        panic!("WITHOUT\n{}", measured(ways, 16384, true));
    });
}

#[test]
fn each_way_alone() {
    on_large_stack(|| {
        let mut out = String::new();
        let mut judge = Judge::default();
        for way in OPEN.iter().chain(&["during_updates"]) {
            let mut ways = Ways::NONE;
            assert!(ways.set(way, true), "{way}");
            let seeds: Vec<u64> = (0..8192).collect();
            let mut first = None;
            for seeds in seeds.chunks(TOGETHER) {
                let programs: Vec<Written> = seeds.iter().map(|s| program(*s, ways)).collect();
                for (seed, judged) in seeds.iter().zip(judge.judge(&programs)) {
                    let mut kinds = judged.findings.iter().map(|f| &f.kind);
                    if first.is_none() && kinds.any(|kind| kind.starts_with("wrong")) {
                        first = Some(*seed);
                    }
                }
                if first.is_some() {
                    break;
                }
            }
            writeln!(out, "ALONE {way}: first {first:?}").unwrap();
        }
        panic!("ALONE\n{out}");
    });
}
