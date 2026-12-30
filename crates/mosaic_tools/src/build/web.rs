//! A program for browsers: a page, a script, a style sheet, and the files of the program.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, Symbol};
use mosaic_bind::Shipped;
use mosaic_check::Checked;
use mosaic_check::package::Loader;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{Code, Const, Expr, ExprKind, Fidelity, Program};
use mosaic_js::Entry;

use super::folder::Folder;
use super::imports::Imports;
use super::script::{About, Most, TooLarge, compressed};
use super::{Content, NoPage, Options, fonts, level, no_scene, parts};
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
    script: Option<About>,
}

/// Builds a program that was checked and has an `app`.
pub fn build(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    place: &Path,
) -> Result<Result<Content, NoPage>, Failure> {
    // Before the work, so that nobody waits for a folder that can't be written.
    let mut folder = Folder::new(place)?;
    // While somebody looks for mistakes, the script is larger anyway.
    let most = match options.develop {
        true => None,
        false => Most::of(options.max_script.as_deref(), workspace)?,
    };
    let page = match page(workspace, checked, options, most)? {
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
        script: page.script,
        ..Content::default()
    }))
}

/// Makes the files of a page, and writes none. There is no page if its script is larger than `most`.
pub fn page(
    workspace: &Workspace,
    checked: &Checked,
    options: &Options,
    most: Option<Most>,
) -> Result<Result<Page, NoPage>, Failure> {
    let app = checked.program.app.as_ref();
    let optimize = match &options.optimize {
        Some(name) => level(name),
        None => app.map_or_else(Default::default, |app| app.optimize),
    };
    let is_exact = app.is_some_and(|app| app.fidelity == Fidelity::Exact);
    let step = progress::begin(What::Optimizing);
    // What only runs on other systems stays out.
    let only = MonoOptions {
        target: Some(Symbol::new("web")),
        defaults: options.keeps_state,
        ..MonoOptions::app()
    };
    let program = match mono_with(checked.program.clone(), &only) {
        Ok(program) => program,
        Err(found) => return Ok(Err(vec![*found].into())),
    };
    if let Some(found) = no_scene(&program, "programs for the web") {
        return Ok(Err(vec![found].into()));
    }
    let how = OptOptions {
        address_of: Some(mosaic_js::asset_address),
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
    let wanted = mosaic_js::Options {
        optimize,
        maps: options.develop,
        workers: mosaic_js::Workers::Long,
        base_path: options.base.clone().unwrap_or_else(|| {
            let site = app.and_then(|app| app.site.as_deref());
            site.filter(|_| !options.develop)
                .map_or_else(|| "/".to_owned(), path_of_site)
        }),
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
    let sources = workspace.sources();
    let output = match mosaic_js::generate(&program, Some(sources), &wanted) {
        Ok(output) => output,
        Err(missing) => {
            let found = missing.into_iter().map(|missing| {
                let message = format!("programs for the web can't have this yet: {}", missing.what);
                Diagnostic::error("program.unsupported", missing.at, message)
            });
            return Ok(Err(found.collect::<Vec<_>>().into()));
        }
    };
    if !output.broken.is_empty() {
        let broken = output.broken.iter().map(broken_link);
        return Ok(Err(broken.collect::<Vec<_>>().into()));
    }
    let (mut files, shipped) = generated(&output, &imports, workspace)?;
    let script = files.iter().find(|(path, _)| path == "app.js");
    let script = script.map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned());
    let size = script.as_ref().map_or(0, |script| script.len() as u64);
    let too_much = most.filter(|most| size > most.bytes);
    let mut parts = Vec::new();
    let mut about = None;
    if options.explain || too_much.is_some() {
        // The map would say in the script where it is, so there is another one for this.
        let mapped = mosaic_js::Options {
            maps: true,
            ..wanted.clone()
        };
        let with_map = mosaic_js::generate(&program, Some(sources), &mapped);
        let with_map = with_map.unwrap_or_default();
        let text = |end: &str| with_map.files.iter().find(|file| file.path.ends_with(end));
        if let (Some(script), Some(map)) = (text(".js"), text(".js.map")) {
            let map = without_folders(&map.text, workspace);
            parts = parts::of_script(&script.text, &map);
        }
        if let Some(script) = &script {
            let shares = mosaic_js::explain(&program, sources, &wanted, &output, &compressed);
            let shares = shares.unwrap_or_default();
            about = Some(About::new(script, &output.needs, &shares, &parts, sources));
        }
    }
    if let Some(most) = too_much {
        let what = TooLarge::new(size, most, about.unwrap_or_default(), &parts);
        return Ok(Err(NoPage::TooLarge(Box::new(what))));
    }
    if options.explain {
        // Pages load the script for workers only when the first work begins, so it doesn't count for `--max-script`.
        let of_works = files.iter().filter(|(path, _)| path == "work.js");
        let scripts: Vec<_> = of_works.chain(&shipped.files).cloned().collect();
        parts = parts::with_scripts(parts, &scripts);
    }
    files.extend(shipped.files.iter().cloned());
    drop(step);
    let _step = progress::begin(What::Assets);
    let own = match own_files(&program) {
        Ok(own) => own,
        Err(found) => return Ok(Err(vec![*found].into())),
    };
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
    files.extend(own);
    for asset in checked.assets.iter().filter(|asset| !asset.is_font()) {
        let Some(from) = workspace.project().place_of_asset(asset) else {
            continue;
        };
        files.push((format!("assets/{}", asset.name), read(&from)?));
    }
    if let Some(found) = taken(&files, &program) {
        return Ok(Err(vec![found].into()));
    }
    let notes = output.empty.iter().map(|(place, why)| {
        format!("The first screen of `{place}` appears only when the script runs, because it needs {why}.")
    });
    let notes = notes.chain(shipped.notes.iter().cloned());
    let notes = notes.chain(fonts.notes).collect();
    Ok(Ok(Page {
        files,
        notes,
        parts,
        script: about,
    }))
}

/// The files of a script with the addresses of what it imports, and those that belong to that.
pub(super) fn generated(
    output: &mosaic_js::Output,
    imports: &Imports<'_>,
    workspace: &Workspace,
) -> Result<(Vec<(String, Vec<u8>)>, Shipped), Failure> {
    let left = output.packages.iter().map(|name| name.as_str());
    let (shipped, paths) = imports.ship(left).map_err(failure)?;
    let mut files = Vec::new();
    for file in &output.files {
        if file.path.ends_with(".map") {
            let map = without_folders(&file.text, workspace);
            files.push((file.path.clone(), map.into_bytes()));
            continue;
        }
        if paths.is_empty() || !file.path.ends_with(".js") {
            files.push((file.path.clone(), file.text.clone().into_bytes()));
            continue;
        }
        let text = mosaic_bind::with_addresses(&file.text, |name| {
            let to = paths.get(name)?;
            Some(mosaic_bind::address(&file.path, to))
        });
        files.push((file.path.clone(), text.into_bytes()));
    }
    Ok((files, shipped))
}

/// Where the pages of a site are on its server: `/docs/` for `https://ana.example/docs`.
fn path_of_site(site: &str) -> String {
    let host = site.split_once("://").map_or(site, |(_, rest)| rest);
    let path = host.split_once('/').map_or("", |(_, path)| path);
    match path.trim_end_matches('/') {
        "" => "/".to_owned(),
        path => format!("/{path}/"),
    }
}

/// What is wrong with a link that leads to nothing.
fn broken_link(link: &mosaic_js::Broken) -> Diagnostic {
    let address = &link.address;
    let message = match link.is_part {
        true => format!("no view on the page has the `id` that `{address}` ends with"),
        false => format!("no page of the program has the address `{address}`"),
    };
    let on = match &link.pages[..] {
        [] => String::new(),
        [page] => format!("the link is on the page `{page}`"),
        [page, ..] => format!(
            "the link is on {} pages, such as `{page}`",
            link.pages.len()
        ),
    };
    let wrong = Diagnostic::error("link.broken", link.at, message).note(on);
    match &link.near {
        Some(near) => wrong.note(format!("`{near}` is there")),
        None => wrong,
    }
}

/// A route with the name of a file or a folder that the build writes for something else. One of both would be lost.
fn taken(files: &[(String, Vec<u8>)], program: &Program) -> Option<Diagnostic> {
    let app = program.app.as_ref()?;
    let mut names: HashMap<&str, usize> = HashMap::new();
    let mut folders = HashSet::new();
    for (path, _) in files {
        *names.entry(path).or_default() += 1;
        folders.extend(path.match_indices('/').map(move |(at, _)| &path[..at]));
    }
    for file in &app.files {
        for place in &file.places {
            let name = place.trim_start_matches('/');
            let is_twice = names.get(name).is_some_and(|count| *count > 1);
            if is_twice || folders.contains(name) {
                let what = if is_twice { "file" } else { "folder" };
                let message = format!("the build writes another {what} with the address `{place}`");
                return Some(Diagnostic::error("route.duplicate", file.span, message));
            }
        }
    }
    for route in &app.routes {
        for place in &route.places {
            let name = place.trim_start_matches('/');
            if !name.is_empty() && names.contains_key(name) {
                let at = program.comps[route.comp].span;
                let message = format!("the build writes a file with the address `{place}`");
                let found = Diagnostic::error("route.duplicate", at, message);
                return Some(match name {
                    "404.html" => found.note("what this page shows is that of `route \"/*rest\"`"),
                    "robots.txt" | "sitemap.xml" => found.note(format!(
                        "`route \"{place}\" => \"…\"` writes it another way"
                    )),
                    _ => found,
                });
            }
        }
    }
    None
}

/// How much work what is in one route of files can be: far more than a constant in the script, because nobody waits for it but the build.
const MOST_WORK_IN_FILES: u64 = 2_000_000_000;

/// What the routes that are files have in them, with their paths.
fn own_files(program: &Program) -> Result<Vec<(String, Vec<u8>)>, Box<Diagnostic>> {
    let mut found = Vec::new();
    let Some(app) = &program.app else {
        return Ok(found);
    };
    let mut evaluator = Evaluator::new(program, MOST_WORK_IN_FILES);
    for file in &app.files {
        let content = Expr::new(
            ExprKind::Global(file.content),
            program.globals[file.content].ty,
            file.span,
        );
        let (_, value) = evaluator.code(&Code::constant(content));
        let contents = match value {
            Some(value) if !file.is_list => vec![bytes_in(&value)],
            Some(Expr {
                kind: ExprKind::List(items),
                ..
            }) => items.iter().map(bytes_in).collect(),
            _ => vec![None; file.places.len()],
        };
        for (place, content) in file.places.iter().zip(contents) {
            let Some(content) = content else {
                let message =
                    format!("what is in the file `{place}` can't be worked out while building");
                let wrong = Diagnostic::error("route.constant", file.span, message);
                return Err(Box::new(wrong));
            };
            found.push((place.trim_start_matches('/').to_owned(), content));
        }
    }
    Ok(found)
}

/// The bytes of a text or a list of bytes that is written out.
fn bytes_in(value: &Expr) -> Option<Vec<u8>> {
    let byte = |e: &Expr| match e.kind {
        ExprKind::Const(Const::Int(byte)) => u8::try_from(byte).ok(),
        _ => None,
    };
    match &value.kind {
        ExprKind::Const(Const::Str(text)) => Some(text.as_str().as_bytes().to_vec()),
        ExprKind::Const(Const::Bytes(bytes)) => Some(bytes.to_vec()),
        ExprKind::List(items) => items.iter().map(byte).collect(),
        _ => None,
    }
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

#[cfg(test)]
mod tests {
    use super::path_of_site;

    #[test]
    fn where_a_site_is_on_its_server() {
        for (site, path) in [
            ("https://ana.example", "/"),
            ("https://ana.example/docs", "/docs/"),
            ("https://ana.example/a/b/", "/a/b/"),
        ] {
            assert_eq!(path_of_site(site), path);
        }
    }
}
