//! What checking has found out, and the thread that checks whole packages.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use mosaic_base::source::SourceFile;
use mosaic_base::{FileId, Span};
use mosaic_check::{
    Checked, Definition, DefinitionId, Here, Look, Meaning, Project, SemanticIndex, look,
};
use mosaic_ir::{TyId, print};

/// What is known of a package at one moment.
#[derive(Debug)]
pub struct Analysis {
    /// The files as they were then.
    pub project: Arc<Project>,
    /// What checking them gave.
    pub checked: Checked,
}

impl Analysis {
    /// Checks the code of some files, and as much of others as they need. `None` if it was stopped.
    pub fn among(project: Arc<Project>, files: &[FileId], stop: &AtomicBool) -> Option<Self> {
        let looked = look(
            &project,
            &Look {
                files: Some(files),
                at: None,
                stop: Some(stop),
            },
        )?;
        Some(Self {
            project,
            checked: looked.checked,
        })
    }

    /// The same for the file of a place, and what could stand there.
    pub fn here(project: Arc<Project>, at: Span, stop: &AtomicBool) -> Option<(Self, Here)> {
        let looked = look(
            &project,
            &Look {
                files: Some(&[at.file]),
                at: Some(at),
                stop: Some(stop),
            },
        )?;
        let analysis = Self {
            project,
            checked: looked.checked,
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
    pub analysis: Option<Analysis>,
}

/// The thread that checks whole packages, one after the other.
pub struct Background {
    jobs: Sender<Job>,
}

impl Background {
    /// Starts it. Results go to `done`, until nobody listens any more.
    pub fn start(done: impl Fn(Done) -> bool + Send + 'static) -> Self {
        let (jobs, todo): (Sender<Job>, Receiver<Job>) = channel();
        thread::Builder::new()
            .name("checking".into())
            .spawn(move || {
                for job in todo {
                    let look_at = Look {
                        stop: Some(&job.stop),
                        ..Look::default()
                    };
                    let is_stopped = job.stop.load(Ordering::Relaxed);
                    let looked = (!is_stopped)
                        .then(|| look(&job.project, &look_at))
                        .flatten();
                    let analysis = looked.map(|looked| Analysis {
                        project: job.project.clone(),
                        checked: looked.checked,
                    });
                    let is_wanted = done(Done {
                        package: job.package,
                        changes: job.changes,
                        analysis,
                    });
                    if !is_wanted {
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
        let _ = self.jobs.send(job);
    }
}
