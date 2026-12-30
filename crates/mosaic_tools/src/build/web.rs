//! A program for browsers: a page, a script, a style sheet, and the files of the program.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, Symbol, obj};
use mosaic_bind::Shipped;
use mosaic_check::Checked;
use mosaic_check::package::Loader;
use mosaic_image::Format;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{App, Code, Const, Expr, ExprKind, Fidelity, Program, Scenes};
use mosaic_js::Entry;

use super::folder::Folder;
use super::imports::Imports;
use super::script::{About, Most, TooLarge, compressed};
use super::spare::{Spare, without_lazy};
use super::{Content, NoPage, Options, fonts, level, parts, stage};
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
        advice: options.develop,
        ..MonoOptions::app()
    };
    let program = match mono_with(checked.program.clone(), &only) {
        Ok(program) => program,
        Err(found) => return Ok(Err(vec![*found].into())),
    };
    let how = OptOptions {
        address_of: Some(mosaic_js::asset_address),
        versions: false,
        ..if options.develop {
            OptOptions::default()
        } else {
            OptOptions::release(optimize)
        }
    };
    let written = (options.explain && !options.develop).then(|| program.clone());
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
    if let Some(scenes) = output.scenes {
        with_scenes(&mut files, scenes)?;
    }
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
            let mut found = About::new(script, &output.needs, &shares, &parts, sources);
            found.spare = written.and_then(|written| {
                // Before the addresses of packages were written into it.
                spare(written, &how, workspace, &wanted, output.text("app.js")?)
            });
            about = Some(found);
        }
    }
    if let Some(most) = too_much {
        let what = TooLarge::new(size, most, about.unwrap_or_default(), &parts);
        return Ok(Err(NoPage::TooLarge(Box::new(what))));
    }
    if options.explain {
        // Pages load the script for workers only when the first work begins, so it doesn't count for `--max-script`, and that of scenes when one is seen.
        let of_works = files
            .iter()
            .filter(|(path, _)| path == "work.js" || path == "scene.js");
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
    let mut unopened = Vec::new();
    if let Some(app) = app.filter(|_| !options.develop) {
        let has_own = files.iter().any(|(path, _)| path == MANIFEST);
        let icon = app.icon.as_deref().unwrap_or_default();
        let place = format!("assets/{icon}");
        let picture = files.iter().find(|(path, _)| *path == place && !has_own);
        let text = picture.and_then(|(_, bytes)| manifest(&app.title, icon, bytes, opens(app)));
        unopened = match (has_own, &text) {
            (true, _) => with_own_manifest(app),
            (false, None) => not_installable(app),
            (false, Some(_)) => other_schemes(app),
        };
        if let Some(text) = text {
            for (path, bytes) in &mut files {
                if path.ends_with(".html") {
                    *bytes = with_manifest(&String::from_utf8_lossy(bytes)).into_bytes();
                }
            }
            files.push((MANIFEST.to_owned(), text.into_bytes()));
        }
    }
    if let Some(found) = taken(&files, &program) {
        return Ok(Err(vec![found].into()));
    }
    let notes = output.empty.iter().map(|(place, why)| {
        format!("The first screen of `{place}` appears only when the script runs, because it needs {why}.")
    });
    let notes = notes.chain(shipped.notes.iter().cloned());
    let notes = notes.chain(unopened);
    let notes = notes.chain(fonts.notes).collect();
    Ok(Ok(Page {
        files,
        notes,
        parts,
        script: about,
    }))
}

/// Adds what paints scenes, which the script loads when the first one comes into sight.
fn with_scenes(files: &mut Vec<(String, Vec<u8>)>, scenes: Scenes) -> Result<(), Failure> {
    let modules = stage::modules(scenes, &Loader::default().cache.join("build"))?;
    let connects = files.iter().filter(|(path, _)| path == "scene.js");
    let all: Vec<_> = connects
        .chain(&modules)
        .map(|(_, bytes)| bytes.clone())
        .collect();
    let script = files.iter_mut().find(|(path, _)| path == "app.js");
    if let Some((_, script)) = script {
        let text = String::from_utf8_lossy(script);
        let text = mosaic_js::with_version(&text, all.iter().map(Vec::as_slice));
        *script = text.into_bytes();
    }
    files.extend(modules);
    Ok(())
}

/// Paths with `/`, and what is in the files.
pub(super) type Files = Vec<(String, Vec<u8>)>;

/// The files of a script with the addresses of what it imports, and those that belong to that.
pub(super) fn generated(
    output: &mosaic_js::Output,
    imports: &Imports<'_>,
    workspace: &Workspace,
) -> Result<(Files, Shipped), Failure> {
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

/// What `lazy: false` for all tables would save, if anything. `script` is the one without that.
fn spare(
    mut program: Program,
    how: &OptOptions,
    workspace: &Workspace,
    wanted: &mosaic_js::Options,
    script: &str,
) -> Option<Spare> {
    let sources = workspace.sources();
    let by = without_lazy(&mut program, sources);
    if by.is_empty() {
        return None;
    }
    let mut program = opt(program, how);
    Imports::of(&mut program, workspace);
    let output = mosaic_js::generate(&program, Some(sources), wanted).ok()?;
    let other = output.text("app.js").unwrap_or_default();
    let compressed = compressed(script).checked_sub(compressed(other))?;
    (compressed > 0).then(|| Spare {
        size: script.len().saturating_sub(other.len()) as u64,
        compressed: compressed as u64,
        by,
    })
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

/// What browsers read when somebody installs a page. All servers know what kind of file this name has.
const MANIFEST: &str = "manifest.json";

/// The least width of an icon with pixels, in the browsers that ask for one.
const LEAST_ICON: u32 = 192;

/// What a browser needs to install a page as an app: its name and an icon. There is none for an icon that browsers wouldn't take, since the page would only
/// load a file for nothing. All addresses in it begin where the file is, so it is right for a site in a folder too. `opens` is what [`opens`] says.
fn manifest(title: &str, icon: &str, bytes: &[u8], opens: Vec<(String, Json)>) -> Option<String> {
    let info = mosaic_image::probe(bytes)?;
    let (kind, sizes) = match info.format {
        Format::Svg => ("image/svg+xml", "any".to_owned()),
        Format::Png if info.width == info.height && info.width >= LEAST_ICON => {
            ("image/png", format!("{0}x{0}", info.width))
        }
        _ => return None,
    };
    let icon = obj! {
        "src" => mosaic_js::asset_address(icon),
        "sizes" => sizes,
        "type" => kind,
    };
    let mut all = vec![
        ("name".to_owned(), title.into()),
        ("start_url".to_owned(), ".".into()),
        ("display".to_owned(), "standalone".into()),
        ("icons".to_owned(), vec![icon].into()),
    ];
    all.extend(opens);
    Some(Json::Obj(all).to_string())
}

/// What the manifest says of the `schemes`, `file_types` and `once` of an app. Nothing if the page opens neither addresses nor files.
fn opens(app: &App) -> Vec<(String, Json)> {
    let mut out = Vec::new();
    let schemes = mosaic_js::schemes_in_pages(app).into_iter();
    let schemes: Vec<Json> = schemes
        .map(|scheme| obj! { "protocol" => scheme, "url" => mosaic_js::OPENED })
        .collect();
    if !schemes.is_empty() {
        out.push(("protocol_handlers".to_owned(), schemes.into()));
    }
    // One for all kinds, so that files of several kinds that are opened together stay together.
    let mut accept: Vec<(String, Vec<String>)> = Vec::new();
    for kind in &app.file_types {
        let endings = kind.endings.iter().map(|ending| format!(".{ending}"));
        match accept.iter_mut().find(|(mime, _)| *mime == kind.mime) {
            Some((_, all)) => all.extend(endings),
            None => accept.push((kind.mime.clone(), endings.collect())),
        }
    }
    if !accept.is_empty() {
        let accept = accept.into_iter();
        let accept = accept.map(|(mime, endings)| (mime, endings.into()));
        let handler = obj! { "action" => ".", "accept" => Json::Obj(accept.collect()) };
        out.push(("file_handlers".to_owned(), vec![handler].into()));
    }
    if !out.is_empty() && app.is_once() {
        // The page that is there hears of it and stays as it is. Browsers that can't do that decide by themselves.
        let how = obj! { "client_mode" => vec!["focus-existing", "auto"] };
        out.push(("launch_handler".to_owned(), how));
    }
    out
}

/// The settings that say what the system opens with an app, as far as it has them.
fn opening(app: &App) -> Option<&'static str> {
    match (app.schemes.is_empty(), app.file_types.is_empty()) {
        (true, true) => None,
        (false, true) => Some("`schemes`"),
        (true, false) => Some("`file_types`"),
        (false, false) => Some("`schemes` and `file_types`"),
    }
}

/// The note for a page with something to open that can't be installed.
fn not_installable(app: &App) -> Vec<String> {
    let note = |what| {
        format!(
            "The {what} of the `app` do nothing in browsers, because this page can't be installed. For that it needs an `icon`: an SVG, or a square PNG at least {LEAST_ICON} pixels wide."
        )
    };
    opening(app).map(note).into_iter().collect()
}

/// The note for a program that writes the manifest itself.
fn with_own_manifest(app: &App) -> Vec<String> {
    let note = |what| {
        format!(
            "The program writes `{MANIFEST}` itself, so browsers only read there what they can open with the page, and not in the {what} of the `app`."
        )
    };
    opening(app).map(note).into_iter().collect()
}

/// The notes for schemes that have another name in browsers, or none.
fn other_schemes(app: &App) -> Vec<String> {
    let mut notes = Vec::new();
    for scheme in &app.schemes {
        match mosaic_js::scheme_in_pages(scheme) {
            Some(name) if name == *scheme => {}
            Some(name) => notes.push(format!(
                "Browsers open the page with `{name}:` instead of `{scheme}:`, because pages can't have that one."
            )),
            None => notes.push(format!(
                "Browsers can't open the page with `{scheme}:`. A scheme with nothing but letters, such as `todo`, is `web+todo:` there."
            )),
        }
    }
    notes
}

/// Names the manifest after the icon. A page in a folder has a `base` before it.
fn with_manifest(page: &str) -> String {
    let icon = page.find("<link rel=icon");
    let end = icon.and_then(|at| Some(at + page[at..].find('>')? + 1));
    let Some(at) = end else {
        return page.to_owned();
    };
    format!(
        "{}<link rel=manifest href={MANIFEST}>{}",
        &page[..at],
        &page[at..]
    )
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
    use super::{manifest, path_of_site, with_manifest};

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
    #[test]
    fn what_makes_a_page_installable() {
        let drawing = b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>";
        let found = manifest("Tea \"time\"", "my icon.svg", drawing, Vec::new());
        let wanted = r#"{"name":"Tea \"time\"","start_url":".","display":"standalone","icons":[{"src":"assets/my icon.svg","sizes":"any","type":"image/svg+xml"}]}"#;
        assert_eq!(found.as_deref(), Some(wanted));
        let picture = |width: u32, height: u32| {
            let data = vec![255; (width * height * 4) as usize];
            let pixels = mosaic_image::Pixels {
                width,
                height,
                data,
            };
            mosaic_image::encode_png(&pixels).expect("a picture")
        };
        let found = manifest("Tea", "icon.png", &picture(512, 512), Vec::new());
        assert!(
            found.is_some_and(|found| found.contains(r#""sizes":"512x512","type":"image/png""#))
        );
        // Too small, not square, and no picture.
        assert_eq!(
            manifest("Tea", "icon.png", &picture(64, 64), Vec::new()),
            None
        );
        assert_eq!(
            manifest("Tea", "icon.png", &picture(512, 200), Vec::new()),
            None
        );
        assert_eq!(manifest("Tea", "icon.png", b"tea", Vec::new()), None);
        let page = "<base href=/docs/><link rel=icon href=\"assets/a b.svg\"><title>Tea</title>";
        let wanted = "<base href=/docs/><link rel=icon href=\"assets/a b.svg\"><link rel=manifest href=manifest.json><title>Tea</title>";
        assert_eq!(with_manifest(page), wanted);
    }
}
