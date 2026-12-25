//! Running programs: with limits, several at once, and stopping one together with all that it has started.

use std::io::{self, Read};
use std::panic::resume_unwind;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{fs, mem, thread};

use super::Problem;

/// What a program may use up. A server can send without an end, and nobody knows that before.
pub(crate) struct Limits<'a> {
    pub time: Duration,
    /// Together with all that it has started. On Windows, nobody looks at this.
    pub memory: u64,
    /// What there may be in a folder that it writes to.
    pub folder: Option<(&'a Path, u64)>,
}

/// How a program has ended.
pub(crate) struct Ended {
    pub is_success: bool,
    pub output: Vec<u8>,
    pub errors: Vec<u8>,
}

/// The most that is kept of what goes wrong. The end says why, but nobody has to write megabytes for that.
const MOST_ERRORS: u64 = 1 << 20;

/// Runs a program, and stops it if it goes beyond a limit. Of its output, there is one byte more than `most` at the most.
pub(crate) fn run(command: &mut Command, limits: &Limits, most: u64) -> Result<Ended, Problem> {
    let start = Instant::now();
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| cannot_start(&error))?;
    let (output, errors) = (child.stdout.take(), child.stderr.take());
    let output = output.map(|from| Reading::new(from, most + 1)).transpose();
    let errors = errors
        .map(|from| Reading::new(from, MOST_ERRORS))
        .transpose();
    let (output, errors) = match (output, errors) {
        (Ok(output), Ok(errors)) => (output, errors),
        (Err(error), _) | (_, Err(error)) => {
            stop(&mut child);
            return Err(cannot_start(&error));
        }
    };
    let mut wait = Duration::from_millis(1);
    let mut looked = start;
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status.success()),
            Ok(None) => {}
            Err(error) => break Err(Problem::Git(error.to_string())),
        }
        thread::sleep(wait);
        wait = (wait * 3 / 2).min(Duration::from_millis(100));
        if let Some((folder, most)) = limits.folder
            && size_of(folder) > most
        {
            let most = most >> 20;
            break Err(Problem::Refused(format!("it sends more than {most} MB")));
        }
        if start.elapsed() > limits.time {
            let minutes = limits.time.as_secs() / 60;
            let why = format!("it takes longer than {minutes} minutes");
            break Err(Problem::Refused(why));
        }
        // This looks at every process, so not as often. Most programs have ended before.
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            let memory: u64 = family(child.id()).iter().map(|one| one.memory).sum();
            if memory > limits.memory {
                let most = limits.memory >> 20;
                let why = format!("it takes more than {most} MB of memory");
                break Err(Problem::Refused(why));
            }
        }
    };
    let is_success = ended.inspect_err(|_| stop(&mut child))?;
    Ok(Ended {
        is_success,
        output: output.map(Reading::finish).unwrap_or_default(),
        errors: errors.map(Reading::finish).unwrap_or_default(),
    })
}

/// How many repositories are asked at once.
pub(crate) const MOST_AT_ONCE: usize = 8;

/// Does the same with several repositories at once, because most of the time goes by with waiting for servers.
pub(crate) fn at_once<'a, T: Sync, R: Send + 'a>(
    all: &'a [T],
    work: impl Fn(&T) -> R + Sync + 'a,
) -> impl Iterator<Item = R> + 'a {
    all.chunks(MOST_AT_ONCE).flat_map(move |some| {
        let work = &work;
        thread::scope(|scope| {
            let start = |one| thread::Builder::new().spawn_scoped(scope, move || work(one));
            let threads: Vec<_> = some.iter().map(start).collect();
            let results = threads.into_iter().zip(some);
            let results = results.map(|(thread, one)| match thread {
                Ok(thread) => thread.join().unwrap_or_else(|panic| resume_unwind(panic)),
                // Some systems allow only a few.
                Err(_) => work(one),
            });
            results.collect::<Vec<R>>()
        })
    })
}

/// What a program writes. A thread of its own reads it and may stay behind: whatever the program has started in the
/// background can hold the other end for hours.
struct Reading {
    text: Arc<Mutex<Vec<u8>>>,
    end: Receiver<()>,
}

impl Reading {
    fn new(from: impl Read + Send + 'static, most: u64) -> io::Result<Self> {
        let text = Arc::new(Mutex::new(Vec::new()));
        let (sender, end) = mpsc::channel();
        let shared = Arc::clone(&text);
        thread::Builder::new().spawn(move || {
            // Dropped at the end, which is all that it says.
            let _sender: mpsc::Sender<()> = sender;
            let mut from = from.take(most);
            let mut part = vec![0; 1 << 16];
            while let Ok(len @ 1..) = from.read(&mut part) {
                let Ok(mut text) = shared.lock() else { return };
                text.extend_from_slice(&part[..len]);
            }
        })?;
        Ok(Self { text, end })
    }

    /// To be called when the program has ended. What it wrote is there then, and only has to be taken.
    fn finish(self) -> Vec<u8> {
        let _ = self.end.recv_timeout(Duration::from_secs(1));
        self.text
            .lock()
            .map(|mut text| mem::take(&mut *text))
            .unwrap_or_default()
    }
}

/// Stops a program and everything that it has started. Those would go on, because nobody tells them.
pub(crate) fn stop(child: &mut Child) {
    let numbers = family(child.id());
    let numbers = numbers.iter().map(|one| one.number.to_string());
    if cfg!(windows) {
        let mut all = Command::new("taskkill");
        all.args(["/T", "/F", "/PID", &child.id().to_string()]);
        let _ = all.output();
    } else {
        // The one of the shell, because not every system has it as a program.
        let mut all = Command::new("sh");
        all.args(["-c", "kill -KILL \"$@\"", "sh"]).args(numbers);
        let _ = all.output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// A running program.
struct Process {
    number: u32,
    parent: u32,
    /// In bytes.
    memory: u64,
}

/// A process and all that it has started. Nothing where the system doesn't say.
fn family(number: u32) -> Vec<Process> {
    let is_first = |one: &Process| one.number == number;
    let (mut found, mut others): (Vec<_>, Vec<_>) = processes().into_iter().partition(is_first);
    let mut at = 0;
    while let Some(parent) = found.get(at).map(|one| one.number) {
        let is_child = |one: &Process| one.parent == parent;
        let (mut children, rest) = others.into_iter().partition(is_child);
        found.append(&mut children);
        others = rest;
        at += 1;
    }
    found
}

#[cfg(target_os = "linux")]
fn processes() -> Vec<Process> {
    let folders = fs::read_dir("/proc").into_iter().flatten().flatten();
    let read = |folder: fs::DirEntry| {
        let number = folder.file_name().to_str()?.parse().ok()?;
        let text = fs::read_to_string(folder.path().join("status")).ok()?;
        let field = |name: &str| {
            let line = text.lines().find_map(|line| line.strip_prefix(name))?;
            line.split_whitespace().next()?.parse::<u64>().ok()
        };
        Some(Process {
            number,
            parent: field("PPid:")? as u32,
            memory: field("VmRSS:").unwrap_or(0) << 10,
        })
    };
    folders.filter_map(read).collect()
}

#[cfg(all(unix, not(target_os = "linux")))]
fn processes() -> Vec<Process> {
    let mut command = Command::new("ps");
    command.args(["-A", "-o", "pid=", "-o", "ppid=", "-o", "rss="]);
    let output = command.output().map(|output| output.stdout);
    let read = |line: &str| {
        let mut numbers = line.split_whitespace().map(|word| word.parse::<u64>().ok());
        let mut next = || numbers.next().flatten();
        Some(Process {
            number: next()? as u32,
            parent: next()? as u32,
            memory: next()? << 10,
        })
    };
    let text = String::from_utf8(output.unwrap_or_default());
    text.unwrap_or_default().lines().filter_map(read).collect()
}

#[cfg(not(unix))]
fn processes() -> Vec<Process> {
    Vec::new()
}

pub(crate) fn cannot_start(error: &io::Error) -> Problem {
    match error.kind() {
        io::ErrorKind::NotFound => Problem::NoGit,
        _ => Problem::Git(error.to_string()),
    }
}

/// The size of all files in a folder.
fn size_of(folder: &Path) -> u64 {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.metadata() {
            Ok(about) if about.is_dir() => size_of(&entry.path()),
            Ok(about) => about.len(),
            Err(_) => 0,
        })
        .sum()
}
