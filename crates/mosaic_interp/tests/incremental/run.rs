//! Running a program, and what can be seen of it.

use std::fmt::Write;
use std::rc::Rc;

use mosaic_abi::{EventId, PropId};
use mosaic_interp::platform::Memory;
use mosaic_interp::{Code, Look, Options, Runtime, Value};
use mosaic_ir::Program;
use mosaic_scene::{
    Button, Input, Modifiers, NodeId, Point, PointerAction, PointerKind, Scene, Size, Value as Prop,
};

use crate::make::{Made, Of};

/// What the program doesn't decide itself.
#[derive(Clone, Copy)]
pub struct Around {
    pub width: f32,
    pub dark: bool,
}

/// High enough for everything, so that all of it can be clicked.
pub const HEIGHT: f32 = 20_000.0;

/// A running program.
pub struct Running {
    pub rt: Runtime,
    pub around: Around,
    window: u32,
    now: f64,
}

/// Why nothing can be said about a program.
#[derive(Debug)]
pub enum Stop {
    /// It takes too long.
    Slow,
    /// It stopped, which none of these programs should.
    Trap(String),
}

impl Running {
    pub fn open(
        program: &Rc<Program>,
        made: &Made,
        start: Vec<Value>,
        around: Around,
    ) -> Result<Self, Stop> {
        let look = look(around);
        let options = Options {
            step_limit: Some(3_000_000),
            look,
            ..Options::default()
        };
        let mut rt = Runtime::new(program.clone(), Box::new(Memory::default()), options);
        let props = made.start.iter().map(|(cell, _)| *cell).zip(start);
        let window = rt.open(made.app, props.collect());
        let mut running = Self {
            rt,
            around,
            window: window.unwrap_or(0),
            now: 0.0,
        };
        running.check()?;
        running.resize(around.width);
        running.settle()?;
        Ok(running)
    }

    /// Whether it still runs.
    fn check(&self) -> Result<(), Stop> {
        match self.rt.stopped() {
            None => Ok(()),
            Some(trap) if trap.code() == Code::Interrupted => Err(Stop::Slow),
            Some(trap) => Err(Stop::Trap(format!("{trap:?}"))),
        }
    }

    pub fn resize(&mut self, width: f32) {
        self.around.width = width;
        let size = Size::new(width, HEIGHT);
        let input = Input::Resize {
            size,
            scale: 1.0,
            insets: [0.0; 4],
        };
        self.rt.input(self.window, input);
    }

    pub fn set_dark(&mut self, dark: bool) {
        self.around.dark = dark;
        self.rt.set_look(look(self.around));
    }

    /// One frame, some time after the last.
    pub fn frame(&mut self, by: f64) -> Result<(), Stop> {
        self.now += by;
        self.rt.frame(self.window, self.now);
        self.check()
    }

    /// Frames until nothing more happens.
    pub fn settle(&mut self) -> Result<(), Stop> {
        for _ in 0..500 {
            self.frame(0.0)?;
            match self.rt.wake_at() {
                Some(time) => self.now = time.max(self.now + 1.0),
                None => return Ok(()),
            }
        }
        Err(Stop::Trap("it never rests".to_owned()))
    }

    pub fn scene(&mut self) -> &mut Scene {
        self.rt.window_scene(self.window)
    }

    /// Clicks one of the views that listen to it.
    pub fn click(&mut self, which: impl FnOnce(usize) -> usize) {
        let places = places(self.scene());
        if !places.is_empty() {
            for input in press(self.now, places[which(places.len())]) {
                self.rt.input(self.window, input);
            }
        }
    }
}

/// A finger goes down and up.
pub fn press(time: f64, position: Point) -> [Input; 2] {
    [PointerAction::Down, PointerAction::Up].map(|action| Input::Pointer {
        time,
        action,
        position,
        kind: PointerKind::Touch,
        id: 1,
        button: Button::Primary,
        pressure: 1.0,
        modifiers: Modifiers::default(),
    })
}

/// Everything that is shown, each view before what is in it.
fn nodes(scene: &Scene) -> Vec<(usize, NodeId)> {
    let mut all = Vec::new();
    let mut work = vec![(0, scene.root())];
    while let Some((depth, node)) = work.pop() {
        all.push((depth, node));
        let from = work.len();
        work.extend(scene.children(node).map(|child| (depth + 1, child)));
        work[from..].reverse();
    }
    all
}

/// Where something can be clicked.
pub fn places(scene: &mut Scene) -> Vec<Point> {
    let nodes = nodes(scene).into_iter();
    nodes
        .filter(|(_, node)| scene.listens(*node, EventId::Click))
        .filter_map(|(_, node)| scene.rect(node))
        .map(|(at, size)| Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0))
        .collect()
}

/// The state that a program shows.
pub fn state(scene: &mut Scene, made: &Made) -> Vec<Value> {
    let text = nodes(scene)
        .into_iter()
        .find(|(_, node)| text(&scene.prop(*node, PropId::Id)) == "state")
        .map(|(_, node)| text(&scene.prop(node, PropId::Text)))
        .expect("it shows its state");
    let parts = made.start.iter().zip(text.split('|'));
    parts.map(|((_, of), part)| read(*of, part)).collect()
}

/// Everything that can be seen, and where.
pub fn dump(scene: &mut Scene) -> Vec<String> {
    let mut lines = Vec::new();
    for (depth, node) in nodes(scene) {
        let kind = scene.kind(node).map_or("nothing", |kind| kind.name());
        let mut line = format!("{:depth$}{kind}", "");
        for prop in PropId::ALL {
            let value = scene.prop(node, *prop);
            if !matches!(value, Prop::Unset) {
                let _ = write!(line, " {}={value:?}", prop.name());
            }
        }
        for event in EventId::ALL {
            if scene.listens(node, *event) {
                let _ = write!(line, " on {}", event.name());
            }
        }
        if let Some((at, size)) = scene.rect(node) {
            let _ = write!(line, " at={},{},{},{}", at.x, at.y, size.width, size.height);
        }
        lines.push(line);
    }
    lines
}

fn look(around: Around) -> Look {
    Look {
        dark: around.dark,
        reduced_motion: false,
        rtl: false,
        ..Look::default()
    }
}

fn text(value: &Prop) -> String {
    match value {
        Prop::Str(text) => text.as_str().to_owned(),
        _ => String::new(),
    }
}

/// Reads JSON. All of it was written by the program, so only what it can contain matters.
fn read(of: Of, text: &str) -> Value {
    let number = |text: &str| Value::Int(text.parse().expect("a number"));
    match of {
        Of::Int => number(text),
        Of::Bool => Value::Bool(text == "true"),
        Of::Maybe if text == "null" => Value::None,
        Of::Maybe => Value::some(number(text)),
        Of::Ints => {
            let items = text.trim_matches(['[', ']']).split(',');
            Value::list(items.filter(|item| !item.is_empty()).map(number).collect())
        }
        Of::Str => {
            let mut plain = String::new();
            let mut chars = text[1..text.len() - 1].chars();
            while let Some(c) = chars.next() {
                plain.push(if c == '\\' {
                    chars.next().expect("something after it")
                } else {
                    c
                });
            }
            Value::str(&plain)
        }
        other => panic!("no state is a {other:?}"),
    }
}

/// Where two dumps differ, with only the parts of the lines that are different.
pub fn difference(updated: &[String], fresh: &[String]) -> Option<String> {
    if updated == fresh {
        return None;
    }
    let mut message = String::new();
    let longest = updated.len().max(fresh.len());
    let line = |lines: &[String], at: usize| lines.get(at).cloned().unwrap_or_default();
    for at in 0..longest {
        let (a, b) = (line(updated, at), line(fresh, at));
        if a != b {
            let _ = write!(
                message,
                "  view {at}, after updates: {a}\n  view {at}, made anew:     {b}\n"
            );
            if message.len() > 4000 {
                break;
            }
        }
    }
    Some(message)
}
