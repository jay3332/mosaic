//! Checking only what one file needs: the component in it is the same program as when everything is checked.

use std::path::Path;

use mosaic_base::render;
use mosaic_check::{Project, check_for, check_shown, load};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{Program, print};

/// The program with only a component and what it reaches, as text.
fn only(mut program: Program, root: mosaic_base::Symbol) -> String {
    if let Some(app) = &mut program.app {
        app.windows.clear();
        app.routes.clear();
    }
    // Only the whole program has tests, and they are shown in `Plain`.
    program.tests.clear();
    let options = MonoOptions {
        roots: vec![root],
        ..MonoOptions::app()
    };
    let text = print::program(&mono_with(program, &options).expect("types with an end"));
    // Services, and what code reads, are in the order in which code was looked at. That is another one, and says nothing.
    let mut lines: Vec<String> = text.lines().map(any_order).collect();
    let is_service = |line: &String| line.trim_start().starts_with("service ");
    for services in lines.chunk_by_mut(|a, b| is_service(a) && is_service(b)) {
        services.sort_unstable();
    }
    lines.join("\n")
}

/// A line with what is read, `{@a, @b}`, in the order of the alphabet.
fn any_order(line: &str) -> String {
    let mut parts = line.split("{@");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (cells, after) = part.split_once('}').expect("an end");
        let mut cells: Vec<&str> = cells.split(", @").collect();
        cells.sort_unstable();
        out += &format!("{{@{}}}{after}", cells.join(", @"));
    }
    out
}

fn same(project: &Project) {
    let whole = check_for(project, &[]).program;
    let own = project.files().filter(|file| !project.is_std(*file));
    for file in own {
        let checked = check_shown(project, &[], file);
        let mut errors = checked.diagnostics.iter().filter(|d| d.is_error());
        if let Some(error) = errors.next() {
            panic!("{}", render::text(project.sources(), error, false));
        }
        let comps = checked.program.comps.iter();
        let shown = comps.filter(|comp| comp.span.file == file && comp.generics.is_empty());
        for path in shown.map(|comp| comp.path) {
            // What is made for a component has a name that is made, too.
            if whole.comps.iter().any(|comp| comp.path == path) {
                let (less, all) = (
                    only(checked.program.clone(), path),
                    only(whole.clone(), path),
                );
                assert!(less == all, "{path}:\n{}", first_difference(&less, &all));
            }
        }
    }
}

fn first_difference(less: &str, all: &str) -> String {
    let mut lines = less.lines().zip(all.lines());
    let (less, all) = lines
        .find(|(a, b)| a != b)
        .unwrap_or(("the end", "the end"));
    format!("with less: {less}\nwith all:  {all}")
}

#[test]
fn examples_are_the_same() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut count = 0;
    for folder in ["apps", "ports"] {
        for package in std::fs::read_dir(examples.join(folder)).expect("a folder") {
            let package = package.expect("a package").path();
            if package.join("mosaic.toml").exists() {
                println!("{}", package.display());
                same(&load(&package).project);
                count += 1;
            }
        }
    }
    assert!(count > 10, "only {count} packages");
}

#[test]
fn mistakes_elsewhere_are_not_said() {
    let mut project = Project::new();
    let package = project.add_package("small", "");
    let row = "import size.{size}\nexport component Row { Text(\"${size()}\") }\n";
    let row = project.add_file(package, "row.mos", row);
    let size = "export func size() -> int = 3\nexport func other() -> int = \"4\"\n";
    let size = project.add_file(package, "size.mos", size);
    project.add_file(
        package,
        "far.mos",
        "component Far { Text(4) }\ntest \"far\" { check(1) }\n",
    );
    let codes = |project: &Project, file| -> Vec<&str> {
        let checked = check_shown(project, &[], file);
        checked
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .map(|d| d.code)
            .collect()
    };
    assert_eq!(codes(&project, row), [""; 0]);
    // The whole file counts for the one that is shown, and what is used for the others.
    assert_eq!(codes(&project, size), ["type.mismatch"]);
    project.set_file(size, "export func size() -> int = \"3\"\n");
    assert_eq!(codes(&project, row), ["type.mismatch"]);
}

/// What a service says about its functions is known, too, where nobody calls them.
#[test]
fn services_of_others_have_effects() {
    let text = "service Fake for router {
  state history: List<string> = []
  computed path: string = \"\"
  computed can_go_back: bool = false
  func push(path: string) { history.push(path) }
  func replace(path: string) {}
  func back(to: string? = none) { let _ = history.pop() }
}
";
    let project = Project::single("fake.mos", text);
    let file = project.files().find(|file| !project.is_std(*file));
    let shown = check_shown(&project, &[], file.expect("a file"));
    for checked in [shown, check_for(&project, &[])] {
        let errors = checked.diagnostics.iter().filter(|d| d.is_error());
        let errors: Vec<String> = errors
            .map(|d| render::text(project.sources(), d, false))
            .collect();
        assert!(errors.is_empty(), "{errors:?}");
    }
}
