//! What to show: finding the component, or the app, that somebody has named.

use std::fmt;
use std::path::Path;

use mosaic_base::diagnostic::closest;
use mosaic_base::source::is_code;
use mosaic_base::{FileId, Span};
use mosaic_syntax::ast::{Item, ItemKind, Route};

use crate::answer::{Failure, there_are};
use crate::workspace::Workspace;

/// As many names as a message lists.
const LISTED: usize = 12;

/// What a [`Stage`](super::Stage) shows. It stays the same after a change of the program, as long as the component is there.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    /// The app with its windows, at one of its addresses, such as `/message/1`, or where it starts.
    App(Option<String>),
    /// A component.
    Component {
        /// Its file as messages show it: `src/cards/track_row.mos`.
        file: String,
        /// Its name.
        name: String,
    },
    /// What a test has on the screen at its end, or where it fails.
    Test {
        /// The file of the test.
        file: String,
        /// Its name.
        name: String,
        /// The file and the name of a component, if only the first of these in each window is shown.
        inside: Option<(String, String)>,
    },
}

/// A component of the program or of the library.
struct Found<'a> {
    path: &'a str,
    name: &'a str,
    exported: bool,
    generic: bool,
}

impl Found<'_> {
    fn subject(&self) -> Subject {
        Subject::Component {
            file: self.path.to_owned(),
            name: self.name.to_owned(),
        }
    }
}

/// Opens the program that is meant, and finds in it what to show.
///
/// | Written | Meant |
/// | --- | --- |
/// | nothing | The app of the package around the current folder |
/// | `examples/mail` | The app of that package |
/// | `/message/1`, `examples/mail:/message/1` | The app at this address |
/// | `counter.mos` | The app or the one component of this file |
/// | `album.mos:TrackRow`, `examples/mail:Inbox` | A component of this file or package |
/// | `InviteRow` | A component of the package around the current folder, or of the library |
///
/// ```no_run
/// use mosaic_tools::stage::{self, Subject};
///
/// let (workspace, subject) = stage::open(Some("examples/counter.mos"))?;
/// assert_eq!(subject.to_string(), "Counter");
/// // Later, in the same program.
/// let other = Subject::find(&workspace, "Button")?;
/// # Ok::<_, mosaic_tools::Failure>(())
/// ```
pub fn open(what: Option<&str>) -> Result<(Workspace, Subject), Failure> {
    let here = Path::new(".");
    let Some(what) = what else {
        let workspace = Workspace::open(here)?;
        let subject = Subject::of_package(&workspace)?;
        return Ok((workspace, subject));
    };
    let in_place = |place: &str, name: Option<&str>| {
        let path = Path::new(place);
        let workspace = Workspace::open(path)?;
        let file = if path.is_dir() {
            None
        } else {
            workspace.file_at(path)
        };
        let subject = match (file, name) {
            (_, Some(name)) if name.starts_with('/') => Subject::at(&workspace, name)?,
            (_, Some(name)) => Subject::named(&workspace, file, name)?,
            (Some(file), None) => Subject::of_file(&workspace, file)?,
            (None, None) => Subject::of_package(&workspace)?,
        };
        Ok((workspace, subject))
    };
    // A folder can have the name of a component, but nobody writes it like one.
    if is_code(what) || Path::new(what).exists() && !is_name(what) {
        return in_place(what, None);
    }
    if let Some((place, name)) = what.rsplit_once(':')
        && (is_code(place) || Path::new(place).exists())
    {
        return in_place(place, Some(name));
    }
    match Workspace::open(here) {
        Ok(workspace) => {
            let subject = Subject::find(&workspace, what)?;
            Ok((workspace, subject))
        }
        Err(failure) => {
            // The library is everywhere.
            let nothing = Workspace::in_memory("");
            let subject = in_library(&nothing, what).ok_or_else(|| {
                if !is_name(what) {
                    return failure;
                }
                if in_files(&nothing, library(&nothing)).iter().any(|c| c.name == what) {
                    return is_generic(what);
                }
                Failure::usage(format!("there is no package here that could have `{what}`"))
                    .hint(format!("Name the file too, as in `cards.mos:{what}`, or go to the folder of the package."))
            })?;
            Ok((nothing, subject))
        }
    }
}

impl Subject {
    /// What is meant in a program that is open: `/message/1`, `src/cards.mos`, `src/cards.mos:TrackRow` or `TrackRow`.
    pub fn find(workspace: &Workspace, what: &str) -> Result<Self, Failure> {
        // A path can begin like an address.
        let place = what.rsplit_once(':').map_or(what, |(place, _)| place);
        if what.starts_with('/') && !is_code(place) {
            return Self::at(workspace, what);
        }
        let (place, name) = match what.rsplit_once(':') {
            Some((place, name)) => (place, Some(name)),
            None if is_code(what) => (what, None),
            None => return Self::named(workspace, None, what),
        };
        let file = workspace
            .project()
            .find(place)
            .or_else(|| workspace.file_at(Path::new(place)));
        let Some(file) = file else {
            return Err(Failure::usage(format!(
                "{} has no file `{place}`",
                workspace.name()
            )));
        };
        match name {
            Some(name) if name.starts_with('/') => Self::at(workspace, name),
            Some(name) => Self::named(workspace, Some(file), name),
            None => Self::of_file(workspace, file),
        }
    }

    /// The app at an address, for which it needs a route.
    fn at(workspace: &Workspace, address: &str) -> Result<Self, Failure> {
        let Some(file) = app(workspace) else {
            let name = workspace.name();
            return Err(Failure::usage(format!(
                "`{address}` is an address of an app, and {name} has no `app`"
            )));
        };
        let items = &workspace.project().parsed(file).module.items;
        let routes = items.iter().filter_map(|item| match &item.kind {
            ItemKind::App(app) => Some(app.all_routes()),
            _ => None,
        });
        let sources = workspace.project().sources();
        let written = |route: &Route| match route.address() {
            Some(address) => address.to_owned(),
            None => {
                let Span { file, start, end } = route.pattern.span;
                let text = &sources.file(file).text[start as usize..end as usize];
                text.trim_matches('"').to_owned()
            }
        };
        let patterns: Vec<String> = routes.flatten().map(written).collect();
        if patterns.iter().any(|pattern| fits(pattern, address)) {
            return Ok(Self::App(Some(address.to_owned())));
        }
        let patterns: Vec<String> = patterns
            .iter()
            .map(|pattern| format!("`{pattern}`"))
            .collect();
        let failure = Failure::usage(format!("no route of {} fits `{address}`", workspace.name()));
        Err(failure.hint(match patterns.is_empty() {
            true => "It has no routes at all.".to_owned(),
            false => there_are(patterns.len(), &patterns.join(", ")),
        }))
    }

    /// The app of the package, or what stands for it: the component called `App`, or the only one that is exported.
    pub fn of_package(workspace: &Workspace) -> Result<Self, Failure> {
        if app(workspace).is_some() {
            return Ok(Self::App(None));
        }
        let all = in_files(workspace, workspace.files());
        if let Some(found) = one_of(&all) {
            return Ok(found.subject());
        }
        if workspace.has_errors_in(workspace.files()) {
            // What is wrong says more than that nothing was found, and the stage tells it.
            return Ok(Self::App(None));
        }
        let name = workspace.name();
        Err(choose(
            &all,
            &format!("{name} has no `app`"),
            &format!("{name} has nothing to show: no `app` and no component"),
        ))
    }

    /// What a file is about: its `app`, its component `App`, or the only component that it exports or has.
    pub fn of_file(workspace: &Workspace, file: FileId) -> Result<Self, Failure> {
        if app(workspace) == Some(file) {
            return Ok(Self::App(None));
        }
        let all = in_files(workspace, [file]);
        if let Some(found) = one_of(&all) {
            return Ok(found.subject());
        }
        let path = &workspace.sources().file(file).path;
        if workspace.has_errors_in([file]) {
            return Ok(Self::Component {
                file: path.clone(),
                name: "App".to_owned(),
            });
        }
        Err(choose(
            &all,
            &format!("`{path}` has several components"),
            &format!("`{path}` has no component to show"),
        ))
    }

    /// What to show after a change of the program, when [`open`] has found this one for `what`. It is the same if somebody has named it.
    /// Who has named only a package or a file wants to see what that is about now.
    ///
    /// # Errors
    /// As for [`open`], when nothing is there to show any more.
    pub fn after_change(&self, workspace: &Workspace, what: Option<&str>) -> Result<Self, Failure> {
        let file = match (self, what) {
            (Self::App(Some(_)), _) => return Ok(self.clone()),
            (_, None) => None,
            (_, Some(what)) if is_code(what) => Some(match workspace.file_at(Path::new(what)) {
                Some(file) => file,
                None => return Ok(self.clone()),
            }),
            (_, Some(what)) if Path::new(what).is_dir() && !is_name(what) => None,
            _ => return Ok(self.clone()),
        };
        match file {
            Some(file) => Self::of_file(workspace, file),
            None => Self::of_package(workspace),
        }
    }

    /// The component with a name, in one file or in the whole program and the library.
    fn named(workspace: &Workspace, file: Option<FileId>, name: &str) -> Result<Self, Failure> {
        match Self::found(workspace, file, name)? {
            (_, true) => Err(is_generic(name)),
            (found, false) => Ok(found),
        }
    }

    /// The same for one that a test shows, so it can have type parameters. Gives its file and its name.
    pub(super) fn component_in_test(
        workspace: &Workspace,
        file: Option<FileId>,
        name: &str,
    ) -> Result<(String, String), Failure> {
        match Self::found(workspace, file, name)?.0 {
            Self::Component { file, name } => Ok((file, name)),
            _ => unreachable!("only components are looked for"),
        }
    }

    /// The component with a name, and whether it has type parameters.
    fn found(
        workspace: &Workspace,
        file: Option<FileId>,
        name: &str,
    ) -> Result<(Self, bool), Failure> {
        let own = match file {
            Some(file) => in_files(workspace, [file]),
            None => in_files(workspace, workspace.files()),
        };
        let found: Vec<&Found<'_>> = own.iter().filter(|c| c.name == name).collect();
        match found[..] {
            [found] => return Ok((found.subject(), found.generic)),
            [] => {}
            [..] => {
                let places: Vec<_> = found
                    .iter()
                    .map(|c| format!("`{}:{name}`", c.path))
                    .collect();
                return Err(
                    Failure::usage(format!("several components are called `{name}`"))
                        .hint(format!("Name one: {}.", places.join(", "))),
                );
            }
        }
        if file.is_none() {
            // Packages that this one uses, and then the library.
            let others = workspace.loaded().packages.iter().skip(1);
            let others = others.flat_map(|package| workspace.files_of(package));
            let others = in_files(workspace, others);
            let library = in_files(workspace, library(workspace));
            let mut all = others.iter().chain(&library).filter(|c| c.name == name);
            let generic = all.clone().next();
            if let Some(found) = all.find(|c| !c.generic).or(generic) {
                return Ok((found.subject(), found.generic));
            }
        }
        let place = match file {
            Some(file) => format!("`{}`", workspace.sources().file(file).path),
            None => workspace.name(),
        };
        let mut failure = Failure::usage(format!("{place} has no component `{name}`"));
        let library = in_files(workspace, library(workspace).filter(|_| file.is_none()));
        let near = |all: &[Found<'_>]| closest(name, all.iter().map(|c| c.name)).map(str::to_owned);
        if let Some(near) = near(&own) {
            return Err(failure.hint(format!("Is it `{near}`?")));
        }
        if let Some(near) = near(&library) {
            failure = failure.hint(format!("The library has `{near}`."));
        }
        if !own.is_empty() {
            failure = failure.hint(there_are(
                own.len(),
                &list(&own.iter().collect::<Vec<_>>(), false),
            ));
        }
        Err(failure)
    }

    /// The file of a component, or the one with the `app`.
    pub(crate) fn file(&self, workspace: &Workspace) -> Option<FileId> {
        match self {
            Self::App(_) => app(workspace),
            Self::Component { file, .. } | Self::Test { file, .. } => {
                workspace.project().find(file)
            }
        }
    }
}

impl fmt::Display for Subject {
    /// `InviteRow`, or `/message/1` for an address of the app, or `InviteRow "a long name"` for one in a test.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::App(None) => f.write_str("the app"),
            Self::App(Some(path)) => f.write_str(path),
            Self::Component { name, .. } => f.write_str(name),
            Self::Test { name, inside, .. } => match inside {
                Some((_, component)) => write!(f, "{component} {name:?}"),
                None => write!(f, "{name:?}"),
            },
        }
    }
}

/// The components of a package that can be shown by themselves, each with its file, for completions.
pub fn components(workspace: &Workspace) -> Vec<(String, String)> {
    let mut all = in_files(workspace, workspace.files());
    all.retain(|c| !c.generic);
    let own = |c: &Found<'_>| {
        let is_only = all.iter().filter(|other| other.name == c.name).count() == 1;
        let name = if is_only {
            c.name.to_owned()
        } else {
            format!("{}:{}", c.path, c.name)
        };
        (name, c.path.to_owned())
    };
    all.iter().map(own).collect()
}

/// The names of all themes, for completions.
pub fn themes(workspace: &Workspace) -> Vec<(String, String)> {
    let items = items(workspace, workspace.project().files());
    let themes = items.filter_map(|(_, item)| match &item.kind {
        ItemKind::Theme(theme) => Some((theme.name.name.to_string(), String::new())),
        _ => None,
    });
    themes.collect()
}

/// What can take the place of a service, for completions: `http=FakeHttp`.
pub fn stand_ins(workspace: &Workspace) -> Vec<(String, String)> {
    let items = items(workspace, workspace.project().files());
    let all = items.filter_map(|(_, item)| match &item.kind {
        ItemKind::Service(service) => {
            let of = service.implements.as_ref()?.parts.last()?.name;
            Some((format!("{of}={}", service.name.name), String::new()))
        }
        _ => None,
    });
    all.collect()
}

pub(super) fn items(
    workspace: &Workspace,
    files: impl Iterator<Item = FileId>,
) -> impl Iterator<Item = (FileId, &Item)> {
    let project = workspace.project();
    files.flat_map(|file| {
        project
            .parsed(file)
            .module
            .items
            .iter()
            .map(move |item| (file, item))
    })
}

/// Whether a route is for an address: `/note/:id` for `/note/1`, and `/files/*rest` for all that begin like this.
fn fits(pattern: &str, address: &str) -> bool {
    let path = address.split(['?', '#']).next().unwrap_or_default();
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    for wanted in pattern.split('/').filter(|part| !part.is_empty()) {
        // What a value in the pattern is, only the program knows.
        if wanted.starts_with('*') || wanted.contains('$') {
            return true;
        }
        match parts.next() {
            Some(part) if part == wanted || wanted.starts_with(':') => {}
            _ => return false,
        }
    }
    parts.next().is_none()
}

/// Whether a text is written like the name of a component.
pub(super) fn is_name(what: &str) -> bool {
    what.starts_with(|c: char| c.is_ascii_uppercase())
        && what.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The file with the `app` of the package that is open.
pub(super) fn app(workspace: &Workspace) -> Option<FileId> {
    let mut files = workspace.files();
    files.find(|file| {
        let items = &workspace.project().parsed(*file).module.items;
        items
            .iter()
            .any(|item| matches!(item.kind, ItemKind::App(_)))
    })
}

fn library(workspace: &Workspace) -> impl Iterator<Item = FileId> {
    let project = workspace.project();
    project.files().filter(|file| project.is_std(*file))
}

fn in_library(workspace: &Workspace, name: &str) -> Option<Subject> {
    let all = in_files(workspace, library(workspace));
    let found = all.iter().find(|c| c.name == name && !c.generic);
    found.map(Found::subject)
}

/// Everything in files that can be shown by itself.
fn in_files(workspace: &Workspace, files: impl IntoIterator<Item = FileId>) -> Vec<Found<'_>> {
    let components =
        items(workspace, files.into_iter()).filter_map(|(file, item)| match &item.kind {
            ItemKind::Component(component) if !component.is_intrinsic => Some(Found {
                path: &workspace.sources().file(file).path,
                name: component.name.name.as_str(),
                exported: item.exported,
                generic: !component.generics.is_empty(),
            }),
            _ => None,
        });
    components.collect()
}

/// The component that all of them are about.
fn one_of<'a, 'b>(all: &'b [Found<'a>]) -> Option<&'b Found<'a>> {
    let only = |mut some: Box<dyn Iterator<Item = &'b Found<'a>> + 'b>| {
        some.next().filter(|_| some.next().is_none())
    };
    let shown = || all.iter().filter(|c| !c.generic);
    only(Box::new(shown().filter(|c| c.name == "App")))
        .or_else(|| only(Box::new(shown().filter(|c| c.exported))))
        .or_else(|| only(Box::new(shown())))
}

/// Why nothing was chosen, with what there is.
fn choose(all: &[Found<'_>], several: &str, none: &str) -> Failure {
    if all.is_empty() {
        return Failure::usage(none).hint("One is `component App { Text(\"Hello\") }`.");
    }
    let shown: Vec<_> = all.iter().filter(|c| !c.generic).collect();
    if shown.is_empty() {
        return is_generic(all[0].name);
    }
    Failure::usage(format!("{several}, and which one to show isn't said"))
        .hint(format!("Name one: {}.", list(&shown, true)))
}

fn is_generic(name: &str) -> Failure {
    Failure::usage(format!(
        "`{name}` has type parameters, so it can't be shown by itself"
    ))
    .hint("Make a component that uses it, and show that.")
}

/// `TrackList`, `TrackRow` and 3 more
fn list(all: &[&Found<'_>], with_file: bool) -> String {
    let one = |c: &Found<'_>| match with_file {
        true => format!("`{}:{}`", c.path, c.name),
        false => format!("`{}`", c.name),
    };
    let shown: Vec<_> = all.iter().take(LISTED).map(|c| one(c)).collect();
    let rest = all.len().saturating_sub(LISTED);
    match (shown.split_last(), rest) {
        (Some((last, [])), 0) => last.clone(),
        (Some((last, first)), 0) => format!("{} and {last}", first.join(", ")),
        _ => format!("{} and {rest} more", shown.join(", ")),
    }
}
