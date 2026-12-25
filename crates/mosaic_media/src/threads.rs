//! What threads need: a beginning, and messages from one to another. Those of the standard library do more, and would be a
//! third of what a short sound adds to a program.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{Builder, JoinHandle};
use std::time::{Duration, Instant};

/// Begins a thread, if the system allows one more. With a box, all of them share the same code.
pub(crate) fn begin(name: &str, run: Box<dyn FnOnce() + Send>) -> Option<JoinHandle<()>> {
    Builder::new().name(name.to_owned()).spawn(run).ok()
}

struct Inner<T> {
    messages: VecDeque<T>,
    senders: usize,
    has_receiver: bool,
}

struct Both<T> {
    inner: Mutex<Inner<T>>,
    news: Condvar,
}

impl<T> Both<T> {
    fn lock(&self) -> MutexGuard<'_, Inner<T>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) struct Sender<T>(Arc<Both<T>>);

pub(crate) struct Receiver<T>(Arc<Both<T>>);

/// Why there is no message.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Nothing {
    /// None has come so far.
    Yet,
    /// Nobody is left who could send one.
    Ever,
}

pub(crate) fn channel<T>() -> (Sender<T>, Receiver<T>) {
    let both = Arc::new(Both {
        inner: Mutex::new(Inner {
            messages: VecDeque::new(),
            senders: 1,
            has_receiver: true,
        }),
        news: Condvar::new(),
    });
    (Sender(Arc::clone(&both)), Receiver(both))
}

impl<T> Sender<T> {
    /// Sends a message, and says whether there is somebody who can get it.
    pub fn send(&self, message: T) -> bool {
        let mut inner = self.0.lock();
        if !inner.has_receiver {
            // The message may have a sender in it, which needs the lock when it goes.
            drop(inner);
            return false;
        }
        inner.messages.push_back(message);
        drop(inner);
        self.0.news.notify_one();
        true
    }
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        self.0.lock().senders += 1;
        Self(Arc::clone(&self.0))
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let mut inner = self.0.lock();
        inner.senders -= 1;
        let is_last = inner.senders == 0;
        drop(inner);
        if is_last {
            self.0.news.notify_one();
        }
    }
}

impl<T> Receiver<T> {
    /// The next message, for which it waits this long, or for ever.
    pub fn receive(&self, most: Option<Duration>) -> Result<T, Nothing> {
        let until = most.and_then(|most| Instant::now().checked_add(most));
        let mut inner = self.0.lock();
        loop {
            if let Some(message) = inner.messages.pop_front() {
                return Ok(message);
            }
            if inner.senders == 0 {
                return Err(Nothing::Ever);
            }
            let news = &self.0.news;
            inner = if let Some(until) = until {
                let rest = until.saturating_duration_since(Instant::now());
                if rest.is_zero() {
                    return Err(Nothing::Yet);
                }
                let waited = news.wait_timeout(inner, rest);
                waited.unwrap_or_else(PoisonError::into_inner).0
            } else {
                news.wait(inner).unwrap_or_else(PoisonError::into_inner)
            };
        }
    }
}

impl<T> Drop for Receiver<T> {
    fn drop(&mut self) {
        let mut inner = self.0.lock();
        inner.has_receiver = false;
        // They may have senders in them, which need the lock when they go.
        let messages = std::mem::take(&mut inner.messages);
        drop(inner);
        drop(messages);
    }
}

/// A queue with a fixed number of places from one thread to another, where neither ever waits or asks for memory.
struct Places<T> {
    /// Nobody ever finds one of them locked, because both only touch those that are theirs.
    places: Box<[Mutex<Option<T>>]>,
    /// How many were ever put in and taken out.
    put: AtomicUsize,
    taken: AtomicUsize,
}

pub(crate) struct Entrance<T>(Arc<Places<T>>);

pub(crate) struct Exit<T>(Arc<Places<T>>);

pub(crate) fn queue<T>(room: usize) -> (Entrance<T>, Exit<T>) {
    let places = Arc::new(Places {
        places: (0..room.next_power_of_two())
            .map(|_| Mutex::new(None))
            .collect(),
        put: AtomicUsize::new(0),
        taken: AtomicUsize::new(0),
    });
    (Entrance(Arc::clone(&places)), Exit(places))
}

impl<T> Places<T> {
    fn place(&self, at: usize) -> Option<MutexGuard<'_, Option<T>>> {
        self.places[at & (self.places.len() - 1)].try_lock().ok()
    }
}

impl<T> Entrance<T> {
    /// Puts something in, or gives it back if there is no room.
    pub fn put(&mut self, thing: T) -> Result<(), T> {
        let put = self.0.put.load(Ordering::Relaxed);
        if put.wrapping_sub(self.0.taken.load(Ordering::Acquire)) == self.0.places.len() {
            return Err(thing);
        }
        let Some(mut place) = self.0.place(put) else {
            return Err(thing);
        };
        *place = Some(thing);
        drop(place);
        self.0.put.store(put.wrapping_add(1), Ordering::Release);
        Ok(())
    }
}

impl<T> Exit<T> {
    pub fn take(&mut self) -> Option<T> {
        let taken = self.0.taken.load(Ordering::Relaxed);
        if taken == self.0.put.load(Ordering::Acquire) {
            return None;
        }
        let thing = self.0.place(taken)?.take();
        self.0.taken.store(taken.wrapping_add(1), Ordering::Release);
        thing
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    #[test]
    fn messages_arrive_in_order() {
        let (sender, receiver) = channel();
        let other = sender.clone();
        let threads = [(sender, 0), (other, 1)].map(|(sender, who)| {
            thread::spawn(move || {
                for i in 0..10_000 {
                    assert!(sender.send((who, i)));
                }
            })
        });
        let mut next = [0, 0];
        loop {
            match receiver.receive(None) {
                Ok((who, i)) => {
                    assert_eq!(i, next[who]);
                    next[who] += 1;
                }
                Err(nothing) => {
                    assert_eq!(nothing, Nothing::Ever);
                    break;
                }
            }
        }
        assert_eq!(next, [10_000; 2]);
        for thread in threads {
            thread.join().expect("no panic");
        }
    }

    #[test]
    fn nobody_waits_longer_than_said() {
        let (sender, receiver) = channel::<u8>();
        let start = Instant::now();
        assert_eq!(receiver.receive(Some(Duration::ZERO)), Err(Nothing::Yet));
        assert_eq!(
            receiver.receive(Some(Duration::from_millis(20))),
            Err(Nothing::Yet)
        );
        assert!(start.elapsed() >= Duration::from_millis(20));
        let late = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            sender.send(1);
        });
        assert_eq!(receiver.receive(Some(Duration::MAX)), Ok(1));
        assert_eq!(receiver.receive(Some(Duration::MAX)), Err(Nothing::Ever));
        late.join().expect("no panic");
    }

    #[test]
    fn what_nobody_gets_is_dropped() {
        // A message with a sender of its own channel, as the engine gets them.
        struct Message(
            #[expect(dead_code)] Sender<Message>,
            #[expect(dead_code)] Arc<()>,
        );
        let thing = Arc::new(());
        let (sender, receiver) = channel();
        assert!(sender.send(Message(sender.clone(), Arc::clone(&thing))));
        drop(receiver);
        assert_eq!(Arc::strong_count(&thing), 1);
        assert!(!sender.send(Message(sender.clone(), Arc::clone(&thing))));
        assert_eq!(Arc::strong_count(&thing), 1);
    }

    #[test]
    fn a_queue_has_room_for_so_many() {
        let (mut entrance, mut exit) = queue(3);
        assert_eq!(exit.take(), None);
        for i in 0..4 {
            assert_eq!(entrance.put(i), Ok(()));
        }
        assert_eq!(entrance.put(4), Err(4));
        assert_eq!(exit.take(), Some(0));
        assert_eq!(entrance.put(4), Ok(()));
        let writer = thread::spawn(move || {
            let mut next = 5;
            while next < 100_000 {
                match entrance.put(next) {
                    Ok(()) => next += 1,
                    Err(_) => thread::yield_now(),
                }
            }
        });
        let mut next = 1;
        while next < 100_000 {
            match exit.take() {
                Some(i) => {
                    assert_eq!(i, next);
                    next += 1;
                }
                None => thread::yield_now(),
            }
        }
        writer.join().expect("no panic");
        assert_eq!(exit.take(), None);
    }
}
