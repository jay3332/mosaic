//! Programs of others that are needed for a few steps.

use crate::Error;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Runs a program to its end and gives what it has written.
pub(crate) fn run(command: &mut Command, tool: &str, install: &str) -> Result<String, Error> {
    let output = command.output().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::Missing {
            tool: tool.to_owned(),
            install: install.to_owned(),
        },
        _ => Error::File(command.get_program().into(), e),
    })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let text = [output.stderr, output.stdout].concat();
    let text = String::from_utf8_lossy(&text);
    // macOS has a `java` that only says how to get one.
    if text.contains("Unable to locate a Java Runtime") {
        return Err(Error::Missing {
            tool: "A JDK".to_owned(),
            install: crate::android::java(),
        });
    }
    // The tools of Android are scripts that start `java`, and this is how a shell says that it isn't there.
    if cfg!(unix) && output.status.code() == Some(127) {
        return Err(Error::Missing {
            tool: format!("Something that {tool} starts, mostly Java,"),
            install: crate::android::java(),
        });
    }
    // Java's own warnings and the lines of a stack say nothing about what went wrong. And what Java has picked up from the environment can have
    // passwords in it.
    let noise = |l: &str| {
        l.trim().is_empty()
            || l.starts_with("WARNING: ")
            || l.starts_with("\tat ")
            || l.starts_with("\t... ")
            || l.trim_start_matches("NOTE: ").starts_with("Picked up ")
    };
    let lines: Vec<&str> = text.lines().filter(|l| !noise(l)).collect();
    Err(Error::Tool {
        tool: tool.to_owned(),
        message: lines[..lines.len().min(8)].join("\n"),
    })
}

/// The newest of the versions in a folder that has this file.
pub(crate) fn newest(folder: &Path, file: &str) -> Option<PathBuf> {
    let version = |name: &str| -> Vec<u32> {
        name.split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect()
    };
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter(|e| e.path().join(file).exists())
        .max_by_key(|e| version(&e.file_name().to_string_lossy()))
        .map(|e| e.path().join(file))
}

/// Letters and digits that nobody can foresee, for names of files that don't stay.
pub(crate) fn random() -> Result<String, Error> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).map_err(|_| Error::Missing {
        tool: "A source of random numbers".into(),
        install: "The system has to give them".into(),
    })?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// A folder that only the user can open, and that is gone in the end.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Result<Folder, Error> {
        let path = std::env::temp_dir().join(format!("mosaic-bundle-{}", random()?));
        #[cfg(unix)]
        let made = {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(&path)
        };
        // Windows keeps the user's folder for these from others.
        #[cfg(not(unix))]
        let made = std::fs::create_dir(&path);
        made.map_err(|e| Error::file(&path, e))?;
        Ok(Folder(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn messages_have_no_passwords() {
        let script = |text: &str| {
            let mut shell = Command::new("sh");
            run(shell.args(["-c", text]), "`it`", "").unwrap_err()
        };
        let error = script(
            "echo 'Picked up JAVA_TOOL_OPTIONS: -Dpassword=SECRET' >&2
             echo 'NOTE: Picked up JDK_JAVA_OPTIONS: -Dpassword=SECRET' >&2
             echo 'It is broken' >&2; exit 1",
        );
        assert_eq!(error.to_string(), "`it` failed: It is broken");
        let error = script("exit 127");
        assert!(matches!(&error, Error::Missing { .. }), "{error}");
    }

    #[test]
    fn temporary_folders_have_names_of_their_own() {
        let (one, two) = (Folder::new().unwrap(), Folder::new().unwrap());
        assert_ne!(one.path(), two.path());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = one.path().metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        let path = one.path().to_owned();
        std::fs::write(path.join("file"), b"x").unwrap();
        drop(one);
        assert!(!path.exists());
    }
}
