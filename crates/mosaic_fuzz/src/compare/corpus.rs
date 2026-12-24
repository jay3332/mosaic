//! Programs that once showed a mistake in some part of Mosaic, each in a file that says what is right.
//!
//! A file is a program, and after it comments that say what must happen:
//!
//! ```text
//! // prints "1"
//! // prints "two\nlines"
//! // stops with int.overflow
//! ```
//!
//! or `// ends` if it comes to its end, or for a program that is wrong, the code and the lines in which the checker must report it:
//!
//! ```text
//! // error type.mismatch in line 3
//! // warning name.unused in line 4
//! ```

use std::path::{Path, PathBuf};

use mosaic_base::Severity;

use super::check::{Checker, checked};
use super::interp::Interpreter;
use super::{Ending, Finding, Job, Outcome, compare, syntax};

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
    /// The checker says these codes, and nothing else: whether it is a warning, the code and the line.
    Says(Vec<(bool, String, usize)>),
}

/// A text as it stands after `// prints`.
fn quoted(line: &str) -> String {
    let mut out = String::from("\"");
    for c in line.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn unquoted(text: &str) -> Option<String> {
    let mut rest = text.trim().strip_prefix('"')?.strip_suffix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = rest.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match rest.next()? {
            'n' => out.push('\n'),
            'u' => {
                let digits: String = rest.by_ref().skip(1).take_while(|c| *c != '}').collect();
                out.push(char::from_u32(u32::from_str_radix(&digits, 16).ok()?)?);
            }
            c => out.push(c),
        }
    }
    Some(out)
}

impl Entry {
    /// Reads a file.
    pub fn read(text: &str) -> Result<Self, String> {
        let (mut lines, mut end, mut said) = (Vec::new(), None, Vec::new());
        for comment in text.lines().filter_map(|line| line.strip_prefix("// ")) {
            let words: Vec<&str> = comment.split(' ').collect();
            match words[..] {
                ["prints", ..] => {
                    lines.push(unquoted(&comment["prints".len()..]).ok_or_else(|| format!("`{comment}` isn't a text in quotes"))?);
                }
                ["ends"] => end = Some(Ending::Fine),
                ["stops", "with", code] => end = Some(Ending::Stop(code.to_string())),
                [kind @ ("error" | "warning"), code, "in", "line", line] => {
                    let line = line.parse().map_err(|_| format!("`{line}` isn't a line"))?;
                    said.push((kind == "warning", code.to_string(), line));
                }
                _ => {}
            }
        }
        let right = match end {
            Some(end) if said.is_empty() => Right::Runs(Outcome { lines, trees: Vec::new(), end }),
            None if !said.is_empty() && lines.is_empty() => Right::Says(said),
            _ => return Err("it must say either how the program ends, or what the checker reports".to_string()),
        };
        Ok(Self { source: text.to_string(), right })
    }

    /// The text of a new file for a program that runs.
    pub fn written(source: &str, right: &Outcome) -> Option<String> {
        let mut out = format!("{}\n\n", source.trim_end());
        right.lines.iter().for_each(|line| out.push_str(&format!("// prints {}\n", quoted(line))));
        match &right.end {
            Ending::Fine => out.push_str("// ends\n"),
            Ending::Stop(code) => out.push_str(&format!("// stops with {code}\n")),
            Ending::TooLong | Ending::Broken(_) => return None,
        }
        Some(out)
    }

    /// What isn't right about it with the parts of this build.
    pub fn findings(&self) -> Vec<Finding> {
        let mut found: Vec<Finding> = Vec::new();
        match &self.right {
            Right::Runs(right) => {
                found.extend(syntax::accepts(&self.source).err());
                match Checker::default().accepts(&[&self.source]).remove(0) {
                    Ok(accepted) => {
                        let job = Job::of_file(self.source.clone());
                        let run = |program| Interpreter::run_program(program, accepted.file, &job);
                        found.extend(compare(right, "interp", &run(&accepted.program)).err());
                        found.extend(compare(right, "opt", &run(&accepted.fast)).err());
                    }
                    Err(finding) => found.push(finding),
                }
            }
            Right::Says(right) => {
                let (project, checked) = checked(&self.source);
                let mut said: Vec<(bool, String, usize)> = (checked.diagnostics.iter())
                    .map(|d| {
                        let line = self.source[..d.span.start as usize].matches('\n').count() + 1;
                        (d.severity != Severity::Error, d.code.to_string(), line)
                    })
                    .collect();
                said.sort();
                let mut right = right.clone();
                right.sort();
                if said != right {
                    let texts = checked.diagnostics.iter().map(|d| mosaic_base::render::text(project.sources(), d, false));
                    let detail = format!("it must say {right:?}, but says\n{}", texts.collect::<String>());
                    found.push(Finding::new("check: another answer", detail));
                }
            }
        }
        found
    }
}

/// The programs in a folder, in the order of their names.
pub fn programs(folder: &Path) -> Result<Vec<(PathBuf, Entry)>, String> {
    let files = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut paths: Vec<PathBuf> =
        files.flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|e| e == "mos")).collect();
    paths.sort();
    let read = |path: PathBuf| {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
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
            lines: vec!["a \"b\" \\ \u{7f}".into(), "two\nlines".into(), String::new()],
            trees: Vec::new(),
            end: Ending::Stop("int.overflow".into()),
        };
        let text = Entry::written("func main() {}\n", &right).expect("it runs");
        assert_eq!(Entry::read(&text).expect("it can be read").right, Right::Runs(right));
    }

    #[test]
    fn a_file_must_say_what_is_right() {
        assert!(Entry::read("func main() {}\n").is_err());
        assert!(Entry::read("func main() {}\n// ends\n// error a.b in line 1\n").is_err());
        let entry = Entry::read("a\n// error a.b in line 1\n// warning c.d in line 2\n").expect("it can be read");
        assert_eq!(entry.right, Right::Says(vec![(false, "a.b".into(), 1), (true, "c.d".into(), 2)]));
    }
}
