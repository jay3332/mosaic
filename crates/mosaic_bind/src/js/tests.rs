//! The parser against the one of TypeScript itself.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{dump, parse::parse};

/// All files with declarations in a folder.
fn declarations(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = path.to_string_lossy();
        // Links could lead around in a circle.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            declarations(&path, out);
        } else if [".d.ts", ".d.mts", ".d.cts"]
            .iter()
            .any(|end| name.ends_with(end))
        {
            out.push(path);
        }
    }
}

/// Every declaration, member and type in all files of a project, against the package `typescript`:
/// `MOSAIC_BIND_PROJECT=some/folder MOSAIC_BIND_TYPESCRIPT=some/node_modules/typescript`.
#[test]
fn as_typescript_does() {
    let folder = std::env::var_os("MOSAIC_BIND_PROJECT").map(PathBuf::from);
    let typescript = std::env::var_os("MOSAIC_BIND_TYPESCRIPT");
    let (Some(folder), Some(typescript)) = (folder, typescript) else {
        return eprintln!(
            "not tested: `MOSAIC_BIND_PROJECT` is a folder with packages, `MOSAIC_BIND_TYPESCRIPT` the package `typescript`"
        );
    };
    let mut files = Vec::new();
    declarations(&folder.join("node_modules"), &mut files);
    files.sort();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/typescript.mjs");
    let mut node = Command::new("node")
        .arg("--stack-size=8000")
        .arg(script)
        .arg(typescript)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let names: String = files
        .iter()
        .map(|file| format!("{}\n", file.display()))
        .collect();
    node.stdin
        .take()
        .unwrap()
        .write_all(names.as_bytes())
        .unwrap();
    let output = node.wait_with_output().unwrap();
    assert!(output.status.success());
    let output = String::from_utf8_lossy(&output.stdout);
    let (mut same, mut broken, mut wrong) = (0, 0, Vec::new());
    for (path, wanted) in files.iter().zip(output.split("\0\n")) {
        let bytes = std::fs::read(path).unwrap();
        let shown = dump::file(&parse(&String::from_utf8_lossy(&bytes)));
        if shown == wanted {
            same += 1;
        } else if wanted.starts_with("broken\n") {
            broken += 1;
        } else {
            let pair = shown.lines().zip(wanted.lines()).find(|(a, b)| a != b);
            let (ours, theirs) = pair.unwrap_or(("(shorter)", "(shorter)"));
            let start = ours
                .bytes()
                .zip(theirs.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let around = |text: &str| -> String {
                let from = start.saturating_sub(60);
                String::from_utf8_lossy(&text.as_bytes()[from..])
                    .chars()
                    .take(160)
                    .collect()
            };
            wrong.push(format!(
                "{}\n  ours:   {}\n  theirs: {}",
                path.display(),
                around(ours),
                around(theirs)
            ));
        }
    }
    eprintln!(
        "{same} files are the same, {broken} are broken, {} differ",
        wrong.len()
    );
    assert!(
        wrong.is_empty(),
        "{}",
        wrong
            .iter()
            .take(30)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
