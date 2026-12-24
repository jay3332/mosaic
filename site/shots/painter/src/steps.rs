//! What a person does, as text: `click button:Add; type Milk; key Enter; wait 500ms; shot after.png`.
//!
//! | Step | What happens |
//! | --- | --- |
//! | `click T`, `right click T`, `double click T` | the mouse goes to `T` and clicks |
//! | `hover T` | the mouse goes to `T` and stays there |
//! | `press T`, `move T`, `release` | the parts of a click or a drag, for pictures in the middle of one |
//! | `drag T to U` | from one to the other, in several moves |
//! | `wheel T 300`, `wheel T 100,300` | turns the wheel over `T`: the content goes down by 300px, and to the right by 100px |
//! | `type some text` | types into what has the focus. In quotes, `\n`, `\t` and `;` can be a part of it |
//! | `key Control+Shift+Z`, `key Down 3` | presses a key, or several times |
//! | `wait 500ms`, `wait 2s` | the clock of the program goes on, and nobody really waits |
//! | `size 390x800` | the window gets another size |
//! | `choose notes/a.txt` | what the person chooses the next time that the program asks for a file, from those of `--files` |
//! | `list` | prints what is there, by role and label |
//! | `shot after.png` | takes a picture, in the folder of the last one |
//!
//! Steps stand behind each other with `;` or on lines of their own, and `# …` is a note.
//!
//! `T` and `U` say which view is meant: `button:Add` (role and label), `Add` (the label alone; a control rather than a text), `button` (the
//! role alone), `#name` (its `id`) or `300,120` (a point in the window). If no label is exactly like this, one that has it in it counts.
//! `button:Add@2` is the second of several, and `group:Drawing[40,30]` the point 40px to the right of and 30px below its corner, in place of its
//! middle. A view that is scrolled out of sight is scrolled into it first.

use mosaic_abi::{NodeKind, PropId, Role};
use mosaic_interp::testing::Item;
use mosaic_interp::tools::Action;
use mosaic_scene::{
    Button, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction, PointerKind, Size, Str,
    Value,
};

use crate::run::Window;
use crate::{Result, wrong};

/// How often a drag moves.
const MOVES: u8 = 10;
/// Between two things that a hand does, in ms.
const HAND: f64 = 16.0;
/// How many lines a message has at most that says what is there.
const LISTED: usize = 150;
/// Two clicks at one place that are further apart are no double click, in ms.
const APART: f64 = 600.0;

/// One thing to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Click {
        target: String,
        button: Button,
        times: u8,
    },
    Hover(String),
    Press(String),
    Move(String),
    Release,
    Drag(String, String),
    Wheel(String, Point),
    Type(String),
    Key(Key, u32),
    Wait(f64),
    Size(f32, f32),
    Choose(String),
    List,
    Shot(String),
}

/// Names of keys that don't type.
const KEYS: [(&str, NamedKey); 30] = {
    use NamedKey::*;
    [
        ("Enter", Enter),
        ("Tab", Tab),
        ("Space", Space),
        ("Escape", Escape),
        ("Backspace", Backspace),
        ("Delete", Delete),
        ("Up", Up),
        ("Down", Down),
        ("Left", Left),
        ("Right", Right),
        ("Home", Home),
        ("End", End),
        ("PageUp", PageUp),
        ("PageDown", PageDown),
        ("Insert", Insert),
        ("Menu", Menu),
        ("F1", F1),
        ("F2", F2),
        ("F3", F3),
        ("F4", F4),
        ("F5", F5),
        ("F6", F6),
        ("F7", F7),
        ("F8", F8),
        ("F9", F9),
        ("F10", F10),
        ("F11", F11),
        ("F12", F12),
        ("Esc", Escape),
        ("Return", Enter),
    ]
};

/// Takes a text apart at `;` and line ends that aren't in quotes.
fn split(text: &str) -> Vec<String> {
    let (mut all, mut is_quoted, mut is_escaped) = (vec![String::new()], false, false);
    for c in text.chars() {
        match c {
            ';' | '\n' if !is_quoted => {
                all.push(String::new());
                continue;
            }
            '"' if !is_escaped => is_quoted = !is_quoted,
            _ => {}
        }
        is_escaped = c == '\\' && !is_escaped;
        all.last_mut().expect("it starts with one").push(c);
    }
    let steps = all.iter().map(|step| step.trim());
    steps
        .filter(|step| !step.is_empty() && !step.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// `"a\nb"` without its quotes, and everything else as it is.
fn unquoted(text: &str) -> String {
    let Some(inner) = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return text.to_owned();
    };
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some(other) => other,
                None => '\\',
            },
            c => c,
        });
    }
    out
}

fn pair(text: &str, between: char) -> Option<(f32, f32)> {
    let (a, b) = text.split_once(between)?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// `500ms` or `2s`, in ms.
fn duration(text: &str) -> Option<f64> {
    match text.strip_suffix("ms") {
        Some(ms) => ms.trim().parse().ok(),
        None => text
            .strip_suffix('s')?
            .trim()
            .parse::<f64>()
            .ok()
            .map(|s| s * 1000.0),
    }
}

/// `Control+Shift+Z`.
fn key(text: &str) -> Result<Key> {
    let mut modifiers = Modifiers::default();
    let mut rest = text;
    while let Some((held, more)) = rest
        .split_once('+')
        .filter(|(held, more)| !held.is_empty() && !more.is_empty())
    {
        match held.to_lowercase().as_str() {
            "control" | "ctrl" => modifiers.control = true,
            "shift" => modifiers.shift = true,
            "alt" | "option" => modifiers.alt = true,
            "meta" | "command" | "cmd" => modifiers.meta = true,
            _ => {
                return wrong(format!(
                    "{held} can't be held; Control, Shift, Alt and Meta can"
                ));
            }
        }
        rest = more;
    }
    let named = KEYS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(rest));
    let (named, text) = match named {
        Some((_, NamedKey::Space)) => (NamedKey::Space, " ".to_owned()),
        Some((_, named)) => (*named, String::new()),
        None if rest.chars().count() == 1 => (NamedKey::Character, rest.to_owned()),
        None => {
            let names: Vec<_> = KEYS.iter().map(|(name, _)| *name).collect();
            return wrong(format!(
                "there is no key {rest}. There are single characters, and {}",
                names.join(", ")
            ));
        }
    };
    // `key P` is the key with a P on it, which types a small letter without Shift. Shortcuts have small letters even with it.
    let text = match modifiers {
        Modifiers {
            shift: true,
            control: false,
            meta: false,
            ..
        } => text.to_uppercase(),
        _ => text.to_lowercase(),
    };
    Ok(Key {
        named,
        text: Str::new(&text),
        modifiers,
        repeated: false,
        command: modifiers.control,
    })
}

impl Step {
    /// Reads several steps.
    pub fn all(text: &str) -> Result<Vec<Self>> {
        split(text).iter().map(|step| Self::one(step)).collect()
    }

    /// Reads one step.
    pub fn one(text: &str) -> Result<Self> {
        let failed = |why: &str| wrong(format!("the step `{text}`: {why}"));
        let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let rest = rest.trim();
        let click = |target: &str, button, times| {
            Ok(Self::Click {
                target: unquoted(target),
                button,
                times,
            })
        };
        let second = |name: &str| {
            rest.strip_prefix(name)
                .map(str::trim)
                .filter(|target| !target.is_empty())
        };
        if rest.is_empty() && !matches!(word, "release" | "list") {
            return failed("something is missing after it, or there is no such step");
        }
        match word {
            "click" => click(rest, Button::Primary, 1),
            "right" | "double" => match (second("click"), word) {
                (None, _) => {
                    failed("this could be `right click button:Add` or `double click button:Add`")
                }
                (Some(target), "right") => click(target, Button::Secondary, 1),
                (Some(target), _) => click(target, Button::Primary, 2),
            },
            "hover" => Ok(Self::Hover(unquoted(rest))),
            "press" => Ok(Self::Press(unquoted(rest))),
            "move" => Ok(Self::Move(unquoted(rest))),
            "release" => Ok(Self::Release),
            "drag" => match rest.split_once(" to ") {
                Some((from, to)) => Ok(Self::Drag(unquoted(from.trim()), unquoted(to.trim()))),
                None => failed("this could be `drag Milk to 300,120`"),
            },
            "wheel" => {
                let by = rest
                    .rsplit_once(char::is_whitespace)
                    .and_then(|(target, by)| {
                        let by = pair(by, ',').or_else(|| Some((0.0, by.parse().ok()?)))?;
                        Some((target.trim(), Point::new(by.0, by.1)))
                    });
                match by {
                    Some((target, by)) => Ok(Self::Wheel(unquoted(target), by)),
                    None => failed("this could be `wheel list:Notes 300`"),
                }
            }
            "type" => Ok(Self::Type(unquoted(rest))),
            "key" => {
                let (name, times) = match rest.rsplit_once(char::is_whitespace) {
                    Some((name, times)) => (
                        name.trim(),
                        times
                            .parse()
                            .map_err(|_| format!("the step `{text}`: {times} isn't a number"))?,
                    ),
                    None => (rest, 1),
                };
                Ok(Self::Key(key(name)?, times))
            }
            "wait" => duration(rest).map_or_else(
                || failed("this could be `wait 500ms` or `wait 2s`"),
                |ms| Ok(Self::Wait(ms)),
            ),
            "size" => pair(rest, 'x').map_or_else(
                || failed("this could be `size 390x800`"),
                |(w, h)| Ok(Self::Size(w, h)),
            ),
            "choose" => Ok(Self::Choose(unquoted(rest))),
            "list" => Ok(Self::List),
            "shot" => Ok(Self::Shot(unquoted(rest))),
            _ => failed(
                "there are click, right click, double click, hover, press, move, release, drag, wheel, type, key, wait, size, choose, list and shot",
            ),
        }
    }
}

/// A mouse and a keyboard.
pub struct Hands {
    at: Point,
    /// Where and when the last click was.
    clicked: Option<(Point, f64)>,
    is_down: bool,
}

impl Hands {
    pub fn new() -> Self {
        Self {
            at: Point::default(),
            clicked: None,
            is_down: false,
        }
    }

    /// Does one step, except for [`Step::List`] and [`Step::Shot`], which are for whoever has the files.
    pub fn act(&mut self, window: &mut Window, step: &Step) -> Result<()> {
        match step {
            Step::Click {
                target,
                button,
                times,
            } => {
                let at = self.go(window, target)?;
                let now = window.session.now();
                let is_again = |(before, when): (Point, f64)| {
                    (before.x - at.x).hypot(before.y - at.y) < 20.0 && now - when < APART
                };
                if self.clicked.is_some_and(is_again) {
                    window.wait(APART)?;
                }
                for _ in 0..*times {
                    self.mouse(window, PointerAction::Down, at, *button)?;
                    self.mouse(window, PointerAction::Up, at, *button)?;
                }
                self.clicked = Some((at, window.session.now()));
            }
            Step::Hover(target) | Step::Move(target) => drop(self.go(window, target)?),
            Step::Press(target) => {
                let at = self.go(window, target)?;
                self.mouse(window, PointerAction::Down, at, Button::Primary)?;
            }
            Step::Release => self.mouse(window, PointerAction::Up, self.at, Button::Primary)?,
            Step::Drag(from, to) => {
                let start = self.go(window, from)?;
                self.mouse(window, PointerAction::Down, start, Button::Primary)?;
                // Where it goes is only known now: things can make room as soon as something is held.
                let end = place(window, to, false)?;
                for n in 1..=MOVES {
                    let part = f32::from(n) / f32::from(MOVES);
                    let at = Point::new(
                        start.x + (end.x - start.x) * part,
                        start.y + (end.y - start.y) * part,
                    );
                    self.mouse(window, PointerAction::Move, at, Button::Primary)?;
                }
                self.mouse(window, PointerAction::Up, end, Button::Primary)?;
            }
            Step::Wheel(target, delta) => {
                let position = self.go(window, target)?;
                let time = window.session.now();
                window.session.input(Input::Wheel {
                    time,
                    position,
                    delta: *delta,
                    precise: true,
                    modifiers: Modifiers::default(),
                });
            }
            Step::Type(text) => {
                window.wait(HAND)?;
                if !window.takes_text() {
                    eprintln!(
                        "note: no field has the focus, so `type` presses keys that only the program itself can take"
                    );
                }
                let typed = window.session.act(&Action::Type(None, text.clone()));
                typed.map_err(|trap| trap.message().to_owned())?;
            }
            Step::Key(key, times) => {
                for _ in 0..*times {
                    self.key(window, key)?;
                }
            }
            Step::Wait(ms) => window.wait(*ms)?,
            Step::Size(width, height) => window.resize(*width, *height),
            Step::Choose(path) => window.choose(path)?,
            Step::List | Step::Shot(_) => {}
        }
        window.is_running()?;
        window.answer()
    }

    /// Moves the mouse to a view or point.
    fn go(&mut self, window: &mut Window, target: &str) -> Result<Point> {
        let at = place(window, target, !self.is_down)?;
        self.mouse(window, PointerAction::Move, at, Button::Primary)?;
        Ok(at)
    }

    fn mouse(
        &mut self,
        window: &mut Window,
        action: PointerAction,
        position: Point,
        button: Button,
    ) -> Result<()> {
        window.wait(HAND)?;
        self.at = position;
        match action {
            PointerAction::Down => self.is_down = true,
            PointerAction::Up => self.is_down = false,
            _ => {}
        }
        let input = Input::Pointer {
            time: window.session.now(),
            action,
            position,
            kind: PointerKind::Mouse,
            id: 0,
            button,
            pressure: if self.is_down { 1.0 } else { 0.0 },
            modifiers: Modifiers::default(),
        };
        window.session.input(input);
        window.is_running()
    }

    /// Presses a key. What it types goes into the field with the focus, unless something else has a use for the key.
    fn key(&mut self, window: &mut Window, key: &Key) -> Result<()> {
        window.wait(HAND)?;
        let held = key.modifiers;
        let types = !(key.text.is_empty() || held.control || held.meta);
        let is_used = window.session.input(Input::Key {
            time: window.session.now(),
            key: key.clone(),
        });
        if types && !is_used {
            window.session.input(Input::Text(key.text.clone()));
        }
        if !is_used && window.scene().focused().is_none() {
            let name = KEYS
                .iter()
                .find(|(_, named)| *named == key.named)
                .map_or(key.text.as_str(), |(name, _)| name);
            eprintln!("note: nothing has the focus, and nobody has used the key {name}");
        }
        window.is_running()
    }
}

/// How well an item fits, the best first. Nothing if it doesn't.
fn fit(item: &Item, role: Option<Role>, label: &str) -> Option<u8> {
    if role.is_some_and(|role| role != item.role) {
        return None;
    }
    let is_plain = u8::from(
        matches!(
            item.role,
            Role::Text | Role::Group | Role::Heading | Role::Image
        ) && role.is_none(),
    );
    if item.label == label || label.is_empty() {
        Some(is_plain)
    } else {
        item.label
            .to_lowercase()
            .contains(&label.to_lowercase())
            .then_some(2 + is_plain)
    }
}

/// The view that is meant.
fn find(window: &mut Window, target: &str) -> Result<NodeId> {
    let (name, nth) = match target.rsplit_once('@') {
        Some((name, nth)) if nth.parse::<usize>().is_ok_and(|nth| nth > 0) => {
            (name, nth.parse().expect("it was just read"))
        }
        _ => (target, 1),
    };
    let mut found = Vec::new();
    if let Some(id) = name.strip_prefix('#') {
        let scene = window.scene();
        let mut work = vec![scene.root()];
        while let Some(node) = work.pop() {
            if matches!(scene.prop(node, PropId::Id), Value::Str(of) if of.as_str() == id) {
                found.push(node);
            }
            work.extend(scene.children(node));
        }
    } else {
        let role = name
            .split_once(':')
            .and_then(|(role, label)| Some((Some(Role::from_name(role.trim())?), label.trim())));
        let items = window.session.items();
        let of = |role: Option<Role>, label: &str| {
            let fits: Vec<_> = items
                .iter()
                .filter_map(|item| Some((fit(item, role, label)?, item.node)))
                .collect();
            let best = fits.iter().map(|(fit, _)| *fit).min();
            fits.into_iter()
                .filter(|(fit, _)| Some(*fit) == best)
                .map(|(_, node)| node)
                .collect::<Vec<_>>()
        };
        let (role, label) = role.unwrap_or((None, name));
        found = of(role, label);
        if found.is_empty()
            && let Some(role) = Role::from_name(name)
        {
            found = of(Some(role), "");
        }
    }
    match found.get(nth - 1) {
        Some(node) => Ok(*node),
        None => {
            let there = window.list();
            // Enough to find the right name, and not all cells of a table.
            let mut shown: Vec<_> = there.lines().take(LISTED).collect();
            let more = there.lines().count() - shown.len();
            let more = format!("  … and {more} more, which `--list` shows");
            if there.lines().count() > LISTED {
                shown.push(&more);
            }
            let count = if found.is_empty() {
                "nothing".to_owned()
            } else {
                format!("only {}", found.len())
            };
            wrong(format!(
                "there is {count} for `{target}`. On the screen are:\n{}",
                shown.join("\n")
            ))
        }
    }
}

/// Where the mouse goes for `x,y` or a view: the middle of the part that can be seen.
fn place(window: &mut Window, target: &str, may_scroll: bool) -> Result<Point> {
    if let Some((x, y)) = pair(target, ',') {
        return Ok(Point::new(x, y));
    }
    let inside = target
        .strip_suffix(']')
        .and_then(|rest| rest.rsplit_once('['));
    let inside = inside.and_then(|(target, point)| Some((target, pair(point, ',')?)));
    let node = find(window, inside.map_or(target, |(target, _)| target))?;
    if may_scroll {
        reveal(window, node)?;
    }
    if let Some((_, (x, y))) = inside {
        let corner = window
            .scene()
            .rect(node)
            .map_or(Point::default(), |(at, _)| at);
        return Ok(Point::new(corner.x + x, corner.y + y));
    }
    let Some((at, size)) = window.scene().visible_part(node) else {
        return wrong(format!(
            "`{target}` is there, but nothing of it can be seen"
        ));
    };
    let middle = Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
    let scene = window.scene();
    let mut hit = scene.view_at(middle);
    while let Some(view) = hit.filter(|view| *view != node) {
        hit = scene.parent(view);
    }
    if hit.is_none() {
        eprintln!("note: something else is in front of the middle of `{target}`");
    }
    Ok(middle)
}

/// Moves the scrolls around a view as little as needed to show it.
fn reveal(window: &mut Window, node: NodeId) -> Result<()> {
    let mut at = node;
    let mut has_moved = false;
    loop {
        let scene = window.scene();
        let Some(around) = scene
            .parent(at)
            .filter(|_| scene.kind(at) != Some(NodeKind::Layer))
        else {
            break;
        };
        at = around;
        let Some((offset, room, _)) = scene.scroll_state(around) else {
            continue;
        };
        let (Some((view, size)), Some((corner, _))) = (scene.rect(node), scene.rect(around)) else {
            break;
        };
        let to = Point::new(
            offset.x + distance(view.x - corner.x, size.width, room.width),
            offset.y + distance(view.y - corner.y, size.height, room.height),
        );
        if to != offset {
            scene.scroll_to(around, to);
            has_moved = true;
            // The next one has to know where the view is now.
            window.wait(HAND)?;
        }
    }
    if has_moved {
        window.wait(HAND)?;
    }
    Ok(())
}

/// How far to scroll along one axis, for something that starts at `at` in a part of the size `room`.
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

/// The size of a window with this text: `1280x800`.
pub fn size(text: &str) -> Result<Size> {
    match pair(text, 'x') {
        Some((width, height)) => Ok(Size::new(width, height)),
        None => wrong(format!("{text} isn't a size like 1280x800")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps() {
        let all = Step::all("click button:Add; type \"a; \\\"b\\\"\\n\"\n# a note\nkey Control+Shift+Z; key Down 3; wait 1.5s").unwrap();
        assert_eq!(all.len(), 5);
        assert_eq!(
            all[0],
            Step::Click {
                target: "button:Add".into(),
                button: Button::Primary,
                times: 1
            }
        );
        assert_eq!(all[1], Step::Type("a; \"b\"\n".into()));
        let Step::Key(key, 1) = &all[2] else {
            panic!("{:?}", all[2])
        };
        assert_eq!(
            (key.text.as_str(), key.modifiers.shift, key.command),
            ("z", true, true)
        );
        let Step::Key(key, 3) = &all[3] else {
            panic!("{:?}", all[3])
        };
        assert_eq!(key.named, NamedKey::Down);
        assert_eq!(all[4], Step::Wait(1500.0));
    }

    #[test]
    fn more_steps() {
        assert_eq!(
            Step::one("drag Milk to 3,4"),
            Ok(Step::Drag("Milk".into(), "3,4".into()))
        );
        assert_eq!(
            Step::one("wheel list:My notes 300"),
            Ok(Step::Wheel("list:My notes".into(), Point::new(0.0, 300.0)))
        );
        assert_eq!(Step::one("size 390x800"), Ok(Step::Size(390.0, 800.0)));
        for text in [
            "click",
            "jump button",
            "wait long",
            "key Hyper+A",
            "drag Milk",
        ] {
            assert!(Step::one(text).is_err(), "{text}");
        }
    }
}
