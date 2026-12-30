//! Whatever somebody types, it is checked, formatted and shown in an editor. `mosaic-fuzz hunt unfinished` tries it with as many programs as
//! there is time for.
#![cfg(feature = "editor")]

use std::path::Path;
use std::time::Duration;

use mosaic_fuzz::caught::each;
use mosaic_fuzz::command::on_large_stack;
use mosaic_fuzz::compare::Finding;
use mosaic_fuzz::compare::parts::TOGETHER;
use mosaic_fuzz::unfinished::look::Looker;
use mosaic_fuzz::unfinished::{USUAL, Unfinished, read};

#[test]
fn unfinished_programs_are_answered() {
    on_large_stack(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let all = read(&USUAL.map(|folder| root.join(folder))).expect("they can be read");
        assert!(all.len() > 2000, "only {}", all.len());
        // Builds that aren't optimized run beside many others.
        let mut looker = Looker::new(&[], Duration::from_secs(60)).expect("all parts are there");
        let mut found: Vec<Finding> = Vec::new();
        for start in (0..320).step_by(TOGETHER) {
            let made: Vec<(u64, Unfinished)> = (start..start + TOGETHER as u64)
                .map(|seed| (seed, Unfinished::new(&all, seed)))
                .collect();
            let look = |some: &[(u64, Unfinished)]| {
                let texts: Vec<&str> = some.iter().map(|(_, one)| one.text.as_str()).collect();
                let mut found = vec![None; some.len()];
                found[0] = looker.together(&texts);
                found
            };
            let together = each(&made, look, Some, |(_, one)| one.text.clone());
            found.extend(together.into_iter().flatten());
            // An editor asks a lot about each.
            for (seed, one) in made.iter().step_by(4) {
                for finding in looker.alone(&one.text, &one.places(*seed)) {
                    let detail = format!("{}\nseed {seed}\n{}", finding.detail, one.text);
                    found.push(Finding { detail, ..finding });
                }
            }
        }
        let found: Vec<String> = (found.iter())
            .map(|finding| format!("{}\n{}", finding.kind, finding.detail))
            .collect();
        assert!(found.is_empty(), "{}", found.join("\n\n"));
    });
}
