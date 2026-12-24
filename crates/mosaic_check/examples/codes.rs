//! Shows what the checker says about the examples of the catalog of codes:
//! `cargo run -p mosaic_check --example codes -- [--all] [start of a code…]`.
//!
//! Without `--all`, only examples with something unexpected are shown.

use mosaic_check::{Project, check, codes};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show_all = args.iter().any(|a| a == "--all");
    let starts: Vec<&String> = args.iter().filter(|a| *a != "--all").collect();
    let (mut good, mut bad) = (0, 0);
    for entry in codes::all() {
        if !starts.is_empty() && !starts.iter().any(|s| entry.code.starts_with(s.as_str())) {
            continue;
        }
        for (which, example) in [("wrong", entry.wrong), ("right", entry.right)] {
            let mut project = Project::new();
            let package = project.add_package("example", "example");
            for (path, text) in codes::files(example) {
                if path.ends_with(".mos") {
                    project.add_file(package, path, text);
                }
            }
            let diagnostics = check(&project).diagnostics;
            let is_right = which == "right";
            let fits = if is_right {
                diagnostics.is_empty()
            } else {
                diagnostics.iter().any(|d| d.code == entry.code)
                    && diagnostics
                        .iter()
                        .all(|d| d.code == entry.code || !d.is_error())
            };
            if fits {
                good += 1;
            } else {
                bad += 1;
            }
            if fits && !show_all {
                continue;
            }
            println!(
                "==== {} {which}{}",
                entry.code,
                if fits { "" } else { ", UNEXPECTED" }
            );
            print!("{example}");
            for diagnostic in &diagnostics {
                print!(
                    "{}",
                    mosaic_base::render::text(project.sources(), diagnostic, false)
                );
            }
        }
    }
    println!("{good} as expected, {bad} not");
}
