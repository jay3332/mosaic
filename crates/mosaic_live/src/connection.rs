//! The side of a tool: it finds programs, and asks them.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::patience::Patience;
use crate::place::{self, Nobody, Places, Stream};
use crate::wire;
use crate::words::{Hello, Lost, Moment, Program, Question};

/// A line to a program that is running.
#[derive(Debug)]
pub struct Connection {
    hello: Hello,
    line: Stream,
    patience: Patience,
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
            match Self::open_in(folder, number, places.patience) {
                Ok(connection) => return Ok(connection),
                Err(Lost::Nobody) => {}
                Err(other) => lost = other,
            }
        }
        Err(lost)
    }

    fn open_in(folder: &Path, number: u32, patience: Patience) -> Result<Self, Lost> {
        let line = place::connect(folder, number);
        let mut line = line.map_err(|why| match why {
            Nobody::Gone => Lost::Nobody,
            Nobody::Stranger => Lost::NotYours,
            Nobody::Failed(why) => Lost::Closed(why.to_string()),
        })?;
        // One that has no room for another tool may have said so and be gone already, so the line is read in any case.
        let begun = wire::write(&mut line, &patience.text(), &[]);
        // Its own work doesn't matter for saying who it is, so whoever takes longer is stopped or hangs.
        let most = patience.begin;
        let answer = wire::read(&mut line, wire::ANSWER, Some(most));
        let (json, _) = answer.map_err(|why| match begun {
            Ok(()) => lost_by(&why, most),
            Err(_) => Lost::Nobody,
        })?;
        if let Some(lost) = Lost::read(&json) {
            return Err(lost);
        }
        let hello = Hello::read(&json)?;
        Ok(Self {
            hello,
            line,
            patience,
            lost: None,
        })
    }

    /// Who the program is.
    pub fn hello(&self) -> &Hello {
        &self.hello
    }
}

/// Why nothing could be read from a program in this time. The whole of it stands still then, not only what it is busy with: otherwise its door
/// would have said so.
fn lost_by(why: &io::Error, most: Duration) -> Lost {
    match why.kind() {
        ErrorKind::TimedOut => Lost::Busy {
            ms: most.as_millis().try_into().unwrap_or(u32::MAX),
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
        let most = self.patience.longest(question);
        let answer = wire::write(&mut self.line, &question.text(), &[])
            .and_then(|()| wire::read(&mut self.line, wire::ANSWER, Some(most)));
        let (json, pixels) = answer.map_err(|why| {
            // What comes later would be taken for the answer to another question.
            self.lost.insert(lost_by(&why, most)).clone()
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
            let open = move || Connection::open_in(&folder, number, places.patience);
            (number, scope.spawn(open))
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
