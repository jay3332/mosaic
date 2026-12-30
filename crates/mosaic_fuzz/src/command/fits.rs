//! Whether the components of a program fit, as `mosaic check --strict` will ask it, and as the tests of `mosaic_prove` ask it of the library.

use std::path::Path;
use std::time::Instant;

use mosaic_base::render;
use mosaic_check::{check, load};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::check::{Checker, Options as Asked};
use mosaic_prove::prove::Prover;

use super::Options;

/// Asks it of each component of a package or a file, or of those with this in their name, also in the library: `fits <path> [name]`. Shows how
/// long each answer took and what stands in the way, and with a name how much the solver has to know. Says whether all of them fit.
pub(super) fn fits(o: &Options) -> Result<bool, String> {
    let path = o.words.get(1).ok_or("which package or file?")?;
    let project = load(Path::new(path)).project;
    let checked = check(&project);
    let sources = project.sources();
    if let Some(wrong) = checked.diagnostics.iter().find(|found| found.is_error()) {
        return Err(render::text(sources, wrong, false));
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(checked.program, &options).map_err(|wrong| wrong.message)?;
    let mut prover = Prover::new(&program);
    if let Some(steps) = o.steps {
        prover.options.steps = steps;
    }
    let asked = Asked {
        strict: true,
        fixes: false,
        ..Asked::default()
    };
    let checker = Checker::new(&prover, sources, asked);
    let mut all_fit = true;
    for (id, comp) in program.comps.iter_enumerated() {
        let is_meant = match o.words.get(2) {
            Some(name) => comp.name.as_str().contains(name.as_str()),
            None => !sources.file(comp.span.file).path.starts_with("std/"),
        };
        if !is_meant {
            continue;
        }
        let start = Instant::now();
        let found = checker.component(id);
        print!(
            "{}: {} findings in {:.1?}",
            comp.name,
            found.len(),
            start.elapsed()
        );
        // To make it once more takes a while.
        if o.words.get(2).is_some_and(|name| !name.is_empty()) {
            let facts = prover.case(id, &[], 1).machine.g.cx.solver.facts().len();
            print!(", {facts} facts");
        }
        println!();
        for found in &found {
            print!("{}", render::text(sources, found, false));
        }
        all_fit &= found.is_empty();
    }
    Ok(all_fit)
}
