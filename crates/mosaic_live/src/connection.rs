//! The side of a tool: it finds programs, and asks them.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use mosaic_base::obj;

use crate::door::longest;
use crate::place::{self, Nobody, Places, Stream};
use crate::wire;
use crate::words::{Hello, Lost, Moment, Program, Question, WORDS};

/// How long a program has to say who it is. Its own work doesn't matter for this, so whoever takes longer is stopped or hangs.
const GREETING: Duration = Duration::from_secs(3);

/// A line to a program that is running.
#[derive(Debug)]
pub struct Connection {
    hello: Hello,
    line: Stream,
    /// Why there is no answer any more.
    lost: Option<Lost>,
}

impl Connection {
    /// Goes to the program with this number.
    ///
    /// # Errors
    /// [`Lost::Nobody`] if there is none.
    pub fn open(places: &Places, number: u32) -> Result<Self, Lost> {
        let mut lost = Lost::Nobody;
        for folder in &places.folders {
            match Self::open_in(folder, number) {
                Ok(connection) => return Ok(connection),
                Err(Lost::Nobody) => {}
                Err(other) => lost = other,
            }
        }
        Err(lost)
    }

    fn open_in(folder: &Path, number: u32) -> Result<Self, Lost> {
        let line = place::connect(folder, number);
        let mut line = line.map_err(|why| match why {
            Nobody::Gone => Lost::Nobody,
            Nobody::Stranger => Lost::NotYours,
            Nobody::Failed(why) => Lost::Closed(why.to_string()),
        })?;
        let gone = |_| Lost::Nobody;
        wire::write(&mut line, &obj! { "words" => WORDS }, &[]).map_err(gone)?;
        let (json, _) = wire::read(&mut line, wire::ANSWER, Some(GREETING)).map_err(lost_by)?;
        if let Some(lost) = Lost::read(&json) {
            return Err(lost);
        }
        let hello = Hello::read(&json)?;
        Ok(Self {
            hello,
            line,
            lost: None,
        })
    }

    /// Who the program is.
    pub fn hello(&self) -> &Hello {
        &self.hello
    }
}

/// Why nothing could be read from a program.
fn lost_by(why: io::Error) -> Lost {
    match why.kind() {
        ErrorKind::TimedOut => Lost::Busy {
            ms: GREETING.as_millis() as u32,
            has_begun: true,
        },
        ErrorKind::InvalidData => Lost::Broken(why.to_string()),
        _ => Lost::Ended,
    }
}

impl Program for Connection {
    fn ask(&mut self, question: &Question) -> Result<Moment, Lost> {
        if let Some(lost) = &self.lost {
            return Err(lost.clone());
        }
        let most = longest(question);
        let answer = wire::write(&mut self.line, &question.json(), &[])
            .and_then(|()| wire::read(&mut self.line, wire::ANSWER, Some(most)));
        let (json, pixels) = answer.map_err(|why| {
            let lost = match lost_by(why) {
                // The whole program stands still, not only what it is busy with: otherwise its door would have said so.
                Lost::Busy { .. } => Lost::Busy {
                    ms: most.as_millis().try_into().unwrap_or(u32::MAX),
                    has_begun: true,
                },
                lost => lost,
            };
            // What comes later would be taken for the answer to another question.
            self.lost.insert(lost).clone()
        })?;
        if let Some(lost) = Lost::read(&json) {
            return Err(lost);
        }
        Moment::read(&json, pixels).map_err(Lost::Broken)
    }
}

/// What runs now.
#[derive(Debug, Default)]
pub struct Apps {
    /// A line to each program, by their numbers.
    pub found: Vec<Connection>,
    /// Programs that didn't say who they are, and why.
    pub silent: Vec<(u32, Lost)>,
    /// Folders in which there could be more, and why nobody can look into them.
    pub closed: Vec<(PathBuf, String)>,
}

/// Finds every program of this user that lets tools in.
pub fn apps(places: &Places) -> Apps {
    let mut apps = Apps::default();
    let mut all = Vec::new();
    for folder in &places.folders {
        match place::waiting(folder) {
            Ok(numbers) => all.extend(numbers.into_iter().map(|number| (folder, number))),
            Err(why) => apps.closed.push((folder.clone(), why.to_string())),
        }
    }
    // One that hangs doesn't keep the others waiting.
    thread::scope(|scope| {
        let open = |(folder, number): (&PathBuf, u32)| {
            let folder = folder.clone();
            (
                number,
                scope.spawn(move || Connection::open_in(&folder, number)),
            )
        };
        let threads: Vec<_> = all.into_iter().map(open).collect();
        for (number, thread) in threads {
            let broken = || Err(Lost::Broken("it can't be read".to_owned()));
            match thread.join().unwrap_or_else(|_| broken()) {
                Ok(connection) => apps.found.push(connection),
                // It was killed, and left its place behind.
                Err(Lost::Nobody) => {}
                Err(lost) => apps.silent.push((number, lost)),
            }
        }
    });
    apps.found.sort_by_key(|app| app.hello.number);
    apps
}
