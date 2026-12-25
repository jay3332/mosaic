//! Packages: those in `tests/js`, with the options on the first line of their declarations.

mod common;

use std::path::{Path, PathBuf};

use common::node::Verdict;
use common::{args, golden, node, path, sound, web};
use mosaic_bind::{JsOptions, bind_js};

/// The packages in `tests/js`: the folder of each one, and the name that its `package.json` gives it.
fn packages_here() -> Vec<(PathBuf, String)> {
    let folders = std::fs::read_dir(path("js")).unwrap();
    let folders = folders.map(|entry| entry.unwrap().path());
    let mut all: Vec<(PathBuf, String)> = folders
        .filter(|folder| folder.is_dir())
        .map(|folder| {
            let about = std::fs::read_to_string(folder.join("package.json")).unwrap();
            let (_, rest) = about.split_once("\"name\": \"").unwrap();
            let name = rest.split('"').next().unwrap().to_owned();
            (folder, name)
        })
        .collect();
    all.sort();
    all
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for file in std::fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        let to = to.join(file.file_name());
        if file.path().is_dir() {
            copy(&file.path(), &to);
        } else {
            std::fs::copy(file.path(), to).unwrap();
        }
    }
}

/// A project of its own for each test, with all packages in its `node_modules`.
fn project(name: &str) -> PathBuf {
    let project = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("bind-{name}"));
    for (folder, name) in packages_here() {
        copy(&folder, &project.join("node_modules").join(name));
    }
    project
}

#[test]
fn packages() {
    let project = project("packages");
    let all = packages_here();
    assert!(all.len() > 4);
    for (folder, name) in all {
        let text = std::fs::read_to_string(folder.join("index.d.ts")).unwrap_or_default();
        let mut args = args(&name, &text);
        args.js.project = project.clone();
        let bound = args
            .bind()
            .unwrap_or_else(|problem| panic!("{name}: {problem}"));
        let file = folder.file_name().unwrap().to_string_lossy();
        golden(&format!("js/{file}.mos"), &bound.text);
        sound(&bound);
        assert_eq!(
            args.bind().unwrap().text,
            bound.text,
            "{name}: not the same again"
        );
        if !node::is_there() {
            eprintln!("{name}: not tested with Node");
        } else if let Verdict::NotHere(said) | Verdict::Wrong(said) =
            node::compare(&bound.library, &project, false)
        {
            panic!("{name}: Node says\n{said}");
        }
    }
}

/// A file of the project has no version.
#[test]
fn files() {
    let folder = project("files").join("node_modules/shapes");
    let options = JsOptions {
        project: folder,
        ..JsOptions::default()
    };
    let bound = bind_js("./index.js", &options).unwrap();
    assert!(
        bound.text.contains("extern js \"./index.js\" {"),
        "{}",
        bound.text
    );
    sound(&bound);
}

#[test]
fn mistakes() {
    let options = JsOptions {
        project: project("mistakes"),
        ..JsOptions::default()
    };
    let shown = |name: &str| bind_js(name, &options).unwrap_err().to_string();
    for (name, wanted) in [
        (
            "nobody",
            "the package `nobody` isn't there\n  Install it in the project: `npm install nobody`.",
        ),
        (
            "shapes/nothing",
            "the package `shapes` has no entry `nothing` with declarations",
        ),
        (
            "shapes/empty",
            "the package `shapes` has no entry `empty` with declarations",
        ),
        ("../shapes", "`../shapes` isn't the name of a package\n"),
        ("./slider.js", "`./slider.js` has no declarations\n"),
    ] {
        let message = shown(name);
        assert!(message.starts_with(wanted), "{name}: {message}");
    }
}

/// Of what a package has and the declarations here say nothing about, only what its own declarations know.
fn without_unknown(says: &str, project: &Path, name: &str) -> String {
    let modules = project.join("node_modules");
    let types = format!("@types/{}", name.trim_start_matches('@').replace('/', "__"));
    let mut words = std::collections::HashSet::new();
    let mut folders = vec![modules.join(name), modules.join(types)];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten() {
            let path = entry.unwrap().path();
            let is_types = |path: &str| {
                [".d.ts", ".d.mts", ".d.cts"]
                    .iter()
                    .any(|it| path.ends_with(it))
            };
            if path.is_dir() {
                folders.push(path);
            } else if is_types(&path.to_string_lossy()) {
                let text = std::fs::read_to_string(path).unwrap_or_default();
                for line in text.lines().map(str::trim_start) {
                    let is_inner = ["private", "protected", "*", "//"];
                    if !is_inner.iter().any(|it| line.starts_with(it)) {
                        let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
                        words.extend(line.split(|c| !is_part(c)).map(str::to_owned));
                    }
                }
            }
        }
    }
    let lines = says.lines().filter_map(|line| {
        let Some(silent) = line.strip_prefix("silent: ") else {
            return Some(line.to_owned());
        };
        let known = |path: &&str| words.contains(path.rsplit('.').next().unwrap_or(path));
        let known: Vec<&str> = silent.split(' ').filter(known).collect();
        (!known.is_empty()).then(|| format!("silent: {}", known.join(" ")))
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The packages of a project, without those that only have types, or some of them: `MOSAIC_BIND_ONLY=leaflet,three`.
fn names(project: &Path) -> Vec<String> {
    let inside = |folder: &Path| {
        let entries = std::fs::read_dir(folder).unwrap();
        let names = entries.map(|it| it.unwrap().file_name().to_string_lossy().into_owned());
        names
            .filter(|name| !name.starts_with('.'))
            .collect::<Vec<_>>()
    };
    let modules = project.join("node_modules");
    let mut names = Vec::new();
    for name in inside(&modules) {
        if name == "@types" {
            continue;
        } else if name.starts_with('@') {
            let own = inside(&modules.join(&name));
            names.extend(own.iter().map(|own| format!("{name}/{own}")));
        } else {
            names.push(name);
        }
    }
    if let Ok(only) = std::env::var("MOSAIC_BIND_ONLY") {
        names.retain(|name| only.split(',').any(|it| it == name));
    }
    names.sort();
    names
}

/// Everything in a project with real packages: `MOSAIC_BIND_PROJECT=some/folder`. Nothing about them is known, except for
/// what is always true.
#[test]
fn whole_packages() {
    let Some(project) = std::env::var_os("MOSAIC_BIND_PROJECT").map(PathBuf::from) else {
        return eprintln!("not tested: `MOSAIC_BIND_PROJECT` is a folder with `node_modules`");
    };
    let has_page = node::has_page();
    for name in names(&project) {
        match bind_js(
            &name,
            &JsOptions {
                project: project.clone(),
                ..JsOptions::default()
            },
        ) {
            Ok(bound) => {
                sound(&bound);
                let mut verdict = node::compare(&bound.library, &project, false);
                // Some need a page for loading, and some have less without one.
                if has_page
                    && (!matches!(verdict, Verdict::Right(_)) || bound.text.contains("\"Element\""))
                {
                    let in_page = node::compare(&bound.library, &project, true);
                    // What Node has found is still true if a page can't load it.
                    if matches!(verdict, Verdict::NotHere(_))
                        || !matches!(in_page, Verdict::NotHere(_))
                    {
                        verdict = in_page;
                    }
                }
                let says = match verdict {
                    Verdict::NotHere(why) => format!("can't be loaded: {why}"),
                    Verdict::Right(what) => what,
                    Verdict::Wrong(what) => format!("WRONG\n{what}"),
                };
                let says = without_unknown(&says, &project, &name);
                eprintln!(
                    "{name}: {} declarations, {} left out, {says}",
                    bound.library.items().count(),
                    bound.library.left_out.len()
                );
            }
            Err(problem)
                if problem
                    .hints
                    .iter()
                    .any(|hint| hint.contains("Please report it")) =>
            {
                panic!("{problem}")
            }
            Err(problem) => eprintln!("{name}: {problem}"),
        }
    }
}

/// Programs that use real packages, by their names: `tests/programs`. What each function gives stands in
/// comments at their end, and options of the tool in one at the beginning.
#[test]
fn programs() {
    let Some(project) = std::env::var_os("MOSAIC_BIND_PROJECT").map(PathBuf::from) else {
        return eprintln!("not tested: `MOSAIC_BIND_PROJECT` is a folder with `node_modules`");
    };
    if !node::is_there() {
        return eprintln!("not tested: Node isn't there");
    }
    let inside = |folder: PathBuf| {
        let entries = std::fs::read_dir(folder).unwrap();
        entries.map(|entry| entry.unwrap().path())
    };
    let mut programs: Vec<PathBuf> = inside(path("programs")).collect();
    let pages = path("programs").join("page");
    if node::has_page() {
        programs.extend(inside(pages.clone()));
    } else {
        eprintln!("those that need a page aren't tested: Playwright isn't there");
    }
    let mut wrong = Vec::new();
    for program in programs.iter().filter(|it| it.is_file()) {
        let name = program.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(program).unwrap();
        let mut args = args(&name, &text);
        args.js.project = project.clone();
        let bound = args
            .bind()
            .unwrap_or_else(|problem| panic!("{name}: {problem}"));
        let (code, wanted): (Vec<&str>, Vec<&str>) =
            (text.lines().filter(|line| !line.starts_with("// bind:")))
                .partition(|line| !line.starts_with("// "));
        let found = web::run(
            &bound,
            &project,
            &name,
            &code.join("\n"),
            program.starts_with(&pages),
        );
        let wanted = wanted.join("\n").replace("// ", "");
        eprintln!("{name}\n{found}");
        if found.trim_end() != wanted {
            wrong.push(format!("{name} gives\n{found}and not\n{wanted}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
