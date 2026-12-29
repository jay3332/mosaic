//! What the thread of the program and those of a connection both use.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::{Data, News, Tell};

/// How many bytes are read before the program asks for them. When it doesn't, the server has to wait.
const AHEAD: usize = 1 << 20;

pub(crate) struct Shared {
    tell: Tell,
    state: Mutex<State>,
    /// Something is there to be sent, there is room for more, or it closes.
    #[cfg_attr(unix, allow(dead_code))]
    pub changed: Condvar,
}

#[derive(Default)]
pub(crate) struct State {
    /// What is to be sent, with the keys of their answers.
    pub out: VecDeque<(u64, Data)>,
    /// Nobody needs the connection any more.
    pub is_closing: bool,
    /// What has come, and nobody has asked for yet.
    news: VecDeque<News>,
    size: usize,
    /// Somebody waits for the next one.
    asked: Option<u64>,
}

impl State {
    pub fn has_room(&self) -> bool {
        self.size < AHEAD
    }
}

fn size(news: &News) -> usize {
    // Also many empty ones take room.
    size_of::<News>()
        + match news {
            News::Text(text) => text.len(),
            News::Bytes(bytes) => bytes.len(),
            _ => 0,
        }
}

impl Shared {
    pub fn new(tell: Tell) -> Arc<Self> {
        Arc::new(Self {
            tell,
            state: Mutex::default(),
            changed: Condvar::new(),
        })
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn answer(&self, key: u64, news: News) {
        (self.tell)(key, news);
    }

    /// The program wants the next message.
    pub fn ask(&self, key: u64) {
        let mut state = self.state();
        let Some(news) = state.news.pop_front() else {
            state.asked = Some(key);
            return;
        };
        state.size -= size(&news);
        drop(state);
        self.answer(key, news);
    }

    /// Something has come.
    pub fn arrived(&self, news: News) {
        let mut state = self.state();
        match state.asked.take() {
            Some(key) => {
                drop(state);
                self.answer(key, news);
            }
            None => {
                state.size += size(&news);
                state.news.push_back(news);
            }
        }
    }
}

/// How many connections still have to say that they close.
static LEAVING: Mutex<usize> = Mutex::new(0);
static LEFT: Condvar = Condvar::new();

fn leaving() -> MutexGuard<'static, usize> {
    LEAVING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Exists while a connection hasn't told the server that it closes.
pub(crate) struct Leaving(());

impl Leaving {
    pub fn new() -> Self {
        *leaving() += 1;
        Self(())
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        *leaving() -= 1;
        LEFT.notify_all();
    }
}

/// Waits until the servers of all connections that were closed know it, but not long: for the end of a program.
pub fn finish() {
    let end = Instant::now() + Duration::from_millis(500);
    let mut count = leaving();
    while *count > 0 {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        let waited = LEFT.wait_timeout(count, left);
        count = waited.unwrap_or_else(PoisonError::into_inner).0;
    }
}
