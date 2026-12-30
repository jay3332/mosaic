//! A device that somebody uses: the program runs on a board that is only played, and this has its display, its clock, its finger and its keys.
//!
//! The program is a process of its own. So one that never rests, or that stops, takes nothing with it.

use std::io::{BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use super::{Placed, Played, Seen, Step, said_by};
use crate::answer::Failure;
use crate::files::describe;

/// How many touches can wait for a program that is busy. Later ones are lost, as they are on a board.
const WAITING: usize = 256;

/// What the program has said.
#[derive(Default)]
struct Heard {
    display: Vec<u16>,
    /// Something was painted since somebody has asked.
    is_new: bool,
    /// The time in ms until which it waits for a step. Nothing while it is busy.
    waits_until: Option<u32>,
    /// Why it has ended.
    end: Option<Failure>,
}

/// A program that runs on a played board, until this is dropped.
pub struct Playing {
    child: Child,
    input: ChildStdin,
    heard: Arc<Mutex<Heard>>,
    steps: Vec<Step>,
    width: u32,
    height: u32,
}

fn lock(heard: &Mutex<Heard>) -> MutexGuard<'_, Heard> {
    heard.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Played {
    /// Starts it on a display of this size. `ring` is called on another thread whenever it has painted, waits, or has ended.
    ///
    /// # Errors
    /// When the system can't start it.
    pub fn start(
        &self,
        width: u32,
        height: u32,
        ring: impl Fn() + Send + 'static,
    ) -> Result<Playing, Failure> {
        let failed = |error: std::io::Error| {
            Failure::tool(format!("the device can't be played: {}", describe(&error)))
        };
        let mut command = Command::new(&self.program);
        command.args([&width.to_string(), &height.to_string(), "live"]);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(failed)?;
        let (Some(input), Some(output), Some(mut errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            unreachable!("all three are pipes");
        };
        let heard = Arc::new(Mutex::new(Heard {
            display: vec![0; width as usize * height as usize],
            ..Heard::default()
        }));
        let here = heard.clone();
        let listen = move || {
            let display = lock(&here).display.clone();
            let _ = listen(
                BufReader::new(output),
                display,
                width as usize,
                &here,
                &ring,
            );
            // It has ended, or says something that nobody understands.
            let mut said = String::new();
            let _ = errors.read_to_string(&mut said);
            let mut heard = lock(&here);
            heard.waits_until = None;
            heard.end = Some(said_by(&said, "it ended by itself"));
            drop(heard);
            ring();
        };
        let thread = thread::Builder::new().name("device".into()).spawn(listen);
        if let Err(error) = thread {
            let _ = child.kill();
            let _ = child.wait();
            return Err(failed(error));
        }
        Ok(Playing {
            child,
            input,
            heard,
            steps: Vec::new(),
            width,
            height,
        })
    }
}

/// Follows what `device/computer/board.c` writes, until it ends.
fn listen(
    mut output: impl Read,
    mut display: Vec<u16>,
    width: usize,
    heard: &Mutex<Heard>,
    ring: &impl Fn(),
) -> std::io::Result<()> {
    let mut is_painted = false;
    loop {
        let mut start = [0; 1];
        output.read_exact(&mut start)?;
        if start == *b"W" {
            let mut until = [0; 4];
            output.read_exact(&mut until)?;
            let mut heard = lock(heard);
            if std::mem::take(&mut is_painted) {
                heard.display.copy_from_slice(&display);
                heard.is_new = true;
            }
            heard.waits_until = Some(u32::from_le_bytes(until));
            drop(heard);
            ring();
            continue;
        }
        let mut place = [0; 8];
        output.read_exact(&mut place)?;
        let [x, y, wide, high] = std::array::from_fn(|i| {
            usize::from(u16::from_le_bytes([place[2 * i], place[2 * i + 1]]))
        });
        let mut pixels = vec![0; wide * high * 2];
        output.read_exact(&mut pixels)?;
        for (row, pixels) in pixels.chunks_exact((wide * 2).max(1)).enumerate() {
            let at = (y + row) * width + x;
            let Some(line) = display.get_mut(at..at + wide) else {
                return Ok(());
            };
            for (pixel, bytes) in line.iter_mut().zip(pixels.as_chunks::<2>().0) {
                *pixel = u16::from_le_bytes([bytes[0], bytes[1]]);
            }
        }
        is_painted = true;
    }
}

impl Playing {
    /// Pixels from side to side, and from top to bottom.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Somebody touches the display or a key. [`Self::pass`] tells the program. Waiting and looking aren't for this.
    pub fn touch(&mut self, step: Step) {
        // Where a finger was on its way doesn't matter to a program that was busy meanwhile.
        if let (Step::Move(..), Some(last @ Step::Move(..))) = (step, self.steps.last_mut()) {
            *last = step;
        } else if self.steps.len() < WAITING {
            self.steps.push(step);
        }
    }

    /// Tells the program what time it is, in ms since its start, and what was touched, if it waits for that. Gives the time at which this has to be
    /// called again, if nothing rings before.
    pub fn pass(&mut self, now: u32) -> Option<u32> {
        let mut heard = lock(&self.heard);
        let until = heard.waits_until?;
        if self.steps.is_empty() && now < until {
            // The largest one stands for no time at all.
            return (until != u32::MAX).then_some(until);
        }
        heard.waits_until = None;
        drop(heard);
        let mut text = format!("at:{now}\n");
        for step in self.steps.drain(..) {
            if let Some(step) = step.argument() {
                text.push_str(&step);
                text.push('\n');
            }
        }
        // If it has ended, the other thread says so.
        let _ = self.input.write_all(text.as_bytes());
        let _ = self.input.flush();
        None
    }

    /// Whether something was painted since the last call.
    pub fn is_changed(&mut self) -> bool {
        std::mem::take(&mut lock(&self.heard).is_new)
    }

    /// Whether the program has nothing to do until somebody touches something, or until some time.
    pub fn is_resting(&self) -> bool {
        self.steps.is_empty() && lock(&self.heard).waits_until.is_some()
    }

    /// Why the program has ended, once.
    pub fn end(&mut self) -> Option<Failure> {
        lock(&self.heard).end.take()
    }

    /// What is on the display, without the places of the views.
    pub fn seen(&self) -> Seen {
        Seen {
            width: self.width,
            height: self.height,
            display: lock(&self.heard).display.clone(),
            views: Vec::<Placed>::new(),
        }
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
