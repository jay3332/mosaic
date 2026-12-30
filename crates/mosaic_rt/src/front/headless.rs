//! Running without a display, for tests and pictures of programs. The clock only goes on when it is told to, and everything else that differs
//! from run to run is fixed too.
//!
//! | Variable | |
//! | --- | --- |
//! | `MOSAIC_PICTURE` | writes the first window as a PNG file, once nothing moves any more |
//! | `MOSAIC_SCRIPT` | reads what a user does from this file, or from the standard input if it is `-`: see `script.rs` |
//! | `MOSAIC_SOUND` | writes what the program plays as a WAV file. The time of the script passes for it too. Without it, nothing is played |
//! | `MOSAIC_CAMERA` | what the camera sees is a pattern that moves, in this size, `640x480`. Without it, it is gray |
//! | `MOSAIC_SIZE` | the size of the window, `800x600`, with `@2` for two pixels in each px |
//! | `MOSAIC_DARK` | `1` for a dark window |
//! | `MOSAIC_RENDERER` | `gpu` paints with the graphics processor, and ends the program if there is none |
//! | `MOSAIC_DATA` | the folder for files and storage. Without it they are gone when the program ends |

use std::ffi::c_int;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use mosaic_scene::{Input, Key, NamedKey, Size};

use super::surface::Surface;
use super::var;
use crate::ops::{self, Answer, Scheduled, Sharing};
use crate::runtime::{at_work, with};
use crate::services::clock::Fake;
use crate::services::later::Planned;
use crate::services::{self, Wish};
use crate::turns::{self, Appearance};

/// What the variables ask for.
pub(super) struct Wanted {
    picture: Option<PathBuf>,
    script: Option<String>,
    size: Option<(Size, f32)>,
    dark: bool,
}

pub(super) fn wanted() -> Option<Wanted> {
    let (picture, script) = (var("MOSAIC_PICTURE"), var("MOSAIC_SCRIPT"));
    if picture.is_none() && script.is_none() {
        return None;
    }
    Some(Wanted {
        picture: picture.map(PathBuf::from),
        script,
        size: var("MOSAIC_SIZE").as_deref().and_then(size_of),
        dark: var("MOSAIC_DARK").as_deref() == Some("1"),
    })
}

/// Reads `800x600@2`.
pub(super) fn size_of(text: &str) -> Option<(Size, f32)> {
    let (size, scale) = text.split_once('@').unwrap_or((text, "1"));
    let (width, height) = size.split_once('x')?;
    let size = Size::new(width.parse().ok()?, height.parse().ok()?);
    let is_good = |x: f32| (1.0..=16_384.0).contains(&x);
    let scale = scale.parse().ok()?;
    (is_good(size.width) && is_good(size.height) && (0.1..=8.0).contains(&scale))
        .then_some((size, scale))
}

/// A window that nobody sees.
pub(super) struct Headless {
    pub now: f64,
    pub appearance: Appearance,
    pub clipboard: String,
    /// The picture on the clipboard, when there is no text.
    pub picture: Option<Vec<u8>>,
    /// What the front did for the program, as lines.
    pub done: Vec<String>,
    /// What the user chooses the next time that the program asks for files.
    pub files: Vec<PathBuf>,
    /// When the window wants its next frame.
    next: Option<f64>,
    is_closed: bool,
    surface: Surface,
    #[cfg(feature = "gpu")]
    gpu: Option<mosaic_gpu::Gpu>,
}

/// ms from one frame to the next.
const FRAME: f64 = 16.0;

/// ms of sound that pass at once.
const SOUND: f64 = 20.0;

/// Real time that pictures and answers of other threads may take.
const PATIENCE: Duration = Duration::from_secs(20);

/// Real time to see that somebody else has changed a file. Mostly nobody does.
const LOOK: Duration = Duration::from_secs(1);

fn resize((size, scale): (Size, f32)) -> Input {
    Input::Resize {
        size,
        scale,
        insets: [0.0; 4],
    }
}

impl Headless {
    pub fn open(size: Option<(Size, f32)>, dark: bool) -> Self {
        with(|rt| {
            rt.fake = Some(Fake::NEW);
            rt.language = "en-US".to_owned();
        });
        let appearance = Appearance {
            dark,
            right_to_left: turns::is_rtl(),
            ..Appearance::default()
        };
        let window = turns::app_windows(with(|rt| rt.app)).first();
        let or = |x: f64, usual: f32| if x > 0.0 { x as f32 } else { usual };
        let size = size.unwrap_or_else(|| {
            let (width, height) = window.map_or((0.0, 0.0), |w| (w.width, w.height));
            (Size::new(or(width, 800.0), or(height, 600.0)), 1.0)
        });
        turns::open(super::new_scene(), resize(size), appearance);
        super::places::show();
        let mut this = Self {
            now: 0.0,
            appearance,
            clipboard: String::new(),
            picture: None,
            done: Vec::new(),
            files: Vec::new(),
            next: Some(0.0),
            is_closed: false,
            surface: Surface::new(),
            #[cfg(feature = "gpu")]
            gpu: (var("MOSAIC_RENDERER").as_deref() == Some("gpu")).then(|| {
                mosaic_gpu::Gpu::offscreen()
                    .unwrap_or_else(|why| crate::stop::stop("test.no_gpu", &why))
            }),
        };
        this.wishes();
        this
    }

    /// Something happened to the window.
    pub fn input(&mut self, input: Input) -> bool {
        let used = turns::input(0, input);
        self.settle();
        used
    }

    /// Somebody wants to see this place. False if the program has none like it.
    pub fn open_place(&mut self, place: &str) -> bool {
        let is_place = turns::arrive(0, place);
        self.settle();
        is_place
    }

    /// Somebody goes back with the button of a phone: first that closes what Escape closes. False if nothing was open, and there is no place before.
    pub fn step_back(&mut self) -> bool {
        let time = self.now;
        let key = Key {
            named: NamedKey::Escape,
            ..Key::default()
        };
        let used = self.input(Input::Key { time, key });
        let is_done = used || turns::step_back(0, false);
        self.settle();
        is_done
    }

    /// Somebody wants to close the window.
    pub fn close(&mut self) {
        if turns::may_close(0, false) {
            self.done.push("the window closes".to_owned());
            self.is_closed = true;
        } else {
            self.settle();
        }
    }

    pub fn resize(&mut self, size: (Size, f32)) {
        self.input(resize(size));
    }

    pub fn change_appearance(&mut self, change: impl FnOnce(&mut Appearance)) {
        change(&mut self.appearance);
        turns::appearance(self.appearance);
        self.settle();
    }

    /// Makes frames until nothing happens without time. Afterwards the picture is up to date.
    pub fn settle(&mut self) {
        let mut turns = turns::Turns::new();
        let mut rounds = 0;
        loop {
            self.wishes();
            if self.is_closed {
                return;
            }
            self.frame();
            self.wishes();
            let has_answers = ops::has_arrivals();
            turns::arrivals();
            let goes_on = self.next.is_some_and(|next| next <= self.now);
            if !turns.have_passed() && !has_answers && !goes_on {
                return;
            }
            // A `clock.frame()` or an animation needs time, but an answer may lead to the next question at once.
            rounds = if has_answers { 0 } else { rounds + 1 };
            if goes_on && rounds > 1 {
                return;
            }
        }
    }

    fn frame(&mut self) {
        let frame = turns::frame(0, self.now);
        self.next = frame.next;
        at_work(0, |scene| {
            let (size, scale) = (scene.window_size(), scene.scale());
            let pixels = |x: f32| (x * scale).round().max(1.0) as u32;
            let size = (pixels(size.width), pixels(size.height));
            #[cfg(feature = "gpu")]
            if let Some(gpu) = &self.gpu {
                self.surface.pixmap = on_card(gpu, scene, size);
                return;
            }
            self.surface.paint(scene, &frame, size, |_| {});
        });
        with(|rt| rt.tidy());
    }

    /// Lets time pass, with a frame whenever the program or the scene wants one.
    pub fn wait(&mut self, ms: f64) {
        let until = self.now + ms;
        loop {
            // How long another thread needs for a picture has nothing to do with this clock.
            self.wait_for_pictures();
            if self.is_closed {
                break;
            }
            let next = [self.next, turns::wake_at()].into_iter().flatten();
            let next = next.fold(f64::INFINITY, f64::min);
            // What wants the next picture gets it after the time of one.
            let next = if next <= self.now {
                self.now + FRAME
            } else {
                next
            };
            // Sound tells what happens to it at any time.
            let hears = crate::services::tape::pass(0.0);
            if hears && ops::has_arrivals() {
                // How quick it was with that has nothing to do with this clock either.
                self.settle();
                continue;
            }
            let next = if hears {
                next.min(self.now + SOUND)
            } else {
                next
            };
            if next > until {
                break;
            }
            crate::services::tape::pass(next - self.now);
            self.now = next;
            self.settle();
        }
        crate::services::tape::pass(until - self.now);
        self.now = until;
        if ops::has_arrivals() {
            self.settle();
        }
    }

    /// Waits for what other threads do: files, pictures, answers of servers.
    pub fn wait_for_others(&mut self) {
        let start = Instant::now();
        // When there was something to do for the last time.
        let mut last = start;
        while !self.is_closed {
            if with(|rt| rt.images.are_coming() || rt.ops.work_goes_on()) {
                last = Instant::now();
            } else if with(|rt| rt.ops.listening()) == 0 || last.elapsed() > LOOK {
                return;
            }
            if ops::has_answers() {
                last = Instant::now();
            }
            if !self.look(start) {
                return;
            }
        }
    }

    fn wait_for_pictures(&mut self) {
        let start = Instant::now();
        while with(|rt| rt.images.are_coming()) && !self.is_closed && self.look(start) {}
    }

    /// Takes what other threads have finished, or else gives them a moment. False when they have needed too long.
    fn look(&mut self, start: Instant) -> bool {
        if ops::has_arrivals() {
            turns::arrivals();
            self.settle();
        } else if start.elapsed() > PATIENCE {
            crate::stop::warn("test.slow", "something still isn't finished after 20 s");
            return false;
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
        true
    }

    pub fn picture(&self) -> Vec<u8> {
        super::png::encode(&self.surface.pixmap)
    }

    fn wishes(&mut self) {
        let answer = |ticket, answer| ops::arrive(ops::Arrival::Answer(ticket, answer));
        for wish in services::wishes() {
            let mut done = |text: String| self.done.push(text);
            match wish {
                Wish::Title(_, title) => done(format!("title: {title}")),
                // There is only one here.
                Wish::Window(_) => {}
                Wish::Close(_) => {
                    done("the window closes".to_owned());
                    self.is_closed = true;
                }
                Wish::OpenUrl(url) => done(format!("opens {url}")),
                Wish::Tap(tap) => done(format!("tap: {}", tap.name())),
                Wish::FullScreen { ticket, window, on } => {
                    done(format!("full screen: {}", if on { "on" } else { "off" }));
                    turns::input(window, Input::WindowFull(on));
                    answer(ticket, Answer::Done(true));
                }
                Wish::Copy { ticket, text } => {
                    done(format!("clipboard: {text}"));
                    self.clipboard = text;
                    self.picture = None;
                    answer(ticket, Answer::Done(true));
                }
                Wish::Paste(ticket) => {
                    let text = Some(self.clipboard.clone()).filter(|text| !text.is_empty());
                    answer(ticket, Answer::Text(text));
                }
                Wish::CopyPicture { ticket, data } => {
                    done(format!("clipboard: a picture of {} bytes", data.len()));
                    self.clipboard.clear();
                    self.picture = Some(data);
                    answer(ticket, Answer::Done(true));
                }
                Wish::PastePicture(ticket) => {
                    answer(ticket, Answer::Picture(self.picture.clone()));
                }
                Wish::Choose {
                    ticket,
                    types,
                    many,
                } => {
                    done(format!("asks for files: {}", types.join(" ")));
                    let mut files = std::mem::take(&mut self.files);
                    files.truncate(if many { usize::MAX } else { 1 });
                    answer(ticket, Answer::Files(services::files::chosen(&files)));
                }
                Wish::Pick {
                    ticket,
                    name,
                    is_folder,
                } => {
                    let what = if is_folder { "a folder" } else { "a place for" };
                    done(format!("asks for {what} {name}").trim_end().to_owned());
                    let mut files = std::mem::take(&mut self.files);
                    files.truncate(1);
                    let files = if is_folder {
                        services::files::chosen(&files)
                    } else {
                        let places = files.iter().map(|path| services::files::chosen_place(path));
                        places.collect()
                    };
                    answer(ticket, Answer::Files(files));
                }
                Wish::SaveAs { ticket, name, data } => {
                    done(format!("saves {name}: {} bytes", data.len()));
                    answer(ticket, Answer::Done(true));
                }
                Wish::AskToNotify(ticket) => {
                    done("asks whether it may show notifications".to_owned());
                    answer(ticket, Answer::Done(true));
                }
                Wish::Notify {
                    ticket,
                    title,
                    text,
                } => {
                    done(format!("notification: {title}: {text}"));
                    answer(ticket, Answer::Done(true));
                }
                Wish::Message(message) => {
                    let mut line = format!("notification: {}: {}", message.title, message.text);
                    for (what, words) in [
                        (" with the buttons ", message.buttons.join(", ")),
                        (", which leads to ", message.to.clone()),
                    ] {
                        if !words.is_empty() {
                            line += what;
                            line += &words;
                        }
                    }
                    done(line);
                    if let services::messages::Tells::Shown(ticket) = message.tells {
                        answer(ticket, Answer::Done(true));
                    }
                }
                Wish::Plan(ticket, planned) => {
                    let Planned {
                        id, title, text, ..
                    } = planned;
                    done(format!("plans the notification {id}: {title}: {text}"));
                    answer(ticket, Answer::Scheduled(Scheduled::WhileRunning));
                }
                Wish::Withdraw(id) => done(format!("takes back the notification {id}")),
                Wish::Share {
                    ticket,
                    text,
                    title,
                    url,
                } => {
                    let parts = [title, text, url];
                    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
                    done(format!("shares {}", parts.join(", ")));
                    answer(ticket, Answer::Shared(Sharing::Shared));
                }
            }
        }
        for ask in at_work(0, |scene| scene.take_asks()) {
            match ask {
                mosaic_scene::Ask::Copy(text) => {
                    self.done.push(format!("clipboard: {}", text.as_str()));
                    self.clipboard = text.as_str().to_owned();
                    self.picture = None;
                }
                mosaic_scene::Ask::Paste { items } => {
                    let picture = self.picture.as_deref().filter(|_| items);
                    let input = match picture {
                        Some(data) => {
                            Input::PasteItems(vec![mosaic_scene::DropItem::Picture(data.into())])
                        }
                        None => Input::Paste(mosaic_scene::Str::new(&self.clipboard)),
                    };
                    turns::input(0, input);
                }
                mosaic_scene::Ask::Open(url) => {
                    self.done.push(format!("opens {}", url.as_str()));
                }
                mosaic_scene::Ask::Cursor(_) | mosaic_scene::Ask::TextInput(_) => {}
            }
        }
    }

    pub fn is_closed(&self) -> bool {
        self.is_closed
    }
}

/// Paints all of a window with the graphics processor.
#[cfg(feature = "gpu")]
fn on_card(
    gpu: &mosaic_gpu::Gpu,
    scene: &mut mosaic_scene::Scene,
    (width, height): (u32, u32),
) -> mosaic_paint::Pixmap {
    let watches = crate::pixels::can_stop();
    let painted = gpu
        .with_renderer(|renderer| renderer.watch(watches))
        .and_then(|()| {
            gpu.picture(width, height, |canvas| {
                let all = mosaic_paint::IRect::new(0, 0, width as i32, height as i32);
                scene.paint(canvas, all);
            })
        });
    let stops = gpu.with_renderer(mosaic_gpu::Renderer::stops);
    crate::pixels::stopped(&stops.unwrap_or_default());
    painted.unwrap_or_else(|lost| crate::stop::stop("test.no_gpu", &lost.to_string()))
}

/// A folder for what the program keeps, so that nothing of this run stays. `None` if there is one for it already.
fn with_own_data() -> Option<PathBuf> {
    if var("MOSAIC_DATA").is_some() {
        return None;
    }
    let folder = std::env::temp_dir().join(format!("mosaic-{}", std::process::id()));
    with(|rt| rt.data = Some(folder.clone()));
    Some(folder)
}

/// Runs the program until its script or its picture is done.
pub(super) fn run(wanted: Wanted) -> c_int {
    let folder = with_own_data();
    let mut window = Headless::open(wanted.size, wanted.dark);
    window.settle();
    let mut code = 0;
    if let Some(script) = &wanted.script
        && let Err(why) = super::script::run(&mut window, script)
    {
        println!("{why}");
        code = 1;
    }
    if let Some(path) = &wanted.picture {
        window.wait_for_others();
        // Views that come may move first. Something that never stops moving is shown as it is then.
        let end = window.now + 1000.0;
        while window.now < end && window.next.is_some() {
            window.wait(FRAME);
        }
        if let Err(why) = std::fs::write(path, window.picture()) {
            crate::stop::warn("test.picture", &format!("{}: {why}", path.display()));
            code = 1;
        }
    }
    turns::end();
    crate::runtime::end();
    if let Some(folder) = folder {
        ops::finish_line();
        // It is only there if the program has kept something.
        let _ = std::fs::remove_dir_all(folder);
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(size_of("320x200"), Some((Size::new(320.0, 200.0), 1.0)));
        assert_eq!(size_of("10x20@2"), Some((Size::new(10.0, 20.0), 2.0)));
        for bad in ["", "10", "0x5", "10x20@0", "10x-1", "1e9x3"] {
            assert_eq!(size_of(bad), None, "{bad}");
        }
    }
}
