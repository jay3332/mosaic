//! Painting windows with a graphics processor.
//!
//! [`Graphics`] decides whether there is one that is worth it, and gives a painter for each frame. If there is none, or if its driver fails later,
//! windows go on with pixels, which the program paints with `mosaic_paint`:
//!
//! ```no_run
//! use mosaic_shell::gpu::{Graphics, Painter};
//! use mosaic_shell::{App, Damage, Event, Shell, Target, WindowId, WindowOptions};
//!
//! struct Program {
//!     graphics: Graphics,
//! }
//!
//! fn paint(painter: &mut dyn Painter) {}
//!
//! impl App for Program {
//!     fn start(&mut self, cx: &mut Shell) {
//!         self.graphics.open_window(cx, WindowOptions::default()).unwrap();
//!     }
//!     fn wake(&mut self, cx: &mut Shell) {
//!         self.graphics.wake(cx);
//!     }
//!     fn event(&mut self, cx: &mut Shell, window: WindowId, event: Event) {
//!         if event == Event::CloseRequested {
//!             self.graphics.close(window);
//!             cx.close_window(window);
//!         }
//!     }
//!     fn frame(&mut self, cx: &mut Shell, window: WindowId, target: Target<'_>) -> Damage {
//!         let changed = Damage::ALL;
//!         if target.pixels.is_empty() {
//!             return self.graphics.paint(cx, window, &target, &changed, &mut |p| paint(p));
//!         }
//!         // Here with `mosaic_paint::Renderer`.
//!         changed
//!     }
//! }
//! ```
//!
//! No window waits for the driver, which may need half a second to load and to compile its shaders. Meanwhile, windows have pixels. Another thread
//! does the work, and then they change to the graphics processor, which nobody sees.
//!
//! The environment variable `MOSAIC_RENDERER` overrides what the program wants: `cpu` never uses a graphics processor, and `gpu` uses it from the
//! first frame on, also one that is only emulated, which tests do. `later` takes an emulated one too, but begins with pixels.
//!
//! It paints with Metal on macOS and iOS, and with OpenGL on Linux, BSD and Windows. On Android it was never tried, so windows there always have
//! pixels.

pub use mosaic_gpu::mosaic_paint::{IRect, Painter};
pub use mosaic_gpu::{Canvas, Stats, mosaic_paint};

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread::JoinHandle;

use mosaic_gpu::{Gpu, Prepared, Renderer, Server, Window, window};

use crate::app::Target;
use crate::geometry::Damage;
use crate::options::{Presentation, WindowId, WindowOptions};
use crate::shell::{Backend, Error, Shell};

/// How often the graphics processor may go away before we give up, unless it works for a while in between.
const MOST_LOSSES: u32 = 3;
/// How many frames that is.
const A_WHILE: u32 = 1000;

/// What a program wants to paint with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// The graphics processor, if there is one that isn't only emulated by software, as soon as it is ready.
    #[default]
    Best,
    /// Never the graphics processor.
    Cpu,
    /// The graphics processor, even if it is emulated. The first frame waits for it.
    Gpu,
}

impl Choice {
    /// What the environment says, or this, and whether it may be emulated.
    fn or_environment(self) -> (Self, bool) {
        match std::env::var("MOSAIC_RENDERER").as_deref() {
            Ok("cpu") => (Self::Cpu, false),
            Ok("gpu") => (Self::Gpu, true),
            Ok("later") => (Self::Best, true),
            _ => (self, self == Self::Gpu),
        }
    }
}

/// The thread that gets the graphics processor ready.
struct Preparation {
    result: Receiver<Result<Prepared, String>>,
    thread: Option<JoinHandle<()>>,
    /// Whether it should end.
    stop: Arc<AtomicBool>,
}

impl Preparation {
    fn start(cx: &Shell, emulated: bool) -> io::Result<Self> {
        let waker = cx.waker();
        let has_both = cfg!(all(
            unix,
            not(any(target_vendor = "apple", target_os = "android"))
        ));
        let server = if cx.backend.is_wayland() {
            Server::Wayland
        } else {
            Server::X11
        };
        let server = has_both.then_some(server);
        let (sender, result) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::Builder::new()
            .name("graphics".into())
            .spawn(move || {
                // Nobody waits for it if the program has ended.
                let _ = sender.send(Prepared::new(server, emulated, &stopped));
                waker.wake();
            })?;
        Ok(Self {
            result,
            thread: Some(thread),
            stop,
        })
    }
}

impl Drop for Preparation {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Drivers don't like it if the process ends while they work.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn watch(gpu: &Gpu, on: bool) {
    // One that is lost will be made again.
    let _ = gpu.with_renderer(|renderer| renderer.watch(on));
}

/// The graphics processor, for all windows of a program.
///
/// Drop it, or [`close`](Self::close) its windows, before they are closed.
#[derive(Default)]
pub struct Graphics {
    choice: Choice,
    /// Whether it may be emulated.
    emulated: bool,
    preparation: Option<Preparation>,
    /// What came of it, until it is used.
    prepared: Option<Prepared>,
    /// Whether windows can have it from the beginning.
    ready: bool,
    /// Windows with pixels that will change when it is ready.
    waiting: Vec<WindowId>,
    windows: Vec<(WindowId, Window)>,
    /// Those of them that have shown nothing yet.
    new: Vec<WindowId>,
    /// Usually one. Windows of different kinds may need their own.
    gpus: Vec<Gpu>,
    /// Why there will be no more frames.
    refused: Option<String>,
    losses: u32,
    /// Frames since the last loss.
    frames: u32,
    changed: Vec<IRect>,
    stats: Stats,
    /// Whether the program wants to know where functions for pixels stop.
    watches: bool,
}

impl Graphics {
    /// Nothing happens before the first window.
    pub fn new(choice: Choice) -> Self {
        let (choice, emulated) = choice.or_environment();
        Self {
            choice,
            emulated,
            ready: choice == Choice::Gpu,
            ..Self::default()
        }
    }

    /// Opens a window with the best [`Presentation`] that there is now, whatever the options say about it. If it is pixels, that may change with
    /// [`wake`](Self::wake).
    ///
    /// # Errors
    /// As for [`Shell::open_window`].
    pub fn open_window(
        &mut self,
        cx: &mut Shell,
        mut options: WindowOptions,
    ) -> Result<WindowId, Error> {
        let wanted = self.is_wanted(&options);
        if wanted && !self.ready && self.preparation.is_none() {
            // Without another thread it has to be done here, with the first frame.
            self.preparation = Preparation::start(cx, self.emulated).ok();
            self.ready = self.preparation.is_none();
        }
        options.presentation = if wanted && self.ready {
            Presentation::External
        } else {
            Presentation::Pixels
        };
        let window = cx.open_window(options)?;
        if wanted && !self.ready {
            self.waiting.push(window);
        }
        Ok(window)
    }

    /// Changes windows to the graphics processor if it has become ready. Call this in [`App::wake`](crate::App::wake).
    pub fn wake(&mut self, cx: &mut Shell) {
        let Some(preparation) = &self.preparation else {
            return;
        };
        match preparation.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(prepared)) => {
                let info = prepared.info();
                if info.software && !self.emulated {
                    self.refused = Some(format!("{} is only software", info.name));
                } else {
                    self.prepared = Some(prepared);
                }
            }
            // Some drivers only work with a window, which shows with the next frame.
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {}
        }
        self.preparation = None;
        self.ready = true;
        let windows = std::mem::take(&mut self.waiting);
        if self.refused.is_none() {
            for window in windows {
                cx.set_presentation(window, Presentation::External);
            }
        }
    }

    /// Whether such a window should have the graphics processor. If that really works shows with the first frame.
    fn is_wanted(&self, options: &WindowOptions) -> bool {
        let possible = if cfg!(windows) {
            // OpenGL has no transparent windows there.
            !options.transparent
        } else {
            cfg!(all(unix, not(target_os = "android")))
        };
        let wanted = match self.choice {
            // An emulated one needs no card.
            Choice::Best => self.emulated || window::has_processor(),
            Choice::Cpu => false,
            Choice::Gpu => true,
        };
        possible && wanted && self.refused.is_none()
    }

    /// Paints and shows a frame of a window that was opened without pixels. The result is what
    /// [`App::frame`](crate::App::frame) has to return.
    ///
    /// Only `changed` differs from the last frame. `draw` may have to paint more, which
    /// [`clip_bounds`](Painter::clip_bounds) tells, and may be called more than once.
    ///
    /// If the graphics processor doesn't work, the window goes on with pixels, all of which are new.
    pub fn paint(
        &mut self,
        cx: &mut Shell,
        window: WindowId,
        target: &Target,
        changed: &Damage,
        draw: &mut dyn FnMut(&mut Canvas),
    ) -> Damage {
        self.stats = Stats::default();
        let (width, height) = (target.width, target.height);
        let problem = match self.window(cx, window, (width, height)) {
            Err(reason) => Some(reason),
            Ok(i) => {
                self.changed.clear();
                let is_new = self.new.contains(&window);
                // All of the first picture is new to the window, whatever the program had shown with pixels.
                let changed = if is_new { &Damage::ALL } else { changed };
                let changed = changed.clipped(width, height);
                let rects = changed.rects().iter();
                self.changed
                    .extend(rects.map(|r| IRect::new(r.x, r.y, r.width, r.height)));
                match self.windows[i].1.paint(width, height, &self.changed, draw) {
                    Ok(stats) => {
                        self.stats = stats;
                        if self.windows[i].1.is_behind() {
                            cx.request_frame(window);
                        }
                        self.frames = self.frames.saturating_add(1);
                        if self.frames > A_WHILE {
                            self.losses = 0;
                        }
                        return if stats.is_empty() || self.windows[i].1.is_behind() {
                            Damage::NONE
                        } else {
                            self.new.retain(|&w| w != window);
                            changed
                        };
                    }
                    Err(lost) => {
                        (self.losses, self.frames) = (self.losses + 1, 0);
                        (self.losses > MOST_LOSSES).then(|| lost.to_string())
                    }
                }
            }
        };
        // Everything has to be made again, or never.
        let mut ids: Vec<WindowId> = self.windows.drain(..).map(|w| w.0).collect();
        self.gpus.clear();
        self.new.clear();
        if !ids.contains(&window) {
            ids.push(window);
        }
        for &id in &ids {
            match problem {
                None => cx.request_frame(id),
                Some(_) => cx.set_presentation(id, Presentation::Pixels),
            }
        }
        if problem.is_some() {
            self.refused = problem;
        }
        Damage::NONE
    }

    /// Finds a window, or prepares painting in it.
    fn window(
        &mut self,
        cx: &mut Shell,
        id: WindowId,
        (width, height): (u32, u32),
    ) -> Result<usize, String> {
        if let Some(reason) = &self.refused {
            return Err(reason.clone());
        }
        if let Some(i) = self.windows.iter().position(|w| w.0 == id) {
            return Ok(i);
        }
        let raw = cx.raw_window(id).ok_or("there is no such window")?;
        // SAFETY: the window exists until the program closes it, and it was told to let go of it here before.
        let connect = |gpu: &Gpu| unsafe { Window::new(gpu, raw.window, width, height) };
        let fitting = self.gpus.iter().filter(|gpu| gpu.is_for(&raw.display));
        let made = match fitting.filter_map(|gpu| connect(gpu).ok()).next() {
            Some(window) => window,
            None => {
                // SAFETY: the connection to the display exists as long as the shell, which outlives the program's `App`.
                let gpu = unsafe {
                    match self.prepared.take() {
                        Some(prepared) => Gpu::prepared(prepared, raw.display, raw.window),
                        None => Gpu::new(raw.display, raw.window),
                    }
                }?;
                let info = gpu.info();
                if info.software && !self.emulated {
                    return Err(format!("{} is only software", info.name));
                }
                let window = connect(&gpu)?;
                watch(&gpu, self.watches);
                self.gpus.push(gpu);
                window
            }
        };
        self.windows.push((id, made));
        self.new.push(id);
        Ok(self.windows.len() - 1)
    }

    /// Lets go of a window. This must happen before it is closed.
    pub fn close(&mut self, window: WindowId) {
        self.windows.retain(|w| w.0 != window);
        self.new.retain(|&w| w != window);
        self.waiting.retain(|&w| w != window);
    }

    /// Whether to find out from the next frame on where functions for pixels stop, for [`stops`](Self::stops). Painting them takes twice as
    /// long then, so this is for programs that are being developed.
    pub fn watch(&mut self, on: bool) {
        if std::mem::replace(&mut self.watches, on) != on {
            self.gpus.iter().for_each(|gpu| watch(gpu, on));
        }
    }

    /// Where functions for pixels have stopped in the last frame, which was one of this window: see [`Renderer::stops`]. This waits for the
    /// graphics processor.
    pub fn stops(&self, window: WindowId) -> Vec<(u64, u32)> {
        if !self.watches {
            return Vec::new();
        }
        let window = self.windows.iter().find(|w| w.0 == window);
        // If it is lost, the next frame tells.
        window.map_or_else(Vec::new, |(_, window)| {
            let stops = window.gpu().with_renderer(Renderer::stops);
            stops.unwrap_or_default()
        })
    }

    /// Frees memory that is only needed when something is painted, for example when no window can be seen. Phones want this
    /// at [`Notice::Suspended`](crate::Notice::Suspended): it also makes sure that the last frame is on its way before the
    /// system forbids it.
    pub fn trim(&self) {
        self.gpus.iter().for_each(Gpu::trim);
    }

    /// From now on it behaves as if the graphics processor had been reset, which happens rarely, for trying what a program
    /// does then: windows ask for a new frame, and everything is made again.
    pub fn lose(&self) {
        self.gpus.iter().for_each(Gpu::lose);
    }

    /// The names of the graphics processor and its driver, when it is in use.
    pub fn name(&self) -> Option<String> {
        let info = self.gpus.first()?.info();
        Some(format!("{} ({})", info.name, info.driver))
    }

    /// Why windows have pixels although a graphics processor was wanted, if that is so.
    pub fn refused(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    /// What the last frame took.
    pub fn stats(&self) -> Stats {
        self.stats
    }
}
