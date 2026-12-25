//! A program for browsers: a page, a script, a style sheet, and the files of the program.

use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Symbol};
use mosaic_check::Checked;
use mosaic_ir::Fidelity;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::Entry;

use super::folder::Folder;
use super::{Content, Options, Said, level, parts};
use crate::answer::Failure;
use crate::bind::failure;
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
    // What only runs on other systems stays out.
    let only = MonoOptions {
        target: Some(Symbol::new("web")),
        ..MonoOptions::app()
    };
    let program = match mono_with(checked.program.clone(), &only) {
        Ok(program) => program,
        Err(found) => return Ok(Err(vec![*found])),
    };
    let how = OptOptions {
        address_of: Some(mosaic_js::asset_address),
        ..if options.develop {
            OptOptions::default()
        } else {
            OptOptions::release(optimize)
        }
    };
    let program = opt(program, &how);
    let wanted = mosaic_js::Options {
        optimize,
        base_path: options.base.clone().unwrap_or_else(|| "/".to_owned()),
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
    let is_address = |name: &str| {
        ["https://", "http://", "/"]
            .iter()
            .any(|begin| name.starts_with(begin))
    };
    let names = output.packages.iter().map(|name| name.as_str());
    let names: Vec<&str> = names.filter(|name| !is_address(name)).collect();
    let shipped = mosaic_bind::ship_js(&names, &workspace.package().folder).map_err(failure)?;
    for file in &output.files {
        if file.path.ends_with(".map") {
            folder.write(
                &file.path,
                without_folders(&file.text, workspace).as_bytes(),
            )?;
            continue;
        }
        if names.is_empty() || !file.path.ends_with(".js") {
            folder.write(&file.path, file.text.as_bytes())?;
            continue;
        }
        let text = mosaic_bind::with_addresses(&file.text, |name| {
            let to = shipped.entries.get(name)?;
            Some(mosaic_bind::address(&file.path, to))
        });
        folder.write(&file.path, text.as_bytes())?;
    }
    for (path, bytes) in &shipped.files {
        folder.write(path, bytes)?;
    }
    for asset in &checked.assets {
        let Some(from) = workspace.project().place_of_asset(asset) else {
            continue;
        };
        folder.write(&format!("assets/{}", asset.name), &read(&from)?)?;
    }
    let notes = output.empty.iter().map(|(place, why)| {
        format!("The first screen of `{place}` appears only when the script runs, because it needs {why}.")
    });
    let notes = notes.chain(shipped.notes.iter().cloned()).collect();
    let mut parts = Vec::new();
    if options.explain {
        // The map would say in the script where it is, so there is another one for this.
        let with_map = mosaic_js::generate(&program, Some(workspace.sources()), &wanted);
        let output = with_map.unwrap_or_default();
        let text = |end: &str| output.files.iter().find(|file| file.path.ends_with(end));
        if let (Some(script), Some(map)) = (text(".js"), text(".js.map")) {
            let map = without_folders(&map.text, workspace);
            parts = parts::of_script(&script.text, &map);
        }
        parts = parts::with_scripts(parts, &shipped.files);
    }
    folder.finish().map(|files| {
        Ok(Content {
            files,
            notes,
            parts,
        })
    })
}

/// A map with the paths of files as they are in the package. Where that is on somebody's computer is nobody's business.
fn without_folders(map: &str, workspace: &Workspace) -> String {
    let places = [
        Some(workspace.package().folder.clone()),
        std::env::home_dir(),
    ];
    let mut map = map.to_owned();
    for (place, new) in places.into_iter().zip(["\"", "\"~/"]) {
        let Some(place) = place.filter(|place| place.components().count() > 1) else {
            continue;
        };
        // As it stands in the JSON, with its quote and with what separates it from the rest.
        let place = place.join("").to_string_lossy().into_owned();
        let text = Json::from(place).to_string();
        map = map.replace(text.trim_end_matches('"'), new);
    }
    map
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
