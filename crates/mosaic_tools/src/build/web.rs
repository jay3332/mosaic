//! A program for browsers: a page, a script, a style sheet, and the files of the program.

use std::path::{Component, Path};

use mosaic_base::Diagnostic;
use mosaic_check::Checked;
use mosaic_ir::Fidelity;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::Entry;

use super::folder::Folder;
use super::{Content, Options, Said, level, parts};
use crate::answer::Failure;
use crate::files::{describe, shown};
use crate::workspace::Workspace;

/// Builds a program that was checked and has an `app`.
pub fn build(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    place: &Path,
) -> Result<Said, Failure> {
    // Before the work, so that nobody waits for a folder that can't be written.
    let mut folder = Folder::new(place)?;
    let app = checked.program.app.as_ref();
    let optimize = match &options.optimize {
        Some(name) => level(name),
        None => app.map_or_else(Default::default, |app| app.optimize),
    };
    let is_exact = app.is_some_and(|app| app.fidelity == Fidelity::Exact);
    let program = match mono_with(checked.program.clone(), &MonoOptions::app()) {
        Ok(program) => program,
        Err(found) => return Ok(Err(vec![*found])),
    };
    let how = if options.develop {
        OptOptions::default()
    } else {
        OptOptions::release(optimize)
    };
    let program = opt(program, &how);
    let wanted = mosaic_js::Options {
        optimize,
        fidelity: if is_exact {
            mosaic_js::Fidelity::Exact
        } else {
            mosaic_js::Fidelity::Normal
        },
        ..if options.develop {
            mosaic_js::Options::dev(Entry::App)
        } else {
            mosaic_js::Options::release(Entry::App)
        }
    };
    let sources = options.develop.then(|| workspace.sources());
    let output = match mosaic_js::generate(&program, sources, &wanted) {
        Ok(output) => output,
        Err(missing) => {
            let found = missing.into_iter().map(|missing| {
                let message = format!("programs for the web can't have this yet: {}", missing.what);
                Diagnostic::error("program.unsupported", missing.at, message)
            });
            return Ok(Err(found.collect()));
        }
    };
    for file in &output.files {
        folder.write(&file.path, file.text.as_bytes())?;
    }
    for asset in &checked.assets {
        let Some(from) = workspace.project().place_of_asset(asset) else {
            continue;
        };
        folder.write(&format!("assets/{}", asset.name), &read(&from)?)?;
    }
    for package in &output.packages {
        script(workspace, package.as_str(), &mut folder)?;
    }
    let notes = output.empty.iter().map(|(place, why)| {
        format!("The first screen of `{place}` appears only when the script runs, because it needs {why}.")
    });
    let notes = notes.collect();
    let mut parts = Vec::new();
    if options.explain {
        // The map would say in the script where it is, so there is another one for this.
        let with_map = mosaic_js::generate(&program, Some(workspace.sources()), &wanted);
        let output = with_map.unwrap_or_default();
        let text = |end: &str| output.files.iter().find(|file| file.path.ends_with(end));
        if let (Some(script), Some(map)) = (text(".js"), text(".js.map")) {
            parts = parts::of_script(&script.text, &map.text);
        }
    }
    folder.finish().map(|files| {
        Ok(Content {
            files,
            notes,
            parts,
        })
    })
}

/// Takes in a script that isn't Mosaic, if it is a file of the package. Browsers load others by their address.
fn script(workspace: &Workspace, source: &str, folder: &mut Folder) -> Result<(), Failure> {
    if source.starts_with("https://") || source.starts_with("http://") || source.starts_with('/') {
        return Ok(());
    }
    let is_below = |path: &str| {
        let mut parts = Path::new(path).components();
        parts.all(|part| matches!(part, Component::Normal(_)))
    };
    match source.strip_prefix("./") {
        Some(path) if is_below(path) => {
            folder.write(path, &read(&workspace.package().folder.join(path))?)
        }
        _ => Err(Failure::tool(format!(
            "the program uses `{source}`, and packages of npm can't be put into pages yet"
        ))
        .hint("Name its address, as in `https://…`, or put the script into the package and name it with `./` in front.")),
    }
}

fn read(place: &Path) -> Result<Vec<u8>, Failure> {
    std::fs::read(place).map_err(|error| {
        Failure::tool(format!(
            "`{}` can't be read: {}",
            shown(place),
            describe(&error)
        ))
    })
}
