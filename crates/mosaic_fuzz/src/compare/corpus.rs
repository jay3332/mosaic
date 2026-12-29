//! Programs that once showed a mistake in some part of Mosaic, each in a file that says what is
//! right.
//!
//! A file is a program, and after it comments that say what must happen:
//!
//! ```text
//! // prints "1"
//! // prints "two\nlines"
//! // stops with int.overflow
//! ```
//!
//! as in [`report`], or for a program that is wrong, the codes and the lines in which the checker
//! must report them:
//!
//! ```text
//! // error type.mismatch in line 3
//! // warning name.unused in line 4
//! ```

use std::path::{Path, PathBuf};

use mosaic_base::Severity;

use super::check::{PATH, checked};
use super::parts::Parts;
use super::{Ending, Finding, Job, Outcome, report};

/// A file of the corpus.
#[derive(Clone, Debug)]
pub struct Entry {
    /// The program.
    pub source: String,
    /// What must happen.
    pub right: Right,
}

/// What a program of the corpus must do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Right {
    /// It runs, and does this.
    Runs(Outcome),
    /// The checker says these codes, and nothing else: whether it is a warning, the code and the
    /// line.
    Says(Vec<(bool, String, usize)>),
}

impl Entry {
    /// Reads a file.
    pub fn read(text: &str) -> Result<Self, String> {
        let comments: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("// "))
            .collect();
        let runs = report::read(&comments.join("\n"))?;
        let mut says = Vec::new();
        for comment in &comments {
            if let [kind @ ("error" | "warning"), code, "in", "line", line] =
                comment.split(' ').collect::<Vec<_>>()[..]
            {
                let line = line.parse().map_err(|_| format!("`{line}` isn't a line"))?;
                says.push((kind == "warning", code.to_string(), line));
            }
        }
        let right = match runs {
            Some(outcome) if says.is_empty() => Right::Runs(outcome),
            None if !says.is_empty() => Right::Says(says),
            _ => {
                return Err(
                    "it must say either how the program ends, or what the checker reports"
                        .to_string(),
                );
            }
        };
        Ok(Self {
            source: text.to_string(),
            right,
        })
    }

    /// The text of a new file for a program that runs. Nothing if it isn't known how it ends.
    pub fn written(source: &str, right: &Outcome) -> Option<String> {
        if !matches!(right.end, Ending::Fine | Ending::Stop(_)) {
            return None;
        }
        let comments: String = report::written(right)
            .lines()
            .map(|line| format!("// {line}\n"))
            .collect();
        Some(format!("{}\n\n{comments}", source.trim_end()))
    }

    /// What isn't right about it with these parts.
    pub fn findings(&self, parts: &mut Parts) -> Vec<Finding> {
        let mut found: Vec<Finding> = Vec::new();
        match &self.right {
            Right::Runs(right) => {
                let job = Job::of_file(self.source.clone());
                found = parts.look_at_file(job, Some(right.clone())).1;
            }
            Right::Says(right) => {
                let (project, checked) = checked(&self.source);
                let mut said: Vec<(bool, String, usize)> = (checked.diagnostics.iter())
                    .map(|d| {
                        let file = project.sources().file(d.span.file);
                        let line = file.text[..d.span.start as usize].matches('\n').count() + 1;
                        // The checker may also say something about a file of the library, which no program of the corpus expects.
                        let code = match file.path == PATH {
                            true => d.code.to_string(),
                            false => format!("{} in {}", d.code, file.path),
                        };
                        (d.severity != Severity::Error, code, line)
                    })
                    .collect();
                said.sort();
                let mut right = right.clone();
                right.sort();
                if said != right {
                    let texts = checked
                        .diagnostics
                        .iter()
                        .map(|d| mosaic_base::render::text(project.sources(), d, false));
                    let detail = format!(
                        "it must say {right:?}, but says\n{}",
                        texts.collect::<String>()
                    );
                    found.push(Finding::new(kind_of(&right, &said), detail));
                }
            }
        }
        found
    }
}

/// The kind of finding when a program with one mistake gets another answer, by the names that random mistakes have.
fn kind_of(right: &[(bool, String, usize)], said: &[(bool, String, usize)]) -> String {
    let [(_, code, _)] = right else {
        return "check: another answer".to_string();
    };
    let is_there = said.iter().any(|(_, other, _)| other == code);
    let what = match said.iter().find(|(_, other, _)| other != code) {
        Some((_, other, _)) if is_there => format!("also {other}"),
        Some((_, other, _)) => format!("it is {other}"),
        None if is_there => "another place".to_string(),
        None => "nothing is said".to_string(),
    };
    format!("mistake {code}: {what}")
}

/// The programs in a folder, in the order of their names.
pub fn programs(folder: &Path) -> Result<Vec<(PathBuf, Entry)>, String> {
    let files = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut paths: Vec<PathBuf> = files
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|e| e == "mos"))
        .collect();
    paths.sort();
    let read = |path: PathBuf| {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let entry = Entry::read(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((path, entry))
    };
    paths.into_iter().map(read).collect()
}

/// The folder of the corpus of this crate.
pub fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_can_be_read() {
        let right = Outcome {
            lines: vec![
                "a \"b\" \\ \u{7f}".into(),
                "two\nlines".into(),
                String::new(),
            ],
            trees: Vec::new(),
            end: Ending::Stop("int.overflow".into()),
        };
        let text = Entry::written("func main() {}\n", &right).expect("it runs");
        assert_eq!(
            Entry::read(&text).expect("it can be read").right,
            Right::Runs(right)
        );
    }

    #[test]
    fn a_file_must_say_what_is_right() {
        assert!(Entry::read("func main() {}\n").is_err());
        assert!(Entry::read("func main() {}\n// ends\n// error a.b in line 1\n").is_err());
        let entry = Entry::read("a\n// error a.b in line 1\n// warning c.d in line 2\n")
            .expect("it can be read");
        assert_eq!(
            entry.right,
            Right::Says(vec![(false, "a.b".into(), 1), (true, "c.d".into(), 2)])
        );
    }
}
