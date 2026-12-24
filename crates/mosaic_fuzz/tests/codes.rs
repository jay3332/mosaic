//! Every code of appendix C has a program with this mistake, or a reason why not.

use std::collections::BTreeSet;

use mosaic_fuzz::grammar::CHAPTERS;
use mosaic_fuzz::mistake::changes::BREAKS;
use mosaic_fuzz::mistake::{NOT_COVERED, codes_of, rules};

fn codes() -> BTreeSet<String> {
    CHAPTERS
        .iter()
        .flat_map(|chapter| codes_of(chapter))
        .map(|code| code.name)
        .collect()
}

#[test]
fn codes_are_covered() {
    let all = codes();
    assert!(
        all.len() > 200,
        "the chapters are read wrong: {} codes",
        all.len()
    );
    let mut covered: BTreeSet<&str> = rules().iter().map(|rule| rule.code).collect();
    covered.extend(BREAKS.iter().map(|way| way.code()));
    let without: BTreeSet<&str> = NOT_COVERED.iter().map(|(code, _)| *code).collect();
    let missing: Vec<_> = all
        .iter()
        .filter(|code| !covered.contains(code.as_str()) && !without.contains(code.as_str()))
        .collect();
    assert!(missing.is_empty(), "no program and no reason: {missing:?}");
    let old: Vec<_> = without
        .iter()
        .filter(|code| covered.contains(*code) || !all.contains(**code))
        .collect();
    assert!(old.is_empty(), "these don't need a reason: {old:?}");
}

/// A program for a code that the specification doesn't have finds nothing.
#[test]
fn codes_exist() {
    let all = codes();
    let rules = rules();
    let unknown: Vec<_> = rules
        .iter()
        .filter(|r| !r.is_free && !all.contains(r.code))
        .map(|r| r.code)
        .collect();
    assert!(unknown.is_empty(), "{unknown:?}");
}
