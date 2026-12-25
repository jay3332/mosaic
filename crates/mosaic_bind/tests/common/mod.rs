//! What the tests of both sides need.

#![allow(dead_code)]

pub mod cc;
pub mod node;
pub mod web;

use std::path::{Path, PathBuf};

use mosaic_bind::model::{Effect, ItemKind, Library, Origin, Param, Pass, Type};
use mosaic_bind::write::ty;
use mosaic_bind::{Args, Bound, rules};

/// A file or a folder of the tests.
pub fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name)
}

/// The options that a case has on its first line: `// bind: --link z`.
pub fn args(library: &str, text: &str) -> Args {
    let first = text.lines().next().unwrap_or("");
    let words = first
        .strip_prefix("// bind:")
        .unwrap_or("")
        .split_whitespace();
    let words = words.chain([library]).map(str::to_owned);
    Args::read(words).unwrap_or_else(|problem| panic!("{library}: {problem}"))
}

/// Compares a text with a file. `UPDATE=1` writes the file.
pub fn golden(name: &str, text: &str) {
    let path = path(name);
    if std::env::var_os("UPDATE").is_some() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let old = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if old != text {
        let line = old.lines().zip(text.lines()).position(|(a, b)| a != b);
        let line = line.unwrap_or_else(|| old.lines().count().min(text.lines().count()));
        let at = |text: &str| text.lines().nth(line).unwrap_or("(the end)").to_owned();
        panic!(
            "{name}:{} is different. `UPDATE=1` writes the file.\n  file: {}\n  now:  {}",
            line + 1,
            at(&old),
            at(text)
        );
    }
}

/// Everything that has to be true for each output, whatever the library is: the specification allows it, the formatter
/// leaves it as it is, and the checker finds nothing, not even something to warn about.
pub fn sound(bound: &Bound) {
    let name = &bound.module;
    let problems = rules::problems(&bound.library);
    assert!(problems.is_empty(), "{name}: {}", problems.join("\n"));
    accepted(name, &bound.text);
    let formatted = mosaic_syntax::format(&bound.text).unwrap();
    assert_eq!(formatted, bound.text, "{name}: the formatter changes it");
    let count = bound.library.doubts.len()
        + bound
            .library
            .items()
            .map(|item| item.doubts.len())
            .sum::<usize>();
    assert_eq!(
        bound.checks().len(),
        count,
        "{name}: a doubt isn't found again"
    );
}

/// Gives a file to the checker, which mustn't say anything.
pub fn accepted(name: &str, text: &str) {
    let project = mosaic_check::Project::single(&format!("{name}.mos"), text);
    let checked = mosaic_check::check(&project);
    if let Some(d) = checked.diagnostics.first() {
        let shown = mosaic_base::render::text(project.sources(), d, false);
        panic!(
            "{name}: the checker says {} things. The first one:\n{shown}",
            checked.diagnostics.len()
        );
    }
}

/// Gives a program that uses the declarations to the checker, which mustn't say anything about it. It doesn't look at types of
/// an `extern` block yet, so that would find little. Therefore it gets functions with bodies in place of the foreign ones.
pub fn used_by(bound: &Bound, name: &str, program: &str) {
    for library in [bound.text.clone(), with_bodies(&bound.library)] {
        let mut project = mosaic_check::Project::new();
        let package = project.add_package(name, "");
        project.add_file(package, &format!("{}.mos", bound.module), library);
        project.add_file(package, &format!("{name}.mos"), program);
        let checked = mosaic_check::check(&project);
        // Names of C are only right in an `extern` block. Outside of one, a function that only has a body like this has no
        // effect, so nothing seems to use its services, and its result seems to be all there is to it.
        let is_ours =
            |code: &str| ["naming.case", "needs.unused", "statement.unused"].contains(&code);
        let mut said = checked.diagnostics.iter();
        if let Some(d) = said.find(|d| !is_ours(d.code)) {
            panic!("{}", mosaic_base::render::text(project.sources(), d, false));
        }
    }
}

/// The declarations as ordinary ones, with the types that calls of the foreign functions have.
fn with_bodies(library: &Library) -> String {
    let mut out = String::new();
    for it in &library.enums {
        let cases: Vec<String> = it.cases.iter().map(|it| format!("case {it}")).collect();
        out += &format!("export enum {} {{ {} }}\n", it.name, cases.join("  "));
    }
    for item in library.items() {
        out += &match &item.kind {
            ItemKind::Handle(it) => format!("export struct {} {{}}\n", it.name),
            ItemKind::Struct(it) => {
                let fields = it.fields.iter().map(|it| {
                    let default = if it.can_leave_out { " = none" } else { "" };
                    format!("{}: {}{default}", it.name, ty(&it.ty))
                });
                let fields = fields.collect::<Vec<_>>().join(", ");
                format!("export struct {} {{ {fields} }}\n", it.name)
            }
            // The value comes from the package.
            ItemKind::Const(it) if matches!(library.origin, Origin::Js { .. }) => {
                let ty = ty(&it.ty);
                format!(
                    "func value_of_{0}() -> {ty} = panic(\"JavaScript\")\nexport const {0}: {ty} = value_of_{0}()\n",
                    it.name
                )
            }
            ItemKind::Const(it) => {
                let value = match &it.ty {
                    Type::Optional(_) => "none".to_owned(),
                    Type::String => "\"\"".to_owned(),
                    Type::Named(name) => format!("{name}()"),
                    _ => "0".to_owned(),
                };
                format!("export const {}: {} = {value}\n", it.name, ty(&it.ty))
            }
            ItemKind::Func(it) => {
                let (outs, params): (Vec<&Param>, Vec<&Param>) =
                    it.params.iter().partition(|it| it.pass == Pass::Out);
                let params = params.iter().map(|it| {
                    let default = match it.pass {
                        Pass::Optional => " = none",
                        Pass::Empty => " = \"\"",
                        Pass::In | Pass::Out => "",
                    };
                    format!("{}: {}{default}", it.name, ty(&it.ty))
                });
                let mut parts: Vec<String> = outs.iter().map(|it| ty(&it.ty)).collect();
                if it.result != Type::Void {
                    parts.insert(0, ty(&it.result));
                }
                let result = match parts.as_slice() {
                    [] => "void".to_owned(),
                    [one] => one.clone(),
                    _ => format!("({})", parts.join(", ")),
                };
                let effect = match &it.effect {
                    Effect::Pure => String::new(),
                    Effect::Acts { needs, .. } => format!(" needs {{ {} }}", needs.join(", ")),
                };
                let params = params.collect::<Vec<_>>().join(", ");
                let start = match &it.effect {
                    Effect::Acts { is_async: true, .. } => "async ",
                    _ => "",
                };
                format!(
                    "export {start}func {}({params}) -> {result}{effect} = panic(\"C\")\n",
                    it.name
                )
            }
        };
    }
    out
}
