//! The C of small functions and of a small program with views, so that a change of the generator is seen. `MOSAIC_BLESS=1` writes the files again.

use std::path::Path;

use mosaic_c::{Options, Target};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{FuncId, Optimize};

/// What an `app` becomes, without what stands in the themes of `std`.
fn whole(name: &str, source: &str) -> String {
    let project = Project::single(name, source);
    let checked = mosaic_check::check(&project);
    assert!(checked.is_ok(), "{name}: {:#?}", checked.diagnostics);
    let target = Target::parse("x86_64-linux-gnu").expect("a target");
    let options = Options::release(target, Optimize::Balanced);
    let output = mosaic_c::whole::translate(checked.program, project.sources(), &options, None)
        .expect("no problems");
    let mut text = String::new();
    for file in &output.files {
        text.push_str(&format!("// ===== {}\n{}\n", file.name, file.text));
    }
    let mut file = 0;
    while !text.contains(&format!("{{[{file}] = ")) {
        file += 1;
    }
    let text = (text.replace(&format!("MOS_AT({file}, "), "MOS_AT(0, "))
        .replace(&format!("{{[{file}] = "), "{[0] = ");
    let mut out = String::new();
    let mut is_left_out = false;
    for line in text.lines() {
        let is_value = line.starts_with("static const")
            && (line.contains("_tokens[] = ") || line.contains(" c_"));
        if is_value {
            out.push_str(&line[..line.find('=').unwrap_or(line.len())]);
            out.push_str("= {…};\n");
        } else if !is_left_out {
            out.push_str(line);
            out.push('\n');
        }
        is_left_out = (is_value || is_left_out) && !line.ends_with(';');
    }
    out
}

/// What a file becomes, with files called by their names alone: their numbers depend on how many there are in `std`. In a release build only functions are kept that `export` is in front of, or that they need.
fn made(name: &str, source: &str, is_release: bool) -> String {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    let file = project.add_file(app, name, source);
    let checked = mosaic_check::check(&project);
    let errors: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect();
    assert!(checked.is_ok(), "{name}: {errors:#?}");
    let program = mono_with(
        checked.program,
        &MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        },
    )
    .expect("no endless types");
    let options = if is_release {
        OptOptions::release(Optimize::Balanced)
    } else {
        OptOptions::default()
    };
    let program = opt(
        program,
        &OptOptions {
            keep_unused: true,
            ..options
        },
    );
    let exports: Vec<FuncId> = program
        .funcs
        .iter_enumerated()
        .filter(|(_, f)| f.span.file == file && f.captures == 0 && !f.name.as_str().contains('.'))
        // Others are only called by the program itself, which can do that in another way.
        .filter(|(_, f)| {
            !source.starts_with("// exported")
                || source.contains(&format!("\nexport func {}(", f.name.as_str()))
        })
        .map(|(id, _)| id)
        .collect();
    let target = Target::parse("x86_64-linux-gnu").expect("a target");
    let mut options = if is_release {
        Options::release(target, Optimize::Balanced)
    } else {
        Options::develop(target)
    };
    options.exports = exports;
    let output = mosaic_c::generate(&program, project.sources(), &options);
    assert!(output.problems.is_empty(), "{name}: {:?}", output.problems);
    assert_eq!(
        mosaic_c::generate(&program, project.sources(), &options).files,
        output.files,
        "the same every time"
    );
    let mut text = String::new();
    for file in &output.files {
        text.push_str(&format!("// ===== {}\n{}\n", file.name, file.text));
    }
    let stem = name.trim_end_matches(".mos");
    let number = file.0;
    text.replace(&format!("MOS_AT({number}, "), "MOS_AT(0, ")
        .replace(&format!("{stem}_{number}.c"), &format!("{stem}.c"))
}

/// Their C isn't compared, because it has all of `http` in it.
#[test]
fn requests_outside_of_components() {
    let source = "
async func load(url: string) -> string needs { http } {
  let sent = await http.send(Request(url))
  let answer = await http.get(url)
  return (sent.value?.text ?? \"\") + (answer.value?.text ?? \"\")
}
import std.http.{Request}
";
    let made = made("requests.mos", source, true);
    assert!(made.contains(" *f_load(mos_str url, "));
    assert!(made.contains("mos_http_send("));
}

/// On a page, nothing is counted unless somebody has asked before it is sent.
#[test]
fn an_upload_asks_before_it_begins() {
    let source = "
async func send_large(url: string) -> int needs { http, clock } {
  let result = await http.upload(Request(url, method: .post, body: .text(\"a\")), sent: _ => { })
  return result.value?.status ?? 0
}
import std.http.{Request}
";
    let made = made("large.mos", source, true);
    assert!(made.contains("(void)mos_http_left("));
}

#[test]
fn small_programs() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let is_blessed = std::env::var_os("MOSAIC_BLESS").is_some();
    let mut wrong = Vec::new();
    let mut count = 0;
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .expect("the folder")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "mos"))
        .collect();
    files.sort();
    for path in files {
        let source = std::fs::read_to_string(&path).expect("a file");
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a name")
            .to_owned();
        for (kind, is_release) in [("c", true), ("develop.c", false)] {
            // Only one file is needed to see what is different while a program is written.
            if !is_release && !source.starts_with("// develop") {
                continue;
            }
            let to = path.with_extension(kind);
            let made = if source.contains("\napp ") {
                whole(&name, &source)
            } else {
                made(&name, &source, is_release)
            };
            count += 1;
            if is_blessed {
                std::fs::write(&to, &made).expect("can be written");
                continue;
            }
            let right = std::fs::read_to_string(&to)
                .unwrap_or_default()
                .replace("\r\n", "\n");
            if made != right {
                let line = made
                    .lines()
                    .zip(right.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or(0);
                wrong.push(format!(
                    "{}:{}: {:?} instead of {:?}",
                    to.display(),
                    line + 1,
                    made.lines().nth(line),
                    right.lines().nth(line)
                ));
            }
        }
    }
    assert!(
        count > 0 && wrong.is_empty(),
        "set MOSAIC_BLESS=1 if these are right:\n{}",
        wrong.join("\n")
    );
}
