//! What the camera sees, and photos of it.
//!
//! A system gives brightness and color, and an [`Eye`] makes pictures of them on the thread or in the call that has them, but only while somebody sees them
//! or wants a photo. The device is open from [`Camera::start`] until [`Camera::stop`].

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
mod jpeg;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::deck::Ticket;
use crate::picture::Picture;
use crate::picture::convert::{Colors, Plane, Planes, turn};
use crate::threads;

/// Where the pictures come from.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub enum Lens {
    /// A camera of this computer or phone.
    #[default]
    System,
    /// None at all, for tests: gray with a white bar that goes to the right, in this size. It has two sides.
    Pattern(u32, u32),
    /// None at all, for tests: this is why.
    Nothing(Blind),
}

/// Why nothing can be seen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Blind {
    /// The person or the system has said no.
    Refused,
    /// This system can't.
    Unsupported,
    /// There is no camera, or it is gone.
    NotFound,
    /// Another program has it.
    Busy,
    /// Something else, in words of the system.
    Failed(String),
}

/// An open camera.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct View {
    /// How large its pictures are, as they are shown.
    pub size: (u32, u32),
    /// Whether it looks at the person.
    pub is_front: bool,
    /// Whether there is one that looks away from the person.
    pub has_back: bool,
    /// Whether there is one that looks at the person.
    pub has_front: bool,
}

/// What can happen to a camera.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sight {
    /// It sees something, or its pictures have another size now.
    Opened(View),
    /// It sees nothing, and won't.
    Failed(Blind),
    /// Nobody wants it any more.
    Closed,
}

/// A photo.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shot {
    /// A JPEG file.
    pub data: Vec<u8>,
    /// Pixels in a row, and how many rows there are.
    pub size: (u32, u32),
}

/// An answer to somebody who waits.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Seen {
    /// For [`Camera::news`].
    Sight(Sight),
    /// For [`Camera::shoot`]. Nothing if the camera was closed before.
    Shot(Option<Shot>),
}

/// What needs the activity on Android: asking the person, which waits for the answer on a thread that may, and by how many quarters the screen is turned.
#[cfg(target_os = "android")]
pub fn ask_for_camera_with(ask: fn() -> bool, turned: fn() -> u8) {
    android::ask_with(ask, turned);
}

type Tell = dyn Fn(Ticket, Seen) + Send + Sync;
type See = dyn Fn() + Send + Sync;

#[derive(Default)]
struct State {
    /// Whether it was closed, or has ended by itself.
    is_over: bool,
    is_seen: bool,
    news: VecDeque<Sight>,
    waits: Option<Ticket>,
    /// Who waits for a photo.
    shots: Vec<Ticket>,
    ready: Option<Picture>,
    /// Memory of pictures that nobody needs any more.
    spare: Vec<Vec<u32>>,
}

struct Shared {
    state: Mutex<State>,
    tell: Arc<Tell>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn say(&self, sight: Sight) {
        let mut state = self.lock();
        if state.is_over {
            return;
        }
        state.news.push_back(sight);
        self.hand_out(state);
    }

    fn hand_out(&self, mut state: MutexGuard<'_, State>) {
        if state.waits.is_some()
            && let Some(news) = state.news.pop_front()
            && let Some(ticket) = state.waits.take()
        {
            drop(state);
            (self.tell)(ticket, Seen::Sight(news));
        }
    }

    /// Nothing comes any more. Whoever waits hears that.
    fn end(&self) {
        let mut state = self.lock();
        state.is_over = true;
        state.ready = None;
        let shots = std::mem::take(&mut state.shots);
        drop(state);
        for ticket in shots {
            (self.tell)(ticket, Seen::Shot(None));
        }
    }
}

/// The camera of a program. One is open at most.
pub struct Camera {
    tell: Arc<Tell>,
    see: Arc<See>,
    is_seen: bool,
    now: Option<(i32, Arc<Shared>)>,
    /// That of the last one. A camera that is open can't be opened again.
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for Camera {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let number = self.now.as_ref().map(|(number, _)| number);
        f.debug_struct("Camera")
            .field("open", &number)
            .finish_non_exhaustive()
    }
}

impl Camera {
    /// `tell` answers to [`Self::news`] and [`Self::shoot`]. `see` hears that there is a new picture, and not again before [`Self::frame`] has taken it.
    /// Both are called on any thread.
    pub fn new(
        tell: impl Fn(Ticket, Seen) + Send + Sync + 'static,
        see: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            tell: Arc::new(tell),
            see: Arc::new(see),
            is_seen: false,
            now: None,
            thread: None,
        }
    }

    /// Opens a camera, after the one before is closed. It may have to ask the person first, and never waits.
    pub fn start(&mut self, number: i32, from: Lens, is_front: bool) {
        self.close();
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                is_seen: self.is_seen,
                ..State::default()
            }),
            tell: Arc::clone(&self.tell),
        });
        let mut eye = Eye {
            shared: Arc::clone(&shared),
            see: Arc::clone(&self.see),
            view: View::default(),
            pixels: Vec::new(),
            turned: Vec::new(),
        };
        let before = self.thread.take();
        let run = move || {
            if let Some(before) = before {
                let _ = before.join();
            }
            if eye.is_over() {
                return;
            }
            let why = match from {
                Lens::Nothing(why) => why,
                Lens::Pattern(width, height) => pattern(&mut eye, is_front, width, height),
                Lens::System => watch(&mut eye, is_front),
            };
            eye.shared.say(Sight::Failed(why));
            eye.shared.end();
        };
        self.thread = threads::begin("camera", Box::new(run));
        if self.thread.is_none() {
            shared.say(Sight::Failed(Blind::Failed("no thread".to_owned())));
            shared.end();
        }
        self.now = Some((number, shared));
    }

    /// Closes the one with this number.
    pub fn stop(&mut self, number: i32) {
        if self.of(number).is_some() {
            self.close();
        }
    }

    fn close(&mut self) {
        if let Some((_, shared)) = self.now.take() {
            shared.end();
            let waits = shared.lock().waits.take();
            if let Some(ticket) = waits {
                (self.tell)(ticket, Seen::Sight(Sight::Closed));
            }
        }
    }

    fn of(&self, number: i32) -> Option<&Arc<Shared>> {
        let (own, shared) = self.now.as_ref()?;
        (*own == number).then_some(shared)
    }

    /// Answers with what happens next, at once if there is something.
    pub fn news(&self, number: i32, ticket: Ticket) {
        let Some(shared) = self.of(number) else {
            return (self.tell)(ticket, Seen::Sight(Sight::Closed));
        };
        let mut state = shared.lock();
        state.waits = Some(ticket);
        shared.hand_out(state);
    }

    /// Answers with a photo of the next picture.
    pub fn shoot(&self, number: i32, ticket: Ticket) {
        if let Some(shared) = self.of(number) {
            let mut state = shared.lock();
            if !state.is_over {
                return state.shots.push(ticket);
            }
        }
        (self.tell)(ticket, Seen::Shot(None));
    }

    /// Whether somebody sees the pictures. While nobody does, none are made.
    pub fn show(&mut self, is_seen: bool) {
        self.is_seen = is_seen;
        if let Some((_, shared)) = &self.now {
            shared.lock().is_seen = is_seen;
        }
    }

    /// The newest picture, if there is one since the last call. `spare` is the memory of one that nobody needs any more, or nothing.
    pub fn frame(&self, spare: Option<Vec<u32>>) -> Option<Picture> {
        let (_, shared) = self.now.as_ref()?;
        let mut state = shared.lock();
        if state.spare.len() < 2 {
            state.spare.extend(spare);
        }
        state.ready.take()
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.close();
    }
}

/// What a system shows its pictures to.
struct Eye {
    shared: Arc<Shared>,
    see: Arc<See>,
    view: View,
    pixels: Vec<u32>,
    turned: Vec<u32>,
}

impl Eye {
    /// Whether nobody wants it any more.
    fn is_over(&self) -> bool {
        self.shared.lock().is_over
    }

    /// Notes which cameras there are, and which one this is.
    fn begins(&mut self, view: View) {
        self.view = View {
            size: (0, 0),
            ..view
        };
    }

    /// Takes a picture that has to be turned to the right by so many quarters.
    fn look(&mut self, planes: &Planes<'_>, quarters: u8) {
        let size = match quarters % 2 {
            0 => (planes.width as u32, planes.height as u32),
            _ => (planes.height as u32, planes.width as u32),
        };
        if self.view.size != size {
            self.view.size = size;
            self.shared.say(Sight::Opened(self.view));
        }
        let mut state = self.shared.lock();
        if state.is_over || !state.is_seen && state.shots.is_empty() {
            return;
        }
        drop(state);
        if !planes.write(&mut self.pixels) {
            return;
        }
        let size = (planes.width, planes.height);
        turn(&mut self.pixels, size, quarters, false, &mut self.turned);
        let (width, height) = self.view.size;
        let mut picture = Picture {
            width,
            height,
            pixels: std::mem::take(&mut self.pixels),
        };
        state = self.shared.lock();
        let shots = std::mem::take(&mut state.shots);
        drop(state);
        if !shots.is_empty() {
            let shot = Shot {
                data: jpeg::encode(&picture),
                size: self.view.size,
            };
            for ticket in shots {
                (self.shared.tell)(ticket, Seen::Shot(Some(shot.clone())));
            }
        }
        if self.view.is_front {
            // As in a mirror.
            (picture.pixels.chunks_mut(width as usize)).for_each(<[u32]>::reverse);
        }
        state = self.shared.lock();
        if state.is_over || !state.is_seen {
            self.pixels = picture.pixels;
            return;
        }
        let old = state.ready.replace(picture);
        let was_taken = old.is_none();
        self.pixels = match old {
            Some(old) => old.pixels,
            None => state.spare.pop().unwrap_or_default(),
        };
        drop(state);
        if was_taken {
            (self.see)();
        }
    }
}

/// A picture that moves, until nobody wants it any more. The size is even.
fn pattern(eye: &mut Eye, is_front: bool, width: u32, height: u32) -> Blind {
    eye.begins(View {
        is_front,
        has_back: true,
        has_front: true,
        ..View::default()
    });
    let (width, height) = (width as usize, height as usize);
    let half = vec![128; (width / 2) * (height / 2)];
    let mut light = vec![0; width * height];
    for turn in 0.. {
        if eye.is_over() {
            break;
        }
        let bar = turn * 8 % width;
        for row in light.chunks_mut(width) {
            row.fill(128);
            row[bar..width.min(bar + 8)].fill(255);
        }
        let part = |bytes, row| Plane {
            bytes,
            row,
            step: 1,
        };
        let planes = Planes {
            width,
            height,
            y: part(&light, width),
            u: part(&half, width / 2),
            v: part(&half, width / 2),
            colors: Colors {
                is_full: true,
                ..Colors::default()
            },
        };
        eye.look(&planes, 0);
        std::thread::sleep(Duration::from_millis(33));
    }
    Blind::NotFound
}

/// Shows what a camera of the system sees, after asking for it where that is necessary. It comes back when nobody wants that any more, or says why there is
/// nothing.
fn watch(eye: &mut Eye, is_front: bool) -> Blind {
    #[cfg(target_os = "linux")]
    return linux::watch(eye, is_front);
    #[cfg(windows)]
    return windows::watch(eye, is_front);
    #[cfg(target_vendor = "apple")]
    return apple::watch(eye, is_front);
    #[cfg(target_os = "android")]
    return android::watch(eye, is_front);
    #[allow(unreachable_code)]
    {
        let _ = (eye, is_front);
        Blind::Unsupported
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    /// A camera, its answers, and its pictures.
    fn camera() -> (Camera, Receiver<(Ticket, Seen)>, Receiver<()>) {
        let ((tell, told), (see, seen)) = (channel(), channel());
        let camera = Camera::new(
            move |ticket, what| {
                let _ = tell.send((ticket, what));
            },
            move || {
                let _ = see.send(());
            },
        );
        (camera, told, seen)
    }

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn it_opens_shows_and_closes() {
        let (mut camera, told, seen) = camera();
        camera.start(1, Lens::Pattern(64, 32), false);
        camera.news(1, 10);
        let view = View {
            size: (64, 32),
            is_front: false,
            has_back: true,
            has_front: true,
        };
        let opened = Seen::Sight(Sight::Opened(view));
        assert_eq!(told.recv_timeout(LONG), Ok((10, opened)));
        // Nobody sees it, so nothing is made.
        assert!(seen.recv_timeout(Duration::from_millis(100)).is_err());
        camera.show(true);
        seen.recv_timeout(LONG).expect("a picture");
        let first = camera.frame(None).expect("it is there");
        assert_eq!((first.width, first.height), (64, 32));
        seen.recv_timeout(LONG).expect("another one");
        assert_ne!(camera.frame(Some(first.pixels.clone())), Some(first));
        camera.news(1, 11);
        camera.stop(1);
        let closed = Seen::Sight(Sight::Closed);
        assert_eq!(told.recv_timeout(LONG), Ok((11, closed.clone())));
        camera.news(1, 12);
        assert_eq!(told.recv_timeout(LONG), Ok((12, closed)));
        assert_eq!(camera.frame(None), None);
    }

    #[test]
    fn photos_are_files() {
        let (mut camera, told, _seen) = camera();
        camera.shoot(1, 1);
        assert_eq!(told.recv_timeout(LONG), Ok((1, Seen::Shot(None))));
        camera.start(2, Lens::Pattern(64, 32), true);
        // Also without anybody who sees it.
        camera.shoot(2, 2);
        let Ok((2, Seen::Shot(Some(shot)))) = told.recv_timeout(LONG) else {
            panic!("no photo");
        };
        assert_eq!(shot.size, (64, 32));
        let read = mosaic_image::decode(&shot.data, mosaic_image::Options::default());
        let read = read.expect("a JPEG file");
        assert_eq!((read.width, read.height), shot.size);
        camera.stop(2);
        camera.shoot(2, 3);
        assert_eq!(told.recv_timeout(LONG), Ok((3, Seen::Shot(None))));
    }

    #[test]
    fn the_front_is_a_mirror() {
        let (tell, told) = channel();
        let mut eye = Eye {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    is_seen: true,
                    ..State::default()
                }),
                tell: Arc::new(move |_, seen| tell.send(seen).unwrap()),
            }),
            see: Arc::new(|| {}),
            view: View::default(),
            pixels: Vec::new(),
            turned: Vec::new(),
        };
        let gray = [128; 1];
        let part = |bytes| Plane {
            bytes,
            row: 2,
            step: 1,
        };
        let mut seen = |is_front, quarters, shots: &[Ticket]| {
            eye.shared.lock().shots.extend(shots);
            eye.begins(View {
                is_front,
                ..View::default()
            });
            let planes = Planes {
                width: 2,
                height: 2,
                y: part(&[0, 50, 100, 150]),
                u: part(&gray),
                v: part(&gray),
                colors: Colors {
                    is_full: true,
                    ..Colors::default()
                },
            };
            eye.look(&planes, quarters);
            let ready = eye.shared.lock().ready.take().expect("a picture");
            ready.pixels.iter().map(|x| x & 255).collect::<Vec<u32>>()
        };
        assert_eq!(seen(false, 0, &[]), [0, 50, 100, 150]);
        assert_eq!(seen(true, 0, &[]), [50, 0, 150, 100]);
        assert_eq!(seen(false, 1, &[]), [100, 0, 150, 50]);
        assert_eq!(seen(true, 1, &[]), [0, 100, 50, 150]);
        // A photo isn't one.
        assert_eq!(seen(true, 0, &[1]), [50, 0, 150, 100]);
        let Ok(Seen::Shot(Some(shot))) = told.recv() else {
            panic!("no photo");
        };
        let read = mosaic_image::decode(&shot.data, mosaic_image::Options::default());
        let read = read.expect("a JPEG file");
        assert!(read.data[0] < 20 && read.data[4] > 30, "{:?}", read.data);
    }

    #[test]
    fn why_there_is_nothing() {
        let (mut camera, told, _seen) = camera();
        camera.start(1, Lens::Nothing(Blind::Refused), false);
        camera.news(1, 1);
        let refused = Seen::Sight(Sight::Failed(Blind::Refused));
        assert_eq!(told.recv_timeout(LONG), Ok((1, refused)));
        camera.start(2, Lens::Pattern(16, 16), false);
        camera.news(2, 2);
        let answer = told.recv_timeout(LONG);
        assert!(matches!(answer, Ok((2, Seen::Sight(Sight::Opened(_))))));
    }
}
