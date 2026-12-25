//! Messages as lines, over standard input and output.

use std::collections::BTreeSet;
use std::io::{self, BufRead, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use mosaic_base::json::Json;

use crate::LONGEST;
use crate::project::Project;
use crate::protocol::{self, Era, Message, Problem, Request, acknowledged, answer, ended, refusal};
use crate::server::{Job, Step, lock, start_worker, step};

/// Serves a client until its input ends, and does what it has asked for until then.
pub fn serve(
    mut input: impl BufRead,
    output: impl Write + Send,
    project: Project,
) -> io::Result<()> {
    let client = Client {
        output: Mutex::new(output),
        open: Mutex::new(BTreeSet::new()),
        is_gone: AtomicBool::new(false),
    };
    thread::scope(|scope| {
        let jobs = start_worker(scope, project)?;
        let mut has_begun = false;
        let mut line = Vec::new();
        while !client.is_gone.load(Ordering::Relaxed) {
            line.clear();
            match read_line(&mut input, &mut line)? {
                Line::End => break,
                Line::TooLong => {
                    let message = format!("a message can have {LONGEST} bytes at most");
                    client.refuse(&Json::Null, &Problem::new(Problem::NOT_A_REQUEST, message));
                }
                Line::Complete if line.trim_ascii().is_empty() => {}
                Line::Complete => match protocol::read(&line) {
                    Ok(Message::Request(request)) => {
                        if let Some(job) = client.start(request, &mut has_begun) {
                            // It only fails when the worker is gone, and then so is this program.
                            let _ = jobs.send(job);
                        }
                    }
                    Ok(Message::Notification { method, params }) => {
                        if method == "notifications/cancelled"
                            && let Some(id) = params.get("requestId")
                        {
                            client.close(id);
                        }
                    }
                    Ok(Message::Answer) => {}
                    Err((id, problem)) => client.refuse(&id, &problem),
                },
            }
        }
        Ok::<(), io::Error>(())
    })?;
    client.say_goodbye();
    Ok(())
}

/// The other end.
struct Client<W> {
    output: Mutex<W>,
    /// The requests without an answer yet, as they are written. One that is canceled isn't here any more.
    open: Mutex<BTreeSet<String>>,
    /// Whether nobody reads the output any more.
    is_gone: AtomicBool,
}

impl<W: Write + Send> Client<W> {
    /// Answers a request, or says what has to be done for it.
    fn start(&self, request: Request, has_begun: &mut bool) -> Option<Job<'_>> {
        let is_old = request.version().is_none()
            && (*has_begun || ["initialize", "ping"].contains(&request.method.as_str()));
        let era = if is_old { Era::Legacy } else { Era::Modern };
        if era == Era::Modern
            && let Err(problem) = request.check_meta()
        {
            self.refuse(&request.id, &problem);
            return None;
        }
        if !lock(&self.open).insert(request.id.to_string()) {
            let message = "another request with this `id` has no answer yet";
            self.refuse(&request.id, &Problem::new(Problem::NOT_A_REQUEST, message));
            return None;
        }
        *has_begun |= is_old && request.method == "initialize";
        let id = request.id.clone();
        match step(&request, era) {
            Step::Done(result) => {
                self.finish(&id, era, result);
                None
            }
            Step::Call(call) => Some(Job {
                id: id.to_string(),
                call,
                is_wanted: Box::new({
                    let id = id.to_string();
                    move || lock(&self.open).contains(&id)
                }),
                done: Box::new(move |result| self.finish(&id, era, Ok(result))),
            }),
            Step::Listen => {
                self.write(&acknowledged(&id));
                None
            }
        }
    }

    /// Writes an answer, unless nobody wants it any more.
    fn finish(&self, id: &Json, era: Era, result: Result<Json, Problem>) {
        if self.close(id) {
            match result {
                Ok(result) => self.write(&answer(id, era, result)),
                Err(problem) => self.refuse(id, &problem),
            }
        }
    }

    /// Forgets a request, and gives whether it was open.
    fn close(&self, id: &Json) -> bool {
        lock(&self.open).remove(&id.to_string())
    }

    fn refuse(&self, id: &Json, problem: &Problem) {
        self.write(&refusal(id, problem));
    }

    fn write(&self, message: &Json) {
        let mut output = lock(&self.output);
        let result = writeln!(output, "{message}").and_then(|()| output.flush());
        if result.is_err() {
            self.is_gone.store(true, Ordering::Relaxed);
        }
    }

    /// Ends what is still open: those who wait for changes learn that there won't be any.
    fn say_goodbye(&self) {
        let open = std::mem::take(&mut *lock(&self.open));
        for id in open {
            let id = Json::parse(&id).unwrap_or_default();
            self.write(&answer(&id, Era::Modern, ended(&id)));
        }
    }
}

/// What was read.
#[derive(PartialEq, Eq, Debug)]
enum Line {
    /// A line, or what is there at the end of the input.
    Complete,
    /// It was left out.
    TooLong,
    /// There is nothing more.
    End,
}

/// Reads a line without keeping more of it than a message may have.
fn read_line(input: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<Line> {
    let mut length = 0;
    loop {
        let part = match input.fill_buf() {
            Ok(part) => part,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        let end = part.iter().position(|byte| *byte == b'\n');
        let new = &part[..end.unwrap_or(part.len())];
        let is_last = end.is_some() || part.is_empty();
        length += new.len();
        if length <= LONGEST {
            line.extend_from_slice(new);
        }
        let used = new.len() + usize::from(end.is_some());
        input.consume(used);
        if is_last {
            return Ok(match length {
                0 if end.is_none() => Line::End,
                _ if length > LONGEST => Line::TooLong,
                _ => Line::Complete,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines() {
        let long = "x".repeat(LONGEST + 1);
        let text = format!("one\r\n\n{long}\n{}\nend", "y".repeat(LONGEST));
        let mut input = io::BufReader::with_capacity(1000, text.as_bytes());
        let mut next = || {
            let mut line = Vec::new();
            let kind = read_line(&mut input, &mut line).unwrap();
            (kind, line.len())
        };
        assert_eq!(next(), (Line::Complete, 4));
        assert_eq!(next(), (Line::Complete, 0));
        assert_eq!(next().0, Line::TooLong);
        assert_eq!(next(), (Line::Complete, LONGEST));
        assert_eq!(next(), (Line::Complete, 3));
        assert_eq!(next(), (Line::End, 0));
    }
}
