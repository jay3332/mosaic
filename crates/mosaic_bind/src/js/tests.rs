//! The parser against the one of TypeScript itself.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{dump, parse::parse};
use crate::left_out::left_out;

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

/// Every declaration, member and type in all files of a project, against the package `typescript`. Both are in `tests/packages` after `npm ci`,
/// or `MOSAIC_BIND_PROJECT=some/folder MOSAIC_BIND_TYPESCRIPT=some/node_modules/typescript` names others.
#[test]
fn as_typescript_does() {
    let named = |name| std::env::var_os(name).map(PathBuf::from);
    let folder = named("MOSAIC_BIND_PROJECT")
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/packages"));
    let typescript =
        named("MOSAIC_BIND_TYPESCRIPT").unwrap_or_else(|| folder.join("node_modules/typescript"));
    if !typescript.is_dir() {
        return left_out("nobody has called `npm ci` in `tests/packages`");
    }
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

/// Runs something with the stack that a thread has if nobody says anything.
fn on_a_small_stack(run: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(2 << 20);
    thread.spawn(run).unwrap().join().unwrap();
}

#[test]
fn deep_nesting() {
    on_a_small_stack(|| {
        const DEEP: usize = 200_000;
        for (open, close) in [
            ("(", ")"),
            ("[", "]"),
            ("{ a: ", " }"),
            ("A<", ">"),
            ("(x: ", ") => void"),
            ("new (x: ", ") => void"),
            ("A extends B ? ", " : C"),
            ("A extends infer B extends ", " ? 1 : 2"),
            ("keyof ", ""),
            ("readonly ", "[]"),
            ("unique ", ""),
            ("typeof import('a', { with: ", "})"),
            ("`${", "}`"),
            ("| ", ""),
            ("{ [K in ", "]: 1 }"),
            ("{ [K in A as ", "]: 1 }"),
            ("[a: ", "]"),
            ("[...", "]"),
            ("", "[0]"),
            ("", "[]"),
            ("", ".a"),
            ("", " | A"),
            ("(", ")[0][0][0][0][0][0][0][0][0][0]"),
        ] {
            let ty = format!("{}A{}", open.repeat(DEEP), close.repeat(DEEP));
            dump::file(&parse(&format!("type T = {ty}; type After = 1;")));
            // And without its end.
            parse(&format!("function f(x: {}", open.repeat(DEEP)));
        }
        for (open, close) in [
            ("namespace A { ", "}"),
            ("declare global { ", "}"),
            ("{ ", "}"),
            ("class A { a: ", "}"),
            ("interface A extends B<", "> {}"),
            ("@a(", ")"),
            ("enum A { a = (", ") }"),
            ("const a = [", "]"),
        ] {
            dump::file(&parse(&format!(
                "{}{}",
                open.repeat(DEEP),
                close.repeat(DEEP)
            )));
        }
    });
}

/// Numbers that look random, and are the same each time.
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end as u64) as usize
    }
}

#[test]
fn broken_input() {
    on_a_small_stack(|| {
        let mut random = Random(0x5eed);
        let mut texts = Vec::new();
        for folder in ["shapes", "atlas", "clock", "graphs", "tools"] {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/js")
                .join(folder);
            let mut files = Vec::new();
            declarations(&folder, &mut files);
            assert!(!files.is_empty());
            texts.extend(files.iter().map(|it| std::fs::read_to_string(it).unwrap()));
        }
        let all = texts.concat();
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        let mut words: Vec<&str> = all.split_inclusive(|c| !is_part(c)).collect();
        words.extend([
            "`",
            "${",
            "}",
            "/*",
            "*/",
            "//",
            "\"",
            "'",
            "\\",
            "\0",
            "\u{feff}",
            "é",
            "\u{1f600}",
            "<",
            ">",
            "=>",
            "?",
            ":",
            "-?",
            "+?",
            "...",
            "#a",
            "@",
            "1e",
            "0x",
            "1_",
            "infer ",
            "asserts ",
            "is ",
            "unique symbol",
            "satisfies ",
            "accessor ",
            "\n",
            "\r\n",
        ]);
        for round in 0..3_000 {
            let text: String = match round % 3 {
                // Words in any order.
                0 => (0..random.below(400))
                    .map(|_| words[random.below(words.len())])
                    .collect(),
                // A file that ends too early.
                1 => {
                    let text = &texts[random.below(texts.len())];
                    let mut end = random.below(text.len());
                    while !text.is_char_boundary(end) {
                        end -= 1;
                    }
                    text[..end].to_owned()
                }
                // A file with a few other characters in it.
                _ => {
                    let text = &texts[random.below(texts.len())];
                    let mut chars: Vec<char> = text.chars().take(4_000).collect();
                    for _ in 0..=random.below(8) {
                        let word = words[random.below(words.len())];
                        let at = random.below(chars.len());
                        let end = (at + random.below(6)).min(chars.len());
                        chars.splice(at..end, word.chars());
                    }
                    chars.into_iter().collect()
                }
            };
            dump::file(&parse(&text));
        }
    });
}
