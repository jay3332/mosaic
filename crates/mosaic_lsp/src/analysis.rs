//! What checking has found out, and the thread that checks whole packages.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::{mem, thread};

use mosaic_base::source::SourceFile;
use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_check::{
    Checked, Definition, DefinitionId, Here, LOOK_STACK, LibraryCode, Look, Meaning, Project,
    SemanticIndex, begin_on_this_thread, get_ready, look_on_this_thread,
};
use mosaic_ir::{FuncBody, Program, TyId, print};

/// What is known of a package at one moment.
#[derive(Debug)]
pub struct Analysis {
    /// The files as they were then.
    pub project: Arc<Project>,
    /// What checking them gave. The program has only what [`take_code`] leaves. Of the library the index has only references from code
    /// that the package uses, or from the files that were asked for.
    pub checked: Checked,
}

/// What [`take_code`] takes away: everything else, and what functions do.
type Code = (Program, Vec<FuncBody>);

/// Takes everything out of a program that nobody in an editor asks for, which is most of its memory. Types stay, and what functions look
/// like from outside.
fn take_code(program: &mut Program) -> Code {
    let mut code = mem::take(program);
    program.types = mem::take(&mut code.types);
    program.structs = mem::take(&mut code.structs);
    program.enums = mem::take(&mut code.enums);
    program.refined = mem::take(&mut code.refined);
    program.opaques = mem::take(&mut code.opaques);
    program.traits = mem::take(&mut code.traits);
    program.funcs = mem::take(&mut code.funcs);
    let written = program.funcs.iter_mut().map(|func| &mut func.body);
    let written = written.filter(|body| matches!(body, FuncBody::Expr(_)));
    let bodies = written.map(|body| mem::replace(body, FuncBody::None));
    (code, bodies.collect())
}

/// Checks are made on the threads of the server themselves, which have a stack of [`LOOK_STACK`] for that.
impl Analysis {
    /// Checks the code of some files, and as much of others as they need. `None` if it was stopped.
    pub fn among(project: Arc<Project>, files: &[FileId], stop: &AtomicBool) -> Option<Self> {
        let looked = look_on_this_thread(
            &project,
            &Look {
                files: Some(files),
                stop: Some(stop),
                ..Look::default()
            },
        )?;
        Some(Self::new(project, looked.checked).0)
    }

    /// What is wrong with the code of some files, as far as they say it by themselves. `None` if it was stopped.
    pub fn early(
        project: &Project,
        files: &[FileId],
        stop: &AtomicBool,
    ) -> Option<Vec<Diagnostic>> {
        let look_at = Look {
            files: Some(files),
            stop: Some(stop),
            ..Look::default()
        };
        let begun = begin_on_this_thread(project, &look_at)?;
        let early = begun.early().iter();
        let own = early.filter(|d| files.contains(&d.span.file));
        Some(own.cloned().collect())
    }

    /// The same for the file of a place, and what could stand there.
    pub fn here(project: Arc<Project>, at: Span, stop: &AtomicBool) -> Option<(Self, Here)> {
        let looked = look_on_this_thread(
            &project,
            &Look {
                files: Some(&[at.file]),
                at: Some(at),
                stop: Some(stop),
                ..Look::default()
            },
        )?;
        Some((Self::new(project, looked.checked).0, looked.here))
    }

    /// Also gives what isn't kept, because it takes a while to free all of that.
    fn new(project: Arc<Project>, mut checked: Checked) -> (Self, Code) {
        let code = take_code(&mut checked.program);
        (Self { project, checked }, code)
    }

    /// Definitions and references.
    pub fn index(&self) -> &SemanticIndex {
        &self.checked.index
    }

    /// A definition.
    pub fn definition(&self, id: DefinitionId) -> &Definition {
        &self.checked.index.definitions[id]
    }

    /// A file with its text.
    pub fn source(&self, file: FileId) -> &SourceFile {
        self.project.sources().file(file)
    }

    /// The text of a place.
    pub fn text(&self, span: Span) -> &str {
        let text = &self.source(span.file).text;
        text.get(span.start as usize..span.end as usize)
            .unwrap_or_default()
    }

    /// A type as it is written.
    pub fn show(&self, ty: TyId) -> String {
        print::ty(&self.checked.program, ty)
    }

    /// The type of a definition that is a value.
    pub fn type_of(&self, id: DefinitionId) -> Option<TyId> {
        match self.definition(id).meaning {
            Meaning::Type(ty) => Some(ty),
            _ => None,
        }
    }
}

/// A check of a whole package.
#[derive(Debug)]
pub struct Job {
    /// The number of the package.
    pub package: u64,
    /// The number of its changes at that time.
    pub changes: u64,
    /// Its files.
    pub project: Arc<Project>,
    /// Ends the check early.
    pub stop: Arc<AtomicBool>,
}

/// What a [`Job`] has given.
#[derive(Debug)]
pub struct Done {
    /// The number of the package.
    pub package: u64,
    /// The number of its changes when the job started.
    pub changes: u64,
    /// What it is.
    pub found: Found,
}

/// See [`Done`].
#[derive(Debug)]
pub enum Found {
    /// What is wrong with the code of these files by itself. Everything else comes later.
    Early(Arc<Project>, Vec<Diagnostic>),
    /// The job is done.
    Everything(Arc<Analysis>),
    /// The job was stopped.
    Nothing,
}

/// The thread that checks whole packages, one after the other.
pub struct Background {
    jobs: Sender<Task>,
}

enum Task {
    Check(Job),
    /// Frees what old checks have found. This can take longer than an answer.
    Free(#[expect(dead_code, reason = "it is only dropped")] Vec<Arc<Analysis>>),
    /// Nothing happens at the moment.
    Rest,
}

impl Background {
    /// Starts it. Results go to `done`, until nobody listens any more. It calls `rest` for [`Self::rest`].
    pub fn start(
        done: impl Fn(Done) -> bool + Send + 'static,
        rest: impl Fn() + Send + 'static,
    ) -> Self {
        let (jobs, todo): (Sender<Task>, Receiver<Task>) = channel();
        thread::Builder::new()
            .name("checking".into())
            .stack_size(LOOK_STACK)
            .spawn(move || {
                get_ready();
                for task in todo {
                    let job = match task {
                        Task::Check(job) => job,
                        Task::Free(_) => continue,
                        Task::Rest => {
                            rest();
                            continue;
                        }
                    };
                    // The library has no mistakes, and whoever opens a file of it looks at that by itself.
                    let look_at = Look {
                        stop: Some(&job.stop),
                        library: LibraryCode::Used(&[]),
                        ..Look::default()
                    };
                    let tell = |found| {
                        done(Done {
                            package: job.package,
                            changes: job.changes,
                            found,
                        })
                    };
                    let is_stopped = job.stop.load(Ordering::Relaxed);
                    let begun = (!is_stopped)
                        .then(|| begin_on_this_thread(&job.project, &look_at))
                        .flatten();
                    let looked = begun.and_then(|begun| {
                        tell(Found::Early(job.project.clone(), begun.early().to_vec()));
                        begun.finish()
                    });
                    let analysis =
                        looked.map(|looked| Analysis::new(job.project.clone(), looked.checked));
                    let (analysis, _code) = analysis.unzip();
                    let found = analysis.map_or(Found::Nothing, |analysis| {
                        Found::Everything(Arc::new(analysis))
                    });
                    if !tell(found) {
                        break;
                    }
                }
            })
            .expect("starting a thread");
        Self { jobs }
    }

    /// Adds a job.
    pub fn check(&self, job: Job) {
        // The thread only ends with the server.
        let _ = self.jobs.send(Task::Check(job));
    }

    /// Takes checks that nobody needs any more.
    pub fn free(&self, old: Vec<Arc<Analysis>>) {
        if !old.is_empty() {
            let _ = self.jobs.send(Task::Free(old));
        }
    }

    /// Says that nobody has asked for anything for a while.
    pub fn rest(&self) {
        let _ = self.jobs.send(Task::Rest);
    }
}
