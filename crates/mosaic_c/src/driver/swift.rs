//! Libraries in Swift. Each one becomes a module of its own, so that files of several packages can have the same names, and `swiftc` makes one
//! object of it. The libraries of Swift are a part of Apple's systems.

use std::path::{Path, PathBuf};
use std::process::Command;

use mosaic_base::progress::{self, What};
use mosaic_ir::Optimize;

use super::cache::{self, Cache};
use super::compiler::Compiler;
use super::error::Error;
use super::hash::Hash;
use super::{Build, Library, output};
use crate::target::System;

const BORDER: &str = include_str!("../../runtime/swift/border.swift");
const WAITING: &str = include_str!("../../runtime/swift/waiting.swift");

/// What the linker gets.
#[derive(Default)]
pub(super) struct Modules {
    pub(super) args: Vec<String>,
    /// The first library with tasks, and the oldest version of the system that has them.
    pub(super) tasks: Option<(String, u32)>,
}

/// The oldest macOS and iOS that have what tasks in Swift need. Xcode could put it into programs for older ones, but makes none for an iOS before 15
/// any more: https://developer.apple.com/support/xcode
fn has_tasks(system: System) -> Option<u32> {
    match system {
        System::MacOs => Some(12),
        System::Ios { .. } => Some(15),
        _ => None,
    }
}

/// `xcrun --sdk iphoneos` in front of a command, or nothing where there is no Xcode.
fn tools(system: System) -> &'static [&'static str] {
    match system {
        System::Ios { simulator: true } => &["xcrun", "--sdk", "iphonesimulator"],
        System::Ios { simulator: false } => &["xcrun", "--sdk", "iphoneos"],
        System::MacOs => &["xcrun", "--sdk", "macosx"],
        _ => &[],
    }
}

/// What Xcode says.
fn ask(tools: &[&str], what: &[&str]) -> Option<String> {
    let mut command = Command::new(tools.first()?);
    let done = command.args(&tools[1..]).args(what).output().ok()?;
    let text = String::from_utf8_lossy(&done.stdout).trim().to_owned();
    (done.status.success() && !text.is_empty()).then_some(text)
}

/// The same target, for another version of its system.
fn with_version(target: &str, system: System, version: u32) -> String {
    // `arm64-apple-ios14-simulator`
    let name = system.name();
    let at = target.find(name).map_or(target.len(), |at| at + name.len());
    let rest = target[at..].trim_start_matches(|c: char| c.is_ascii_digit());
    format!("{}{version}{rest}", &target[..at])
}

fn refused(library: &Library, message: String) -> Error {
    Error::Library {
        lang: library.lang.clone(),
        source: library.source.clone(),
        span: library.span,
        message,
    }
}

/// Compiles the libraries in Swift, if there are any.
pub(super) fn build(build: &Build, compiler: &Compiler, cache: &Cache) -> Result<Modules, Error> {
    let libraries = build.output.libraries.iter();
    let libraries: Vec<&Library> = libraries.filter(|one| one.lang == "swift").collect();
    let Some(first) = libraries.first() else {
        return Ok(Modules::default());
    };
    if build.options.library.is_some() {
        let why = "a library for other programs can't have functions in Swift yet";
        return Err(refused(first, why.to_owned()));
    }
    let _step = progress::begin(What::CompilingSwift);
    let system = build.options.target.system;
    let old = build.options.target.triple();
    let version = has_tasks(system);
    let new = version.map_or_else(
        || old.clone(),
        |version| with_version(&old, system, version),
    );
    let mut made = Modules::default();
    for library in libraries {
        let target = if library.has_async { &new } else { &old };
        let object = one(build, compiler, cache, library, target)?;
        if let Some(version) = version
            && made.tasks.is_none()
        {
            // An ordinary function can start a task, too, and then an older system refuses to start the program.
            let bytes = std::fs::read(&object).map_err(|e| Error::file(&object, &e))?;
            let has_tasks = bytes.windows(12).any(|part| part == b"_swift_task_");
            made.tasks = has_tasks.then(|| (library.source.clone(), version));
        }
        made.args.push(object.to_string_lossy().into_owned());
    }
    if let [.., platform] = tools(system) {
        // The linker finds there what an object asks for: the libraries of the system, and small ones for older systems.
        let sdk = ask(tools(system), &["--show-sdk-path"]);
        let sdk = sdk.map(|sdk| format!("-L{sdk}/usr/lib/swift"));
        let tool = ask(tools(system), &["--find", "swiftc"]);
        let bin = tool.as_deref().and_then(|tool| Path::new(tool).parent());
        let small = bin.map(|bin| format!("-L{}/../lib/swift/{platform}", bin.display()));
        made.args.extend(sdk.into_iter().chain(small));
    }
    if made.tasks.is_some() {
        made.args.push(format!("--target={new}"));
    }
    Ok(made)
}

/// Compiles one library, or finds it in the cache.
fn one(
    build: &Build,
    compiler: &Compiler,
    cache: &Cache,
    library: &Library,
    target: &str,
) -> Result<PathBuf, Error> {
    if library.options.iter().any(|(name, _)| name == "version") {
        let why = "packages of Swift can't be built yet, only files and what comes with the system";
        return Err(refused(library, why.to_owned()));
    }
    let own = match &library.local {
        Some(path) if library.source.ends_with(".swift") => {
            Some(std::path::absolute(path).map_err(|e| Error::file(Path::new(path), &e))?)
        }
        None if !library.source.ends_with(".swift") => None,
        _ => {
            let why = "a file in Swift ends with `.swift`, and begins with `./` for the folder of this module";
            return Err(refused(library, why.to_owned()));
        }
    };
    let text = match &own {
        Some(path) => std::fs::read(path).map_err(|error| {
            refused(
                library,
                format!("{} can't be read: {error}", path.display()),
            )
        })?,
        None => Vec::new(),
    };
    let level = match build.options.optimize {
        _ if build.options.develop => "-Onone",
        Optimize::Speed | Optimize::Balanced => "-O",
        Optimize::Size | Optimize::Memory => "-Osize",
    };
    let path = own.as_deref().unwrap_or(Path::new(""));
    let key = Hash::new()
        .and(compiler.identity().as_bytes())
        .and(target.as_bytes())
        .and(level.as_bytes())
        .and(BORDER.as_bytes())
        .and(WAITING.as_bytes())
        .and(path.as_os_str().as_encoded_bytes())
        .and(&text)
        .and(library.file.text.as_bytes());
    let tools = tools(build.options.target.system);
    let suffix = if tools.is_empty() { "so" } else { "o" };
    let object = cache.path(key, suffix);
    if object.exists() {
        cache::touch(&object);
        return Ok(object);
    }
    let folder = cache.temporary("swift");
    std::fs::create_dir_all(&folder).map_err(|e| Error::file(&folder, &e))?;
    let mut files = vec![
        (library.file.name.as_str(), library.file.text.as_str()),
        ("mos_border.swift", BORDER),
    ];
    files.extend(library.has_async.then_some(("mos_waiting.swift", WAITING)));
    for (name, text) in &files {
        let path = folder.join(name);
        std::fs::write(&path, text).map_err(|e| Error::file(&path, &e))?;
    }
    let words = [tools, &["swiftc"]].concat();
    let mut command = Command::new(words[0]);
    command.args(&words[1..]).current_dir(&folder);
    if tools.is_empty() {
        // An object for Linux doesn't say which libraries of Swift it needs. This is only for tests.
        command.arg("-emit-library");
    } else {
        command.args(["-emit-object", "-target", target]);
    }
    let module = library.file.name.trim_end_matches(".swift");
    command.args([
        "-module-name",
        module,
        level,
        "-parse-as-library",
        "-whole-module-optimization",
        "-swift-version",
        "5",
        // What a program says about a mistake has the name of a file, and where somebody builds is nobody's business.
        "-enable-upcoming-feature",
        "ConciseMagicFile",
        // They would hide what is wrong.
        "-suppress-warnings",
        "-diagnostic-style",
        "llvm",
    ]);
    let made = cache.temporary(suffix);
    command.arg("-o").arg(&made).args(own);
    command.args(files.iter().map(|(name, _)| name));
    let done = output(&mut command);
    _ = std::fs::remove_dir_all(&folder);
    let missing = || Error::NoSwift {
        source: library.source.clone(),
        help: "It comes with Xcode, from the App Store.".into(),
    };
    let done = done.map_err(|_| missing())?;
    if !done.is_fine {
        // `xcrun: error: unable to find utility "swiftc", not a developer tool or in PATH`
        if done.text.contains("unable to find utility") {
            return Err(missing());
        }
        return Err(refused(library, done.text));
    }
    cache::take(&made, &object)?;
    Ok(object)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::{Arch, Target};

    #[test]
    fn a_target_gets_another_version() {
        for (system, right) in [
            (System::MacOs, "arm64-apple-macos12"),
            (System::Ios { simulator: false }, "arm64-apple-ios15"),
            (
                System::Ios { simulator: true },
                "arm64-apple-ios15-simulator",
            ),
        ] {
            let target = Target {
                system,
                arch: Arch::Arm64,
            };
            let version = has_tasks(system).expect("a version");
            assert_eq!(with_version(&target.triple(), system, version), right);
        }
    }
}
