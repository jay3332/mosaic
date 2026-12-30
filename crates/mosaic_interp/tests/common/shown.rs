//! A program in windows, with a clock and a pointer.

use std::rc::Rc;

use mosaic_interp::platform::Memory;
use mosaic_interp::testing::items;
use mosaic_interp::tools::Restored;
use mosaic_interp::{Code, Options, Runtime};
use mosaic_ir::Program;
use mosaic_scene::{Button, Input, Modifiers, Point, PointerAction, PointerKind, Size};

/// A running program and its clock.
pub struct Shown {
    pub rt: Runtime,
    pub now: f64,
}

impl Shown {
    /// Starts a program, and shows its windows.
    pub fn with(source: &str, options: Options) -> Self {
        Self::on(&Memory::default().name, source, options)
    }

    /// Starts a program on a target with this name.
    pub fn on(target: &str, source: &str, options: Options) -> Self {
        Self::begin(target, source, options, false)
    }

    /// Starts a program that is going to [change](Self::change).
    pub fn changing(source: &str) -> Self {
        Self::begin("web", source, super::options(), true)
    }

    /// Starts a program on a system that can open more windows, with only the first one.
    pub fn alone(source: &str) -> Self {
        let mut platform = Memory::default();
        platform.has_windows = true;
        let program = Rc::new(super::lower(source));
        let mut rt = Runtime::new(program, Box::new(platform), super::options());
        rt.start(None, 0.0);
        let mut shown = Self { rt, now: 0.0 };
        shown.resize(0, 400.0, 300.0);
        shown.frame(0.0);
        shown
    }

    /// Starts a program that the checker has read.
    pub fn of(program: Program) -> Self {
        let name = Memory::default().name;
        Self::run(&name, program, super::options(), false)
    }

    fn begin(target: &str, source: &str, options: Options, changes: bool) -> Self {
        Self::run(target, super::lower(source), options, changes)
    }

    /// Starts a program that is there already.
    pub fn run(target: &str, program: Program, options: Options, changes: bool) -> Self {
        let mut platform = Memory::default();
        target.clone_into(&mut platform.name);
        let program = Rc::new(program);
        let mut rt = Runtime::new(program, Box::new(platform), options);
        if changes {
            rt.expect_changes();
        }
        rt.start(None, 0.0);
        // As if the program had asked for all of them in its first turn.
        let mut others = (1..).take_while(|_| target != "terminal");
        while others.next().is_some_and(|window| rt.open_window(window)) {}
        let mut shown = Self { rt, now: 0.0 };
        for window in shown.rt.windows().collect::<Vec<_>>() {
            shown.resize(window, 400.0, 300.0);
        }
        shown.frame(0.0);
        shown
    }

    /// Starts a program that never runs for ever.
    pub fn new(source: &str) -> Self {
        Self::with(source, super::options())
    }

    /// Goes on with another program.
    pub fn change(&mut self, source: &str) -> Restored {
        let program = Rc::new(super::lower(source));
        let size = Input::Resize {
            size: Size::new(400.0, 300.0),
            scale: 1.0,
            insets: [0.0; 4],
        };
        self.rt.change_program(program, &mut |_| size.clone())
    }

    /// Gives a window a size.
    pub fn resize(&mut self, window: u32, width: f32, height: f32) {
        self.rt.input(
            window,
            Input::Resize {
                size: Size::new(width, height),
                scale: 1.0,
                insets: [0.0; 4],
            },
        );
    }

    /// Lets time pass, and makes a frame of each window.
    pub fn frame(&mut self, by: f64) {
        self.now += by;
        for window in self.rt.windows().collect::<Vec<_>>() {
            self.rt.frame(window, self.now);
        }
    }

    /// Does something with the mouse, which is number 0, or with a finger.
    pub fn pointer(&mut self, window: u32, action: PointerAction, id: i32, x: f32, y: f32) -> bool {
        self.rt.input(
            window,
            Input::Pointer {
                time: self.now,
                action,
                position: Point::new(x, y),
                kind: if id == 0 {
                    PointerKind::Mouse
                } else {
                    PointerKind::Touch
                },
                id,
                button: Button::Primary,
                pressure: 1.0,
                modifiers: Modifiers::default(),
            },
        )
    }

    /// Clicks with the mouse.
    pub fn click(&mut self, window: u32, x: f32, y: f32) {
        self.pointer(window, PointerAction::Down, 0, x, y);
        self.pointer(window, PointerAction::Up, 0, x, y);
        self.frame(0.0);
    }

    /// What has been printed since the last time.
    pub fn printed(&mut self) -> String {
        super::printed(&mut self.rt).join("; ")
    }

    /// The names of everything that a window shows.
    pub fn labels(&mut self, window: u32) -> String {
        let scene = self.rt.window_scene(window);
        items(scene)
            .into_iter()
            .map(|item| item.label.to_string())
            .filter(|label| !label.is_empty())
            .collect::<Vec<_>>()
            .join("; ")
    }

    /// Why the program has stopped.
    pub fn stopped(&self) -> Option<Code> {
        self.rt.stopped().map(|trap| trap.code())
    }
}
