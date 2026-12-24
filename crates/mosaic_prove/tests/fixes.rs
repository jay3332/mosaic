//! Every change that is offered for the programs in `tests/messages` is made and looked at again.

#![allow(missing_docs)]

mod small;

use mosaic_base::{Diagnostic, Edit, FixStatus};
use mosaic_prove::check::{Checker, Options};
use mosaic_prove::prove::Prover;

const PROGRAMS: [(&str, &str); 4] = [
    ("overflow", include_str!("messages/overflow.mos")),
    ("strict", include_str!("messages/strict.mos")),
    ("specs", include_str!("messages/specs.mos")),
    ("remedies", include_str!("messages/remedies.mos")),
];

fn problems(source: &str, options: Options) -> Vec<Diagnostic> {
    let program = small::compile(source);
    let files = small::files(source);
    let prover = Prover::new(&program);
    Checker::new(&prover, &files, options).program()
}

fn with_edits(source: &str, edits: &[Edit]) -> String {
    let mut edits = edits.to_vec();
    edits.sort_by_key(|edit| edit.span.start);
    let mut changed = source.to_owned();
    for edit in edits.iter().rev() {
        let place = edit.span.start as usize..edit.span.end as usize;
        changed.replace_range(place, &edit.text);
    }
    changed
}

#[test]
fn what_is_offered_helps() {
    let mut count = 0;
    for (name, source) in PROGRAMS {
        let options = Options {
            strict: name == "strict",
            ..Options::default()
        };
        let before = problems(source, options);
        for problem in &before {
            for fix in &problem.fixes {
                let changed = with_edits(source, &fix.edits);
                assert_eq!(fix.status, FixStatus::Proved);
                let options = Options {
                    fixes: false,
                    ..options
                };
                let after = problems(&changed, options);
                let left: Vec<_> = after.iter().map(|d| &d.message).collect();
                assert!(
                    after.len() < before.len(),
                    "{}: {} doesn't help in\n{changed}\n{left:#?}",
                    problem.message,
                    fix.title
                );
                count += 1;
            }
        }
    }
    assert!(count >= 12, "only {count} fixes");
}
