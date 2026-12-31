//! Programs in a window of the interpreter, with somebody who does what a script says. It uses only
//! what every shell can: input, time and frames. So it needs no `test`, and it sees the tree of the
//! screen after every step.

use std::cell::RefCell;

use mosaic_abi::{NodeKind, PropId, Role, Tristate};
use mosaic_base::FileId;
use mosaic_interp::testing::{Item, items};
use mosaic_interp::{Code, Runtime};
use mosaic_ir::{CompId, Program};
use mosaic_scene::{
    Button, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction, PointerKind, Scene,
    Size, Str, Value,
};

use super::{Ending, Job};
use crate::ui::Action;

/// How many frames in a row there can be without anything happening.
const FRAMES: usize = 8;
/// How many times something can happen at one moment.
const MOMENTS: usize = 10_000;
/// Milliseconds from one frame to the next, for what waits for a frame.
const FRAME: f64 = 16.0;

/// Shows the component of a job, does what its script says, and closes the window. Gives how that
/// ended. What a test alone can do, which is [`Action::Raw`], is left out.
pub(super) fn show(
    mut rt: Runtime,
    program: &Program,
    file: FileId,
    job: &Job,
    printed: &RefCell<Vec<String>>,
    trees: &mut Vec<String>,
) -> Ending {
    // Time goes on by itself in a window, and in a test only when it says so.
    if job.source.contains("sleep(0ms)") {
        return Ending::TooLong;
    }
    // The test of a program that somebody wrote can show another component, with values that only it knows.
    if !job.source.contains(&format!("component {} ", job.app)) {
        return Ending::TooLong;
    }
    let comp = program
        .comps
        .iter()
        .position(|c| c.span.file == file && c.name.as_str() == job.app);
    let Some(comp) = comp else {
        return Ending::Broken(format!("there is no component `{}`", job.app));
    };
    rt.start(Some(CompId(comp as u32)), 0.0);
    let Some(window) = rt.windows().next() else {
        return ending(&rt);
    };
    // As in a test, where motion takes no time: what goes away doesn't lie over the rest until then.
    rt.window_scene(window).set_still(true);
    rt.hold_works();
    let mut person = Person {
        rt,
        window,
        now: 0.0,
        printed,
    };
    let done = person.follow(&job.script, trees);
    match done {
        Err(ending) => ending,
        Ok(()) => {
            person.rt.end();
            ending(&person.rt)
        }
    }
}

/// How it has ended so far.
pub(super) fn ending(rt: &Runtime) -> Ending {
    match rt.stopped() {
        None => Ending::Fine,
        Some(trap) if trap.code() == Code::Interrupted => Ending::TooLong,
        Some(trap) if trap.code() == Code::Unsupported => Ending::Broken(trap.to_string()),
        Some(trap) => Ending::Stop(trap.code().name().to_string()),
    }
}

/// Something can't be clicked. While views slide to their places, a person waits, but then other things happen too.
fn hidden<T>(is_moving: bool) -> Result<T, Ending> {
    if is_moving {
        return Err(Ending::TooLong);
    }
    stop("test.gone")
}

fn stop<T>(code: &str) -> Result<T, Ending> {
    Err(Ending::Stop(code.to_string()))
}

struct Person<'p> {
    rt: Runtime,
    window: u32,
    now: f64,
    printed: &'p RefCell<Vec<String>>,
}

impl Person<'_> {
    fn follow(&mut self, script: &[Action], trees: &mut Vec<String>) -> Result<(), Ending> {
        self.resize(1280.0, 800.0)?;
        trees.push(self.tree());
        for action in script {
            self.act(action)?;
            trees.push(self.tree());
        }
        Ok(())
    }

    fn act(&mut self, action: &Action) -> Result<(), Ending> {
        match action {
            Action::Click(role, label) => {
                let node = self.find(role, label)?;
                self.click(node)
            }
            Action::ClickAt(role, at) => {
                let found = self.items().into_iter().filter(|i| i.role.name() == *role);
                match found.map(|i| i.node).nth(*at) {
                    Some(node) => self.click(node),
                    None => stop("list.index"),
                }
            }
            Action::Type(label, text) => {
                let field = self.find("text_field", label)?;
                self.fill(field, text)
            }
            Action::Advance(time) => self.advance(*time),
            Action::Resize(width, height) => self.resize(*width as f32, *height as f32),
            Action::Text => {
                let text = text(self.scene());
                let words: Vec<&str> = text
                    .split([' ', '\n', '\t'])
                    .filter(|w| !w.is_empty())
                    .collect();
                self.say(format!("text: {}", words.join(" ")));
                Ok(())
            }
            Action::Spoken => {
                let spoken: Vec<String> = self.items().iter().map(spoken).collect();
                self.say(format!("spoken: {}", spoken.join(" | ")));
                Ok(())
            }
            Action::Press(key) => {
                let (named, text) = key_like(key);
                self.press(named, text, Modifiers::default())
            }
            Action::Value(label) => {
                let field = self.find("text_field", label)?;
                let found = self.items().into_iter().find(|i| i.node == field);
                self.say(format!("value: {}", found.expect("it was found").value));
                Ok(())
            }
            Action::Raw(_) | Action::Given(..) => Ok(()),
        }
    }

    fn say(&self, line: String) {
        self.printed.borrow_mut().push(line);
    }

    fn scene(&mut self) -> &mut Scene {
        self.rt.window_scene(self.window)
    }

    fn items(&mut self) -> Vec<Item> {
        items(self.scene())
    }

    /// The text of what is on the screen, as [`super::tree`] wants it.
    fn tree(&mut self) -> String {
        let scene = self.scene();
        let items = items(scene).into_iter().map(|item| {
            let (at, size) = scene.rect(item.node).unwrap_or_default();
            let place = [at.x, at.y, size.width, size.height].map(f64::from);
            (item.depth, spoken(&item), place)
        });
        super::tree(items)
    }

    fn find(&mut self, role: &str, label: &str) -> Result<NodeId, Ending> {
        let mut found = self.items();
        found.retain(|i| i.role.name() == role && i.label == label);
        match &found[..] {
            [one] => Ok(one.node),
            _ => stop("test.not_found"),
        }
    }

    /// Makes frames until none is needed.
    fn rest(&mut self) -> Result<(), Ending> {
        let mut frames = 0;
        while frames < FRAMES {
            frames += 1;
            let frame = self.rt.frame(self.window, self.now);
            match ending(&self.rt) {
                Ending::Fine => {}
                other => return Err(other),
            }
            if frame.next.is_none_or(|next| next > self.now) {
                // As in a test: works in the background arrive when nothing else is left, also what the system has done. How much time they get in a
                // window depends on the machine.
                if let Some((id, answer)) = self.rt.platform().finished() {
                    self.rt.finished(id, answer);
                } else if !self.rt.finish_work() {
                    break;
                }
                frames = 0;
            }
        }
        // Something still moves, and time stands still.
        Ok(())
    }

    fn input(&mut self, input: Input) -> Result<bool, Ending> {
        let is_used = self.rt.input(self.window, input);
        self.rest()?;
        Ok(is_used)
    }

    fn resize(&mut self, width: f32, height: f32) -> Result<(), Ending> {
        let size = Size::new(width, height);
        let (scale, insets) = (1.0, [0.0; 4]);
        self.input(Input::Resize {
            size,
            scale,
            insets,
        })
        .map(drop)
    }

    /// Lets time pass, and everything happen that waits for it.
    fn advance(&mut self, time: f64) -> Result<(), Ending> {
        let target = self.now + time;
        let mut moments = 0;
        while let Some(at) = self.rt.wake_at() {
            if at > target {
                break;
            }
            moments = if at > self.now { 0 } else { moments + 1 };
            if moments > MOMENTS {
                return stop("turn.endless");
            }
            self.now = self.now.max(at);
            let before = self.rt.steps();
            self.rt.wake(self.now);
            self.rest()?;
            if self.rt.steps() == before && self.rt.wake_at().is_some_and(|at| at <= self.now) {
                // Something waits for the next frame.
                if self.now + FRAME > target {
                    break;
                }
                self.now += FRAME;
            }
        }
        self.now = target;
        self.rest()
    }

    fn pointer(&mut self, action: PointerAction, position: Point) -> Result<(), Ending> {
        self.input(Input::Pointer {
            time: self.now,
            action,
            position,
            kind: PointerKind::Mouse,
            id: 0,
            button: Button::Primary,
            pressure: if action == PointerAction::Down {
                1.0
            } else {
                0.0
            },
            modifiers: Modifiers::default(),
        })
        .map(drop)
    }

    fn click(&mut self, node: NodeId) -> Result<(), Ending> {
        self.reveal(node)?;
        let now = self.now;
        let is_moving = self.rt.frame(self.window, now).next;
        let is_moving = is_moving.is_some_and(|next| next <= now);
        let scene = self.scene();
        let Some((at, size)) = scene.visible_part(node) else {
            return hidden(is_moving);
        };
        let middle = Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
        let mut hit = scene.view_at(middle);
        while hit.is_some_and(|view| view != node) {
            hit = hit.and_then(|view| scene.parent(view));
        }
        if hit.is_none() {
            return hidden(is_moving);
        }
        for action in [PointerAction::Move, PointerAction::Down, PointerAction::Up] {
            self.pointer(action, middle)?;
        }
        Ok(())
    }

    /// Scrolls until something can be seen.
    fn reveal(&mut self, node: NodeId) -> Result<(), Ending> {
        let mut around = self.scene().parent(node);
        while let Some(scroll) = around {
            let scene = self.scene();
            around = scene.parent(scroll);
            let Some((offset, viewport, _)) = scene.scroll_state(scroll) else {
                continue;
            };
            let (Some((at, size)), Some((corner, _))) = (scene.rect(node), scene.rect(scroll))
            else {
                return stop("test.gone");
            };
            let to = Point::new(
                offset.x + distance(at.x - corner.x, size.width, viewport.width),
                offset.y + distance(at.y - corner.y, size.height, viewport.height),
            );
            if to != offset {
                scene.scroll_to(scroll, to);
                self.rest()?;
            }
        }
        Ok(())
    }

    /// Presses a key. What it types goes into the text field with the focus if nothing uses the
    /// key.
    fn press(&mut self, named: NamedKey, text: &str, modifiers: Modifiers) -> Result<(), Ending> {
        let key = Key {
            named,
            text: Str::new(text),
            base: Str::new(&text.to_lowercase()),
            modifiers,
            repeated: false,
            command: modifiers.control,
        };
        let time = self.now;
        let up = key.clone();
        let is_used = self.rt.input(self.window, Input::Key { time, key });
        if !is_used && !text.is_empty() && !modifiers.control {
            self.rt.input(self.window, Input::Text(Str::new(text)));
        }
        self.rest()?;
        if self.scene().holds_keys() {
            self.rt.input(self.window, Input::KeyUp { time, key: up });
        }
        self.rest()
    }

    /// Replaces the text of a text field, one character after the other.
    fn fill(&mut self, field: NodeId, text: &str) -> Result<(), Ending> {
        self.scene().focus(Some(field), false);
        self.rest()?;
        if self.scene().focused() != Some(field) {
            return stop("test.gone");
        }
        let all = Modifiers {
            control: true,
            ..Modifiers::default()
        };
        self.press(NamedKey::Character, "a", all)?;
        if text.is_empty() {
            return self.press(NamedKey::Backspace, "", Modifiers::default());
        }
        for c in text.chars() {
            let named = if c == ' ' {
                NamedKey::Space
            } else {
                NamedKey::Character
            };
            self.press(named, c.encode_utf8(&mut [0; 4]), Modifiers::default())?;
        }
        Ok(())
    }
}

/// A key by its name in Mosaic, with what it types.
fn key_like(name: &str) -> (NamedKey, &'static str) {
    let named = match name {
        "space" => return (NamedKey::Space, " "),
        "enter" => NamedKey::Enter,
        "tab" => NamedKey::Tab,
        "escape" => NamedKey::Escape,
        "backspace" => NamedKey::Backspace,
        "delete" => NamedKey::Delete,
        "up" => NamedKey::Up,
        "down" => NamedKey::Down,
        "left" => NamedKey::Left,
        "right" => NamedKey::Right,
        "home" => NamedKey::Home,
        "end" => NamedKey::End,
        "page_up" => NamedKey::PageUp,
        "page_down" => NamedKey::PageDown,
        "f2" => NamedKey::F2,
        "f3" => NamedKey::F3,
        "f4" => NamedKey::F4,
        "f8" => NamedKey::F8,
        _ => NamedKey::Other,
    };
    (named, "")
}

/// How far to scroll along one axis, for something that starts at `at` in a part of the size
/// `room`.
fn distance(at: f32, size: f32, room: f32) -> f32 {
    let (start, end) = (at, at + size - room);
    if start < 0.0 && end < 0.0 {
        start.max(end)
    } else if start > 0.0 && end > 0.0 {
        start.min(end)
    } else {
        0.0
    }
}

fn property(scene: &Scene, node: NodeId, prop: PropId) -> String {
    match scene.prop(node, prop) {
        Value::Str(text) => text.as_str().to_string(),
        _ => String::new(),
    }
}

/// All text, in the order of the tree.
fn text(scene: &Scene) -> String {
    let is = |node, prop| matches!(scene.prop(node, prop), Value::Bool(true));
    let layers: Vec<NodeId> = scene.open_layers().collect();
    // Only what is in the modal layer in front, and in those in front of it.
    let front = layers.iter().rposition(|layer| is(*layer, PropId::Modal));
    let front = &layers[front.unwrap_or(layers.len())..];
    let mut all = String::new();
    let mut work = vec![(scene.root(), !front.is_empty())];
    while let Some((node, is_behind)) = work.pop() {
        if is(node, PropId::Hidden) || is(node, PropId::Inert) {
            continue;
        }
        let kind = scene.kind(node);
        let is_behind = match kind {
            Some(NodeKind::Layer) if !front.is_empty() => !front.contains(&node),
            _ => is_behind,
        };
        let from = work.len();
        work.extend(scene.children(node).map(|child| (child, is_behind)));
        work[from..].reverse();
        if is_behind {
            continue;
        }
        match kind {
            Some(NodeKind::Text) => {
                all.push(' ');
                all.push_str(&property(scene, node, PropId::Text));
            }
            Some(NodeKind::Span) => all.push_str(&property(scene, node, PropId::Text)),
            Some(NodeKind::TextInput) => {
                let value = property(scene, node, PropId::Value);
                all.push(' ');
                all.push_str(&if value.is_empty() {
                    property(scene, node, PropId::Placeholder)
                } else {
                    value
                });
            }
            _ => {}
        }
    }
    all
}

/// What a screen reader says for an item.
fn spoken(item: &Item) -> String {
    let role = match item.role {
        Role::Text | Role::Image | Role::Group => String::new(),
        Role::Heading if item.level != 0 => format!("heading level {}", item.level),
        role => role.name().replace('_', " "),
    };
    let say = |is: bool, word| if is { word } else { "" };
    let parts = [
        item.label.as_str(),
        &role,
        &item.value,
        match item.checked {
            Tristate::Unset => "",
            Tristate::Off => "not checked",
            Tristate::On => "checked",
            Tristate::Mixed => "partly checked",
        },
        say(item.selected, "selected"),
        match item.expanded {
            Tristate::Unset => "",
            Tristate::Off => "collapsed",
            Tristate::On | Tristate::Mixed => "expanded",
        },
        say(item.disabled, "disabled"),
        &item.hint,
    ];
    let said: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    said.join(", ")
}
