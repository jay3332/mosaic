//! Many programs in many processes, for hours.
//!
//! A program can end the process that runs it, by taking all memory or in a build that ends at a panic. So each process gets some
//! hundred programs, and those of one that breaks off are looked at again in halves, until it is clear which one it was.

use std::collections::BTreeMap;
use std::process::{Command, Output};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::Options;

/// How often is told how far it is.
const PAUSE: Duration = Duration::from_secs(60);

struct Hunt<'o> {
    o: &'o Options,
    start: Instant,
    state: Mutex<State>,
}

struct State {
    next: u64,
    done: u64,
    /// How many programs there were when a new kind of finding came last.
    last_new: u64,
    told: Instant,
    /// How often each kind of finding came, and the first seed.
    kinds: BTreeMap<String, (u64, u64)>,
    /// What the processes complain about, after which nothing goes on.
    wrong: Option<String>,
}

/// Runs the programs with the seeds that `run` would take. Says whether all is well.
pub(super) fn hunt(o: &Options) -> Result<bool, String> {
    let now = Instant::now();
    let hunt = Hunt {
        o,
        start: now,
        state: Mutex::new(State {
            next: o.from,
            done: 0,
            last_new: 0,
            told: now,
            kinds: BTreeMap::new(),
            wrong: None,
        }),
    };
    std::thread::scope(|scope| {
        for _ in 0..o.jobs {
            scope.spawn(|| {
                while let Some((from, count)) = hunt.take() {
                    hunt.look(from, count);
                }
            });
        }
    });
    hunt.tell(&hunt.state());
    let state = hunt.state();
    if let Some(wrong) = &state.wrong {
        return Err(wrong.clone());
    }
    for (kind, (count, seed)) in &state.kinds {
        println!("{count} times, first with seed {seed}: {kind}");
    }
    Ok(state.kinds.is_empty())
}

impl Hunt<'_> {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next programs for a process.
    fn take(&self) -> Option<(u64, u64)> {
        let mut state = self.state();
        let left = (self.o.from + self.o.count).saturating_sub(state.next);
        if left == 0 || state.wrong.is_some() {
            return None;
        }
        let (from, count) = (state.next, left.min(self.o.chunk));
        state.next += count;
        Some((from, count))
    }

    fn look(&self, from: u64, count: u64) {
        match self.run(from, count) {
            Ok(output) if matches!(output.status.code(), Some(0 | 1)) => {
                self.found(count, findings(&String::from_utf8_lossy(&output.stdout)));
            }
            Ok(output) if output.status.code() == Some(2) => {
                let message = String::from_utf8_lossy(&output.stderr).into_owned();
                self.state().wrong = Some(message);
            }
            Ok(output) if count == 1 => {
                let said = String::from_utf8_lossy(&output.stderr);
                let why = said.lines().find(|line| !line.is_empty());
                let kind = format!("breaks off: {}", why.unwrap_or("nobody knows why"));
                self.found(1, vec![(kind, 1, from)]);
            }
            Ok(_) => {
                let half = count / 2;
                self.look(from, half);
                self.look(from + half, count - half);
            }
            Err(error) => self.state().wrong = Some(error.to_string()),
        }
    }

    fn run(&self, from: u64, count: u64) -> std::io::Result<Output> {
        let me = std::env::current_exe()?;
        let mut command = match self.o.memory {
            // Not every system has this limit.
            Some(gigabytes) => {
                let mut shell = Command::new("sh");
                let limit = "ulimit -v \"$0\" 2>/dev/null; exec \"$@\"";
                shell.args(["-c", limit, &(gigabytes * 1_000_000).to_string()]);
                shell.arg(me);
                shell
            }
            None => Command::new(me),
        };
        command.arg("run").args(&self.o.words[1..]);
        command.args(["--from", &from.to_string(), "--count", &count.to_string()]);
        command.args(&self.o.passed).output()
    }

    /// Counts programs and what was found in them. What is new is told at once.
    fn found(&self, count: u64, found: Vec<(String, u64, u64)>) {
        let mut state = self.state();
        state.done += count;
        for (kind, times, seed) in found {
            if let Some((all, first)) = state.kinds.get_mut(&kind) {
                *all += times;
                *first = seed.min(*first);
                continue;
            }
            println!("{seed}: {kind}");
            state.last_new = state.done;
            state.kinds.insert(kind, (times, seed));
        }
        if state.told.elapsed() > PAUSE {
            state.told = Instant::now();
            self.tell(&state);
        }
    }

    fn tell(&self, state: &State) {
        let time = self.start.elapsed();
        println!(
            "{} programs in {time:.0?}, {:.1} in a second, {} since the last new kind of finding",
            state.done,
            state.done as f64 / time.as_secs_f64(),
            state.done - state.last_new,
        );
    }
}

/// The kinds of findings that `run` lists, how often each came, and the first seed.
fn findings(shown: &str) -> Vec<(String, u64, u64)> {
    let found = shown.lines().filter_map(|line| {
        let (times, rest) = line.split_once(" times, first with seed ")?;
        let (seed, kind) = rest.split_once(": ")?;
        Some((kind.to_string(), times.parse().ok()?, seed.parse().ok()?))
    });
    found.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_are_read() {
        let shown = "3 programs in 1.0s\n2 times, first with seed 17: opt: prints: something\n    1 times, first\n";
        let found = findings(shown);
        assert_eq!(found, [("opt: prints: something".to_string(), 2, 17)]);
    }
}
