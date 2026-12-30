//! Whole programs: from a file or a package to a folder that a browser can open.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::OnceLock;

use mosaic_base::json::Json;
use mosaic_check::{Project, check, imports_for, load, start};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_js::{Entry, Options, Output, generate};

/// A program that was generated.
pub struct App {
    pub program: Rc<Program>,
    /// Where its files are.
    pub folder: PathBuf,
}

/// The folder of the whole project.
pub fn repository() -> &'static Path {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    own.ancestors().nth(2).expect("crates/mosaic_js")
}

/// Compiles a file or the folder of a package, given from the folder of the project, and writes what a browser needs. `std` is the library alone.
pub fn build(path: &str, entry: &Entry, is_dev: bool) -> App {
    let (program, output) = compile(path, entry, is_dev);
    let kind = if *entry == Entry::App { "app" } else { "tests" };
    let level = if is_dev { "dev" } else { "release" };
    // Tests that run at the same time can build the same program.
    let test = std::thread::current()
        .name()
        .unwrap_or("main")
        .replace("::", "_");
    let path = path.replace(['/', '.'], "_");
    let folder = super::folder(&format!("{kind}_{level}/{test}/{path}"));
    for file in &output.files {
        let to = folder.join(&file.path);
        std::fs::create_dir_all(to.parent().expect("a folder")).expect("a folder");
        std::fs::write(to, &file.text).expect("a file");
    }
    if output.scenes.is_some() && super::has_browser() {
        for name in ["scene.wasm", "soft.wasm"] {
            std::fs::copy(modules().join(name), folder.join(name)).expect("it was built");
        }
    }
    App {
        program: Rc::new(program),
        folder,
    }
}

/// The folder with the modules that paint scenes, which are built from their source once for all tests.
fn modules() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let folder = repository().join("target/stage");
        for (name, features) in [("scene", "card,models"), ("soft", "models")] {
            let done = Command::new("python3")
                .arg(repository().join("crates/mosaic_stage/tools/build.py"))
                .arg(folder.join(format!("{name}.wasm")))
                .args(["--features", features])
                .output()
                .expect("python3");
            let said = String::from_utf8_lossy(&done.stderr);
            assert!(done.status.success(), "{said}");
        }
        folder
    })
}

/// The same without files.
pub fn compile(path: &str, entry: &Entry, is_dev: bool) -> (Program, Output) {
    let file = repository().join(path);
    let project = match path {
        "std" => Project::new(),
        // A file of the library knows names that a program imports.
        _ if path.starts_with("std/") => {
            let text = std::fs::read_to_string(&file).expect("a file of the library");
            let name = path.rsplit('/').next().expect("a name");
            Project::single(name, format!("{text}\n{}", imports_for(&text)))
        }
        _ => load(file.to_str().expect("a path that is text")).project,
    };
    let mut checked = check(&project);
    let is_app = *entry == Entry::App;
    if is_app {
        start(&project, &mut checked).unwrap_or_else(|found| panic!("{path}: {}", found.message));
    }
    // Some scenarios of the model have sizes that depend on themselves, to say what happens then.
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error() && found.code != "layout.cyclic")
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(shown.is_empty(), "{path}:\n{shown}");
    let keep = if is_app {
        MonoOptions::app()
    } else {
        MonoOptions::default()
    };
    let mut program = mono_with(checked.program, &keep).expect("a program that ends");
    // As for the target `web`: a browser makes texts larger by itself.
    if let Some(app) = &mut program.app {
        app.follows_text_size = false;
    }
    let passes = OptOptions {
        level: if is_dev {
            OptLevel::Dev
        } else {
            OptLevel::Release
        },
        ..OptOptions::default()
    };
    let program = opt(program, &passes);
    let options = if is_dev {
        Options::dev(entry.clone())
    } else {
        Options::release(entry.clone())
    };
    let output = generate(&program, Some(project.sources()), &options);
    let output = output.unwrap_or_else(|missing| panic!("{path}: {missing:?}"));
    (program, output)
}

/// Runs a script of `tests/browser`, and gives the JSON in each line that it prints.
pub fn browser(script: &str, args: &[&str]) -> Vec<Json> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser");
    let printed = super::node(&folder, script, args);
    printed.lines().map(read).collect()
}

fn read(line: &str) -> Json {
    Json::parse(line).unwrap_or_else(|_| panic!("no JSON: {line}"))
}

/// What a test did in the browser.
pub struct Outcome {
    pub name: String,
    /// The message, if it failed.
    pub error: Option<String>,
    pub printed: String,
}

impl Outcome {
    /// The code of the message, such as `test.expect`, or nothing.
    pub fn code(&self) -> &str {
        let text = self.error.as_deref().unwrap_or("");
        let text = text.strip_prefix("Error: ").unwrap_or(text);
        text.split([':', '\n']).next().unwrap_or("")
    }
}

/// Runs the tests of these programs in Chromium, each in a page of its own.
pub fn run_tests(apps: &[App]) -> Vec<Vec<Outcome>> {
    let args: Vec<&str> = std::iter::once("logs").chain(folders(apps)).collect();
    outcomes(browser("run.mjs", &args))
}

/// Runs the tests of these programs in Node with the small DOM, each in a page of its own.
pub fn run_tests_in_node(apps: &[App]) -> Vec<Vec<Outcome>> {
    let args: Vec<&str> = folders(apps).collect();
    let printed = super::node(&super::runtime().join("dom"), "run.mjs", &args);
    outcomes(printed.lines().map(read).collect())
}

fn folders(apps: &[App]) -> impl Iterator<Item = &str> {
    apps.iter()
        .map(|app| app.folder.to_str().expect("a path that is text"))
}

/// What the lines of a runner say: a folder and its tests in each.
fn outcomes(lines: Vec<Json>) -> Vec<Vec<Outcome>> {
    let outcome = |found: &Json| {
        let [name, error, printed] = found.as_arr().expect("a list") else {
            panic!("three things: {found:?}")
        };
        let lines = printed.as_arr().expect("a list").iter();
        Outcome {
            name: name.as_str().expect("a name").to_owned(),
            error: error.as_str().map(str::to_owned),
            printed: lines
                .filter_map(Json::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
        }
    };
    let of_app = |line: Json| {
        let parts = line.as_arr().expect("a folder and its tests").to_vec();
        parts[1]
            .as_arr()
            .expect("a list")
            .iter()
            .map(outcome)
            .collect()
    };
    lines.into_iter().map(of_app).collect()
}
