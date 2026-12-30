//! What this crate promises about the programs that it writes, without any other part of Mosaic.

use mosaic_fuzz::ast::{Expr, Func, Kind, Known, Mode, Owner, Stmt, Type};
use mosaic_fuzz::change::WAYS;
use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::machine::End;
use mosaic_fuzz::make::{Case, Features, Settings, any, interface, prediction, pure};
use mosaic_fuzz::mistake::changes::BREAKS;
use mosaic_fuzz::mistake::rules;
use mosaic_fuzz::rng::Rng;
use mosaic_fuzz::shrink::{Limits, shrink};
use mosaic_fuzz::ui::Member;
use mosaic_fuzz::walk::Visit;

fn case(seed: u64) -> Case {
    any(seed, Settings::default())
}

#[test]
fn a_seed_always_gives_the_same() {
    on_large_stack(|| {
        for seed in 0..60 {
            let (a, b) = (case(seed), case(seed));
            assert_eq!(a.source(), b.source(), "seed {seed}");
            assert_eq!(a.expected, b.expected, "seed {seed}");
        }
        assert_ne!(case(2).source(), case(4).source());
    });
}

/// There is no `-` before a number that has no negative: the checker doesn't take it.
#[test]
fn unsigned_numbers_have_no_minus() {
    #[derive(Default)]
    struct Minus {
        signed: usize,
        unsigned: usize,
    }
    impl Visit for Minus {
        fn expr(&mut self, e: &Expr) {
            match (&e.kind, &e.ty) {
                (Kind::Negate(_), Type::Int(kind)) if !kind.is_signed() => self.unsigned += 1,
                (Kind::Negate(_), Type::Int(_)) => self.signed += 1,
                _ => {}
            }
        }
    }
    on_large_stack(|| {
        let mut found = Minus::default();
        for seed in 0..400 {
            found.walk_program(&case(seed).program);
        }
        assert_eq!(found.unsigned, 0);
        assert!(found.signed > 0);
    });
}

/// No event is called in a `defer` directly in a `mount`: the component is removed when it runs, and the checker warns.
#[test]
fn no_event_is_called_when_nobody_hears_it() {
    #[derive(Default)]
    struct Events(usize);
    impl Visit for Events {
        fn expr(&mut self, e: &Expr) {
            self.0 += usize::from(matches!(e.kind, Kind::Emit(..)));
        }
    }
    on_large_stack(|| {
        let (mut all, mut defers) = (Events::default(), 0);
        for seed in 0..400 {
            let case = interface(seed, Settings::default());
            for member in case.program.parts.iter().flat_map(|part| &part.members) {
                let Member::Mount(block) = member else {
                    continue;
                };
                all.walk_block(block);
                for stmt in block {
                    let Stmt::Defer(inner) = stmt else {
                        continue;
                    };
                    let mut late = Events::default();
                    late.walk_block(inner);
                    assert_eq!(late.0, 0, "seed {seed}");
                    defers += 1;
                }
            }
        }
        assert!(all.0 > 0 && defers > 0);
    });
}

/// A handler tells its owner something and reads a context behind that, which the owner provides from a state: the context has its
/// value until the views are updated. Parts have disagreed about this.
#[test]
fn contexts_are_read_behind_a_change() {
    on_large_stack(|| {
        let (mut reads, mut states) = (0, 0);
        for seed in 0..400 {
            let source = interface(seed, Settings::default()).source();
            let lines: Vec<&str> = source.lines().map(str::trim).collect();
            let contexts =
                (lines.iter()).filter_map(|l| l.strip_prefix("context ")?.split(':').next());
            for name in contexts {
                let is_read = |line: &str| {
                    line == format!("print(\"${name}\")")
                        || line == format!("print(\"${{{name}}}\")")
                };
                reads += lines.iter().filter(|line| is_read(line)).count();
                let mut given = (lines.iter()).filter_map(|l| {
                    l.strip_prefix(&format!("provide {name} = "))?
                        .strip_suffix(" {")
                });
                let is_state = |value: &str| {
                    (lines.iter()).any(|l| {
                        l.starts_with(&format!("state {value} "))
                            || l.starts_with(&format!("state {value}:"))
                    })
                };
                states += usize::from(given.any(is_state));
            }
        }
        // By chance alone, there were 17 and 10.
        assert!(reads > 75 && states > 20, "{reads} reads, {states} states");
    });
}

/// All features together, often: each of these is in at least one of ten programs that can have it.
#[test]
fn features_appear_often() {
    const PURE: &[&str] = &[
        "struct ",
        "enum ",
        "extend ",
        "extend<",
        "type ",
        "trait ",
        "<T",
        " where ",
        "match ",
        " => ",
        "defer",
        "for ",
        "while ",
        "if let ",
        " ?? ",
        "?.",
        "none",
        ".ok(",
        "json.encode(",
        "json.decode<",
        "\\u{",
        "$",
        "forall ",
        "exists ",
        "[:",
        "uint8",
        "int64",
        "float32",
        "%",
        "ms",
        "-9223372036854775808",
        "char",
        "return ",
        "run(",
        ".fold(",
        ".map(",
        " in ",
        "<<",
        "mutating ",
        "(&",
        "[0..",
    ];
    const INTERFACE: &[&str] = &[
        "property ",
        "event ",
        "state ",
        "computed ",
        "watch ",
        "mount ",
        "children",
        "bind ",
        " key ",
        "match ",
        "if ",
        "provide ",
        "context ",
        "service ",
        "async computed ",
        "await ",
        "clock.sleep",
        "consume ",
        "clock.advance",
        ".click()",
        ".type(",
        "view.resize",
        "view.spoken",
        "spawn ",
        "Checkbox(",
        "TextField(",
        "disabled: ",
        "animate: ",
        "theme ",
        "template ",
        "gesture ",
        "layout ",
        "Layer(",
        "self.width",
        "lazy: ",
        "focus_group",
        "view.press(",
        "on key(",
        ".drag(by: ",
        // As many columns as fit: `.fit(min: …)` or `.fill(min: …)`.
        "columns: .fi",
        "rows: [",
        "column_span: .all",
    ];
    on_large_stack(|| {
        const COUNT: u64 = 400;
        let count = |make: &dyn Fn(u64) -> Case, words: &[&str]| -> Vec<usize> {
            let mut found = vec![0; words.len()];
            for seed in 0..COUNT {
                let source = make(seed).source();
                words
                    .iter()
                    .zip(&mut found)
                    .for_each(|(word, n)| *n += usize::from(source.contains(word)));
            }
            found
        };
        let set = Settings::default();
        let rare = |words: &[&str], found: Vec<usize>, least: usize| -> Vec<(String, usize)> {
            words
                .iter()
                .zip(found)
                .filter(|(_, n)| *n < least)
                .map(|(w, n)| (w.to_string(), n))
                .collect()
        };
        let least = COUNT as usize / 200;
        assert_eq!(rare(PURE, count(&|seed| pure(seed, set), PURE), least), []);
        assert_eq!(
            rare(
                INTERFACE,
                count(&|seed| interface(seed, set), INTERFACE),
                least
            ),
            []
        );
    });
}

#[test]
fn settings_are_kept() {
    on_large_stack(|| {
        let mut allowed = Features::none();
        assert!(allowed.set("structs", true));
        assert!(!allowed.set("nothing like this", true));
        let set = Settings {
            allowed,
            mixing: 100,
            ..Settings::default()
        };
        for seed in 0..60 {
            let source = pure(seed, set).source();
            assert!(
                !source.contains("enum ")
                    && !source.contains("json.decode")
                    && !source.contains("float"),
                "{source}"
            );
        }
        let small = Settings {
            size: 1,
            depth: 1,
            ..Settings::default()
        };
        let large = Settings {
            size: 4,
            depth: 4,
            ..Settings::default()
        };
        let length = |set| {
            (0..20)
                .map(|seed| pure(seed, set).source().len())
                .sum::<usize>()
        };
        assert!(length(small) * 3 < length(large));
    });
}

/// Everything that a trait can have is there often, and the code for all types with a trait finds values of its types.
#[test]
fn traits_have_all_that_they_can_have() {
    on_large_stack(|| {
        let mut set = Settings {
            allowed: Features::none(),
            mixing: 100,
            stops: 0,
            ..Settings::default()
        };
        assert!(set.allowed.set("members", true));
        let (mut found, mut fine) = ([0; 9], 0);
        for seed in 0..200 {
            let case = pure(seed, set);
            let p = &case.program;
            let is_const = |f: &&Func| f.mode == Mode::Const;
            let mut asks = (p.asks.iter().flat_map(|(_, asks)| asks)).flat_map(|ask| &ask.types);
            let there = [
                p.traits.iter().any(|t| t.types.len() > 1),
                p.traits
                    .iter()
                    .any(|t| t.types.iter().any(|(_, asks)| !asks.is_empty())),
                p.traits.iter().any(|t| !t.defaults.is_empty()),
                p.traits.iter().any(|t| !t.above.is_empty()),
                p.impls.iter().any(|i| !i.params.is_empty()),
                p.funcs.iter().filter(is_const).any(|f| f.body.is_none()),
                (p.funcs.iter().filter(is_const))
                    .any(|f| matches!(f.owner, Owner::Trait(_)) && f.body.is_some()),
                asks.any(|(_, known)| matches!(known, Known::Is(_))),
                case.source().contains("Self."),
            ];
            for (there, found) in there.iter().zip(&mut found) {
                *found += usize::from(*there);
            }
            fine += usize::from(matches!(case.expected, Some((_, End::Fine))));
        }
        assert!(found.iter().all(|n| *n >= 20), "{found:?}");
        assert!(fine >= 190, "only {fine} of 200");
    });
}

/// Nearly all programs come to their end, and most of the others stop in a way that is meant to be
/// tested.
#[test]
fn most_programs_go_on_to_their_end() {
    on_large_stack(|| {
        let mut fine = 0;
        for seed in 0..300 {
            match case(seed).expected {
                Some((_, End::Fine)) | None => fine += 1,
                Some((_, End::Stop(_))) => {}
                Some((_, End::Unknown)) => {
                    panic!("seed {seed} has an unknown end as its prediction")
                }
            }
        }
        assert!(fine > 200, "only {fine} of 300");
    });
}

/// The two forms of a program do the same, also for the interpreter of this crate.
#[test]
fn changes_keep_the_meaning() {
    on_large_stack(|| {
        let mut changed = [0; WAYS.len()];
        for seed in 0..400 {
            let old = case(seed);
            let Some(expected) = &old.expected else {
                continue;
            };
            for (way, count) in WAYS.iter().zip(&mut changed) {
                let Some(new) = way.change(&old, &mut Rng::new(seed)) else {
                    continue;
                };
                *count += 1;
                // What it adds as text isn't known to the interpreter.
                if way.name() == "dead" {
                    continue;
                }
                assert_ne!(new.source(), old.source(), "seed {seed}, {}", way.name());
                let found = prediction(&new.program, new.app, &new.script);
                assert_eq!(
                    found.as_ref(),
                    Some(expected),
                    "seed {seed}, {}\n{}",
                    way.name(),
                    new.source()
                );
            }
        }
        assert!(changed.iter().all(|n| *n >= 20), "{changed:?}");
    });
}

/// A mistake is one change: the right and the wrong form are the same but for one place, and the
/// mark is in the text.
#[test]
fn mistakes_are_one_change() {
    on_large_stack(|| {
        let all = rules();
        let mut made = 0;
        for seed in 0..600 {
            let case = case(seed);
            let mut rng = Rng::new(seed);
            let mistake = if seed % 3 == 0 {
                rng.pick(&BREAKS).change(&case, &mut rng)
            } else {
                rng.pick(&all).within(&case, &mut rng)
            };
            let Some(mistake) = mistake else { continue };
            made += 1;
            assert_ne!(mistake.right, mistake.wrong, "seed {seed}");
            assert!(
                mistake.wrong.iter().any(|file| !file.marks.is_empty()),
                "seed {seed}: {} has no place",
                mistake.code
            );
            for file in &mistake.wrong {
                for mark in &file.marks {
                    assert!(
                        file.text.is_char_boundary(mark.start)
                            && file.text.is_char_boundary(mark.end),
                        "seed {seed}"
                    );
                }
            }
        }
        assert!(made > 400, "only {made}");
    });
}

#[test]
fn shrinking_leaves_what_matters() {
    on_large_stack(|| {
        let (mut tried, mut large) = (0, 0);
        for seed in 0..3000 {
            let case = pure(seed, Settings::default());
            let fails = |case: &Case| {
                let printed = case
                    .expected
                    .as_ref()
                    .is_some_and(|(lines, _)| lines.iter().any(|line| line.contains("true")));
                printed && case.source().contains("match ")
            };
            if !fails(&case) || tried == 100 {
                continue;
            }
            tried += 1;
            let small = shrink(case, Limits::default(), &mut |cases| {
                cases.iter().map(fails).collect()
            });
            assert!(fails(&small));
            // A trait or a struct that something still needs stays whole, so not every program gets as small as most do: about
            // 30 of 100 keep 450 characters or more. A few programs say nothing about that.
            let size = small.source().len();
            assert!(size < 1000, "seed {seed} is still\n{}", small.source());
            large += usize::from(size >= 450);
            assert!(
                size < 1000 && large <= 40,
                "seed {seed} is still\n{}",
                small.source()
            );
        }
        assert_eq!(tried, 100);
    });
}
