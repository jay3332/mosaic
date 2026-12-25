//! Writes the list of files of the standard library, which `src/project.rs` includes, and which icons it uses itself, for
//! `src/icons.rs`.
//!
//! `MOSAIC_STD_TEXT` makes the texts smaller, for a compiler that people load with a page. With `code` they have no comments,
//! and with `names` the icons have no drawings either, which nobody misses until a program is shown. Everything that is left
//! stays where it was, line by line, so messages are the same.

use std::collections::HashSet;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("set by cargo")).join("../../std");
    let mut files = Vec::new();
    // Blaze lets a build script read only its own package. It checks the code without the library: see
    // `docs/work/fast-builds.md`.
    match collect(&root, &root, &mut files) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            println!("cargo::warning=`std` can't be read: this compiler has no standard library");
        }
        done => done?,
    }
    files.sort();

    println!("cargo::rerun-if-env-changed=MOSAIC_STD_TEXT");
    let kept = env::var("MOSAIC_STD_TEXT").unwrap_or_default();
    let out = PathBuf::from(env::var("OUT_DIR").expect("set by cargo"));
    if !matches!(&*kept, "" | "code" | "names") {
        return Err(io::Error::other(format!(
            "`MOSAIC_STD_TEXT` is `code` or `names`, and not `{kept}`"
        )));
    }

    let mut list = String::from(
        "/// Every file of the standard library, sorted: its path in `std`, such as `core/math.mos`, and its text.\n\
         static STD: &[(&str, &str)] = &[\n",
    );
    let (mut icons, mut words) = (Vec::new(), HashSet::new());
    for (i, (path, place)) in files.iter_mut().enumerate() {
        let text = fs::read_to_string(&*place)?;
        if !kept.is_empty() {
            *place = out.join(format!("{i}.mos"));
            fs::write(&*place, smaller(&text, kept == "names"))?;
        }
        if path.starts_with("icons/") {
            let names = text.lines().filter_map(|l| l.strip_prefix("  const "));
            icons.extend(names.filter_map(|l| Some(l.split_once(':')?.0.to_owned())));
        } else {
            let is_other = |c: char| !c.is_alphanumeric() && c != '_';
            words.extend(text.split(is_other).map(str::to_owned));
        }
        writeln!(list, "    ({path:?}, include_str!({place:?})),")
            .expect("a string takes everything");
    }
    list.push_str("];\n");
    fs::write(out.join("std.rs"), list)?;
    icons.retain(|name| words.contains(name));
    fs::write(out.join("icons.rs"), format!("&{icons:?}"))
}

/// A text without the lines that are comments, and with `path: ""` in place of drawings if they go too.
fn smaller(text: &str, without_drawings: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        const DRAWING: &str = "IconData(\"";
        let drawing = line.find(DRAWING).and_then(|at| {
            let start = at + line[at..].find("path: \"")? + "path: \"".len();
            Some(start..start + line[start..].find('"')?)
        });
        match drawing {
            _ if line.trim_start().starts_with("//") => {}
            Some(drawing) if without_drawings => {
                out.push_str(&line[..drawing.start]);
                out.push_str(&line[drawing.end..]);
            }
            _ => out.push_str(line),
        }
        out.push('\n');
    }
    out
}

/// Adds the path in `root` and the place of each `.mos` file in `folder`. Cargo runs this again when a folder or a file
/// in it changes.
fn collect(root: &Path, folder: &Path, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    println!("cargo::rerun-if-changed={}", folder.display());
    for entry in fs::read_dir(folder)? {
        let place = entry?.path();
        if place.is_dir() {
            collect(root, &place, files)?;
        } else if place
            .extension()
            .is_some_and(|extension| extension == "mos")
        {
            let inside = place.strip_prefix(root).expect("found in it");
            let names: Vec<_> = inside
                .iter()
                .map(|name| name.to_str().expect("file names in std are plain"))
                .collect();
            files.push((names.join("/"), fs::canonicalize(&place)?));
        }
    }
    Ok(())
}
