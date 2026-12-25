//! Writes the list of example programs, which `src/docs/examples.rs` includes.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("set by cargo")).join("../..");
    let mut files = Vec::new();
    // Blaze lets a build script read only its own package. It checks the code without the examples: see
    // `docs/work/fast-builds.md`.
    match collect(&root.join("examples"), "examples", &mut files) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            println!("cargo::warning=`examples` can't be read: this program shows none");
        }
        done => done?,
    }
    files.sort();

    let mut list = String::from(
        "/// Every example program: its path in the repository, and its text.\n\
         static EXAMPLES: &[(&str, &str)] = &[\n",
    );
    for (path, place) in &files {
        writeln!(list, "    ({path:?}, include_str!({place:?})),")
            .expect("a string takes everything");
    }
    list.push_str("];\n");
    let out = Path::new(&env::var("OUT_DIR").expect("set by cargo")).join("examples.rs");
    fs::write(out, list)
}

/// Adds each `.mos` file in `folder`. Cargo runs this again when a folder or a file in it changes.
fn collect(folder: &Path, path: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    println!("cargo::rerun-if-changed={}", folder.display());
    for entry in fs::read_dir(folder)? {
        let place = entry?.path();
        let name = place.file_name().unwrap_or_default().to_string_lossy();
        let path = format!("{path}/{name}");
        if place.is_dir() {
            collect(&place, &path, files)?;
        } else if name.ends_with(".mos") {
            files.push((path, fs::canonicalize(&place)?));
        }
    }
    Ok(())
}
