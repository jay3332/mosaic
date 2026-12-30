use std::collections::BTreeSet;

use super::*;

fn state(what: Interaction) -> When {
    When::fact(Fact::State(what))
}

fn window(from: f32, below: f32) -> When {
    When::fact(Fact::Window(Widths { from, below }))
}

#[test]
fn combines() {
    let (hovered, pressed) = (state(Interaction::Hovered), state(Interaction::Pressed));
    assert!(hovered.clone().and(&hovered.not()).is_never());
    assert!(hovered.clone().or(hovered.not()).is_always());
    assert_eq!(hovered.not().not(), hovered);
    assert_eq!(hovered.clone().and(&When::always()), hovered);
    assert!(hovered.clone().and(&When::never()).is_never());
    // The first covers the second.
    assert_eq!(hovered.clone().or(hovered.clone().and(&pressed)), hovered);
    let neither = hovered.clone().or(pressed.clone()).not();
    assert_eq!(neither, hovered.not().and(&pressed.not()));
    assert_eq!(hovered.clone().and(&pressed).not().0.len(), 2);
}

/// Whether it can only hold while the other one does. `false` if that can't be seen.
fn is_within(when: &When, other: &When) -> bool {
    let covers = |all: &All, more: &All| more.iter().all(|term| says(all, term));
    when.0
        .iter()
        .all(|all| other.0.iter().any(|more| covers(all, more)))
}

/// The same as `sets`, with every way written down. This is how it was done before.
fn together(whens: &[When], is_next: &dyn Fn(&[usize], usize) -> bool) -> Vec<(Vec<usize>, When)> {
    let mut all: Vec<(Vec<usize>, When)> = vec![(Vec::new(), When::always())];
    let mut seen: HashSet<Vec<usize>> = HashSet::new();
    let mut done = 0;
    while done < all.len() {
        let (on, when) = all[done].clone();
        for i in (0..whens.len()).filter(|i| !on.contains(i)) {
            if !on.is_empty() && !is_next(&on, i) {
                continue;
            }
            let both = when.clone().and(&whens[i]);
            if both.is_never() {
                continue;
            }
            let mut next = on.clone();
            next.push(i);
            while let Some(more) = (0..whens.len())
                .find(|j| !next.contains(j) && is_next(&next, *j) && is_within(&both, &whens[*j]))
            {
                next.push(more);
            }
            next.sort_unstable();
            if seen.insert(next.clone()) {
                all.push((next, both));
            }
        }
        done += 1;
    }
    all
}

#[test]
fn sets_are_found_in_two_ways() {
    const INF: f32 = f32::INFINITY;
    let slot = |tag| {
        let what = What::Slot(0, Test::Tag(tag));
        When::fact(Fact::Switch(Switch { owner: 1, what }))
    };
    let child = |id| When::fact(Fact::Content(id, false, All::new().into()));
    let hovered = state(Interaction::Hovered);
    let all = [
        hovered.clone(),
        hovered.not().and(&slot(1)),
        slot(2).or(child(5)),
        slot(1).or(slot(2)),
        window(-INF, 600.0),
        window(500.0, 900.0).or(child(5).and(&hovered)),
        child(5).not().and(&window(900.0, INF).or(slot(2))),
        child(6).or(child(5)),
    ];
    // Every choice of these.
    for choice in 0..1 << all.len() {
        let whens: Vec<When> = (0..all.len())
            .filter(|i| choice >> i & 1 == 1)
            .map(|i| all[i].clone())
            .collect();
        // All, and only those that are next to each other.
        let next = |on: &[usize], i: usize| on.iter().any(|j| j.abs_diff(i) < 2);
        for is_next in [
            &|_: &[usize], _| true,
            &next as &dyn Fn(&[usize], usize) -> bool,
        ] {
            let found = sets(&whens, is_next).into_iter().map(|set| {
                let from = set.from.iter();
                let when = from.fold(When::always(), |when, i| when.and(&whens[*i]));
                (set.on, when)
            });
            let found: Vec<(Vec<usize>, When)> = found.collect();
            assert_eq!(found, together(&whens, is_next), "{whens:#?}");
        }
        // Each changes some of three things, and later ones win.
        let changes = |i: usize| [0b001_u32, 0b110, 0b010, 0b011, 0b100][i % 5];
        let is_hidden = |on: &[usize], i: usize| {
            let later = on.iter().filter(|j| **j > i);
            changes(i) & !later.fold(0, |all, j| all | changes(*j)) == 0
        };
        let seen = sets(&whens, &|_, _| true).into_iter().map(|set| {
            let on = set.on.iter().copied();
            on.filter(|i| !is_hidden(&set.on, *i)).collect()
        });
        let seen: BTreeSet<Vec<usize>> = seen.collect();
        let found = sets_to_see(&whens, &|_, _| true, &is_hidden);
        assert!(
            found
                .iter()
                .all(|set| set.from.iter().all(|i| set.on.contains(i)))
        );
        let found: Vec<Vec<usize>> = found.into_iter().map(|set| set.on).collect();
        assert_eq!(found.len(), seen.len(), "{whens:#?}");
        assert_eq!(BTreeSet::from_iter(found), seen, "{whens:#?}");
        for set in 0..1_usize << whens.len() {
            let on = || (0..whens.len()).filter(|i| set >> i & 1 == 1);
            let both = on().fold(When::always(), |both, i| both.and(&whens[i]));
            assert_eq!(can_meet(on().map(|i| &whens[i])), !both.is_never());
            assert_eq!(choices(&whens)[set], !both.is_never());
        }
    }
}

#[test]
fn many_ways_are_not_written_down() {
    // Six conditions with forty ways each, which are four thousand million together.
    let some = |from: u32| {
        let children = (from..from + 40).map(|id| Fact::Content(id, false, All::new().into()));
        children.fold(When::never(), |when, fact| when.or(When::fact(fact)))
    };
    let whens: Vec<When> = (0..6).map(|i| some(100 * i)).collect();
    let start = std::time::Instant::now();
    assert_eq!(sets(&whens, &|_, _| true).len(), 64);
    let nothing = whens[0].not();
    assert!(!can_meet(whens.iter().chain([&nothing])));
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

#[test]
fn ranges_meet() {
    const INF: f32 = f32::INFINITY;
    let (small, large) = (window(-INF, 600.0), window(1200.0, INF));
    assert!(small.clone().and(&large).is_never());
    assert_eq!(small.not(), window(600.0, INF));
    assert_eq!(small.not().and(&large.not()), window(600.0, 1200.0));
    assert_eq!(small.clone().or(large.clone()).not(), window(600.0, 1200.0));
    assert!(small.clone().or(small.not()).0.len() == 2);
    assert!(window(5.0, 5.0).is_never());
}

#[test]
fn some_conditions_hold_together() {
    let window = |below| {
        let from = f32::NEG_INFINITY;
        When::fact(Fact::Window(Widths { from, below }))
    };
    let state = |state| When::fact(Fact::State(state));
    let hovered = state(Interaction::Hovered);
    let sets = |whens: &[When], is_next: &dyn Fn(&[usize], usize) -> bool| {
        let sets = together(whens, is_next).into_iter();
        sets.map(|(on, _)| on).collect::<Vec<_>>()
    };
    // What is narrower than 200 is also narrower than 500.
    let whens = [window(500.0), window(200.0), hovered.clone()];
    assert_eq!(
        sets(&whens, &|_, _| true),
        [&[][..], &[0], &[0, 1], &[2], &[0, 2], &[0, 1, 2]]
    );
    // Being hovered has nothing to do with the others.
    let apart = sets(&whens, &|on, i| (i == 2) == on.contains(&2));
    assert_eq!(apart, [&[][..], &[0], &[0, 1], &[2]]);
    assert_eq!(
        sets(&[hovered.clone(), hovered.not()], &|_, _| true),
        [&[][..], &[0], &[1]]
    );
    // Each follows from the next one, so there are few sets and not 2^40.
    let many: Vec<When> = (0..40).map(|i| window(900.0 - i as f32)).collect();
    assert_eq!(together(&many, &|_, _| true).len(), 41);
}

#[test]
fn views_see_each_other() {
    let hovered = When::fact(Fact::CanHover).and(&state(Interaction::Hovered));
    let small = window(0.0, 600.0);
    let of = |fact| Term { fact, holds: true };
    let inner = vec![of(Fact::State(Interaction::Hovered))];
    // What is true everywhere stays outside.
    let nothing = |_| false;
    let seen = hovered
        .and(&small)
        .seen_around(7, Count::One, false, &nothing);
    let expected = [
        Fact::CanHover,
        Fact::Window(Widths {
            from: 0.0,
            below: 600.0,
        }),
        Fact::Content(7, true, inner.into()),
    ];
    assert_eq!(seen, Some(When(vec![expected.map(of).into()])));
    // Something that isn't always there is a condition by itself.
    assert_eq!(
        When::always().seen_around(7, Count::One, false, &nothing),
        Some(When::always())
    );
    let there = When::fact(Fact::Content(7, false, vec![].into()));
    assert_eq!(
        When::always().seen_around(7, Count::Many, false, &nothing),
        Some(there)
    );
    // An element can't ask for its own width.
    let narrow = When::fact(Fact::Container(
        1,
        Widths {
            from: 0.0,
            below: 600.0,
        },
    ));
    assert_eq!(narrow.seen_around(7, Count::One, false, &|c| c == 1), None);
    assert!(
        narrow
            .seen_around(7, Count::One, false, &|c| c == 2)
            .is_some()
    );
}

#[test]
fn what_is_there_once_is_one_thing() {
    let of = |once, state| {
        let inside = When::fact(Fact::State(state)).0.remove(0);
        When::fact(Fact::Content(7, once, inside.into()))
    };
    let (hovered, pressed) = (Interaction::Hovered, Interaction::Pressed);
    let both = When::fact(Fact::State(hovered)).and(&When::fact(Fact::State(pressed)));
    let not_pressed = When::fact(Fact::State(hovered)).and(&When::fact(Fact::State(pressed)).not());
    let inside = |all: &When| When::fact(Fact::Content(7, true, all.0[0].clone().into()));
    assert_eq!(of(true, hovered).and(&of(true, pressed)), inside(&both));
    assert_eq!(
        of(true, hovered).and(&of(true, pressed).not()),
        inside(&not_pressed)
    );
    assert_eq!(of(true, pressed).not().and(&of(true, hovered)).0.len(), 1);
    assert!(of(true, hovered).and(&of(true, hovered).not()).is_never());
    // Of several, one can be hovered and another one pressed.
    assert_eq!(of(false, hovered).and(&of(false, pressed)).0[0].len(), 2);
}

/// The same for all ways in which three views can be in each other, and never something that has more inside and isn't there.
#[test]
fn unfolds_what_is_not_inside() {
    let term = |fact, holds| Term { fact, holds };
    let (hovered, pressed) = (
        Fact::State(Interaction::Hovered),
        Fact::State(Interaction::Pressed),
    );
    let inner = vec![
        term(
            Fact::Content(3, true, vec![term(hovered, true)].into()),
            false,
        ),
        term(
            Fact::Content(3, true, vec![term(pressed, true)].into()),
            true,
        ),
    ];
    let middle = vec![term(Fact::Content(2, true, inner.into()), false)];
    let all = vec![term(Fact::Content(1, true, middle.into()), false)];
    let found = unfolded(&all);
    /// Whether it holds for something in which these views are in each other, the last of which is in these states.
    fn holds(all: &All, there: &[Marker], states: &[Interaction]) -> bool {
        all.iter().all(|t| {
            t.holds
                == match &t.fact {
                    Fact::Content(id, _, inside) => {
                        there.first() == Some(id) && holds(inside, &there[1..], states)
                    }
                    Fact::State(state) => there.is_empty() && states.contains(state),
                    _ => panic!("another fact"),
                }
        })
    }
    fn is_simple(all: &All) -> bool {
        all.iter().all(|t| match &t.fact {
            Fact::Content(_, _, inside) => {
                is_simple(inside)
                    && (t.holds || inside.iter().all(|t| !matches!(t.fact, Fact::Content(..))))
            }
            _ => true,
        })
    }
    assert!(
        !is_simple(&all) && found.0.iter().all(is_simple),
        "{found:?}"
    );
    let both = [Interaction::Hovered, Interaction::Pressed];
    for depth in 0..=3 {
        for states in [&[][..], &both[..1], &both[1..], &both] {
            let there = &[1, 2, 3][..depth];
            let wanted = holds(&all, there, states);
            let is = found.0.iter().any(|all| holds(all, there, states));
            assert_eq!(is, wanted, "{there:?} {states:?} {found:?}");
        }
    }
}

#[test]
fn a_view_is_in_one_other() {
    let (hovered, pressed) = (state(Interaction::Hovered), state(Interaction::Pressed));
    assert!(
        hovered
            .seen_inside(1, &Beside::default(), false)
            .and(&pressed.seen_inside(2, &Beside::default(), false))
            .is_never()
    );
    assert!(
        hovered
            .seen_inside(1, &Beside::default(), false)
            .and(&hovered.not().seen_inside(1, &Beside::default(), false))
            .is_never()
    );
    let both = hovered.clone().and(&pressed);
    assert_eq!(
        hovered
            .seen_inside(1, &Beside::default(), false)
            .and(&pressed.seen_inside(1, &Beside::default(), false)),
        both.seen_inside(1, &Beside::default(), false)
    );
    // To be in one of them says that it isn't in the other, and nothing about whether that one is hovered.
    let (in_one, in_other) = (
        hovered.seen_inside(1, &Beside::default(), false),
        hovered.seen_inside(2, &Beside::default(), false),
    );
    assert!(can_meet([&in_one, &in_other.not()]));
    assert!(can_meet([&in_other.not(), &in_one]));
    assert!(!can_meet([&in_one, &in_one.not()]));
    // What is true of the one around, and what isn't, is about the same view, in any order.
    let both = both.seen_inside(1, &Beside::default(), false);
    for (all, can) in [
        ([&both, &in_one.not()], false),
        ([&in_one, &both.not()], true),
    ] {
        assert_eq!(can_meet(all), can);
        assert_eq!(can_meet([all[1], all[0]]), can);
    }
}

#[test]
fn some_views_are_never_there_together() {
    // The views 3 and 4 are two branches in the view 1.
    let are_apart = |parent, a, b| parent == 1 && matches!((a, b), (3, 4) | (4, 3));
    let hovered = state(Interaction::Hovered);
    let has = |id| {
        let nothing = |_| false;
        let seen = hovered.seen_around(id, Count::Maybe, false, &nothing);
        seen.expect("a condition")
    };
    let both = has(3).and(&has(4));
    assert!(both.possible(1, &are_apart).is_never());
    assert_eq!(both.possible(2, &are_apart), both);
    let without = has(3).and(&has(4).not());
    assert_eq!(without.possible(1, &are_apart), has(3));
    // The same as a view inside or around sees it.
    let around = Beside::default();
    let inside = both.seen_inside(1, &around, false);
    assert!(inside.possible(9, &are_apart).is_never());
    let outside = both.seen_around(1, Count::Many, false, &|_| false);
    let outside = outside.expect("a condition").not();
    assert!(outside.possible(9, &are_apart).is_always());
    // What the view around says of the view 3, this one says of itself, and nothing of the view 4.
    let beside = Beside {
        own: Some(3),
        apart: vec![4],
    };
    let is_in = When::always().seen_inside(1, &around, false);
    assert!(both.seen_inside(1, &beside, false).is_never());
    assert_eq!(without.seen_inside(1, &beside, false), is_in.and(&hovered));
}

#[test]
fn places_exclude_each_other() {
    // The same component in two places, each with three conditions about the view around.
    let (hovered, pressed) = (state(Interaction::Hovered), state(Interaction::Pressed));
    let both = hovered.clone().and(&pressed);
    let places = [1, 2].map(|id| {
        [&hovered, &pressed, &both].map(|w| w.seen_inside(id, &Beside::default(), false))
    });
    let whens = places.concat();
    let on: Vec<Vec<usize>> = sets(&whens, &|_, _| true)
        .into_iter()
        .map(|set| set.on)
        .collect();
    let expected: [&[usize]; 7] = [&[], &[0], &[1], &[0, 1, 2], &[3], &[4], &[3, 4, 5]];
    assert_eq!(on, expected);
}

#[test]
fn a_value_is_one_thing() {
    let is = |test| {
        When::fact(Fact::Switch(Switch {
            owner: 1,
            what: What::Slot(0, test),
        }))
    };
    assert!(is(Test::Tag(1)).and(&is(Test::Tag(2))).is_never());
    assert!(!is(Test::Tag(1)).and(&is(Test::Tag(2)).not()).is_never());
}

/// A menu in a panel in a window, whose rows show two of these things each. The condition is that some row is there, so without it none is. A large program
/// has hundreds of such rows, and it took minutes to see that the window can be there all the same.
#[test]
fn the_work_grows_with_the_alternatives() {
    let inside = |id, once, all: All| Term {
        fact: Fact::Content(id, once, all.into()),
        holds: true,
    };
    let compared = |things: Marker| {
        let shown = |thing| inside(9, false, vec![inside(100 + thing, true, All::new())]);
        let mut row = When::never();
        for one in 0..things {
            for other in 0..one {
                let menu = inside(3, true, vec![shown(one), shown(other)]);
                row.0
                    .push(vec![inside(1, true, vec![inside(2, true, vec![menu])])]);
            }
        }
        let mut whens = row.denials();
        let count = whens.len();
        // The window is there, and one thing in the menu.
        whens.insert(
            0,
            When(vec![vec![inside(
                1,
                true,
                vec![inside(2, true, All::new())],
            )]]),
        );
        let one = inside(3, true, vec![shown(0)]);
        whens.push(When(vec![vec![inside(
            1,
            true,
            vec![inside(2, true, vec![one])],
        )]]));
        KNOWN.take();
        COMPARED.set(0);
        assert!(can_meet(&whens));
        let compared = COMPARED.get();
        assert!(!can_meet(whens.iter().chain([&row])));
        (count, compared)
    };
    let (few, first) = compared(8);
    let (many, second) = compared(16);
    println!("{few} alternatives: {first}, {many}: {second}");
    // Each one is compared with all others, on each of the levels.
    let growth = many * many / (few * few);
    assert!(second < first * growth * 2, "{first} {second}");
    assert!(second < many * many * 20, "{second}");
}
