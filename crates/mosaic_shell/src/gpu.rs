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
//!         let mut options = WindowOptions::default();
//!         options.presentation = self.graphics.presentation(&options);
//!         cx.open_window(options).unwrap();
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
//! The environment variable `MOSAIC_RENDERER` overrides what the program wants: `cpu` never uses a graphics processor, and `gpu` also uses one that
//! is only emulated, which tests do.
//!
//! It paints with Metal on macOS and iOS, and with OpenGL on Linux, BSD and Windows. On Android it was never tried, so windows there always have
//! pixels.

pub use mosaic_gpu::mosaic_paint::{IRect, Painter};
pub use mosaic_gpu::{Canvas, Stats, mosaic_paint};

use mosaic_gpu::{Gpu, Window, window};

use crate::app::Target;
use crate::geometry::Damage;
use crate::options::{Presentation, WindowId, WindowOptions};
use crate::shell::Shell;

/// How often the graphics processor may go away before we give up, unless it works for a while in between.
const MOST_LOSSES: u32 = 3;
/// How many frames that is.
const A_WHILE: u32 = 1000;

/// What a program wants to paint with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// The graphics processor, if there is one that isn't only emulated by software.
    #[default]
    Best,
    /// Never the graphics processor.
    Cpu,
    /// The graphics processor, even if it is emulated.
    Gpu,
}

impl Choice {
    /// What the environment says, or this.
    fn or_environment(self) -> Self {
        match std::env::var("MOSAIC_RENDERER").as_deref() {
            Ok("cpu") => Self::Cpu,
            Ok("gpu") => Self::Gpu,
            _ => self,
        }
    }
}

/// The graphics processor, for all windows of a program.
///
/// Drop it, or [`close`](Self::close) its windows, before they are closed.
#[derive(Default)]
pub struct Graphics {
    choice: Choice,
    windows: Vec<(WindowId, Window)>,
    /// Usually one. Windows of different kinds may need their own.
    gpus: Vec<Gpu>,
    /// Why there will be no more frames.
    refused: Option<String>,
    losses: u32,
    /// Frames since the last loss.
    frames: u32,
    changed: Vec<IRect>,
    stats: Stats,
}

impl Graphics {
    /// Nothing happens before the first frame.
    pub fn new(choice: Choice) -> Self {
        Self {
            choice: choice.or_environment(),
            ..Self::default()
        }
    }

    /// What to open a window with. Whether the graphics processor really works shows with the first frame.
    pub fn presentation(&self, options: &WindowOptions) -> Presentation {
        let possible = if cfg!(windows) {
            // OpenGL has no transparent windows there.
            !options.transparent
        } else {
            cfg!(all(unix, not(target_os = "android")))
        };
        let wanted = match self.choice {
            Choice::Best => window::has_processor(),
            Choice::Cpu => false,
            Choice::Gpu => true,
        };
        if possible && wanted && self.refused.is_none() {
            Presentation::External
        } else {
            Presentation::Pixels
        }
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
                        return if stats.is_empty() {
                            Damage::NONE
                        } else {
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
                let gpu = unsafe { Gpu::new(raw.display, raw.window) }?;
                let info = gpu.info();
                if info.software && self.choice != Choice::Gpu {
                    return Err(format!("{} is only software", info.name));
                }
                let window = connect(&gpu)?;
                self.gpus.push(gpu);
                window
            }
        };
        self.windows.push((id, made));
        Ok(self.windows.len() - 1)
    }

    /// Lets go of a window. This must happen before it is closed.
    pub fn close(&mut self, window: WindowId) {
        self.windows.retain(|w| w.0 != window);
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
