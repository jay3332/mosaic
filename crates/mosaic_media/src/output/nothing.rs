//! What stands in for a device while there is none, so that music goes on and is where it would be when one comes.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use super::{Device, Fill, Moment};

const RATE: u32 = 48000;

struct Nothing {
    /// The thread ends when this is dropped.
    _open: Sender<()>,
}

impl Device for Nothing {
    fn rate(&self) -> u32 {
        RATE
    }
}

pub(super) fn open(mut fill: Fill) -> Box<dyn Device> {
    let (open, closed) = channel();
    let run = move || {
        let start = Instant::now();
        let mut done = 0;
        let mut frames = vec![[0.0; 2]; 2048];
        while closed.recv_timeout(Duration::from_millis(50)) == Err(RecvTimeoutError::Timeout) {
            // After the computer has slept, nothing has to be caught up.
            let passed = start.elapsed().as_millis() as u64 * u64::from(RATE) / 1000;
            done = done.max(passed.saturating_sub(u64::from(RATE)));
            while done < passed {
                let count = frames.len().min((passed - done) as usize);
                fill(
                    &mut frames[..count],
                    Moment {
                        rate: RATE,
                        latency: 0,
                        can_wait: false,
                    },
                );
                done += count as u64;
            }
        }
    };
    // Without a thread, the time stands still, which does no harm.
    let _ = thread::Builder::new().name("silence".to_owned()).spawn(run);
    Box::new(Nothing { _open: open })
}
