//! Writes the list of files of the standard library, which `src/project.rs` includes.
//!
//! `MOSAIC_STD_TEXT` makes the texts smaller, for a compiler that people load with a page. With `code` they have no comments. With
//! `docs` they have only those that are documentation, and the icons have neither drawings nor the words that they are found by:
//! nobody misses these until a program is shown, and they would be half of all documentation.
//! Everything that is left stays where it was, line by line, so messages are the same.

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
    for (i, (path, place)) in files.iter_mut().enumerate() {
        if !kept.is_empty() {
            let text = smaller(&fs::read_to_string(&*place)?, kept == "docs");
            *place = out.join(format!("{i}.mos"));
            fs::write(&*place, text)?;
        }
        writeln!(list, "    ({path:?}, include_str!({place:?})),")
            .expect("a string takes everything");
    }
    list.push_str("];\n");
    fs::write(out.join("std.rs"), list)
}

/// A text without the lines that are comments. With `for_reading`, documentation stays, except for that of icons, and there is `path: ""`
/// in place of drawings.
fn smaller(text: &str, for_reading: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let drawing = drawing(line);
        let start = line.trim_start();
        let is_about_icon = lines
            .peek()
            .is_some_and(|next| self::drawing(next).is_some());
        let is_docs = start.starts_with("///") || start.starts_with("//!");
        let is_kept = for_reading && is_docs && !is_about_icon;
        match drawing {
            _ if start.starts_with("//") && !is_kept => {}
            Some(drawing) if for_reading => {
                out.push_str(&line[..drawing.start]);
                out.push_str(&line[drawing.end..]);
            }
            _ => out.push_str(line),
        }
        if is_kept && out == line && text.lines().any(|line| self::drawing(line).is_some()) {
            out.push_str(" Here they are without their drawings.");
        }
        out.push('\n');
    }
    out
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
