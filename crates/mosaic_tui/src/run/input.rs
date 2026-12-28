//! Gives a program what is pressed, typed and clicked.

use std::io;

use mosaic_scene::{Input, Key, NamedKey, Point, PointerAction, PointerKind, Str};

use super::Runner;
use crate::app::{App, Event, now};
use crate::input::{Item, Mouse, by_word};
use crate::screen::{CELL_HEIGHT, CELL_WIDTH};

/// How far the wheel scrolls with each step, in px.
const WHEEL: f32 = 48.0;

/// Two presses of Ctrl+C within this time always ask the program to close.
const TWICE: f64 = 1000.0;

/// For so many milliseconds between two frames, keys wait until the program has done what the one before asks for.
const SETTLING: f64 = 30.0;

impl<A: App> Runner<A> {
    pub(super) fn send(&mut self, input: Input) -> bool {
        self.app.event(&mut self.shell, Event::Input(input))
    }

    /// Brings the program up to date before it gets a key or a click, if something happened since the last frame: it is for what
    /// is there by now. A key can open a field that the next one belongs to, and both may arrive at once. A long text that comes
    /// as keys has to be let through, though.
    fn settle(&mut self) {
        if !self.shell.wants_frame || self.settling > SETTLING {
            return;
        }
        let from = now();
        self.draw(from);
        self.is_settled = true;
        self.settling += now() - from;
    }

    pub(super) fn take(&mut self, item: Item) -> io::Result<()> {
        if !matches!(item, Item::Mouse(Mouse::Wheel { .. })) {
            self.tell_wheel();
        }
        let is_click = |action| action == PointerAction::Down;
        if matches!(item, Item::Key(_) | Item::Paste(_))
            || matches!(item, Item::Mouse(Mouse::Pointer { action, .. }) if is_click(action))
        {
            self.settle();
        }
        match item {
            Item::Key(key) => self.press(key),
            Item::Released(key) => {
                let time = now();
                self.send(Input::KeyUp { time, key });
            }
            Item::Mouse(mouse) => self.point(mouse),
            Item::Focus(on) => {
                self.send(Input::WindowFocus(on));
            }
            Item::Paste(text) => {
                self.send(Input::Paste(text.as_str().into()));
            }
            Item::Reply(reply) => self.answer(&reply)?,
        }
        Ok(())
    }

    fn press(&mut self, key: Key) {
        let time = now();
        let held = key.modifiers;
        let shortcut = match held.control && !held.alt && !held.meta && !held.shift {
            true => key.base.chars().next(),
            false => None,
        };
        if shortcut == Some('c') {
            self.shell.waker.has_heard();
        }
        let is_second =
            shortcut == Some('c') && self.interrupted_at.is_some_and(|at| time < at + TWICE);
        self.interrupted_at = (shortcut == Some('c') && !is_second).then_some(time);
        // What it would type, if nothing else happens.
        let types = !key.text.is_empty() && !held.control && !held.meta && !held.alt;
        let text: Option<Str> = types.then(|| key.text.clone());
        let was_used = if key.named == NamedKey::Character && key.text.chars().nth(1).is_some() {
            // Text of an input method, not a key.
            false
        } else {
            let by_word = by_word(&key);
            let is_told = self.tells_release(&key);
            // Only if the program has nothing else for Alt.
            self.strike(time, key, is_told)
                || by_word.is_some_and(|key| self.strike(time, key, false))
        };
        if is_second || !was_used && shortcut == Some('c') {
            self.app.event(&mut self.shell, Event::CloseRequested);
        } else if was_used {
            // Nothing else has to happen.
        } else if let Some(text) = text {
            self.send(Input::Text(text));
        } else if shortcut == Some('z') && cfg!(unix) {
            self.shell.suspend();
        } else if shortcut == Some('l') {
            self.screen.forget();
        }
    }

    /// A key goes down, and up again at once if nobody tells when it is let go.
    fn strike(&mut self, time: f64, key: Key, is_told: bool) -> bool {
        let up = (!is_told).then(|| key.clone());
        let was_used = self.send(Input::Key { time, key });
        if let Some(key) = up.filter(|_| was_used) {
            self.send(Input::KeyUp { time, key });
        }
        was_used
    }

    /// Whether the terminal tells when this key is let go. Only the protocol of Kitty has that.
    fn tells_release(&self, key: &Key) -> bool {
        self.shell.capabilities.modern_keys
            && match key.named {
                // It leaves these out, so that they work in a shell after a program that has crashed.
                NamedKey::Enter | NamedKey::Tab | NamedKey::Backspace => false,
                // A sign that needs Shift comes as the sign, and goes as the key that has it.
                NamedKey::Character => key.base.chars().all(char::is_alphanumeric),
                _ => true,
            }
    }

    /// Where something in the terminal is, in px.
    fn position(&self, x: i32, y: i32) -> Point {
        let (width, height) = match self.shell.capabilities.cell {
            Some(cell) if self.shell.capabilities.fine_mouse => cell,
            // The left part of a cell, so that a click puts the caret before a letter.
            _ => {
                let at = |n: i32, part: f32| n as f32 + part;
                return Point::new(at(x, 0.4) * CELL_WIDTH, at(y, 0.5) * CELL_HEIGHT);
            }
        };
        let at = |n: i32, size: u32, px: f32| (n as f32 + 0.5) * px / size as f32;
        Point::new(at(x, width, CELL_WIDTH), at(y, height, CELL_HEIGHT))
    }

    fn point(&mut self, mouse: Mouse) {
        let time = now();
        match mouse {
            Mouse::Pointer {
                action,
                button,
                x,
                y,
                modifiers,
                ..
            } => {
                let position = self.position(x, y);
                let used = self.send(Input::Pointer {
                    time,
                    action,
                    position,
                    kind: PointerKind::Mouse,
                    id: 0,
                    button,
                    pressure: 0.5,
                    modifiers,
                });
                if used && action == PointerAction::Down {
                    self.interrupted_at = None;
                }
            }
            Mouse::Wheel {
                right,
                down,
                x,
                y,
                modifiers,
            } => {
                let step = Point::new(right as f32 * WHEEL, down as f32 * WHEEL);
                let at = self.position(x, y);
                match &mut self.wheel {
                    // Many steps can arrive at once.
                    Some((
                        Input::Wheel {
                            position,
                            delta,
                            modifiers: held,
                            ..
                        },
                        _,
                    )) if *position == at && *held == modifiers => {
                        (delta.x, delta.y) = (delta.x + step.x, delta.y + step.y);
                    }
                    _ => {
                        self.tell_wheel();
                        let input = Input::Wheel {
                            time,
                            position: at,
                            delta: step,
                            precise: false,
                            modifiers,
                        };
                        self.wheel = Some((input, at));
                    }
                }
            }
        }
    }

    /// Tells the steps of the wheel that came together.
    pub(super) fn tell_wheel(&mut self) {
        if let Some((input, _)) = self.wheel.take() {
            self.send(input);
        }
    }
}
