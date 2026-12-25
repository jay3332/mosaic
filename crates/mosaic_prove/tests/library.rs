//! What `mosaic check --strict` says about the real library and the examples, compiled by the checker.
//!
//! `MOSAIC_PROVE_SHOW=1` prints every message, and `MOSAIC_PROVE_ONLY=Slider` looks at one component.

#![allow(missing_docs)]

use std::collections::HashSet;
use std::time::{Duration, Instant};

use mosaic_base::{SourceMap, Span, render};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{CompId, Expr, ExprKind, Program, Theme};
use mosaic_prove::check::{Checker, Options};
use mosaic_prove::prove::Prover;

/// The share of components, in percent, for which there has to be an answer.
const ANSWERED: usize = 85;

/// The values of the standard theme as constants: `color.text` is `color_text`.
fn theme_as_constants() -> String {
    let theme = include_str!("../../../std/ui/theme.mos");
    let (_, theme) = theme.split_once("export theme Base {\n").expect("a theme");
    let (theme, _) = theme.split_once("\n}\n").expect("its end");
    let lines = || {
        theme
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
    };
    let groups: Vec<_> = lines()
        .filter_map(|line| line.strip_prefix("  ")?.strip_suffix(" {"))
        .filter(|name| name.chars().all(|c| c.is_ascii_lowercase()))
        .collect();
    let mut group = None;
    let mut out = String::new();
    for line in lines() {
        if let Some(name) = groups.iter().find(|name| line == format!("  {name} {{")) {
            group = Some(name);
        } else if group.is_some() && line == "  }" {
            group = None;
        } else if let Some(name) = group
            && line.starts_with(|c: char| c == ' ')
            && !line.starts_with("     ")
            && !line.is_empty()
        {
            out += &format!("const {name}_{}\n", line.trim_start());
        } else {
            out += &format!("{line}\n");
        }
    }
    for name in groups {
        for before in [" ", "(", "-"] {
            out = out.replace(&format!("{before}{name}."), &format!("{before}{name}_"));
        }
    }
    out
}

/// Gives the program the standard theme, as long as the checker makes only the names and types of tokens.
fn add_theme(program: &mut Program) {
    if !program.themes.is_empty() {
        return;
    }
    let global = |name: String| {
        let mut all = program.globals.iter_enumerated();
        let (id, _) = all.find(|(_, global)| global.name == name.as_str())?;
        Some(ExprKind::Global(id))
    };
    let tokens = program.tokens.iter().map(|token| Expr {
        kind: global(token.name.as_str().replace('.', "_"))
            .unwrap_or_else(|| panic!("no value for `{}`", token.name)),
        ty: token.ty,
        span: Span::default(),
    });
    let theme = Theme {
        name: "Base".into(),
        values: tokens.collect(),
        spans: program.tokens.iter().map(|_| Span::default()).collect(),
        span: Span::default(),
    };
    program.themes.push(theme);
}

/// Every component of a file, of the parts of the library that it uses, and of those that need no types. `None` if the file has mistakes,
/// which is for another test to say.
fn compile(path: &str, source: &str) -> Option<(Project, Program)> {
    let project = Project::single(path, format!("{source}\n{}", theme_as_constants()));
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|found| found.is_error()) {
        println!("{path} isn't looked at: {}", found.message);
        return None;
    }
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let mut program = mono_with(checked.program, &options).expect("a program that ends");
    add_theme(&mut program);
    Some((project, program))
}

fn sources() -> Vec<(String, String)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let files = std::fs::read_dir(folder).expect("the examples");
    let files = files.map(|file| file.expect("a file").path());
    let mut files: Vec<_> = files
        .filter(|path| path.extension().is_some_and(|e| e == "mos"))
        .collect();
    files.sort();
    let read = |path: std::path::PathBuf| {
        let source = std::fs::read_to_string(&path).expect("a text");
        (
            path.file_name().unwrap().to_string_lossy().into_owned(),
            source,
        )
    };
    files.into_iter().map(read).collect()
}

/// How long this thread has been running, which other programs matter less for than for the time.
fn at_work() -> Duration {
    static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    let known = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
    let nanos = known.and_then(|text| text.split(' ').next()?.parse().ok());
    nanos.map_or_else(|| START.elapsed(), Duration::from_nanos)
}

/// Shows what is said about a component. Whether everything about it is known, and how long that took.
fn look(
    checker: &Checker<'_, '_>,
    sources: &SourceMap,
    comp: CompId,
    name: &str,
) -> (bool, Duration) {
    let start = at_work();
    let said = checker.component(comp);
    let time = at_work() - start;
    let is_known = said.iter().all(|found| found.code != "spec.unknown");
    let codes: Vec<_> = said.iter().map(|found| found.message.as_str()).collect();
    println!(
        "{name}: {time:?} {}",
        if said.is_empty() {
            "fits".into()
        } else {
            codes.join("; ")
        }
    );
    if std::env::var_os("MOSAIC_PROVE_SHOW").is_some() {
        for found in &said {
            println!("{}", render::text(sources, found, false));
        }
    }
    (is_known, time)
}

#[test]
fn there_is_an_answer_for_most_components() {
    let only = std::env::var("MOSAIC_PROVE_ONLY").unwrap_or_default();
    let options = Options {
        strict: true,
        fixes: false,
        ..Options::default()
    };
    let mut seen = HashSet::new();
    let (mut all, mut known) = (0, 0);
    let mut slowest = Vec::new();
    for (path, source) in sources() {
        let Some((project, program)) = compile(&path, &source) else {
            continue;
        };
        let sources = project.sources();
        let prover = Prover::new(&program);
        let checker = Checker::new(&prover, sources, options);
        for (id, comp) in program.comps.iter_enumerated() {
            let place = sources.file(comp.span.file).path.to_string();
            let name = format!("{place} {}", comp.name);
            if !name.contains(&only) || !seen.insert(name.clone()) {
                continue;
            }
            let (is_known, time) = look(&checker, sources, id, &name);
            all += 1;
            known += usize::from(is_known);
            slowest.push((time, name));
        }
    }
    slowest.sort();
    println!("{known} of {all} components have an answer");
    for (time, name) in slowest.iter().rev().take(8) {
        println!("  {name}: {time:?}");
    }
    assert!(
        all > 0 && known * 100 >= all * ANSWERED,
        "only {known} of {all}"
    );
}
