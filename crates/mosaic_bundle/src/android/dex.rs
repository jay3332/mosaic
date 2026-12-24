//! The Java part of the shell, compiled by the tools of Java and Android.

use crate::Error;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What Mosaic's activity is made of.
const SOURCES: [(&str, &str); 4] = [
    (
        "Files.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Files.java"),
    ),
    (
        "MosaicActivity.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/MosaicActivity.java"),
    ),
    (
        "MosaicView.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/MosaicView.java"),
    ),
    (
        "TextConnection.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/TextConnection.java"),
    ),
];

/// Where Android's SDK is.
fn sdk() -> Result<PathBuf, Error> {
    let var = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let usual = [
        var("HOME").map(|h| h.join("Library/Android/sdk")),
        var("HOME").map(|h| h.join("Android/Sdk")),
        var("LOCALAPPDATA").map(|l| l.join("Android\\Sdk")),
    ];
    var("ANDROID_HOME")
        .or_else(|| var("ANDROID_SDK_ROOT"))
        .into_iter()
        .chain(usual.into_iter().flatten())
        .find(|p| p.is_dir())
        .ok_or_else(|| {
            let install = match std::env::consts::OS {
                "macos" => {
                    "This installs it: brew install --cask android-commandlinetools && sdkmanager \"build-tools;36.0.0\" \"platforms;android-36\". \
                     Then set ANDROID_HOME to its folder"
                }
                _ => {
                    "Get the command line tools from https://developer.android.com/studio#command-line-tools-only, run sdkmanager \"build-tools;36.0.0\" \
                     \"platforms;android-36\", and set ANDROID_HOME to its folder"
                }
            };
            Error::Missing {
                tool: "Android's SDK".into(),
                install: install.into(),
            }
        })
}

/// The newest of the versions in a folder of the SDK that has this file.
fn newest(folder: &str, file: &str, install: &str) -> Result<PathBuf, Error> {
    let folder = sdk()?.join(folder);
    let version = |name: &str| -> Vec<u32> {
        name.split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect()
    };
    let entries = std::fs::read_dir(&folder).into_iter().flatten().flatten();
    entries
        .filter(|e| e.path().join(file).exists())
        .max_by_key(|e| version(&e.file_name().to_string_lossy()))
        .map(|e| e.path().join(file))
        .ok_or_else(|| Error::Missing {
            tool: format!("The part of Android's SDK with {file}"),
            install: format!("This installs it: sdkmanager \"{install}\""),
        })
}

/// One of the build tools.
pub(super) fn tool(name: &str) -> Result<PathBuf, Error> {
    let file = match name {
        _ if !cfg!(windows) => name.to_owned(),
        name => format!("{name}.bat"),
    };
    newest("build-tools", &file, "build-tools;36.0.0")
}

pub(super) fn java() -> String {
    let command = match std::env::consts::OS {
        "macos" => "brew install openjdk",
        "windows" => "winget install Microsoft.OpenJDK.21",
        _ => "sudo apt install default-jdk-headless, or that of your distribution",
    };
    format!("This installs it: {command}")
}

/// Runs a program to its end.
pub(super) fn run(command: &mut Command, tool: &str, install: &str) -> Result<(), Error> {
    let output = command.output().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Error::Missing {
            tool: tool.to_owned(),
            install: install.to_owned(),
        },
        _ => Error::File(command.get_program().into(), e),
    })?;
    if output.status.success() {
        return Ok(());
    }
    let text = [output.stderr, output.stdout].concat();
    let text = String::from_utf8_lossy(&text);
    // macOS has a `java` that only says how to get one.
    if text.contains("Unable to locate a Java Runtime") {
        return Err(Error::Missing {
            tool: "A JDK".to_owned(),
            install: java(),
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

/// A folder that is gone in the end.
pub(super) struct Folder(PathBuf);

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

/// `classes.dex` from the sources.
pub(super) fn compile() -> Result<Vec<u8>, Error> {
    let platform = newest("platforms", "android.jar", "platforms;android-36")?;
    let d8 = tool("d8")?;
    let folder = Folder::new()?;
    let classes = folder.path().join("classes");
    std::fs::create_dir(&classes).map_err(|e| Error::file(&classes, e))?;
    let mut javac = Command::new("javac");
    javac.args([
        "-source",
        "8",
        "-target",
        "8",
        "-nowarn",
        "-Xlint:none",
        // Newer versions of `javac` leave parameters without names otherwise, on which `d8` 34 and older stop with an error of their own.
        "-parameters",
        "-encoding",
        "UTF-8",
    ]);
    javac.arg("-bootclasspath").arg(&platform);
    // Java's own part of functions as values, which Android's library doesn't have.
    let stubs = d8.with_file_name("core-lambda-stubs.jar");
    if stubs.exists() {
        javac.arg("-classpath").arg(stubs);
    }
    javac.arg("-d").arg(&classes);
    for (name, source) in SOURCES {
        let path = folder.path().join(name);
        std::fs::write(&path, source).map_err(|e| Error::file(&path, e))?;
        javac.arg(path);
    }
    run(&mut javac, "`javac` of a JDK", &java())?;
    let mut command = Command::new(&d8);
    command
        .args(["--release", "--min-api", "23", "--lib"])
        .arg(&platform);
    command.arg("--output").arg(folder.path());
    let made = classes.join("dev/mosaic");
    let entries = std::fs::read_dir(&made).map_err(|e| Error::file(&made, e))?;
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    command.args(files);
    run(&mut command, "`d8` of Android's SDK", "")?;
    let path = folder.path().join("classes.dex");
    std::fs::read(&path).map_err(|e| Error::file(&path, e))
}
