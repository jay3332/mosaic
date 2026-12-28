//! Lets Node compare declarations with the package itself, see `check.mjs`.
//!
//! This loads the package, so it is only for the ones of the tests, and for those that somebody chose.

use std::fs::File;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use mosaic_bind::model::{ItemKind, Library, Origin, Pass, Type};

/// How long a package can take.
const LONGEST: Duration = Duration::from_secs(120);

/// Whether Node is there.
pub fn is_there() -> bool {
    Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

/// A type as `check.mjs` reads it.
fn ty(of: &Type) -> String {
    let two = |kind: &str, of: &Type| format!("[{kind:?},{}]", ty(of));
    match of {
        Type::Void => "'void'".into(),
        Type::Bool => "'bool'".into(),
        Type::Int(it) if format!("{it:?}").ends_with("64") => "'int64'".into(),
        Type::Int(_) => "'int'".into(),
        Type::Float | Type::Float32 | Type::Dimension(_) => "'float'".into(),
        Type::Color => "'int'".into(),
        Type::Char | Type::String => "'string'".into(),
        Type::Bytes => "'bytes'".into(),
        Type::List(of) => two("list", of),
        Type::Set(of) => two("set", of),
        Type::Optional(of) => two("optional", of),
        Type::Result(of) => two("result", of),
        Type::Map(key, value) => format!("['map',{},{}]", ty(key), ty(value)),
        Type::Tuple(of) => format!("['tuple',[{}]]", list(of.iter().map(ty))),
        Type::Func(..) => "['func']".into(),
        Type::Named(name) => format!("['named',{name:?}]"),
    }
}

fn list(of: impl Iterator<Item = String>) -> String {
    of.collect::<Vec<_>>().join(",")
}

/// The declarations as `check.mjs` reads them.
pub fn declarations(library: &Library) -> String {
    let (mut handles, mut structs, mut consts, mut funcs) = (vec![], vec![], vec![], vec![]);
    for item in library.items() {
        match &item.kind {
            ItemKind::Handle(it) => handles.push(format!("[{:?},{:?}]", it.name, it.foreign)),
            ItemKind::Struct(it) => {
                let fields = it.fields.iter();
                let fields = list(fields.map(|it| format!("[{:?},{}]", it.name, ty(&it.ty))));
                structs.push(format!("{:?}:[{fields}]", it.name));
            }
            ItemKind::Enum(_) => unreachable!("only C has enums in the block"),
            ItemKind::Const(it) => consts.push(format!("[{:?},{}]", it.name, ty(&it.ty))),
            ItemKind::Func(it) => {
                let foreign = it.foreign.as_deref().unwrap_or(&it.name);
                let is_name = foreign
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'));
                let code = if is_name {
                    format!("module.{foreign}")
                } else {
                    foreign.to_owned()
                };
                let params = it.params.iter();
                let params = list(
                    params.map(|it| format!("[{},{}]", ty(&it.ty), it.pass == Pass::Optional)),
                );
                funcs.push(format!(
                    "[{:?},{code:?},[{params}],{}]",
                    it.name,
                    ty(&it.result)
                ));
            }
        }
    }
    let words = |text: &str| {
        let parts = text.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$');
        parts.map(str::to_owned).collect::<Vec<_>>()
    };
    let mut said: Vec<String> = library
        .left_out
        .iter()
        .flat_map(|it| words(&it.name))
        .collect();
    for item in library.items() {
        match &item.kind {
            ItemKind::Handle(it) => said.extend(words(&it.foreign)),
            ItemKind::Struct(it) => said.extend(it.fields.iter().map(|it| it.name.clone())),
            ItemKind::Func(it) => said.extend(words(it.foreign.as_deref().unwrap_or(&it.name))),
            ItemKind::Enum(it) => said.push(it.foreign.clone()),
            ItemKind::Const(it) => said.push(it.name.clone()),
        }
    }
    let enums = library.enums.iter();
    said.extend(
        enums
            .clone()
            .flat_map(|it| [vec![it.name.clone()], it.cases.clone()].concat()),
    );
    said.sort();
    said.dedup();
    let enums = list(enums.map(|it| format!("{:?}:{:?}", it.name, it.cases)));
    format!(
        "{{\nhandles:[{}],\nstructs:{{{}}},\nenums:{{{enums}}},\nconsts:[{}],\nsaid:{said:?},\nfuncs:[\n{}\n]}}",
        handles.join(","),
        structs.join(",\n"),
        consts.join(","),
        funcs.join(",\n")
    )
}

/// What the package itself says about declarations.
pub enum Verdict {
    /// It can't be loaded here: why.
    NotHere(String),
    /// Everything that could be looked at is right: how much that was.
    Right(String),
    /// What isn't.
    Wrong(String),
}

/// Whether there is a browser: `require('playwright')`, which can need `NODE_PATH="$(npm root -g)"`.
pub fn has_page() -> bool {
    Command::new("node")
        .args(["-e", "require('playwright')"])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// A script that runs in a page, and gives what it says with `end(code, text)`.
pub fn in_page(project: &Path, script: &str) -> (Option<i32>, String) {
    std::fs::write(project.join("page.mjs"), include_str!("page.mjs")).unwrap();
    let output = Command::new("node")
        .arg(project.join("page.mjs"))
        .arg(project)
        .arg(script)
        .env("TZ", "UTC")
        .output()
        .unwrap();
    let text = if output.stdout.is_empty() {
        output.stderr
    } else {
        output.stdout
    };
    (
        output.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

/// Compares declarations with the package, which `project` has in its `node_modules`, in Node or in a page.
pub fn compare(library: &Library, project: &Path, is_page: bool) -> Verdict {
    let Origin::Js { package, .. } = &library.origin else {
        panic!("not for JavaScript")
    };
    std::fs::write(project.join("check.mjs"), include_str!("check.mjs")).unwrap();
    let name = package.replace(['/', '@'], "_");
    let what = if is_page { "page" } else { "check" };
    let file = project.join(format!("{name}.{what}.mjs"));
    let said = file.with_extension("txt");
    let _ = std::fs::remove_file(&said);
    let end = if is_page {
        "const end = globalThis.end, showsAll = false;".to_owned()
    } else {
        format!(
            "import {{ writeFileSync }} from 'node:fs';
const showsAll = process.env.UNSURE;
const end = (code, text) => {{ writeFileSync({said:?}, text); process.exit(code) }};"
        )
    };
    let code = format!(
        "{end}
import {{ check }} from './check.mjs';
const library = {};
let module;
try {{ module = await import({package:?}) }} catch (e) {{ await end(3, String(e?.message ?? e).split('\\n')[0]) }}
const {{ functions, members, unsure, wrong, silent }} = check(module, library);
const summary = `${{functions}} functions, ${{members}} members of handles, ${{unsure.length}} of them not seen`;
end(wrong.length ? 1 : 0, [summary, ...wrong, ...silent.length ? ['silent: ' + silent.join(' ')] : [], ...showsAll ? unsure.map(it => 'not seen: ' + it) : []].join('\\n'));
",
        declarations(library)
    );
    std::fs::write(&file, code).unwrap();
    let (code, said) = if is_page {
        in_page(project, &format!("{name}.{what}.mjs"))
    } else {
        in_node(project, &file, &said)
    };
    match code {
        Some(0) => Verdict::Right(said),
        Some(3) => Verdict::NotHere(said),
        _ => Verdict::Wrong(said),
    }
}

/// Runs a script that writes a file. It can read the project, and nothing else. What packages print doesn't matter.
fn in_node(project: &Path, script: &Path, said: &Path) -> (Option<i32>, String) {
    let mut child = Command::new("node")
        .arg("--permission")
        .arg(format!("--allow-fs-read={}", project.display()))
        .arg(format!("--allow-fs-write={}", said.display()))
        .arg(script)
        .current_dir(project)
        .stdout(Stdio::null())
        .stderr(File::create(script.with_extension("err")).unwrap())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > LONGEST {
            child.kill().unwrap();
            child.wait().unwrap();
            return (Some(3), "it takes too long".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = std::fs::read_to_string(said);
    let text =
        text.unwrap_or_else(|_| format!("Node ended with {status} for {}", script.display()));
    (status.code(), text)
}
