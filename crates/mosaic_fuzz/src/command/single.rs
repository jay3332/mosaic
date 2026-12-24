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
    let main = Some(o.words.get(2).cloned().unwrap_or_else(|| "main".to_string()));
    let job = Job { source, app: "App".to_string(), main, script: Vec::new() };
    match Checker::default().accepts(&[&job.source]).remove(0) {
        Ok(accepted) => {
            let plain = Interpreter::run_program(&accepted.program, accepted.file, &job);
            for line in &plain.lines {
                println!("{line}");
            }
            println!("// it {}", plain.end);
            found.extend(compare(&plain, "opt", &Interpreter::run_program(&accepted.fast, accepted.file, &job)).err());
        }
        Err(finding) => found.push(finding),
    }
    for finding in &found {
        println!("{}\n{}", finding.kind, finding.detail);
    }
    Ok(found.is_empty())
}

/// Makes a file smaller as long as a command ends with 0 for it: `reduce <file> <command> [arguments]`. The command gets the
/// path of the program that is tried as its last argument.
pub(super) fn reduce(o: &Options) -> Result<bool, String> {
    let path = o.words.get(1).ok_or("which file?")?;
    let command = o.words.get(2).ok_or("which command?")?;
    let source = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let tried = Path::new(path).with_extension("tried.mos");
    let mut problem = None;
    let mut holds = |source: &String| {
        let result = std::fs::write(&tried, source).and_then(|()| Command::new(command).args(&o.words[3..]).arg(&tried).output());
        match result {
            Ok(output) => output.status.success(),
            Err(e) => {
                problem = Some(format!("{command}: {e}"));
                false
            }
        }
    };
    if !holds(&source) {
        return Err(problem.unwrap_or_else(|| "the command doesn't end with 0 for the file itself".to_string()));
    }
    let small = text::shrink(&source, Limits::default(), &mut |sources| sources.iter().map(&mut holds).collect());
    let _ = std::fs::remove_file(&tried);
    print!("{small}");
    Ok(true)
}
