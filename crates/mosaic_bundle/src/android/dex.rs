//! What Mosaic has in Java, compiled by the tools of Java and Android.

use crate::tool::{self, Folder, run};
use crate::{Error, JavaPart};
use std::path::PathBuf;
use std::process::Command;

/// A file in Java: its name, its text, and what a program has to use to need it.
type Source = (&'static str, &'static str, Option<JavaPart>);

/// What Mosaic's activity is made of, and what the runtime, gamepads and sound have in Java.
pub(super) static SOURCES: [Source; 15] = [
    (
        "Clipboard.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Clipboard.java"),
        None,
    ),
    (
        "Devices.java",
        include_str!("../../../mosaic_rt/android/java/dev/mosaic/Devices.java"),
        Some(JavaPart::Devices),
    ),
    (
        "Files.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Files.java"),
        None,
    ),
    (
        "Gamepads.java",
        include_str!("../../../mosaic_gamepad/android/java/dev/mosaic/Gamepads.java"),
        Some(JavaPart::Gamepads),
    ),
    (
        "Media.java",
        include_str!("../../../mosaic_media/android/java/dev/mosaic/Media.java"),
        Some(JavaPart::Sound),
    ),
    (
        "Messages.java",
        include_str!("../../../mosaic_rt/android/java/dev/mosaic/Messages.java"),
        Some(JavaPart::Notifications),
    ),
    (
        "MosaicActivity.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/MosaicActivity.java"),
        None,
    ),
    (
        "MosaicView.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/MosaicView.java"),
        None,
    ),
    (
        "Notes.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Notes.java"),
        Some(JavaPart::Notifications),
    ),
    (
        "Part.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Part.java"),
        None,
    ),
    (
        "Position.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Position.java"),
        Some(JavaPart::Location),
    ),
    (
        "Services.java",
        include_str!("../../../mosaic_rt/android/java/dev/mosaic/Services.java"),
        None,
    ),
    (
        "TextConnection.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/TextConnection.java"),
        None,
    ),
    (
        "Voice.java",
        include_str!("../../../mosaic_rt/android/java/dev/mosaic/Voice.java"),
        Some(JavaPart::Speech),
    ),
    (
        "Web.java",
        include_str!("../../../mosaic_rt/android/java/dev/mosaic/Web.java"),
        Some(JavaPart::Requests),
    ),
];

/// Those that a program needs that uses these parts, or all of them.
pub(super) fn needed(parts: Option<&[JavaPart]>) -> impl Iterator<Item = &'static Source> {
    SOURCES.iter().filter(move |(_, _, part)| {
        let is_used = |part: JavaPart| parts.is_none_or(|parts| parts.contains(&part));
        part.is_none_or(is_used)
    })
}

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
    tool::newest(&sdk()?.join(folder), file).ok_or_else(|| Error::Missing {
        tool: format!("The part of Android's SDK with {file}"),
        install: format!("This installs it: sdkmanager \"{install}\""),
    })
}

/// One of the build tools.
pub(super) fn build_tool(name: &str) -> Result<PathBuf, Error> {
    let file = match name {
        _ if !cfg!(windows) => name.to_owned(),
        name => format!("{name}.bat"),
    };
    newest("build-tools", &file, "build-tools;36.0.0")
}

pub(crate) fn java() -> String {
    let command = match std::env::consts::OS {
        "macos" => "brew install openjdk",
        "windows" => "winget install Microsoft.OpenJDK.21",
        _ => "sudo apt install default-jdk-headless, or that of your distribution",
    };
    format!("This installs it: {command}")
}

/// Compiles files in Java, each with its name and its text, and gives the folder with the classes, which is below `folder`.
pub(super) fn compile<'a>(
    sources: impl IntoIterator<Item = (&'a str, &'a str)>,
    folder: &Folder,
) -> Result<PathBuf, Error> {
    let platform = platform()?;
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
    let stubs = build_tool("d8")?.with_file_name("core-lambda-stubs.jar");
    if stubs.exists() {
        javac.arg("-classpath").arg(stubs);
    }
    javac.arg("-d").arg(&classes);
    for (name, source) in sources {
        let path = folder.path().join(name);
        std::fs::write(&path, source).map_err(|e| Error::file(&path, e))?;
        javac.arg(path);
    }
    run(&mut javac, "`javac` of a JDK", &java())?;
    Ok(classes)
}

fn platform() -> Result<PathBuf, Error> {
    newest("platforms", "android.jar", "platforms;android-36")
}

/// All that Mosaic has in Java for Android, compiled with the newest tools that are here. A release of Mosaic has it as a file, for
/// [`Options::android_dex`](crate::Options::android_dex).
pub fn classes_dex() -> Result<Vec<u8>, Error> {
    dex_for(None)
}

/// The same with only what a program needs that uses these parts.
pub(super) fn dex_for(parts: Option<&[JavaPart]>) -> Result<Vec<u8>, Error> {
    let folder = Folder::new()?;
    let sources = needed(parts).map(|(name, text, _)| (*name, *text));
    let classes = compile(sources, &folder)?;
    let mut command = Command::new(build_tool("d8")?);
    command
        .args(["--release", "--min-api", "23", "--lib"])
        .arg(platform()?);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_java_file_of_mosaic_is_compiled() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = Vec::new();
        for one in std::fs::read_dir(crates).unwrap() {
            let folder = one.unwrap().path().join("android/java/dev/mosaic");
            for file in std::fs::read_dir(folder).into_iter().flatten() {
                found.push(file.unwrap().file_name().into_string().unwrap());
            }
        }
        found.sort();
        assert_eq!(found, SOURCES.map(|s| s.0));
    }

    #[test]
    fn a_program_has_only_the_java_that_it_uses() {
        let names = |parts: Option<&[JavaPart]>| -> Vec<_> {
            needed(parts).map(|(name, ..)| *name).collect()
        };
        assert_eq!(names(None).len(), SOURCES.len());
        let plain = names(Some(&[]));
        for (name, text, part) in &SOURCES {
            assert_eq!(plain.contains(name), part.is_none(), "{name}");
            // It has to compile without the others.
            let words = |text: &str| -> Vec<String> {
                let code = text.lines().map(|line| line.trim_start());
                let code = code.filter(|line| !line.starts_with(['*', '/']));
                let is_end = |c: char| !c.is_alphanumeric() && c != '_';
                code.flat_map(|line| line.split(is_end).map(str::to_owned))
                    .collect()
            };
            let words = words(text);
            for (other, _, theirs) in &SOURCES {
                let class = other.trim_end_matches(".java");
                let is_there = theirs.is_none() || theirs == part;
                let is_named = words.iter().any(|word| word == class);
                // Android has classes with the same names, and the activity has this one as a text.
                let is_text = text.contains(&format!("\"{class}\""));
                assert!(is_there || !is_named || is_text, "{name} names {class}");
            }
        }
        let one = names(Some(&[JavaPart::Location]));
        assert_eq!(one.len(), plain.len() + 1);
        assert!(one.contains(&"Position.java"));
    }
}
