//! Writes the list of files of the standard library, which `src/project.rs` includes, and which icons it uses itself, for
//! `src/icons.rs`.
//!
//! `MOSAIC_STD_TEXT` makes the texts smaller, for a compiler that people load with a page. With `code` they have no comments. With
//! `docs` they have only the documentation of what a program can use, and the icons have neither drawings nor the words that they are
//! found by: nobody misses these until a program is shown, and they would be half of all documentation.
//! Everything that is left stays where it was, line by line, so messages are the same.

use std::collections::HashSet;
use std::fmt::Write;
use std::ops::Range;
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
    if !matches!(&*kept, "" | "code" | "docs") {
        return Err(io::Error::other(format!(
            "`MOSAIC_STD_TEXT` is `code` or `docs`, and not `{kept}`"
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
            fs::write(&*place, smaller(&text, kept == "docs"))?;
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

/// A text without the lines that are comments. With `for_reading`, documentation of what other modules can see stays, except for that of
/// icons, and there is `path: ""` in place of drawings.
fn smaller(text: &str, for_reading: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        let start = line.trim_start();
        let is_kept = for_reading
            && match start {
                _ if start.starts_with("//!") => true,
                _ if start.starts_with("///") => {
                    let after = lines[i..].iter().find(|line| !is_about_next(line));
                    after.is_some_and(|declaration| is_for_others(declaration))
                }
                _ => false,
            };
        match drawing(line) {
            _ if start.starts_with("//") && !is_kept => {}
            Some(drawing) if for_reading => {
                out.push_str(&line[..drawing.start]);
                out.push_str(&line[drawing.end..]);
            }
            _ => out.push_str(line),
        }
        if is_kept && i == 0 && lines.iter().any(|line| drawing(line).is_some()) {
            out.push_str(" Here they are without their drawings.");
        }
        out.push('\n');
    }
    out
}

/// Comments and attributes, which stand before a declaration.
fn is_about_next(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("//") || line.starts_with('@')
}

/// Whether what is declared in a line can be seen in other modules, as far as the line says it, and isn't an icon.
fn is_for_others(line: &str) -> bool {
    let is_member = line.starts_with(' ') && !line.trim_start().starts_with("private ");
    let is_open = line.starts_with("export ") || line.starts_with("extend ");
    (is_member || is_open) && drawing(line).is_none()
}

/// Where the drawing of an icon is in the line that declares it.
fn drawing(line: &str) -> Option<Range<usize>> {
    let at = line.find("IconData(\"")?;
    let start = at + line[at..].find("path: \"")? + "path: \"".len();
    Some(start..start + line[start..].find('"')?)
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
