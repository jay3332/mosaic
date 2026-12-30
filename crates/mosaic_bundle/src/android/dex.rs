//! What Mosaic has in Java, compiled by the tools of Java and Android.

use crate::Error;
use crate::tool::{self, Folder, run};
use std::path::PathBuf;
use std::process::Command;

/// What Mosaic's activity is made of, and what the runtime and sound have in Java.
pub(super) const SOURCES: [(&str, &str); 10] = [
    (
        "Clipboard.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Clipboard.java"),
    ),
    (
        "Files.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Files.java"),
    ),
    (
        "Gamepads.java",
        include_str!("../../../mosaic_gamepad/android/java/dev/mosaic/Gamepads.java"),
    ),
    (
        "Media.java",
        include_str!("../../../mosaic_media/android/java/dev/mosaic/Media.java"),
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
        "Notes.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Notes.java"),
    ),
    (
        "Position.java",
        include_str!("../../../mosaic_shell/android/java/dev/mosaic/Position.java"),
    ),
    (
        "Services.java",
        include_str!("../../../mosaic_rt/android/java/dev/mosaic/Services.java"),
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
    let folder = Folder::new()?;
    let classes = compile(SOURCES, &folder)?;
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
}
