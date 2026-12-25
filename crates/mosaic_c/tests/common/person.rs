//! Somebody who does with a program in the interpreter what the script of a hidden window says, `crates/mosaic_rt/src/front/script.rs`. Time and
//! frames go by in the same way as there.

use std::rc::Rc;

use mosaic_interp::platform::{Answer, HttpFailure, Memory, OperationId, Platform, Request};
use mosaic_interp::{Look, Options, Runtime, Str, Trap};
use mosaic_ir::{CompId, Program};
use mosaic_scene::{
    Button, Input, Key, Modifiers, NamedKey, Point, PointerAction, PointerKind, Scene, Size,
};

/// Milliseconds from one frame to the next.
const FRAME: f64 = 16.0;

/// A world without a network.
#[derive(Debug, Default)]
struct World {
    memory: Memory,
    offline: Vec<OperationId>,
}

impl Platform for World {
    fn random(&mut self) -> f64 {
        self.memory.random()
    }
    fn epoch(&self) -> f64 {
        self.memory.epoch()
    }
    fn utc_offset(&self, at: f64) -> f64 {
        self.memory.utc_offset(at)
    }
    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        if matches!(request, Request::Http { .. }) {
            self.offline.push(id);
            return Ok(());
        }
        self.memory.start(id, request)
    }
    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        if let Some(id) = self.offline.pop() {
            return Some((id, Answer::Http(Err(HttpFailure::Offline))));
        }
        self.memory.finished()
    }
    fn cancel(&mut self, id: OperationId) {
        self.offline.retain(|other| *other != id);
        self.memory.cancel(id);
    }
    fn stored(&mut self, key: &str) -> Option<Str> {
        self.memory.stored(key)
    }
    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.memory.store(key, value);
    }
    fn copy_text(&mut self, text: &str) {
        self.memory.copy_text(text);
    }
    fn set_title(&mut self, window: u32, title: &str) {
        self.memory.set_title(window, title);
    }
    fn close_window(&mut self, window: u32) {
        self.memory.close_window(window);
    }
    fn open_url(&mut self, url: &str) {
        self.memory.open_url(url);
    }
    fn name(&self) -> &str {
        std::env::consts::OS
    }
    fn language(&self) -> &str {
        self.memory.language()
    }
    fn print(&mut self, line: &str) {
        self.memory.print(line);
    }
}

/// The program in its first window.
pub struct Person {
    pub rt: Runtime,
    pub now: f64,
    look: Look,
    next: Option<f64>,
}

impl Person {
    /// Opens the program.
    pub fn new(program: &Rc<Program>, component: Option<CompId>, size: Size) -> Self {
        let look = Look {
            dark: false,
            reduced_motion: false,
            rtl: false,
        };
        let options = Options {
            look,
            step_limit: Some(100_000_000),
            ..Options::default()
        };
        let mut rt = Runtime::new(Rc::clone(program), Box::new(World::default()), options);
        rt.start(component, 0.0);
        let mut this = Self {
            rt,
            now: 0.0,
            look,
            next: Some(0.0),
        };
        if this.window().is_some() {
            this.input(resized(size));
        }
        this
    }

    pub fn window(&self) -> Option<u32> {
        self.rt.windows().next()
    }

    pub fn scene(&mut self) -> Option<&mut Scene> {
        let window = self.window()?;
        Some(self.rt.window_scene(window))
    }

    fn world(&mut self) -> &mut World {
        let world: &mut dyn std::any::Any = self.rt.platform();
        world.downcast_mut().expect("it was given at the start")
    }

    /// The lines that the program has printed since the last time.
    pub fn printed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.world().memory.printed)
    }

    /// The tree of views.
    pub fn dump(&mut self) -> String {
        self.scene()
            .map(|scene| scene.dump(scene.root()))
            .unwrap_or_default()
    }

    fn input(&mut self, input: Input) -> bool {
        let Some(window) = self.window() else {
            return false;
        };
        let used = self.rt.input(window, input);
        self.settle();
        used
    }

    /// Makes frames until nothing happens without time.
    fn settle(&mut self) {
        let mut rounds = 0;
        let mut steps = self.rt.steps();
        while let Some(window) = self.window() {
            if self.rt.stopped().is_some() {
                return;
            }
            self.next = self.rt.frame(window, self.now).next;
            let mut has_answers = false;
            while let Some((id, answer)) = self.world().finished() {
                self.rt.finished(id, answer);
                has_answers = true;
            }
            let goes_on = self.next.is_some_and(|next| next <= self.now);
            let now = self.rt.steps();
            if std::mem::replace(&mut steps, now) == now && !has_answers && !goes_on {
                return;
            }
            rounds = if has_answers { 0 } else { rounds + 1 };
            if goes_on && rounds > 1 {
                return;
            }
        }
    }

    fn wait(&mut self, ms: f64) {
        let until = self.now + ms;
        while self.window().is_some() && self.rt.stopped().is_none() {
            let next = [self.next, self.rt.wake_at()].into_iter().flatten();
            let next = next.fold(f64::INFINITY, f64::min);
            let next = if next <= self.now {
                self.now + FRAME
            } else {
                next
            };
            if next > until {
                break;
            }
            self.now = next;
            self.settle();
        }
        self.now = until;
    }

    fn pointer(&mut self, place: &str, action: PointerAction) {
        let position = point(place);
        self.input(Input::Pointer {
            time: self.now,
            action,
            position,
            kind: PointerKind::Mouse,
            id: 0,
            button: Button::Primary,
            pressure: 1.0,
            modifiers: Modifiers::default(),
        });
    }

    /// Does what one line of a script says.
    pub fn step(&mut self, line: &str) {
        let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "click" => {
                self.pointer(rest, PointerAction::Down);
                self.pointer(rest, PointerAction::Up);
            }
            "press" => self.pointer(rest, PointerAction::Down),
            "release" => self.pointer(rest, PointerAction::Up),
            "hover" => self.pointer(rest, PointerAction::Move),
            "scroll" => {
                let (place, down) = rest.rsplit_once(' ').expect("a place and px");
                self.input(Input::Wheel {
                    time: self.now,
                    position: point(place),
                    delta: Point::new(0.0, down.parse().expect("a number")),
                    precise: true,
                    modifiers: Modifiers::default(),
                });
            }
            "type" => _ = self.input(Input::Text(Str::new(rest))),
            "key" => self.key(rest),
            "wait" => self.wait(rest.parse().expect("a number")),
            "resize" => {
                let (width, height) = rest.split_once('x').expect("800x600");
                let side = |side: &str| side.parse().expect("a number");
                self.input(resized(Size::new(side(width), side(height))));
            }
            "dark" => {
                self.look.dark = rest != "off";
                self.rt.set_look(self.look);
                self.settle();
            }
            "finish" => {}
            _ => panic!("{line}: nobody here can do that"),
        }
    }

    fn key(&mut self, name: &str) {
        let mut modifiers = Modifiers::default();
        let mut rest = name;
        while let Some((modifier, after)) =
            rest.split_once('+').filter(|(_, after)| !after.is_empty())
        {
            match modifier {
                "shift" => modifiers.shift = true,
                "control" => modifiers.control = true,
                "alt" => modifiers.alt = true,
                _ => panic!("{modifier}"),
            }
            rest = after;
        }
        let named = match rest {
            "enter" => NamedKey::Enter,
            "tab" => NamedKey::Tab,
            "space" => NamedKey::Space,
            "escape" => NamedKey::Escape,
            "backspace" => NamedKey::Backspace,
            "delete" => NamedKey::Delete,
            "up" => NamedKey::Up,
            "down" => NamedKey::Down,
            "left" => NamedKey::Left,
            "right" => NamedKey::Right,
            "home" => NamedKey::Home,
            "end" => NamedKey::End,
            _ => NamedKey::Character,
        };
        let text = match named {
            NamedKey::Character => rest,
            NamedKey::Space => " ",
            _ => "",
        };
        let command = modifiers.control;
        let used = self.input(Input::Key {
            time: self.now,
            key: Key {
                named,
                text: Str::new(text),
                base: Str::new(&text.to_lowercase()),
                modifiers,
                repeated: false,
                command,
            },
        });
        if !used && !text.is_empty() && !command && !modifiers.alt {
            self.input(Input::Text(Str::new(text)));
        }
    }
}

fn resized(size: Size) -> Input {
    Input::Resize {
        size,
        scale: 1.0,
        insets: [0.0; 4],
    }
}

fn point(place: &str) -> Point {
    let (x, y) = place.split_once(',').expect("40,260");
    let side = |side: &str| side.parse().expect("a number");
    Point::new(side(x), side(y))
}
