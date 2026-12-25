//! A program for browsers: a page, a script, a style sheet, and the files of the program.

use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Symbol};
use mosaic_check::Checked;
use mosaic_check::package::Loader;
use mosaic_ir::Fidelity;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_js::Entry;

use super::folder::Folder;
use super::{Content, Options, Said, fonts, level, no_scene, parts};
use crate::answer::Failure;
use crate::bind::failure;
use crate::files::{describe, shown};
use crate::workspace::Workspace;

/// A page with everything that belongs to it.
pub struct Page {
    /// Paths with `/`, and what is in the files.
    pub files: Vec<(String, Vec<u8>)>,
    notes: Vec<String>,
    parts: Vec<parts::Part>,
}

/// Builds a program that was checked and has an `app`.
pub fn build(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    place: &Path,
) -> Result<Said, Failure> {
    // Before the work, so that nobody waits for a folder that can't be written.
    let mut folder = Folder::new(place)?;
    let page = match page(workspace, checked, options)? {
        Ok(page) => page,
        Err(found) => return Ok(Err(found)),
    };
    for (path, bytes) in &page.files {
        folder.write(path, bytes)?;
    }
    let files = folder.finish()?;
    Ok(Ok(Content {
        files,
        notes: page.notes,
        parts: page.parts,
    }))
}

/// Makes the files of a page, and writes none.
pub fn page(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
) -> Result<Result<Page, Vec<Diagnostic>>, Failure> {
    let app = checked.program.app.as_ref();
    let optimize = match &options.optimize {
        Some(name) => level(name),
        None => app.map_or_else(Default::default, |app| app.optimize),
    };
    let is_exact = app.is_some_and(|app| app.fidelity == Fidelity::Exact);
    // What only runs on other systems stays out.
    let only = MonoOptions {
        target: Some(Symbol::new("web")),
        defaults: options.keeps_state,
        ..MonoOptions::app()
    };
    let program = match mono_with(checked.program.clone(), &only) {
        Ok(program) => program,
        Err(found) => return Ok(Err(vec![*found])),
    };
    if let Some(found) = no_scene(&program, "programs for the web") {
        return Ok(Err(vec![found]));
    }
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
            mosaic_js::Options {
                keeps_state: options.keeps_state,
                ..mosaic_js::Options::dev(Entry::App)
            }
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
    let mut files = Vec::new();
    for file in &output.files {
        if file.path.ends_with(".map") {
            let map = without_folders(&file.text, workspace);
            files.push((file.path.clone(), map.into_bytes()));
            continue;
        }
        if names.is_empty() || !file.path.ends_with(".js") {
            files.push((file.path.clone(), file.text.clone().into_bytes()));
            continue;
        }
        let text = mosaic_bind::with_addresses(&file.text, |name| {
            let to = shipped.entries.get(name)?;
            Some(mosaic_bind::address(&file.path, to))
        });
        files.push((file.path.clone(), text.into_bytes()));
    }
    files.extend(shipped.files.iter().cloned());
    let fonts = if options.develop {
        fonts::as_they_are(workspace)?
    } else {
        fonts::for_page(workspace, &program, &Loader::default().cache.join("build"))?
    };
    if !fonts.css.is_empty() {
        for (path, bytes) in &mut files {
            if path.ends_with(".html") {
                *bytes = with_fonts(&String::from_utf8_lossy(bytes), &fonts.css).into_bytes();
            }
        }
    }
    files.extend(fonts.files);
    for asset in checked.assets.iter().filter(|asset| !asset.is_font()) {
        let Some(from) = workspace.project().place_of_asset(asset) else {
            continue;
        };
        files.push((format!("assets/{}", asset.name), read(&from)?));
    }
    let notes = output.empty.iter().map(|(place, why)| {
        format!("The first screen of `{place}` appears only when the script runs, because it needs {why}.")
    });
    let notes = notes.chain(shipped.notes.iter().cloned());
    let notes = notes.chain(fonts.notes).collect();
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
    Ok(Ok(Page {
        files,
        notes,
        parts,
    }))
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

/// Puts the rules for fonts before all others of a page.
fn with_fonts(page: &str, css: &str) -> String {
    if page.contains("<style>") {
        return page.replacen("<style>", &format!("<style>{css}"), 1);
    }
    let link = "<link rel=stylesheet";
    page.replacen(link, &format!("<style>{css}</style>{link}"), 1)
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
