//! What a person does, from the events of a browser.

use mosaic_base::json::Json;
use mosaic_interp::Str;
use mosaic_scene::{
    Button, Input, Key, Modifiers, NamedKey, Point, PointerAction, PointerKind, Size,
};
use mosaic_tools::Failure;

use crate::play::{Result, needed, optional};

/// What `KeyboardEvent.key` is called for keys that type nothing.
const KEYS: [(&str, NamedKey); 28] = [
    ("Enter", NamedKey::Enter),
    ("Tab", NamedKey::Tab),
    (" ", NamedKey::Space),
    ("Escape", NamedKey::Escape),
    ("Backspace", NamedKey::Backspace),
    ("Delete", NamedKey::Delete),
    ("ArrowUp", NamedKey::Up),
    ("ArrowDown", NamedKey::Down),
    ("ArrowLeft", NamedKey::Left),
    ("ArrowRight", NamedKey::Right),
    ("Home", NamedKey::Home),
    ("End", NamedKey::End),
    ("PageUp", NamedKey::PageUp),
    ("PageDown", NamedKey::PageDown),
    ("Insert", NamedKey::Insert),
    ("ContextMenu", NamedKey::Menu),
    ("F1", NamedKey::F1),
    ("F2", NamedKey::F2),
    ("F3", NamedKey::F3),
    ("F4", NamedKey::F4),
    ("F5", NamedKey::F5),
    ("F6", NamedKey::F6),
    ("F7", NamedKey::F7),
    ("F8", NamedKey::F8),
    ("F9", NamedKey::F9),
    ("F10", NamedKey::F10),
    ("F11", NamedKey::F11),
    ("F12", NamedKey::F12),
];

/// Reads one event. The documentation of the crate has their form. The program was started at `start`.
///
/// A key that types something is two: the second counts if nothing in the program has a use for the first.
pub(super) fn read(event: &Json, start: f64) -> Result<Vec<Input>> {
    let number = |name: &str| needed(event, name, Json::as_f64, "a number");
    let maybe = |name: &str| optional(event, name, Json::as_f64, "a number");
    let word = |name: &str| needed(event, name, Json::as_str, "a string");
    let flag = |name: &str| {
        optional(event, name, Json::as_bool, "true or false").map(Option::unwrap_or_default)
    };
    let point = |x: &str, y: &str| Ok(Point::new(number(x)? as f32, number(y)? as f32));
    let modifiers = || {
        Ok(Modifiers {
            shift: flag("shift")?,
            control: flag("control")?,
            alt: flag("alt")?,
            meta: flag("meta")?,
        })
    };
    let time = || number("time").map(|time| time - start);
    let what = word("event")?;
    Ok(vec![match what {
        "down" | "move" | "up" | "cancel" | "leave" => Input::Pointer {
            time: time()?,
            action: match what {
                "down" => PointerAction::Down,
                "move" => PointerAction::Move,
                "up" => PointerAction::Up,
                "cancel" => PointerAction::Cancel,
                _ => PointerAction::Leave,
            },
            position: point("x", "y")?,
            kind: match optional(event, "kind", Json::as_str, "a string")? {
                Some("touch") => PointerKind::Touch,
                Some("pen") => PointerKind::Pen,
                _ => PointerKind::Mouse,
            },
            id: maybe("id")?.unwrap_or(0.0) as i32,
            button: match maybe("button")? {
                Some(2.0) => Button::Secondary,
                Some(1.0) => Button::Middle,
                _ => Button::Primary,
            },
            pressure: maybe("pressure")?.unwrap_or(0.5) as f32,
            modifiers: modifiers()?,
        },
        "wheel" => Input::Wheel {
            time: time()?,
            position: point("x", "y")?,
            delta: point("dx", "dy")?,
            precise: flag("precise")?,
            modifiers: modifiers()?,
        },
        "key" | "key_up" => {
            let (name, command) = (word("key")?, flag("command")?);
            let known = KEYS.iter().find(|(other, _)| *other == name);
            let named = match known {
                Some((_, named)) => *named,
                None if name.chars().count() == 1 => NamedKey::Character,
                None => NamedKey::Other,
            };
            let modifiers = modifiers()?;
            let text = match named {
                NamedKey::Character | NamedKey::Space => name,
                _ => "",
            };
            let base = match event.get("base") {
                Some(_) if !text.is_empty() => word("base")?.to_owned(),
                _ => text.to_lowercase(),
            };
            let (time, key) = (
                time()?,
                Key {
                    named,
                    text: Str::new(text),
                    base: Str::new(&base),
                    modifiers,
                    repeated: flag("repeated")?,
                    command,
                },
            );
            if what == "key_up" {
                return Ok(vec![Input::KeyUp { time, key }]);
            }
            let key = Input::Key { time, key };
            if text.is_empty() || command || modifiers.alt {
                return Ok(vec![key]);
            }
            return Ok(vec![key, Input::Text(Str::new(text))]);
        }
        "text" => Input::Text(Str::new(word("text")?)),
        "compose" => {
            let text = word("text")?;
            let end = text.chars().count() as u32;
            Input::Compose {
                text: Str::new(text),
                over: None,
                selection: Some((end, end)),
            }
        }
        "paste" => Input::Paste(Str::new(word("text")?)),
        "focus" => Input::WindowFocus(flag("has")?),
        "shown" => Input::WindowShown(flag("is")?),
        "resize" => Input::Resize {
            size: Size::new(number("width")? as f32, number("height")? as f32),
            scale: maybe("scale")?.unwrap_or(1.0) as f32,
            insets: [0.0; 4],
        },
        _ => return Err(Failure::usage(format!("there is no event `{what}`"))),
    }])
}
