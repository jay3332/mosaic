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
    // Java's own warnings and the lines of a stack say nothing about what went wrong.
    let noise =
        |l: &str| l.trim().is_empty() || l.starts_with("WARNING: ") || l.starts_with("\tat ");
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

/// A folder that is gone in the end.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Result<Folder, Error> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("mosaic-bundle-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).map_err(|e| Error::file(&path, e))?;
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
