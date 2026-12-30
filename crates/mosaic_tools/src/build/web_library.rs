//! What a package exports, as elements for pages that somebody else writes: a package for npm, whose `index.js` also works in a page without any tools.

use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, Symbol, obj};
use mosaic_check::Checked;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{CompKind, Fidelity};
use mosaic_js::Entry;
use mosaic_js::parts::{Parts, package_name};

use super::folder::Folder;
use super::imports::Imports;
use super::{Content, Options, Said, level, list, web};
use crate::answer::Failure;
use crate::workspace::Workspace;

/// Builds the package.
pub fn build(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    place: &Path,
) -> Result<Said, Failure> {
    let found = mosaic_check::exports(workspace.project(), checked);
    let name = workspace.name();
    if found.components.is_empty() {
        let message = format!("`{name}` exports no component that a page can use");
        return Err(Failure::usage(message).hint(
            "Write `export` in front of a component that shows something. It can't have type parameters.",
        ));
    }
    if options.base.is_some() {
        return Err(Failure::usage(
            "`--base` is for pages, and `--lib` makes none",
        ));
    }
    let fonts = checked.assets.iter().filter(|asset| asset.is_font());
    let fonts: Vec<_> = fonts.map(|asset| &*asset.path).collect();
    if !fonts.is_empty() {
        let message = format!(
            "parts of other pages can't have fonts of the package yet: {}",
            list(&fonts)
        );
        return Err(Failure::usage(message)
            .hint("Take them out of `fonts`, or make a page: the guide has \"Into a program with React\"."));
    }
    let mut notes = Vec::new();
    let functions = found.functions.iter();
    let functions = functions.map(|id| checked.program.funcs[*id].name);
    let left: Vec<_> = (functions.chain(found.others.iter().copied()))
        .map(|name| name.as_str())
        .collect();
    if !left.is_empty() {
        notes.push(format!(
            "{} can't be used in a page yet: only components that show something and have no type parameters.",
            list(&left)
        ));
    }

    let mut folder = Folder::new(place)?;
    let step = progress::begin(What::Optimizing);
    let mut program = checked.program.clone();
    let paths: Vec<Symbol> = (found.components.iter())
        .map(|comp| program.comps[*comp].path)
        .collect();
    let mut optimize = options.optimize.as_deref().map(level).unwrap_or_default();
    if let Some(app) = &mut program.app {
        if app.fidelity == Fidelity::Exact {
            notes.push("`fidelity = .exact` changes nothing in a page of others.".to_owned());
        }
        if options.optimize.is_none() {
            optimize = app.optimize;
        }
        // The theme and the services are those of the program. The page around an element is its window, and has the address.
        app.windows.clear();
        app.routes.clear();
        app.files.clear();
        app.schemes.clear();
        app.file_types.clear();
        app.own_answer = None;
    }
    let only = MonoOptions {
        target: Some(Symbol::new("web")),
        // It is known then that these get any values.
        roots: paths.clone(),
        ..MonoOptions::app()
    };
    let program = match mono_with(program, &only) {
        Ok(program) => program,
        Err(found) => return Ok(Err(vec![*found])),
    };
    let version = workspace.package().version.as_ref();
    let version = version.map_or_else(|| "0.0.0".to_owned(), ToString::to_string);
    let sources = workspace.sources();
    let parts = match Parts::of(&program, Some(sources), (&name, &version), &paths) {
        Ok(parts) => parts,
        Err(found) => return Ok(Err(found)),
    };
    let titled = program.comps.iter();
    let titled = titled.filter(|comp| matches!(comp.kind, CompKind::View) && !comp.page.is_empty());
    let titled: Vec<_> = titled.map(|comp| comp.name.as_str()).collect();
    if !titled.is_empty() {
        notes.push(format!(
            "What {} says about its page is left out, because the page belongs to somebody else.",
            list(&titled)
        ));
    }
    let types = parts.types().to_owned();
    let tags: Vec<_> = parts.tags().map(|tag| format!("<{tag}>")).collect();
    notes.push(format!("`index.js` defines {}.", list(&tags)));

    let how = OptOptions {
        versions: false,
        ..if options.develop {
            OptOptions::default()
        } else {
            OptOptions::release(optimize)
        }
    };
    let mut program = opt(program, &how);
    drop(step);
    let step = progress::begin(What::Generating);
    let imports = Imports::of(&mut program, workspace);
    let entry = Entry::Parts(parts);
    let wanted = mosaic_js::Options {
        optimize,
        maps: options.develop,
        prerender: false,
        ..if options.develop {
            mosaic_js::Options::dev(entry)
        } else {
            mosaic_js::Options::release(entry)
        }
    };
    let output = match mosaic_js::generate(&program, Some(sources), &wanted) {
        Ok(output) => output,
        Err(missing) => {
            let found = missing.into_iter().map(|missing| {
                let what = missing.what;
                let message = format!("parts of other pages can't have this yet: {what}");
                let wrong = Diagnostic::error("program.unsupported", missing.at, message);
                let wrong = match way_out(&what) {
                    Some(way) => wrong.note(way),
                    None => wrong,
                };
                wrong.note(
                    "a page in a frame can have it: the guide has \"Into a program with React\"",
                )
            });
            return Ok(Err(found.collect()));
        }
    };
    let (files, shipped) = web::generated(&output, &imports, workspace)?;
    notes.extend(shipped.notes);
    folder.write(
        "package.json",
        manifest(&package_name(&name), &version).as_bytes(),
    )?;
    folder.write("index.d.ts", types.as_bytes())?;
    for (path, bytes) in files.iter().chain(&shipped.files) {
        folder.write(path, bytes)?;
    }
    drop(step);
    Ok(Ok(Content {
        files: folder.finish()?,
        notes,
        ..Content::default()
    }))
}

/// What to write instead of something that parts can't have, where there is more than a page.
fn way_out(what: &str) -> Option<&'static str> {
    let is = |name: &str| what.starts_with(name);
    if is("`tooltip`") {
        Some("`IconButton` has one inside, and `Button` doesn't")
    } else if is("`live`") {
        Some(
            "a view that is always there can have it, and one that comes later can't, such as the `error` of a `TextField`",
        )
    } else if is("`Layer`") {
        Some("the page can show it instead: send an event when it is time")
    } else if is("`router`") || is("the place of a message") {
        Some("the page has the address: send it an event with the place")
    } else {
        None
    }
}

/// `package.json`. Bundlers may not leave the script out where nothing of it is named: it defines the elements.
fn manifest(name: &str, version: &str) -> String {
    let json: Json = obj! {
        "name" => name,
        "version" => version,
        "type" => "module",
        "main" => "./index.js",
        "types" => "./index.d.ts",
        "exports" => obj! {
            "." => obj! { "types" => "./index.d.ts", "default" => "./index.js" },
        },
        "sideEffects" => true,
    };
    json.pretty() + "\n"
}
