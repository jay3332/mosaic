//! Themes that lie on each other: what each of them makes of what is around it, on a page.
//!
//! A page is light or dark, and what lies on its theme can be so too. The style sheet follows that by itself. So everything here is about a
//! [`Pair`], which is what a place has in the light and in the dark, and views never have to change when the page does.

use std::collections::{BTreeMap, BTreeSet};

use mosaic_abi::PropId;
use mosaic_base::Idx;
use mosaic_ir::stacks::{Lay, PileId, Places, Stacks, has_theme_at_root};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{CompUse, Program, ThemeId};

use crate::css::Pair;

/// What themes make of each other on the pages of a program.
#[derive(Default)]
pub(in crate::code) struct Laid {
    /// For each theme of a `theme:`, what it gives in each place where it can be.
    gives: BTreeMap<ThemeId, BTreeMap<Pair, Pair>>,
    /// Which themes can be somewhere in which other ones, the outer one first.
    pub inside: BTreeSet<(Pair, Pair)>,
    /// A theme can have to look at what is around it.
    pub is_needed: bool,
}

/// Finds them. The numbers of piles are those of the pairs in it.
struct Pairs<'a> {
    stacks: &'a Stacks,
    all: Vec<Pair>,
    gives: BTreeMap<ThemeId, BTreeMap<Pair, Pair>>,
}

impl Pairs<'_> {
    fn number(&mut self, pair: Pair) -> PileId {
        let known = self.all.iter().position(|other| *other == pair);
        PileId::new(known.unwrap_or_else(|| {
            self.all.push(pair);
            self.all.len() - 1
        }))
    }
}

impl Lay for Pairs<'_> {
    // Pages have no forms that are made while they run.
    fn on(&mut self, pile: PileId, theme: ThemeId, _: Option<bool>) -> PileId {
        let around = self.all[pile.index()];
        let on = |around| {
            let around = self.stacks.alone(around, None);
            self.stacks.top(self.stacks.on(around, theme, None))
        };
        let gives = Pair {
            light: on(around.light),
            dark: on(around.dark),
        };
        self.gives.entry(theme).or_default().insert(around, gives);
        self.number(gives)
    }

    fn alone(&mut self, theme: ThemeId, _: Option<bool>) -> PileId {
        self.number(theme.into())
    }
}

impl Laid {
    /// Looks at a program whose page has these themes. `has_tests` is for one that is made for its tests.
    pub fn of(program: &Program, page: Pair, has_tests: bool) -> Self {
        let stacks = Stacks::of(program);
        let mut pairs = Pairs {
            stacks: &stacks,
            all: Vec::new(),
            gives: BTreeMap::new(),
        };
        let window = pairs.number(page);
        let places = Places::find(program, &mut pairs, &[window], has_tests);
        let is_part = |(outer, _): &&(PileId, PileId)| *outer != window;
        let mut inside: BTreeSet<(PileId, PileId)> =
            places.pairs().iter().filter(is_part).copied().collect();
        // What is in one of these is in the outer one too.
        loop {
            let more = inside.iter().flat_map(|(outer, middle)| {
                let deeper = inside.range((*middle, PileId(0))..=(*middle, PileId(u32::MAX)));
                deeper.map(|(_, inner)| (*outer, *inner))
            });
            let more: Vec<_> = more.filter(|pair| !inside.contains(pair)).collect();
            if more.is_empty() {
                break;
            }
            inside.extend(more);
        }
        let inside = inside.into_iter();
        let inside = inside.map(|(outer, inner)| (outer.index(), inner.index()));
        let inside = inside.map(|(outer, inner)| (pairs.all[outer], pairs.all[inner]));
        let is_other = |(theme, gives): (&ThemeId, &BTreeMap<Pair, Pair>)| {
            gives.values().any(|gives| *gives != (*theme).into())
        };
        let mut roots = Roots(program, false);
        walk::walk_program(&mut roots, program);
        Self {
            inside: inside.collect(),
            is_needed: roots.1 || pairs.gives.iter().any(is_other),
            gives: pairs.gives,
        }
    }

    /// What a theme gives, if that is the same in every place where it can be.
    pub fn fixed(&self, theme: ThemeId) -> Option<Pair> {
        let Some(gives) = self.gives.get(&theme) else {
            return Some(theme.into());
        };
        let mut gives = gives.values();
        let first = gives.next()?;
        gives.all(|other| other == first).then_some(*first)
    }

    /// The places where it gives something else than itself, and what that is.
    pub fn others(&self, theme: ThemeId) -> impl Iterator<Item = (Pair, Pair)> + '_ {
        let gives = self.gives.get(&theme).into_iter().flatten();
        gives
            .map(|(around, gives)| (*around, *gives))
            .filter(move |(_, gives)| *gives != theme.into())
    }

    /// Everything that parts can have because of a theme that stands somewhere as a value.
    pub fn all_of(&self, theme: ThemeId) -> BTreeSet<Pair> {
        match self.gives.get(&theme) {
            Some(gives) => gives.values().copied().collect(),
            None => BTreeSet::from([theme.into()]),
        }
    }
}

/// Looks for calls that give a theme to a root that can have one of its own.
struct Roots<'p>(&'p Program, bool);

impl Visitor for Roots<'_> {
    fn comp_use(&mut self, usage: &CompUse) {
        let has_theme = usage.outer.iter().any(|attr| attr.prop == PropId::Theme);
        self.1 |= has_theme && has_theme_at_root(self.0, usage.comp);
        walk::walk_comp_use(self, usage);
    }
}
