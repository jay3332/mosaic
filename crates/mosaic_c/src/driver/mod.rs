//! Makes a program out of C files: finds a compiler, compiles what isn't in the cache, many files at the same time, and links. Cargo builds
//! what is written in Rust, and `swiftc` what is written in Swift.

mod cache;
mod compiler;
mod core;
pub mod device;
mod error;
mod flags;
mod hash;
mod library;
mod links;
mod rust;
mod swift;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use mosaic_base::progress::{self, Step, What};

pub use compiler::{Compiler, Kind};
pub use error::Error;
pub use links::{Link, Links};

use crate::context::{Linked, Options};
use crate::file::File;
use crate::whole::Card;
use crate::{Library, Output};
use cache::Cache;
use hash::Hash;

/// What to build.
#[derive(Clone, Debug)]
pub struct Build<'a> {
    /// The same that the C files were made with.
    pub options: &'a Options,
    /// The C files.
    pub output: &'a Output,
    /// Other C files, such as one with `main`.
    pub extra: &'a [File],
    /// Libraries and objects that are linked, and arguments for the linker such as `-lm`.
    pub link: &'a [String],
    /// Where C libraries are: `[link.x]` in `mosaic.toml`.
    pub links: &'a Links,
    /// Where compiled files are kept, for all programs of a person.
    pub cache: &'a Path,
    /// The program that is made.
    pub program: &'a Path,
}

/// A file in the cache with a name that all these texts are a part of. If it is there, it stays for some more time.
pub(crate) fn kept(cache: &Path, parts: &[String], suffix: &str) -> Result<PathBuf, Error> {
    let key = Hash::new().all(parts.iter().map(String::as_bytes));
    let file = Cache::open(cache)?.path(key, suffix);
    cache::touch(&file);
    Ok(file)
}

/// Changes when a file does.
pub(crate) fn stamp(file: &Path) -> String {
    cache::stamp(file)
}

/// What was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Built {
    /// How many files the compiler looked at. The others were in the cache.
    pub compiled: usize,
    /// How many files there are.
    pub files: usize,
    /// Whether the program was linked, and not in the cache.
    pub linked: bool,
    /// Why the program has the renderer for graphics cards, if it has it.
    pub card: Option<Card>,
    /// Whether it has the part for kernels on graphics cards.
    pub kernels: bool,
    /// Whether it has the part for things in space.
    pub space: bool,
    /// The parts that it has to be heard.
    pub sound: Vec<&'static str>,
    /// Why it needs a newer system than others: the first library in Swift with tasks, and how old the system can be.
    pub tasks_in_swift: Option<(String, u32)>,
    /// What a program is linked with too that has this library inside.
    pub needs: Vec<String>,
    /// The classes in Java that belong to a library for Android.
    pub classes: Vec<crate::Class>,
}

/// One file to compile.
struct Unit<'a> {
    name: &'a str,
    text: Text<'a>,
    flags: &'a [String],
    library: Option<&'a Library>,
    /// It may include files that can change.
    includes: bool,
}

impl<'a> Unit<'a> {
    fn made(file: &'a File, flags: &'a [String]) -> Self {
        Self {
            name: &file.name,
            text: Text::Made(&file.text),
            flags,
            library: None,
            includes: false,
        }
    }
}

/// A compiled file.
struct Object {
    path: PathBuf,
    /// What is in it, when its name doesn't say that alone.
    content: Vec<u8>,
}

impl Object {
    fn of(path: PathBuf, unit: &Unit) -> Result<Self, Error> {
        let content = if unit.includes {
            std::fs::read(&path).map_err(|e| Error::file(&path, &e))?
        } else {
            Vec::new()
        };
        Ok(Self { path, content })
    }
}

enum Text<'a> {
    /// Written into the cache first.
    Made(&'a str),
    /// A part of the core, which is there already.
    There(PathBuf),
}

impl Build<'_> {
    /// Builds with the best compiler for the target.
    pub fn run(&self) -> Result<Built, Error> {
        self.run_with(&Compiler::find(self.options.target)?)
    }

    /// Builds with this compiler.
    pub fn run_with(&self, compiler: &Compiler) -> Result<Built, Error> {
        let cache = Cache::open(self.cache)?;
        let core = core::unpack(&cache)?;
        let mut flags = compiler.flags(self.options, &core);
        flags.extend(compiler.thread_flags(self.output));
        if self.options.page {
            // There is no system that would bring the headers of C.
            flags.push(compiler.include(&core.join("web")));
        }
        let mut core_flags = flags.clone();
        core_flags.extend(compiler.core_flags(self.options));
        let mut library_flags = flags.clone();
        library_flags.extend(
            self.links
                .include
                .iter()
                .map(|folder| compiler.include(folder)),
        );
        // It is code of other people.
        let mut source_flags = library_flags.clone();
        source_flags.push(compiler.no_warnings().to_owned());
        let mut units: Vec<Unit> = Vec::new();
        units.extend(
            self.output
                .files
                .iter()
                .map(|file| Unit::made(file, &flags)),
        );
        units.extend(self.extra.iter().map(|file| Unit {
            includes: true,
            ..Unit::made(file, &library_flags)
        }));
        let in_c = self
            .output
            .libraries
            .iter()
            .filter(|library| library.lang == "c");
        units.extend(in_c.map(|library| Unit {
            includes: true,
            library: Some(library),
            ..Unit::made(&library.file, &library_flags)
        }));
        for path in &self.links.sources {
            let name = path.file_name().and_then(|name| name.to_str());
            units.push(Unit {
                name: name.unwrap_or("source.c"),
                text: Text::There(path.clone()),
                flags: &source_flags,
                library: None,
                includes: true,
            });
        }
        for name in core::sources() {
            units.push(Unit {
                name,
                text: Text::There(core.join("src").join(name)),
                flags: &core_flags,
                library: None,
                includes: false,
            });
        }
        let base = Hash::new()
            .and(compiler.identity().as_bytes())
            .and(core.as_os_str().as_encoded_bytes());
        let compiled = AtomicUsize::new(0);
        let step = progress::begin(What::Compiling);
        step.expect(units.len());
        let objects = in_parallel(&units, |unit| {
            self.compile(compiler, &cache, base, unit, &compiled, &step)
        })?;
        drop(step);
        let rust = rust::build(self, &cache)?;
        let swift = swift::build(self, compiler, &cache)?;
        let step = progress::begin(What::Linking);
        let linked = self.link(compiler, &cache, &core, &objects, &rust, &swift)?;
        if linked {
            step.done()
        } else {
            step.kept()
        }
        drop(step);
        cache.clean();
        Ok(Built {
            compiled: compiled.into_inner(),
            files: units.len(),
            linked,
            card: self.output.card,
            kernels: self.output.kernels,
            space: self.output.space,
            sound: self.output.sound.clone(),
            tasks_in_swift: swift.tasks,
            needs: Vec::new(),
            classes: Vec::new(),
        })
    }

    /// Compiles one file, or finds it in the cache.
    fn compile(
        &self,
        compiler: &Compiler,
        cache: &Cache,
        base: Hash,
        unit: &Unit,
        compiled: &AtomicUsize,
        step: &Step,
    ) -> Result<Object, Error> {
        let text = match &unit.text {
            Text::Made(text) => text.as_bytes(),
            Text::There(path) => path.as_os_str().as_encoded_bytes(),
        };
        let key = base
            .all(unit.flags.iter().map(String::as_bytes))
            .and(unit.name.as_bytes())
            .and(text);
        let object = cache.path(key, compiler.object_suffix());
        let needed = cache.path(key, "d");
        if object.exists() && (!unit.includes || cache::is_current(&object, &needed, unit.name)) {
            cache::touch(&object);
            step.kept();
            return Object::of(object, unit);
        }
        compiled.fetch_add(1, Ordering::Relaxed);
        // Somebody else can compile the same file now, so everything has another name until it is finished.
        let (made, made_needed) = (
            cache.temporary(compiler.object_suffix()),
            cache.temporary("d"),
        );
        let mut command = compiler.command();
        command.args(unit.flags);
        let mut source = None;
        match &unit.text {
            Text::Made(text) => {
                // The name is a part of messages, so each file has a folder of its own.
                let folder = cache.temporary("c");
                std::fs::create_dir_all(&folder).map_err(|e| Error::file(&folder, &e))?;
                let path = folder.join(unit.name);
                std::fs::write(&path, text).map_err(|e| Error::file(&path, &e))?;
                command.current_dir(&folder).arg(unit.name);
                source = Some(folder);
            }
            Text::There(path) => {
                command.arg(path);
            }
        }
        if unit.includes {
            command.args(compiler.dependencies(&made_needed));
        }
        command.args(compiler.compile_to(&made));
        command.args(compiler.always_the_same(&object));
        let result = output(&mut command);
        if let Some(folder) = source {
            _ = std::fs::remove_dir_all(folder);
        }
        let done = result?;
        if !done.is_fine {
            _ = std::fs::remove_file(&made);
            _ = std::fs::remove_file(&made_needed);
            return Err(match unit.library {
                Some(library) => Error::Library {
                    lang: library.lang.clone(),
                    source: library.source.clone(),
                    span: library.span,
                    message: done.text,
                },
                None => Error::Compile {
                    file: unit.name.to_owned(),
                    message: done.text,
                },
            });
        }
        if unit.includes {
            cache::take(&made_needed, &needed)?;
        }
        cache::take(&made, &object)?;
        step.done();
        Object::of(object, unit)
    }

    /// Links the program, unless it was linked before.
    fn link(
        &self,
        compiler: &Compiler,
        cache: &Cache,
        core: &Path,
        objects: &[Object],
        rust: &rust::Crate,
        swift: &swift::Modules,
    ) -> Result<bool, Error> {
        let mut args = if self.options.page {
            compiler.page_flags(self.options, &core.join("web/link.txt"))
        } else {
            compiler.link_flags(self.options)
        };
        args.extend(
            self.links
                .folders
                .iter()
                .map(|folder| compiler.link_folder(folder)),
        );
        for library in &self.output.libraries {
            args.extend(
                library
                    .options
                    .iter()
                    .filter(|(name, _)| name == "link")
                    .filter_map(|(_, name)| self.links.argument(compiler, name)),
            );
        }
        args.extend(
            rust.archive
                .iter()
                .map(|path| path.to_string_lossy().into_owned()),
        );
        // Each has the text of its file in its name.
        args.extend(swift.args.iter().cloned());
        let needs = self.link.iter().chain(&rust.needs);
        args.extend(needs.map(|arg| compiler.as_link_argument(arg)));
        let is_shared = self.options.library == Some(Linked::Shared)
            || (self.options.library.is_none() && args.iter().any(|arg| arg == "-shared"));
        let names = self
            .output
            .header
            .as_ref()
            .map(|header| header.symbols.concat());
        let mut key = Hash::new()
            .and(compiler.identity().as_bytes())
            .all(args.iter().map(String::as_bytes))
            .and(names.unwrap_or_default().as_bytes())
            .and(format!("{:?}", self.options.library).as_bytes());
        key = key.all(
            objects
                .iter()
                .flat_map(|o| [o.path.as_os_str().as_encoded_bytes(), &o.content]),
        );
        for file in self
            .link
            .iter()
            .map(Path::new)
            .chain(rust.archive.as_deref())
            .filter(|p| p.is_file())
        {
            key = key.and(cache::stamp(file).as_bytes());
        }
        let kept = cache.path(key, "program");
        // What Microsoft's linker reads instead of the library itself.
        let for_linker = (self.options.library == Some(Linked::Shared)
            && compiler.target.system == crate::target::System::Windows { gnu: false })
        .then(|| kept.with_extension("lib"));
        let is_there = kept.exists() && for_linker.as_ref().is_none_or(|file| file.exists());
        if !is_there {
            let mut made = cache.temporary("program");
            // Windows writes the name under which a library is linked into it, and into the file for its linker.
            let own = cache.temporary("exports");
            let done = match self.options.library {
                Some(Linked::Static) => self.archive(compiler, cache, objects, rust, &made)?,
                _ if is_shared => {
                    std::fs::create_dir_all(&own).map_err(|e| Error::file(&own, &e))?;
                    made = own.join(self.program.file_name().unwrap_or_default());
                    self.share(compiler, &own, &made, &mut args)?;
                    output(&mut link_command(compiler, objects, &made, &args))?
                }
                _ => output(&mut link_command(compiler, objects, &made, &args))?,
            };
            if done.is_fine {
                if let Some(file) = &for_linker {
                    cache::take(&made.with_extension("lib"), file)?;
                }
                cache::take(&made, &kept)?;
            }
            _ = std::fs::remove_file(&made);
            _ = std::fs::remove_dir_all(&own);
            if !done.is_fine {
                return Err(Error::Link { message: done.text });
            }
        }
        cache::touch(&kept);
        if let Some(folder) = self.program.parent() {
            std::fs::create_dir_all(folder).map_err(|e| Error::file(folder, &e))?;
        }
        // A program that is running can't be written to, but it can be replaced.
        _ = std::fs::remove_file(self.program);
        std::fs::copy(&kept, self.program).map_err(|e| Error::file(self.program, &e))?;
        if let Some(file) = for_linker {
            cache::touch(&file);
            let to = self.program.with_extension("lib");
            std::fs::copy(&file, &to).map_err(|e| Error::file(&to, &e))?;
        }
        Ok(!is_there)
    }
}

fn link_command(compiler: &Compiler, objects: &[Object], made: &Path, args: &[String]) -> Command {
    let mut command = compiler.command();
    command
        .args(objects.iter().map(|o| &o.path))
        .args(compiler.link_to(made))
        .args(args);
    command
}

/// What a command said.
struct Done {
    is_fine: bool,
    text: String,
}

fn output(command: &mut Command) -> Result<Done, Error> {
    let done = command
        .output()
        .map_err(|e| Error::file(Path::new(command.get_program()), &e))?;
    let mut text = String::from_utf8_lossy(&done.stderr).into_owned();
    text.push_str(&String::from_utf8_lossy(&done.stdout));
    Ok(Done {
        is_fine: done.status.success(),
        text: text.trim().to_owned(),
    })
}

/// Does `work` for each item on all processors. The results have the order of the items; of several errors, the first one counts.
fn in_parallel<T: Sync, R: Send>(
    items: &[T],
    work: impl Fn(&T) -> Result<R, Error> + Sync,
) -> Result<Vec<R>, Error> {
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(items.len());
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Result<R, Error>)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(at) else { return };
                    let result = work(item);
                    if result.is_err() {
                        next.store(items.len(), Ordering::Relaxed);
                    }
                    results
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push((at, result));
                }
            });
        }
    });
    let mut results = results
        .into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    results.sort_by_key(|(at, _)| *at);
    results.into_iter().map(|(_, result)| result).collect()
}
