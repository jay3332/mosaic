//! What several tests need.

#![allow(dead_code)]

pub mod asked;
pub mod changes;
pub mod dice;

use mosaic_base::{Diagnostic, Fix};
use mosaic_check::{Checked, Project, check, codes, diagnose};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::validate::{Stage, validate};
use mosaic_ir::{Program, print};

/// A project from a text, which can have several files.
pub fn project(text: &str) -> Project {
    let mut project = Project::new();
    let package = project.add_package("example", "example/");
    for (path, text) in codes::files(text) {
        let language = path
            .strip_prefix("languages/")
            .and_then(|name| name.strip_suffix(".toml"));
        if mosaic_base::source::is_code(path) {
            project.add_file(package, path, text);
        } else if let Some(tag) = language {
            project.add_translations(package, tag, path, text);
        } else {
            project.add_asset(package, path, text);
        }
    }
    project
}

/// Checks a project, and that nothing is said about the library.
pub fn check_all(project: &Project) -> Checked {
    let checked = check(project);
    let in_library = |span: mosaic_base::Span| project.is_std(span.file);
    if let Some(d) = checked.diagnostics.iter().find(|d| in_library(d.span)) {
        let shown = mosaic_base::render::text(project.sources(), d, false);
        panic!("the library has a mistake: {shown}");
    }
    checked
}

/// What is wrong with a project, from checking only what it uses of the library. That takes a small part of the time of [`check_all`], and
/// [`same_with_less`] makes sure for each case that it says the same.
pub fn check_used(project: &Project) -> Vec<Diagnostic> {
    let mut found = diagnose(project).diagnostics;
    found.retain(|d| !project.is_std(d.span.file));
    found
}

/// Whether checking only what is used of the library says the same. If not, the first thing that is different.
///
/// What is said about the library itself doesn't count. It has no mistakes, but a program can give a type of the library a
/// member whose name then hides another one there.
pub fn same_with_less(project: &Project, checked: &Checked) -> Result<(), String> {
    let less = diagnose(project).diagnostics;
    let in_program = |d: &&Diagnostic| !project.is_std(d.span.file);
    let all: Vec<_> = checked.diagnostics.iter().filter(in_program).collect();
    let less: Vec<_> = less.iter().filter(in_program).collect();
    if all == less {
        return Ok(());
    }
    let mut pairs = (0..all.len().max(less.len())).map(|i| (all.get(i), less.get(i)));
    let pair = pairs.find(|(a, b)| a != b);
    Err(format!("`check` and `diagnose` differ: {pair:#?}"))
}

/// What is wrong with the code for a program without errors, before and after the next steps.
pub fn sound(program: Program) -> Vec<String> {
    let problems = validate(&program, Stage::Checked);
    if !problems.is_empty() {
        return named("after checking", problems, &program);
    }
    let options = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = match mono_with(program, &options) {
        Ok(program) => program,
        Err(error) => return vec![format!("mono: {}", error.message)],
    };
    let problems = validate(&program, Stage::Mono);
    if !problems.is_empty() {
        return named("after mono", problems, &program);
    }
    let program = opt(program, &OptOptions::default());
    let problems = validate(&program, Stage::Mono);
    named("after opt", problems, &program)
}

fn named(when: &str, problems: Vec<String>, program: &Program) -> Vec<String> {
    let text = print::program(program);
    let shown = |problem: String| {
        // The function that it is about, if it names one.
        let mut words = problem.split(['`', ' ', ':', ',']);
        let func = words.find(|w| w.contains('#') && text.contains(*w));
        let code = func.and_then(|f| {
            let at = text.find(&format!("fn {f}"))?;
            let end = text[at..].find("\nfn ").map_or(text.len(), |e| at + e);
            Some(
                text[at..]
                    .chars()
                    .take((end - at).min(1500))
                    .collect::<String>(),
            )
        });
        format!("{when}: {problem}\n{}", code.unwrap_or_default())
    };
    problems.into_iter().take(5).map(shown).collect()
}

/// A text after a fix. `None` if the places in it make no sense.
pub fn apply(project: &Project, text: &str, fix: &Fix) -> Option<String> {
    // Where each file begins in the text.
    let files = codes::files(text).into_iter();
    let starts: Vec<(String, usize, usize)> = files
        .map(|(path, part)| {
            let start = part.as_ptr() as usize - text.as_ptr() as usize;
            let path = match mosaic_base::source::is_code(path) {
                true => format!("example/{path}"),
                false => path.to_owned(),
            };
            (path, start, start + part.len())
        })
        .collect();
    let mut edits = Vec::new();
    for edit in &fix.edits {
        let path = &project.sources().file(edit.span.file).path;
        // Files that aren't modules are shown without the folder of the package.
        let is_same = |name: &str| name == path || name.strip_prefix("example/") == Some(path);
        let (_, first, last) = starts.iter().find(|(name, ..)| is_same(name))?;
        let (start, end) = (
            first + edit.span.start as usize,
            first + edit.span.end as usize,
        );
        if start > end || end > *last {
            return None;
        }
        edits.push((start, end, &edit.text));
    }
    edits.sort_by_key(|(start, end, _)| std::cmp::Reverse((*start, *end)));
    let mut text = text.to_owned();
    for (start, end, new) in edits {
        if !text.is_char_boundary(start) || !text.is_char_boundary(end) {
            return None;
        }
        text.replace_range(start..end, new);
    }
    Some(text)
}
