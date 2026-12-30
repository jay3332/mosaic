//! What the checker says about programs with one mistake.

use mosaic_base::Severity;
use mosaic_check::{Checked, Project, check};

use super::Finding;
use super::check::{is_foreseen, with_imports};
use crate::caught::each;
use crate::mistake::{File, Mistake};

/// One diagnostic of a file.
#[derive(Clone, Debug)]
struct Said {
    code: &'static str,
    is_warning: bool,
    /// Whether it can be about the program around the mistake.
    is_foreseen: bool,
    /// The file and the bytes in it.
    at: (usize, std::ops::Range<usize>),
    text: String,
}

fn package(files: &[File], names: impl Fn(usize) -> String) -> (Project, Vec<mosaic_base::FileId>) {
    let mut project = Project::new();
    let package = project.add_package("app", "app/");
    let ids = files
        .iter()
        .enumerate()
        .map(|(i, file)| {
            let (path, text) = (names(i), file.text.as_str());
            let language = path.strip_prefix("languages/");
            match language.and_then(|name| name.strip_suffix(".toml")) {
                Some(tag) => project.add_translations(package, tag, &path, text),
                None => project.add_file(package, &path, with_imports(text)),
            }
        })
        .collect();
    (project, ids)
}

fn said(project: &Project, checked: &Checked, ids: &[mosaic_base::FileId]) -> Vec<Said> {
    let mut all: Vec<Said> = (checked.diagnostics.iter())
        .filter_map(|d| {
            let file = ids.iter().position(|id| *id == d.span.file)?;
            Some(Said {
                code: d.code,
                is_warning: d.severity != Severity::Error,
                is_foreseen: is_foreseen(&project.sources().file(d.span.file).text, d),
                at: (file, d.span.start as usize..d.span.end as usize),
                text: mosaic_base::render::text(project.sources(), d, false),
            })
        })
        .collect();
    all.sort_by_key(|s| s.is_warning);
    all
}

/// Whether a place is in one of the marks, around one, or next to one.
fn is_there(file: &File, at: &std::ops::Range<usize>) -> bool {
    // An error about something that is missing can be at the next word, after the space.
    let next = |end: usize| end + file.text[end..].len() - file.text[end..].trim_start().len();
    file.marks
        .iter()
        .any(|mark| at.start <= next(mark.end) && mark.start <= next(at.end))
}

fn judge(mistake: &Mistake, right: &[Said], wrong: &[Said]) -> Option<Finding> {
    let code = mistake.code;
    // The programs around a mistake have names that nothing uses, changes that nothing reads, and
    // the like, and a mistake can make more of them.
    let is_usual = |said: &Said| {
        let usual = [
            "call.unnamed",
            "event.unheard",
            "name.unused",
            "needs.unused",
            "statement.lost_change",
            "statement.lost_error",
            "statement.unused",
            "statement.unreachable",
            "syntax.parens",
            "watch.never_starts",
            "watch.stops_itself",
        ];
        said.is_foreseen || said.is_warning && usual.contains(&said.code)
    };
    let is_meant =
        |said: &Said| said.code == code && is_there(&mistake.wrong[said.at.0], &said.at.1);
    let without_usual = |all: &[Said], is_meant: &dyn Fn(&Said) -> bool| -> Vec<Said> {
        let rest = all.iter().filter(|s| !is_usual(s) || is_meant(s));
        rest.cloned().collect()
    };
    let right = &without_usual(right, &|_| false)[..];
    let wrong = &without_usual(wrong, &is_meant)[..];
    let texts = |all: &[Said]| all.iter().map(|s| s.text.as_str()).collect::<String>();
    let source = |files: &[File]| {
        files
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join("\n--- next file\n")
    };
    let finding = |kind: String, said: &[Said], files: &[File]| {
        Some(Finding::new(
            kind,
            format!("{}\n{}", texts(said).trim_end(), source(files)),
        ))
    };
    // A rule that prints can stand in a function that a constant calls, and one that calculates can stop there. That tells nothing.
    let is_const = |s: &Said| matches!(s.code, "const.not_pure" | "const.stops");
    if !right.is_empty() && right.iter().all(is_const) {
        return None;
    }
    if let Some(first) = right.first() {
        return finding(
            format!("mistake {code}: the right form is {}", first.code),
            right,
            &mistake.right,
        );
    }
    let group = code.split('.').next().unwrap_or_default();
    let is_free =
        |s: &&Said| s.code == code || mistake.is_free && s.code.split('.').next() == Some(group);
    let is_other = |s: &&Said| mistake.others.contains(&s.code);
    let Some(found) = wrong.iter().find(is_free) else {
        if wrong.iter().any(|s| is_other(&s)) && wrong.iter().all(|s| is_other(&s)) {
            return None;
        }
        let kind = wrong
            .first()
            .map_or("nothing is said".to_string(), |first| {
                format!("it is {}", first.code)
            });
        return finding(format!("mistake {code}: {kind}"), wrong, &mistake.wrong);
    };
    if found.is_warning != mistake.is_warning {
        return finding(
            format!("mistake {code}: the other severity"),
            wrong,
            &mistake.wrong,
        );
    }
    if !is_there(&mistake.wrong[found.at.0], &found.at.1) {
        return finding(
            format!("mistake {code}: at another place"),
            wrong,
            &mistake.wrong,
        );
    }
    if let Some(other) = wrong.iter().find(|s| !is_free(s) && !is_other(s)) {
        return finding(
            format!("mistake {code}: also {}", other.code),
            wrong,
            &mistake.wrong,
        );
    }
    (wrong.iter().filter(is_free).count() > 1)
        .then(|| {
            finding(
                format!("mistake {code}: more than once"),
                wrong,
                &mistake.wrong,
            )
        })
        .flatten()
}

fn alone(files: &[File]) -> Vec<Said> {
    let (project, ids) = package(files, |i| files[i].path.clone());
    said(&project, &check(&project), &ids)
}

/// What is said about files with the same names that are changed after a first check, as in an
/// editor. It must be the same as for a new project.
fn after_edit(old: &[File], new: &[File]) -> Vec<Said> {
    let (mut project, ids) = package(old, |i| old[i].path.clone());
    check(&project);
    for (id, file) in ids.iter().zip(new) {
        project.set_file(*id, with_imports(&file.text));
    }
    said(&project, &check(&project), &ids)
}

/// Looks at one program with a mistake by itself.
fn judge_alone(mistake: &Mistake) -> Option<Finding> {
    let wrong = alone(&mistake.wrong);
    let paths = |files: &[File]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    if paths(&mistake.right) == paths(&mistake.wrong) {
        let texts = |all: &[Said]| all.iter().map(|s| s.text.as_str()).collect::<String>();
        let (new, edited) = (
            texts(&wrong),
            texts(&after_edit(&mistake.right, &mistake.wrong)),
        );
        if new != edited {
            let detail = format!("a new project:\n{new}\nafter an edit:\n{edited}");
            return Some(Finding::new(
                format!("mistake {}: another answer after an edit", mistake.code),
                detail,
            ));
        }
    }
    judge(mistake, &alone(&mistake.right), &wrong)
}

/// What is wrong with programs, also if the checker panics for one or for some of them together.
pub fn judged(all: &[Mistake]) -> Vec<Option<Finding>> {
    let broken = |finding: Finding| {
        Some(Finding {
            kind: format!("mistake: {}", finding.kind),
            ..finding
        })
    };
    let source = |mistake: &Mistake| {
        let texts = mistake.wrong.iter().map(|file| file.text.as_str());
        format!(
            "// {}\n{}",
            mistake.code,
            texts.collect::<Vec<_>>().join("\n")
        )
    };
    each(all, mistakes, broken, source)
}

/// Checks the right and the wrong form of programs, many at once: first the right forms, and then
/// the wrong ones as an edit.
fn mistakes(all: &[Mistake]) -> Vec<Option<Finding>> {
    // Files that don't belong together are checked as modules of one package, and what isn't as it
    // should be is looked at again.
    let single: Vec<usize> = (0..all.len())
        .filter(|i| all[*i].right.len() == 1 && all[*i].wrong.len() == 1)
        .collect();
    let right: Vec<File> = single.iter().map(|i| all[*i].right[0].clone()).collect();
    let (mut project, ids) = package(&right, |i| format!("p{i}.mos"));
    let right = said(&project, &check(&project), &ids);
    for (id, i) in ids.iter().zip(&single) {
        project.set_file(*id, with_imports(&all[*i].wrong[0].text));
    }
    let wrong = said(&project, &check(&project), &ids);
    let of = |said: &[Said], i: usize| -> Vec<Said> {
        said.iter()
            .filter(|s| s.at.0 == i)
            .map(|s| Said {
                at: (0, s.at.1.clone()),
                ..s.clone()
            })
            .collect()
    };
    (all.iter().enumerate())
        .map(|(i, mistake)| {
            if let Some(at) = single.iter().position(|s| *s == i)
                && judge(mistake, &of(&right, at), &of(&wrong, at)).is_none()
            {
                return None;
            }
            judge_alone(mistake)
        })
        .collect()
}
