//! Programs from files.

use std::path::Path;
use std::process::Command;

use super::Options;
use crate::shrink::{Limits, text};

/// Runs a file in all parts, and shows what they say: `try <file> [function]`.
#[cfg(feature = "interp")]
pub(super) fn try_file(o: &Options) -> Result<bool, String> {
    use crate::compare::check::Checker;
    use crate::compare::interp::Interpreter;
    use crate::compare::{Job, compare, syntax};

    let path = o.words.get(1).ok_or("which file?")?;
    let source = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut found: Vec<_> = syntax::accepts(&source).err().into_iter().collect();
    let mut job = Job::of_file(source);
    job.main = o.words.get(2).cloned().or(job.main);
    match Checker::default().accepts(&[&job.source]).remove(0) {
        Ok(accepted) => {
            let plain = Interpreter::run_program(&accepted.program, accepted.file, &job);
            for line in &plain.lines {
                println!("{line}");
            }
            println!("// it {}", plain.end);
            found.extend(
                compare(
                    &plain,
                    "opt",
                    &Interpreter::run_program(&accepted.fast, accepted.file, &job),
                )
                .err(),
            );
        }
        Err(finding) => found.push(finding),
    }
    for finding in &found {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(found.is_empty())
}

/// Looks at all programs of the corpus or another folder, and says which are right: `corpus
/// [folder]`.
#[cfg(feature = "interp")]
pub(super) fn corpus(o: &Options) -> Result<bool, String> {
    use crate::compare::corpus;

    let folder = o
        .words
        .get(1)
        .map_or_else(corpus::folder, std::path::PathBuf::from);
    let mut is_right = true;
    for (path, entry) in corpus::programs(&folder)? {
        let found = entry.findings();
        is_right &= found.is_empty();
        println!(
            "{}: {}",
            path.display(),
            if found.is_empty() { "right" } else { "wrong" }
        );
        for finding in found {
            println!(
                "  {}",
                format!("{}\n{}", finding.kind, finding.detail)
                    .trim_end()
                    .replace('\n', "\n  ")
            );
        }
    }
    Ok(is_right)
}

/// Makes a file smaller as long as a command ends with 0 for it: `reduce <file> <command>
/// [arguments]`. The command gets the path of the program that is tried as its last argument.
pub(super) fn reduce(o: &Options) -> Result<bool, String> {
    let path = o.words.get(1).ok_or("which file?")?;
    let command = o.words.get(2).ok_or("which command?")?;
    let source = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let tried = Path::new(path).with_extension("tried.mos");
    let mut problem = None;
    let mut holds = |source: &String| {
        let result = std::fs::write(&tried, source).and_then(|()| {
            Command::new(command)
                .args(&o.words[3..])
                .arg(&tried)
                .output()
        });
        match result {
            Ok(output) => output.status.success(),
            Err(e) => {
                problem = Some(format!("{command}: {e}"));
                false
            }
        }
    };
    if !holds(&source) {
        return Err(problem
            .unwrap_or_else(|| "the command doesn't end with 0 for the file itself".to_string()));
    }
    let small = text::shrink(&source, Limits::default(), &mut |sources| {
        sources.iter().map(&mut holds).collect()
    });
    let _ = std::fs::remove_file(&tried);
    print!("{small}");
    Ok(true)
}
