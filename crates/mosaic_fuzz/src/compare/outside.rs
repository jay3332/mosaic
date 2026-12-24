//! Backends that are programs of their own.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use super::{Backend, Ending, Job, Outcome, report};

/// A command that runs a program. It gets the path of the file as its last argument, runs the only
/// `test` in it, and writes what happened as [`report`] describes it. Everything else that it
/// writes is ignored.
#[derive(Debug)]
pub struct Outside {
    name: String,
    command: Vec<String>,
    file: PathBuf,
}

impl Outside {
    /// A command with this name, and its words. Programs are written to a file in this folder, one
    /// after the other.
    pub fn new(name: &str, command: Vec<String>, folder: &std::path::Path) -> Self {
        Self {
            name: name.to_string(),
            command,
            file: folder.join(format!("{name}_{}.mos", std::process::id())),
        }
    }

    fn outcome(&self, job: &Job) -> Result<Outcome, String> {
        let [command, args @ ..] = &self.command[..] else {
            return Err("there is no command".to_string());
        };
        std::fs::write(&self.file, &job.source)
            .map_err(|e| format!("{}: {e}", self.file.display()))?;
        let output = (Command::new(command)
            .args(args)
            .arg(&self.file)
            .stdin(Stdio::null())
            .output())
        .map_err(|e| format!("{command}: {e}"))?;
        let said = report::read(&String::from_utf8_lossy(&output.stdout))?;
        said.ok_or_else(|| {
            let errors = String::from_utf8_lossy(&output.stderr);
            format!(
                "it doesn't say how the program ended ({})\n{errors}",
                output.status
            )
        })
    }
}

impl Backend for Outside {
    fn name(&self) -> &str {
        &self.name
    }

    fn run(&mut self, job: &Job) -> Outcome {
        self.outcome(job).unwrap_or_else(|why| Outcome {
            lines: Vec::new(),
            trees: Vec::new(),
            end: Ending::Broken(why),
        })
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn run(script: &str) -> Outcome {
        let command = ["sh", "-c", script, "sh"].map(str::to_string).to_vec();
        Outside::new("outside", command, &std::env::temp_dir())
            .run(&Job::of_file("// prints \"1\"\n// ends\n".to_string()))
    }

    #[test]
    fn a_command_gets_the_file() {
        let right = Outcome {
            lines: vec!["1".into()],
            trees: Vec::new(),
            end: Ending::Fine,
        };
        assert_eq!(run("sed 's|^// ||' \"$1\""), right);
        assert!(
            matches!(run("echo no >&2; exit 3").end, Ending::Broken(why) if why.contains("no") && why.contains('3'))
        );
    }
}
