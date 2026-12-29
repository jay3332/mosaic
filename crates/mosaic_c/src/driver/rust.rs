//! Libraries in Rust. Everything that a program calls becomes one crate, which cargo builds into a library for the linker.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use mosaic_base::progress::{self, What};
use mosaic_ir::Optimize;

use super::cache::{self, Cache};
use super::error::Error;
use super::hash::Hash;
use super::{Build, Library, output};
use crate::code::quoted;

const BORDER: &str = include_str!("../../runtime/rust/border.rs");

/// What the linker needs.
#[derive(Default)]
pub(super) struct Crate {
    /// The library.
    pub(super) archive: Option<PathBuf>,
    /// Arguments for libraries of the system that Rust needs.
    pub(super) needs: Vec<String>,
}

fn is_file(library: &Library) -> bool {
    library
        .local
        .as_ref()
        .is_some_and(|path| path.ends_with(".rs"))
}

fn absolute(path: &str) -> Result<String, Error> {
    let path = std::path::absolute(path).map_err(|e| Error::file(Path::new(path), &e))?;
    Ok(path.to_string_lossy().into_owned())
}

/// `Cargo.toml` and the first file of the crate.
fn texts(libraries: &[(usize, &Library)], optimize: Optimize) -> Result<(String, String), Error> {
    let level = match optimize {
        Optimize::Speed => "3",
        Optimize::Balanced => "2",
        Optimize::Memory => "\"s\"",
        Optimize::Size => "\"z\"",
    };
    let mut toml = format!(
        "[package]\nname = \"mosaic_foreign\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n[lib]\npath = \"lib.rs\"\ncrate-type = [\"staticlib\"]\n\n\
         [profile.release]\nopt-level = {level}\npanic = \"unwind\"\nstrip = \"debuginfo\"\n\n[workspace]\n\n[dependencies]\n"
    );
    let mut lib = String::from(
        "//! Made by the Mosaic compiler: the functions in Rust that a program calls. Changes are lost.\n#![allow(dead_code)]\n\nmod border;\n",
    );
    for (n, library) in libraries {
        _ = writeln!(lib, "mod rust{n};");
        if is_file(library) {
            _ = writeln!(
                lib,
                "#[path = {}]\nmod mos_file{n};",
                quoted(&absolute(library.local.as_deref().unwrap_or(""))?)
            );
            continue;
        }
        if matches!(library.source.as_str(), "std" | "core" | "alloc") {
            continue;
        }
        let all = |wanted: &str| -> Vec<String> {
            library
                .options
                .iter()
                .filter(|(name, _)| name == wanted)
                .map(|(_, value)| quoted(value))
                .collect()
        };
        let name = library.source.rsplit(['/', '\\']).next().unwrap_or("");
        _ = write!(toml, "mos_crate{n} = {{ package = {}", quoted(name));
        if let Some(path) = &library.local {
            _ = write!(toml, ", path = {}", quoted(&absolute(path)?));
        }
        if let Some(version) = all("version").first() {
            _ = write!(toml, ", version = {version}");
        }
        let features = all("features");
        if !features.is_empty() {
            _ = write!(toml, ", features = [{}]", features.join(", "));
        }
        toml.push_str(" }\n");
    }
    Ok((toml, lib))
}

/// Writes a file only when it is another one, so that cargo doesn't build everything again.
fn write(path: &Path, text: &str) -> Result<(), Error> {
    if std::fs::read(path).is_ok_and(|old| old == text.as_bytes()) {
        return Ok(());
    }
    std::fs::write(path, text).map_err(|e| Error::file(path, &e))
}

/// Builds the libraries in Rust, if there are any.
pub(super) fn build(build: &Build, cache: &Cache) -> Result<Crate, Error> {
    // The number of a library is in the name of its file.
    let number = |library: &Library| {
        library
            .file
            .name
            .trim_matches(|c: char| !c.is_ascii_digit())
            .parse()
            .unwrap_or(0)
    };
    let libraries: Vec<(usize, &Library)> = build
        .output
        .libraries
        .iter()
        .filter(|library| library.lang == "rust")
        .map(|library| (number(library), library))
        .collect();
    if libraries.is_empty() {
        return Ok(Crate::default());
    }
    let _step = progress::begin(What::CompilingRust);
    let (toml, lib) = texts(&libraries, build.options.optimize)?;
    let target = build.options.target.rust_name();
    // Cargo only looks at what changed, in a folder that stays the same for this program.
    let program = std::path::absolute(build.program).map_err(|e| Error::file(build.program, &e))?;
    let folder = cache.path(
        Hash::new()
            .and(program.as_os_str().as_encoded_bytes())
            .and(target.as_bytes())
            .and(toml.as_bytes()),
        "rust",
    );
    std::fs::create_dir_all(&folder).map_err(|e| Error::file(&folder, &e))?;
    write(&folder.join("Cargo.toml"), &toml)?;
    write(&folder.join("lib.rs"), &lib)?;
    write(&folder.join("border.rs"), BORDER)?;
    for (_, library) in &libraries {
        write(&folder.join(&library.file.name), &library.file.text)?;
    }
    let mut command = Command::new("cargo");
    command
        .args([
            "rustc",
            "--release",
            "--color",
            "never",
            "--target",
            target,
            "--manifest-path",
        ])
        .arg(folder.join("Cargo.toml"));
    let hidden: Vec<String> = [
        (std::env::home_dir(), "~"),
        (std::env::var_os("CARGO_HOME").map(Into::into), "cargo"),
        (Some(folder.clone()), "mosaic_foreign"),
    ]
    .into_iter()
    .filter_map(|(place, name)| {
        let place = place.filter(|place| place.components().count() > 1)?;
        Some(quoted(&format!(
            "--remap-path-prefix={}={name}",
            place.display()
        )))
    })
    .collect();
    // Messages about mistakes have paths, and where somebody builds is nobody's business. Unlike the variable, this leaves flags of others in place.
    command
        .arg("--config")
        .arg(format!("target.{target}.rustflags=[{}]", hidden.join(", ")));
    command
        .arg("--target-dir")
        .arg(folder.join("target"))
        .args(["--", "--print", "native-static-libs"]);
    let done = output(&mut command).map_err(|_| Error::NoRust {
        help: "Install it from https://rustup.rs.".into(),
    })?;
    if !done.is_fine {
        if done.text.contains("target may not be installed") {
            return Err(Error::NoRust {
                help: format!(
                    "It can't build for this target yet. Run `rustup target add {target}`."
                ),
            });
        }
        let (_, library) = libraries
            .iter()
            .find(|(_, library)| done.text.contains(&library.file.name))
            .unwrap_or(&libraries[0]);
        return Err(Error::Library {
            lang: library.lang.clone(),
            source: library.source.clone(),
            span: library.span,
            message: done.text,
        });
    }
    cache::use_folder(&folder);
    let needs = done
        .text
        .lines()
        .find_map(|line| line.split_once("native-static-libs: "))
        .map_or("", |(_, needs)| needs);
    let name = if target.ends_with("msvc") {
        "mosaic_foreign.lib"
    } else {
        "libmosaic_foreign.a"
    };
    let archive = folder
        .join("target")
        .join(target)
        .join("release")
        .join(name);
    Ok(Crate {
        archive: Some(archive),
        needs: needs.split_whitespace().map(str::to_owned).collect(),
    })
}
