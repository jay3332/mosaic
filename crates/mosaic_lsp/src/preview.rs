//! `mosaic/preview`: what a panel beside the source shows, with the files that it needs for that.
//!
//! The panel has a compiler of its own, `show.wasm`, so nothing is checked here. It gets the files of the package and of those that it
//! needs, and after that only what is different.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::source::without_ending;
use mosaic_base::{FileId, Symbol, obj};
use mosaic_check::{PackageId, Project, is_picture};
use mosaic_syntax::ast::{Item, ItemKind};
use mosaic_syntax::token::Token;

use crate::declared::name_of;
use crate::packages::{Package, Packages};
use crate::protocol::Reply;
use crate::question::Question;

/// Answers that are remembered. A panel that has an older one gets everything again.
const MOST: usize = 1000;

/// What the panels have been told.
#[derive(Default)]
pub struct Previews {
    /// The number of the last answer.
    revision: u64,
    /// The last answers by their numbers.
    answers: BTreeMap<u64, Answered>,
    packages: HashMap<Of, Sent>,
}

/// A package of one of those that are open: panels show it by itself, also if it is open only because another one needs it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Of {
    open: u64,
    package: PackageId,
}

struct Answered {
    of: Of,
    shown: Shown,
}

/// What a panel shows.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Shown {
    App,
    /// A component by its path, such as `cards.row.Row`.
    Component(String),
}

/// The files of a package and of those that it needs, as they were at the last answer.
#[derive(Default)]
struct Sent {
    files: BTreeMap<String, File>,
    /// Files that aren't there any more, with the answer that said so first.
    gone: BTreeMap<String, u64>,
}

struct File {
    text: Arc<str>,
    /// The answer that had this text first.
    since: u64,
    /// The pictures that it names.
    pictures: Vec<String>,
}

/// Answers `mosaic/preview`.
pub fn reply(question: &Question, previews: &mut Previews) -> Reply {
    let project = question.package().project();
    let file = question.file();
    // The library has no files that a panel could be sent.
    let package = match project.is_std(file) {
        true => project.root(),
        false => Some(project.package_of(file)),
    };
    let Some(package) = package else {
        return Ok(Json::Null);
    };
    let of = Of {
        open: question.package().number,
        package,
    };
    let have = question.params.get("have").and_then(Json::as_i64);
    let have = have.and_then(|have| u64::try_from(have).ok());
    let known = have.and_then(|have| Some((have, previews.answers.get(&have)?)));
    let known = known.filter(|(_, answered)| answered.of == of);
    let before = known.map(|(_, answered)| answered.shown.clone());
    let have = known.map(|(have, _)| have);

    let Some(shown) = what_to_show(project, package, file, question.offset()?, before) else {
        return Ok(Json::Null);
    };
    question.go_on()?;
    let packages = question.packages;
    previews.forget_closed(packages);
    previews.revision += 1;
    let revision = previews.revision;
    let sent = previews.packages.entry(of).or_default();
    let needed = needed(project, package);
    let now = sent.update(project, &needed, revision);

    let is_new = |path: &str| have.is_none_or(|have| sent.files[path].since > have);
    let files = now.iter().filter(|(path, _)| is_new(path));
    let files = files.map(|(path, file)| {
        let text = &*project.sources().file(*file).text;
        let uri = packages.uri(question.package(), *file);
        obj! { "path" => path.as_str(), "uri" => uri, "text" => text }
    });
    let gone = have.map(|have| {
        let gone = sent.gone.iter().filter(|(_, since)| **since > have);
        Json::Arr(gone.map(|(path, _)| path.as_str().into()).collect())
    });
    let mut answer = obj! {
        "revision" => revision,
        "package" => name(question.package(), package),
        "packages" => described(question, &needed, sent),
        "files" => Json::Arr(files.collect()),
        "component" => match &shown {
            Shown::App => Json::Null,
            Shown::Component(path) => path.as_str().into(),
        },
    };
    if let (Json::Obj(fields), Some(gone)) = (&mut answer, gone) {
        fields.push(("gone".into(), gone));
    }
    previews.answers.insert(revision, Answered { of, shown });
    while previews.answers.len() > MOST {
        previews.answers.pop_first();
    }
    Ok(answer)
}

impl Previews {
    /// Whether there is a panel that has asked for something.
    pub fn is_empty(&self) -> bool {
        self.answers.is_empty()
    }

    fn forget_closed(&mut self, packages: &Packages) {
        let is_open = |of: &Of| packages.iter().any(|package| package.number == of.open);
        self.packages.retain(|of, _| is_open(of));
        self.answers.retain(|_, answered| is_open(&answered.of));
    }
}

impl Sent {
    /// Takes in the files as they are now, and gives their paths for the panel.
    fn update(
        &mut self,
        project: &Project,
        packages: &[(PackageId, String)],
        revision: u64,
    ) -> Vec<(String, FileId)> {
        let folder = |file| {
            let of = project.package_of(file);
            let mut packages = packages.iter();
            packages.find(|(id, _)| *id == of).map(|(_, folder)| folder)
        };
        let modules = project.files().filter_map(|file| {
            let path = format!("{}{}", folder(file)?, project.path_in_package(file));
            Some((path, file))
        });
        let translations = packages.iter().flat_map(|(package, folder)| {
            let all = project.languages(*package);
            all.map(move |(tag, file)| (format!("{folder}languages/{tag}.toml"), file))
        });
        let now: BTreeMap<String, FileId> = modules.chain(translations).collect();
        for (path, file) in &now {
            let text = &project.sources().file(*file).text;
            let is_same = |known: &File| Arc::ptr_eq(&known.text, text) || known.text == *text;
            if !self.files.get(path).is_some_and(is_same) {
                let file = File {
                    text: text.clone(),
                    since: revision,
                    pictures: pictures(text),
                };
                self.files.insert(path.clone(), file);
                self.gone.remove(path);
            }
        }
        self.files.retain(|path, _| {
            let is_there = now.contains_key(path);
            if !is_there {
                self.gone.insert(path.clone(), revision);
            }
            is_there
        });
        now.into_iter().collect()
    }
}

/// A package and all that it needs, each with what the panel writes before the paths of its files.
fn needed(project: &Project, package: PackageId) -> Vec<(PackageId, String)> {
    let mut all = vec![(package, String::new())];
    let mut next = 0;
    while let Some((of, _)) = all.get(next).cloned() {
        next += 1;
        for (_, on) in project.dependencies(of) {
            if all.iter().any(|(known, _)| *known == on) {
                continue;
            }
            // No module can be called like this.
            let mut folder = format!("{}:/", project.package_name(on));
            if all.iter().any(|(_, known)| *known == folder) {
                folder = format!("{}:{next}/", project.package_name(on));
            }
            all.push((on, folder));
        }
    }
    all
}

/// What `show.wasm` has to know about packages, besides their files.
fn described(question: &Question, packages: &[(PackageId, String)], sent: &Sent) -> Json {
    let project = question.package().project();
    let loaded = question.package().workspace().map(|w| &w.loaded().packages);
    let one = |(id, folder): &(PackageId, String)| {
        let loaded = loaded.and_then(|all| all.iter().find(|package| package.id == *id));
        let place = loaded.map(|package| &package.folder);
        let uses = project.dependencies(*id).filter_map(|(name, on)| {
            let (_, folder) = packages.iter().find(|(id, _)| *id == on)?;
            Some((name.to_owned(), folder.as_str().into()))
        });
        let mut assets: Vec<&str> = Vec::new();
        for (path, file) in &sent.files {
            let is_own = match folder.is_empty() {
                true => !path.contains(":/"),
                false => path.starts_with(folder.as_str()),
            };
            for picture in file.pictures.iter().filter(|_| is_own) {
                let is_there = place.is_some_and(|place| place.join(picture).is_file());
                if is_there && !assets.contains(&&**picture) {
                    assets.push(picture);
                }
            }
        }
        let is_package = loaded.is_some_and(|package| package.version.is_some());
        let uri = match (is_package, place) {
            (true, Some(place)) => crate::uri::of_path(place),
            // A file by itself is all there is of its package.
            _ => {
                let mut files = project
                    .files()
                    .filter(|file| project.package_of(*file) == *id);
                let uri = |file| question.packages.uri(question.package(), file);
                files.next().and_then(uri).unwrap_or_default()
            }
        };
        obj! {
            "name" => project.package_name(*id),
            "uri" => uri,
            "folder" => folder.as_str(),
            "version" => project.version(*id),
            "language" => project.language(*id),
            "uses" => Json::Obj(uses.collect()),
            "assets" => assets,
        }
    };
    Json::Arr(packages.iter().map(one).collect())
}

/// The name of a package, or nothing for a file without one.
fn name(open: &Package, package: PackageId) -> Option<String> {
    let mut all = open.workspace()?.loaded().packages.iter();
    let found = all.find(|one| one.id == package && one.version.is_some())?;
    Some(found.name.clone())
}

/// The pictures that a text names as its files: whatever is in quotes and ends like one.
fn pictures(text: &str) -> Vec<String> {
    // Longer ones aren't paths.
    let is_path = |part: &&str| part.len() < 200 && !part.contains('\n') && is_picture(part);
    text.split('"').filter(is_path).map(str::to_owned).collect()
}

/// A component that can be shown by itself.
struct Component<'a> {
    item: &'a Item,
    name: Symbol,
}

fn component(item: &Item) -> Option<Component<'_>> {
    let name = match &item.kind {
        ItemKind::Component(one) if one.generics.is_empty() && !one.is_intrinsic => one.name,
        ItemKind::Layout(one) | ItemKind::Draw(one) => one.name,
        _ => return None,
    };
    let name = name.name;
    Some(Component { item, name })
}

fn components(project: &Project, file: FileId) -> impl Iterator<Item = Component<'_>> {
    let items = project.parsed(file).module.items.iter();
    items.filter_map(component)
}

fn has_app(project: &Project, file: FileId) -> bool {
    let mut items = project.parsed(file).module.items.iter();
    items.any(|item| matches!(item.kind, ItemKind::App(_)))
}

/// The path of a module: `cards.row`.
fn module(project: &Project, file: FileId) -> String {
    let path = project.path_in_package(file);
    without_ending(path).unwrap_or(path).replace('/', ".")
}

/// The component that the cursor is in, or the one that it belongs to: that from before, or the best guess.
fn what_to_show(
    project: &Project,
    package: PackageId,
    file: FileId,
    offset: u32,
    before: Option<Shown>,
) -> Option<Shown> {
    let shown = |file: FileId, component: &Component<'_>| {
        Shown::Component(format!("{}.{}", module(project, file), component.name))
    };
    let files = || {
        let files = project.files();
        files.filter(|file| project.package_of(*file) == package)
    };
    let is_own = project.package_of(file) == package;
    let items: &[Item] = if is_own {
        &project.parsed(file).module.items
    } else {
        &[]
    };
    let at = items.iter().find(|item| {
        // The comments before something belong to it, and so does the place right behind it.
        let docs = item.docs.as_ref();
        let docs = docs.map_or(0, |docs| (docs.len() + 5 * docs.lines().count()) as u32);
        item.span.start.saturating_sub(docs) <= offset && offset <= item.span.end
    });
    if let Some(item) = at {
        if let Some(component) = component(item) {
            return Some(shown(file, &component));
        }
        if matches!(item.kind, ItemKind::App(_)) {
            return Some(Shown::App);
        }
    }
    // What was shown stays, as long as it is there.
    let is_there = |before: &Shown| match before {
        Shown::App => files().any(|file| has_app(project, file)),
        Shown::Component(path) => path.rsplit_once('.').is_some_and(|(of, name)| {
            let mut files = files().filter(|file| module(project, *file) == of);
            files.any(|file| components(project, file).any(|c| c.name == name))
        }),
    };
    if let Some(before) = before.filter(is_there) {
        return Some(before);
    }
    project.parse_all();
    if let Some(item) = at {
        // A test and an `explore` name what they are about.
        let mut own = files().flat_map(|file| components(project, file).map(move |c| (file, c)));
        let is_about = |c: &Component<'_>| mentions(project, file, item, c.name);
        if matches!(item.kind, ItemKind::Test(_) | ItemKind::Explore(_))
            && let Some((file, component)) = own.find(|(_, c)| is_about(c))
        {
            return Some(shown(file, &component));
        }
        // Something else is for the next component that has a use for it, or for the one before.
        if let Some(name) = name_of(item) {
            let users =
                || components(project, file).filter(|c| mentions(project, file, c.item, name.name));
            let next = users().find(|c| c.item.span.start > item.span.start);
            if let Some(component) = next.or_else(|| users().last()) {
                return Some(shown(file, &component));
            }
        }
    }
    if let Some(component) = main(project, file).filter(|_| is_own) {
        return Some(shown(file, &component));
    }
    if is_own && !items.is_empty() {
        // Files that import this one show what it is good for, best of all where they use what the cursor is in.
        let imports = |other: &FileId| {
            let path = project.import_path(file, *other);
            path.is_some_and(|path| {
                project
                    .parsed(*other)
                    .module
                    .items
                    .iter()
                    .any(|item| match &item.kind {
                        ItemKind::Import(import) => import
                            .path
                            .iter()
                            .map(|part| part.name.as_str())
                            .eq(path.split('.')),
                        _ => false,
                    })
            })
        };
        let users: Vec<FileId> = files().filter(imports).collect();
        let name = at.and_then(name_of).map(|name| name.name);
        let uses = |other: FileId| {
            let mut all = components(project, other);
            all.find(|c| name.is_some_and(|name| mentions(project, other, c.item, name)))
        };
        let user = users.iter().find_map(|other| Some((*other, uses(*other)?)));
        if let Some((other, component)) = user {
            return Some(shown(other, &component));
        }
        for other in users {
            if has_app(project, other) {
                return Some(Shown::App);
            }
            if let Some(component) = main(project, other) {
                return Some(shown(other, &component));
            }
        }
    }
    if files().any(|file| has_app(project, file)) {
        return Some(Shown::App);
    }
    let last = files()
        .filter_map(|file| Some((file, main(project, file)?)))
        .last();
    last.map(|(file, component)| shown(file, &component))
}

/// What a file is for: its component `App`, the last one that others can use, or the last one.
fn main(project: &Project, file: FileId) -> Option<Component<'_>> {
    components(project, file).max_by_key(|c| (c.name == "App", c.item.exported))
}

/// Whether a name is in the code of an item.
fn mentions(project: &Project, file: FileId, item: &Item, name: Symbol) -> bool {
    let (text, tokens) = (
        &project.sources().file(file).text,
        &project.parsed(file).tokens,
    );
    let first = tokens.partition_point(|token| token.span.start < item.span.start);
    let inside = tokens[first..]
        .iter()
        .take_while(|token| token.span.end <= item.span.end);
    let word = |token: &Token| &text[token.span.start as usize..token.span.end as usize];
    inside
        .into_iter()
        .any(|token| token.kind.is_name() && word(token) == name.as_str())
}
