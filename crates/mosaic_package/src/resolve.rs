//! Which versions are used.
//!
//! This is *Choose versions* in chapter 7 of the specification: of all versions that somebody asks for, the newest one
//! for each repository and first number. No version is used that nobody asks for, so there is nothing to search, and the
//! result depends on nothing but the files.

use std::collections::{BTreeMap, BTreeSet};

use super::version::Version;

/// A repository and a version of it.
pub type Wanted = (String, Version);

/// The versions to use, by repository and first number.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Choice {
    pub chosen: BTreeMap<(String, u32), Version>,
    /// Everything that was asked for.
    pub collected: BTreeSet<Wanted>,
}

impl Choice {
    /// What a dependency on a version of a repository means.
    pub fn get(&self, repository: &str, version: Version) -> Option<Version> {
        self.chosen
            .get(&(repository.to_owned(), version.major))
            .copied()
    }
}

/// Collects versions from the ones that the packages of the user ask for. `asks_for` tells what each of some versions asks
/// for: it gets all that are known at a time, so that they can be fetched together.
pub fn choose(
    start: impl IntoIterator<Item = Wanted>,
    mut asks_for: impl FnMut(&[Wanted]) -> Vec<Wanted>,
) -> Choice {
    let mut choice = Choice::default();
    let mut open: Vec<Wanted> = start.into_iter().collect();
    loop {
        // First come, first served, so errors come in the order of the files.
        open.retain(|wanted| choice.collected.insert(wanted.clone()));
        if open.is_empty() {
            return choice;
        }
        for (repository, version) in &open {
            let newest = choice
                .chosen
                .entry((repository.clone(), version.major))
                .or_insert(*version);
            *newest = (*newest).max(*version);
        }
        open = asks_for(&open);
    }
}
