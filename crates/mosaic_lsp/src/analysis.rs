//! What checking has found out, and the threads that check while the server answers.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use mosaic_base::source::SourceFile;
use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_check::{
    Checked, Definition, DefinitionId, Here, LOOK_STACK, Look, Meaning, Project, SemanticIndex,
    first_look, get_ready, look_on_this_thread,
};
use mosaic_ir::{TyId, print};

/// What is known of a package at one moment.
#[derive(Debug)]
pub struct Analysis {
    /// The files as they were then.
    pub project: Arc<Project>,
    /// What checking them gave. Of the library it has only the code that the package uses, or that of the files that were asked for.
    pub checked: Arc<Checked>,
}

/// Checks are made on the threads of the server themselves, which have a stack of [`LOOK_STACK`] for that.
impl Analysis {
    /// Checks the code of some files, and as much of others as they need. `None` if it was stopped.
    pub fn among(project: Arc<Project>, files: &[FileId], stop: &AtomicBool) -> Option<Self> {
        Self::of(project, files, None, stop)
    }

    /// The same for the declaration at a place and nothing else in its file, which takes less time the more there is in that.
    pub fn around(project: Arc<Project>, at: Span, stop: &AtomicBool) -> Option<Self> {
        Self::of(project, &[at.file], Some(at), stop)
    }

    fn of(
        project: Arc<Project>,
        files: &[FileId],
        code: Option<Span>,
        stop: &AtomicBool,
    ) -> Option<Self> {
        let looked = look_on_this_thread(
            &project,
            &Look {
                files: Some(files),
                code,
                at: None,
                stop: Some(stop),
                is_kept: true,
                ..Look::default()
            },
        )?;
        Some(Self {
            project,
            checked: Arc::new(looked.checked),
        })
    }

    /// Checks the declaration at a place, and what could stand there.
    pub fn here(project: Arc<Project>, at: Span, stop: &AtomicBool) -> Option<(Self, Here)> {
        let looked = look_on_this_thread(
            &project,
            &Look {
                files: Some(&[at.file]),
                code: Some(at),
                at: Some(at),
                stop: Some(stop),
                is_kept: true,
                ..Look::default()
            },
        )?;
        let analysis = Self {
            project,
            checked: Arc::new(looked.checked),
        };
        Some((analysis, looked.here))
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
    /// `None` if it was stopped.
    pub analysis: Option<Arc<Analysis>>,
}

/// What is wrong with the code of a file that has just changed. A check of the whole package says it too, later.
#[derive(Debug)]
pub struct Early {
    /// The number of the package.
    pub package: u64,
    /// The number of its changes at that time.
    pub changes: u64,
    /// The files as they were then.
    pub project: Arc<Project>,
    /// The file.
    pub file: FileId,
    /// What [`first_look`] has found.
    pub found: Vec<Diagnostic>,
}

/// The threads that check while the server answers: one takes whole packages, one after the other, and one the file that has changed last.
pub struct Background {
    jobs: Sender<Task>,
    first: Sender<(FileId, Job)>,
}

enum Task {
    Check(Job),
    /// Frees what an old check has found. This can take longer than an answer.
    Free(#[expect(dead_code, reason = "it is only dropped")] Arc<Analysis>),
}

impl Background {
    /// Starts them. Results go to `done` and `early`, until nobody listens any more.
    pub fn start(
        done: impl Fn(Done) -> bool + Send + 'static,
        early: impl Fn(Early) -> bool + Send + 'static,
    ) -> Self {
        let (jobs, todo): (Sender<Task>, Receiver<Task>) = channel();
        thread::Builder::new()
            .name("checking".into())
            .stack_size(LOOK_STACK)
            .spawn(move || {
                for task in todo {
                    let Task::Check(job) = task else {
                        continue;
                    };
                    // The library has no mistakes, and whoever opens a file of it looks at that by itself.
                    let look_at = Look {
                        stop: Some(&job.stop),
                        only_used: true,
                        is_kept: true,
                        ..Look::default()
                    };
                    let is_stopped = job.stop.load(Ordering::Relaxed);
                    let looked = (!is_stopped)
                        .then(|| look_on_this_thread(&job.project, &look_at))
                        .flatten();
                    let project = job.project.clone();
                    let analysis = looked.map(|looked| {
                        Arc::new(Analysis {
                            project: job.project.clone(),
                            checked: Arc::new(looked.checked),
                        })
                    });
                    let is_wanted = done(Done {
                        package: job.package,
                        changes: job.changes,
                        analysis,
                    });
                    if !is_wanted {
                        break;
                    }
                    get_ready(&project);
                }
            })
            .expect("starting a thread");
        let (first, todo) = channel();
        thread::Builder::new()
            .name("looking first".into())
            .stack_size(LOOK_STACK)
            .spawn(move || look_first(&todo, &early))
            .expect("starting a thread");
        Self { jobs, first }
    }

    /// Looks at a file before its package is checked. Of several jobs that wait only the last counts.
    pub fn look_first(&self, file: FileId, job: Job) {
        let _ = self.first.send((file, job));
    }

    /// Adds a job.
    pub fn check(&self, job: Job) {
        // The thread only ends with the server.
        let _ = self.jobs.send(Task::Check(job));
    }

    /// Takes a check of a whole package that nobody needs any more.
    pub fn free(&self, old: Arc<Analysis>) {
        let _ = self.jobs.send(Task::Free(old));
    }
}

fn look_first(todo: &Receiver<(FileId, Job)>, early: &impl Fn(Early) -> bool) {
    while let Ok(next) = todo.recv() {
        let (file, job) = todo.try_iter().last().unwrap_or(next);
        if job.stop.load(Ordering::Relaxed) {
            continue;
        }
        let Some(mut looked) = first_look(&job.project, file, &job.stop) else {
            continue;
        };
        let project = job.project.clone();
        let is_wanted = early(Early {
            package: job.package,
            changes: job.changes,
            project: job.project,
            file,
            found: std::mem::take(&mut looked.diagnostics),
        });
        if !is_wanted {
            break;
        }
        drop(looked);
        // There is time now until the next key is pressed.
        get_ready(&project);
    }
}
