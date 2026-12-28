//! Writes the list of files in `skills/`, which `src/skills.rs` includes.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("set by cargo")).join("../..");
    let mut files = Vec::new();
    println!("cargo::rerun-if-changed={}", root.join("skills").display());
    // Blaze lets a build script read only its own package. It checks the code without the skills: see
    // `docs/work/fast-builds.md`.
    let skills = match fs::read_dir(root.join("skills")) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            println!("cargo::warning=`skills` can't be read: this program has none");
            None
        }
        entries => Some(entries?),
    };
    for entry in skills.into_iter().flatten() {
        let folder = entry?.path();
        // Next to the skills is the program that checks them.
        if folder.join("SKILL.md").is_file() {
            let name = folder.file_name().unwrap_or_default().to_string_lossy();
            collect(&folder, &name, &mut files)?;
        }
    }
    // By folder, so that those of a skill are together and `SKILL.md` is the first of them.
    files.sort_by(|(a, _), (b, _)| a.split('/').cmp(b.split('/')));

    let mut list = String::from(
        "/// Every file of every skill: its path, which begins with the name of the skill, and its text.\n\
         static FILES: &[(&str, &str)] = &[\n",
    );
    for (path, place) in &files {
        writeln!(list, "    ({path:?}, include_str!({place:?})),")
            .expect("a string takes everything");
    }
    list.push_str("];\n");
    let out = Path::new(&env::var("OUT_DIR").expect("set by cargo")).join("skills.rs");
    fs::write(out, list)
}

/// Adds each file in `folder`. Cargo runs this again when a folder or a file in it changes.
fn collect(folder: &Path, path: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    println!("cargo::rerun-if-changed={}", folder.display());
    for entry in fs::read_dir(folder)? {
        let place = entry?.path();
        let name = place.file_name().unwrap_or_default().to_string_lossy();
        let path = format!("{path}/{name}");
        if name.starts_with('.') {
            continue;
        }
        if place.is_dir() {
            collect(&place, &path, files)?;
        } else {
            files.push((path, fs::canonicalize(&place)?));
        }
    }
    Ok(())
}
