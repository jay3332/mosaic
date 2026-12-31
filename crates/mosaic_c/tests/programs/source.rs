//! What is tried: a file, or a package of several.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use mosaic_base::SourceMap;
use mosaic_c::driver::{Link, Links};
use mosaic_check::Project;
use mosaic_ir::{CompId, CompKind, Component, Program, mono};
use mosaic_scene::Size;

use crate::monkey::Monkey;
use crate::person::Person;
use crate::{PICTURES, PICTURES_ALWAYS, Step};

/// A program to try.
pub struct Case {
    /// Also the name of its folder.
    pub name: String,
    /// A file, or a folder with a `mosaic.toml`.
    pub path: PathBuf,
    /// The component that the window shows, instead of what the program says.
    pub shows: Option<String>,
    /// More modules of a single file: the name of each, and the file that has it.
    pub modules: Vec<(&'static str, PathBuf)>,
    /// A text of its files, and what stands there instead.
    pub instead: Option<(&'static str, &'static str)>,
    /// The files that it shows: the name of each, and the folder that has it.
    pub assets: Vec<(&'static str, PathBuf)>,
}

/// A program that is checked.
pub struct Source {
    pub name: String,
    pub program: Program,
    pub sources: SourceMap,
    /// The C libraries that its packages name.
    pub links: Links,
    /// Files that belong beside the program, by the names that it has for them.
    pub assets: Vec<(&'static str, PathBuf)>,
}

impl Case {
    /// The programs in a folder: its files, or the packages in it.
    pub fn all(folder: &Path) -> Vec<Self> {
        let files = std::fs::read_dir(folder).expect("the folder is there");
        let mut all: Vec<Self> = files
            .flatten()
            .map(|file| file.path())
            .filter(|path| {
                path.extension().is_some_and(|ending| ending == "mos")
                    || path.join("mosaic.toml").is_file()
            })
            .map(|path| Self::new(&path))
            .collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    pub fn new(path: &Path) -> Self {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        Self {
            name: name.into_owned(),
            path: path.to_owned(),
            shows: None,
            modules: Vec::new(),
            instead: None,
            assets: Vec::new(),
        }
    }

    /// Reads and checks it, for a program that shows something.
    pub fn read(&self) -> Result<Source, String> {
        self.check(true)
    }

    /// Reads and checks it for its `test` blocks.
    pub fn read_tests(&self) -> Result<Source, String> {
        self.check(false)
    }

    fn check(&self, shows: bool) -> Result<Source, String> {
        let mut loaded = mosaic_check::load(&self.path);
        for (name, file) in &self.modules {
            let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
            loaded.project.add_file(loaded.packages[0].id, name, text);
        }
        if let Some((old, new)) = self.instead {
            let changed = {
                let mut files = loaded.project.sources().iter();
                let has_it = files.find(|(_, file)| file.text.contains(old));
                has_it.map(|(id, file)| (id, file.text.replace(old, new)))
            };
            let (id, text) = changed.ok_or_else(|| format!("no file has `{old}`"))?;
            loaded.project.set_file(id, text);
        }
        if let Some((_, folder)) = self.assets.first() {
            let package = loaded.packages[0].id;
            loaded.project.set_place(package, folder, "");
        }
        let checked = mosaic_check::check(&loaded.project);
        // Some scenarios of the model have sizes that depend on themselves, to say what happens then.
        // Some programs put themes into each other to see that each part has its own.
        let is_meant = |d: &mosaic_base::Diagnostic| {
            !shows && d.code == "layout.cyclic" || d.code == "theme.lost_tokens"
        };
        let wrong: Vec<_> = (loaded.diagnostics.iter().chain(&checked.diagnostics))
            .filter(|d| d.severity == mosaic_base::Severity::Error && !is_meant(d))
            .map(|d| mosaic_base::render::text(loaded.project.sources(), d, false))
            .collect();
        if !wrong.is_empty() {
            return Err(wrong.join("\n"));
        }
        let mut links = Links::default();
        let system = mosaic_c::Target::host().system.name();
        for package in &loaded.packages {
            for of in &package.links {
                let found = of.for_target(system);
                links.add(
                    Path::new(&package.folder),
                    &Link {
                        library: &of.library,
                        include: &found.include,
                        folders: &found.folders,
                        sources: &found.sources,
                        is_static: found.is_static,
                    },
                );
            }
        }
        let mut program = checked.program;
        let named = |name: &str| {
            let mut comps = program.comps.iter_enumerated();
            comps.find(|(_, c)| c.name == name).map(|(id, _)| id)
        };
        let shown = match &self.shows {
            Some(name) => Some(named(name).ok_or("there is no such component")?),
            None if program.app.is_some() || !shows => None,
            None => shown(&loaded.project, &program),
        };
        if let Some(comp) = shown {
            program.app = None;
            program.app = Some(mosaic_c::whole::app_of(&program, comp));
        }
        Ok(Source {
            name: self.name.clone(),
            links,
            program,
            sources: loaded.project.sources().clone(),
            assets: (self.assets.iter())
                .map(|(name, folder)| (*name, folder.join(name)))
                .collect(),
        })
    }
}

/// The best component of a file that isn't an `app`: the last exported one that needs nothing. `None` if all of them do.
fn shown(project: &Project, program: &Program) -> Option<CompId> {
    let is_own = |(_, c): &(CompId, &Component)| {
        matches!(c.kind, CompKind::View) && c.generics.is_empty() && !project.is_std(c.span.file)
    };
    let own = || program.comps.iter_enumerated().rev().filter(is_own);
    let is_complete = |(_, c): &(CompId, &Component)| c.props.iter().all(|p| p.default.is_some());
    let main = own().find(|c| c.1.exported && is_complete(c));
    main.or_else(|| own().find(is_complete)).map(|(id, _)| id)
}

impl Source {
    /// Everything that the interpreter shows while somebody plays with the program, and the script for the other one.
    pub fn play(&self, seed: u64, steps: usize) -> Result<Vec<Step>, String> {
        let program = mono::mono(self.program.clone()).map_err(|e| e.message.clone())?;
        let mut person = Person::new(&Rc::new(program), Size::new(800.0, 600.0), &self.assets);
        let mut monkey = Monkey::new(seed);
        // To look into something: these lines of a file in place of what is random.
        // Some programs have lines of their own, for what nobody does by chance.
        let script = std::env::var("SCRIPT").ok();
        let script = script.map(|file| std::fs::read_to_string(file).expect("SCRIPT is a file"));
        let own = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/programs");
        let own = std::path::Path::new(own).join(format!("{}.txt", self.name));
        let script = script.or_else(|| std::fs::read_to_string(own).ok());
        let mut script = script.as_ref().map(|text| text.lines());
        let mut all = Vec::new();
        let every = if PICTURES_ALWAYS.contains(&&*self.name) {
            1
        } else {
            PICTURES
        };
        for at in 0..=steps {
            let line = match person.scene() {
                Some(scene) if at > 0 => match &mut script {
                    Some(lines) => match lines.next() {
                        Some(line) => line.to_owned(),
                        None => break,
                    },
                    None => monkey.next(scene),
                },
                _ if at == 0 => "wait 0".to_owned(),
                _ => break,
            };
            person.step(&line);
            let stopped = (person.rt.stopped())
                .map(|trap| format!("{}: {}", trap.code().name(), trap.message()));
            let is_over = stopped.is_some();
            all.push(Step {
                line,
                printed: person.printed(),
                tree: if is_over {
                    String::new()
                } else {
                    person.dump()
                },
                picture: (at % every == 0 && !is_over).then(|| person.picture()),
                stopped,
            });
            if is_over {
                break;
            }
        }
        Ok(all)
    }
}
