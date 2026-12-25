//! The folder that a server may look into, and the packages in it that are open.
//!
//! Agents often may read less than the server that they have started, and with HTTP everything on this computer can ask. So no
//! answer has anything from a file outside of the folder, whichever way leads there: a path, a link, or a `mosaic.toml` that
//! names a folder somewhere else. The exceptions are what isn't on this computer first: packages from repositories.

use std::fs;
use std::path::{Component, Path, PathBuf};

use mosaic_base::FileId;
use mosaic_package::canonical;
use mosaic_tools::files::shown;
use mosaic_tools::{Failure, Workspace};

/// How many packages stay open. Each needs some memory, and most work is on one.
const OPEN: usize = 4;
/// How deep packages are looked for if nobody says which one, and in how many folders at most.
const DEPTH: usize = 4;
const FOLDERS: usize = 2000;
/// How many packages a message names.
const NAMES: usize = 10;

const MANIFEST: &str = "mosaic.toml";
const LOCK: &str = "mosaic.lock";

/// A folder and what is open in it.
#[derive(Debug)]
pub struct Project {
    /// An absolute path without links.
    root: PathBuf,
    /// The one that was used last is the last.
    open: Vec<Workspace>,
}

/// A package that somebody has asked for, as it is on the disk now.
pub struct Asked<'a> {
    pub workspace: &'a mut Workspace,
    /// The module that the path names, if it does.
    pub file: Option<FileId>,
}

impl Project {
    /// The folder, or the package around it if it is in one.
    pub fn new(folder: &Path) -> Result<Self, Failure> {
        let root = canonical(folder)
            .ok()
            .filter(|folder| folder.is_dir())
            .ok_or_else(|| Failure::usage(format!("there is no folder `{}`", folder.display())))?;
        let package = root.ancestors().find(|folder| is_package(folder));
        let root = package.unwrap_or(&root).to_owned();
        Ok(Self {
            root,
            open: Vec::new(),
        })
    }

    /// The folder, without links. A program that serves it has to work there, because paths in answers are relative to where it works.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The package that a path belongs to, or the only one that there is.
    pub fn ask(&mut self, path: Option<&str>) -> Result<Asked<'_>, Failure> {
        self.check_root()?;
        let place = match path {
            Some(path) => self.place(path)?,
            None => self.only()?,
        };
        // Opening a package reads one of these files, and writes the other, before anything else is known about it.
        if let Some(package) = place.ancestors().find(|folder| is_package(folder)) {
            for file in [MANIFEST, LOCK].map(|name| package.join(name)) {
                let is_there = fs::symlink_metadata(&file).is_ok();
                if is_there && !canonical(&file).is_ok_and(|file| file.starts_with(&self.root)) {
                    return Err(self.outside(&shown(&file)));
                }
            }
        }
        let known = self.known(&place);
        let mut found = None;
        if let Some(at) = known {
            let mut workspace = self.open.remove(at);
            // A file next to the modules of a package is one by itself, and a package can be gone by now.
            if workspace.refresh().is_ok()
                && (place.is_dir() || workspace.file_at(&place).is_some())
            {
                found = Some(workspace);
            }
        }
        let workspace = match found {
            Some(workspace) => workspace,
            None => Workspace::open(&place)?,
        };
        self.check(&workspace)?;
        if self.open.len() == OPEN {
            self.open.remove(0);
        }
        let file = place.is_file().then(|| workspace.file_at(&place)).flatten();
        self.open.push(workspace);
        let workspace = self.open.last_mut().expect("it was just added");
        Ok(Asked { workspace, file })
    }

    /// Which of the open packages a place belongs to.
    fn known(&self, place: &Path) -> Option<usize> {
        let around = place.ancestors().find(|folder| is_package(folder));
        self.open.iter().position(|workspace| {
            workspace.file_at(place).is_some()
                || workspace.package().version.is_some()
                    && Some(workspace.package().folder.as_path()) == around
        })
    }

    /// Where a path leads. Whether there is something outside of the folder is nothing that anybody learns here.
    fn place(&self, path: &str) -> Result<PathBuf, Failure> {
        let whole = self.root.join(path);
        let found = canonical(&whole).ok();
        let place = found.clone().unwrap_or_else(|| without_dots(&whole));
        if !place.starts_with(&self.root) {
            return Err(self.outside(path));
        }
        found.ok_or_else(|| {
            let failure = Failure::usage(format!("there is no file or folder `{path}`"));
            failure.hint(format!("Paths begin in `{}`.", self.root.display()))
        })
    }

    /// Refuses to look for a project in everything that somebody has. Some agents start their servers there.
    fn check_root(&self) -> Result<(), Failure> {
        let home = std::env::home_dir().and_then(|home| canonical(&home).ok());
        if self.root.parent().is_some() && home.as_ref() != Some(&self.root) {
            return Ok(());
        }
        let message = format!(
            "this server runs in `{}`, which isn't a project",
            self.root.display()
        );
        Err(Failure::usage(message)
            .hint("A person has to name one where the server is set up: `mosaic mcp <folder>`."))
    }

    fn outside(&self, path: &str) -> Failure {
        let root = self.root.display();
        Failure::usage(format!(
            "`{path}` is outside of `{root}`, which is all that this server reads"
        ))
        .hint("For more, a person can start it with a folder that has both: `mosaic mcp <folder>`.")
    }

    /// Refuses a package with something from elsewhere, before anything of it gets into an answer.
    fn check(&self, workspace: &Workspace) -> Result<(), Failure> {
        let packages = &workspace.loaded().packages;
        // What comes from a repository is a copy, unless the repository is on this computer, too.
        let is_fetched = |git: &Option<String>| {
            git.as_ref()
                .is_some_and(|address| !address.starts_with("file:"))
        };
        let fetched: Vec<&Path> = packages
            .iter()
            .filter(|package| is_fetched(&package.git))
            .map(|package| package.folder.as_path())
            .collect();
        let is_allowed = |place: &Path| {
            // The file can be a link.
            let place = canonical(place).unwrap_or_else(|_| place.to_owned());
            place.starts_with(&self.root)
                || fetched
                    .iter()
                    .any(|folder| place.starts_with(canonical(folder).as_deref().unwrap_or(folder)))
        };
        let folders = packages.iter().map(|package| package.folder.as_path());
        let files = workspace.sources().iter();
        let files = files.filter_map(|(file, _)| workspace.place(file));
        match folders.chain(files).find(|place| !is_allowed(place)) {
            Some(place) => Err(self.outside(&shown(place))),
            None => Ok(()),
        }
    }

    /// The package to use when nobody says which.
    fn only(&self) -> Result<PathBuf, Failure> {
        if is_package(&self.root) {
            return Ok(self.root.clone());
        }
        let (mut packages, mut left) = (Vec::new(), FOLDERS);
        packages_below(&self.root, DEPTH, &mut left, &mut packages);
        packages.sort();
        match &packages[..] {
            [one] => Ok(one.clone()),
            [] => Err(Failure::usage(
                "there is no `mosaic.toml` here, so `path` has to name a file",
            )
            .hint("`mosaic new <folder>` makes a package. Or write a `mosaic.toml` with `name = \"…\"` and `version = \"0.1.0\"`, and the program in `src/main.mos`.")),
            many => {
                let names = many.iter().take(NAMES).map(|package| {
                    let inside = package.strip_prefix(&self.root).unwrap_or(package);
                    format!("`{}`", inside.display())
                });
                let mut names = names.collect::<Vec<_>>().join(", ");
                if many.len() > NAMES {
                    names.push_str(", …");
                }
                let failure =
                    Failure::usage("there are several packages here, so `path` has to name one");
                Err(failure.hint(format!("There are {names}.")))
            }
        }
    }
}

fn is_package(folder: &Path) -> bool {
    folder.join(MANIFEST).is_file()
}

/// Finds packages that aren't inside of others.
fn packages_below(folder: &Path, depth: usize, left: &mut usize, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if !is_folder || name.to_string_lossy().starts_with('.') || name == "node_modules" {
            continue;
        }
        if *left == 0 {
            return;
        }
        *left -= 1;
        let place = entry.path();
        if is_package(&place) {
            found.push(place);
        } else if depth > 1 {
            packages_below(&place, depth - 1, left, found);
        }
    }
}

/// A path without `.` and `..`, whether anything is there or not.
fn without_dots(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}
