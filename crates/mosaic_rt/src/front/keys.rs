//! From the words of `mosaic_shell` to those of `mosaic_scene`, and back.

use std::ops::Range;

use mosaic_scene::{Input, Key, Modifiers, NamedKey, Point, Size, Str, TextInputState};
use mosaic_shell as shell;

fn point(p: shell::Point) -> Point {
    Point::new(p.x, p.y)
}

fn modifiers(m: shell::Modifiers) -> Modifiers {
    Modifiers {
        shift: m.shift,
        control: m.control,
        alt: m.alt,
        meta: m.meta,
    }
}

pub(super) fn resize(metrics: &shell::Metrics) -> Input {
    let safe = metrics.safe_area;
    Input::Resize {
        size: Size::new(metrics.size.width, metrics.size.height),
        scale: metrics.scale,
        // The keyboard covers the lower edge with everything that is there.
        insets: [
            safe.top,
            safe.right,
            safe.bottom.max(metrics.keyboard),
            safe.left,
        ],
    }
}

/// None for buttons that programs don't hear of.
pub(super) fn pointer(p: &shell::Pointer) -> Option<Input> {
    use mosaic_scene::{Button, PointerAction, PointerKind};
    let button = match p.button {
        None | Some(shell::Button::Primary) => Button::Primary,
        Some(shell::Button::Secondary) => Button::Secondary,
        Some(shell::Button::Middle) => Button::Middle,
        Some(shell::Button::Back | shell::Button::Forward) => return None,
    };
    Some(Input::Pointer {
        time: p.time,
        action: match p.phase {
            shell::PointerPhase::Move => PointerAction::Move,
            shell::PointerPhase::Down => PointerAction::Down,
            shell::PointerPhase::Up => PointerAction::Up,
            shell::PointerPhase::Leave => PointerAction::Leave,
            shell::PointerPhase::Cancel => PointerAction::Cancel,
        },
        position: point(p.position),
        kind: match p.kind {
            shell::PointerKind::Mouse => PointerKind::Mouse,
            shell::PointerKind::Touch => PointerKind::Touch,
            shell::PointerKind::Pen => PointerKind::Pen,
        },
        id: p.id as i32,
        button,
        pressure: p.pressure,
        modifiers: modifiers(p.modifiers),
    })
}

/// px in a line that a wheel scrolls: three of them are the 100 px of browsers.
const LINE: f32 = 100.0 / 3.0;

pub(super) fn wheel(w: &shell::Wheel) -> Input {
    let precise = w.unit == shell::WheelUnit::Pixels;
    let by = if precise { 1.0 } else { LINE };
    Input::Wheel {
        time: w.time,
        position: point(w.position),
        delta: Point::new(w.delta.x * by, w.delta.y * by),
        precise,
        modifiers: modifiers(w.modifiers),
    }
}

/// Escape alone, as somebody presses it who goes back with a finger.
pub(super) fn escape() -> Key {
    Key {
        named: NamedKey::Escape,
        ..Key::default()
    }
}

/// None for keys that are only held with others, and those that an input method uses.
fn named(key: shell::NamedKey) -> Option<NamedKey> {
    use shell::NamedKey as From;
    Some(match key {
        From::Character => NamedKey::Character,
        From::Enter => NamedKey::Enter,
        From::Tab => NamedKey::Tab,
        From::Space => NamedKey::Space,
        // The button of a phone closes what Escape closes.
        From::Escape => NamedKey::Escape,
        From::Back if cfg!(target_os = "android") => NamedKey::Escape,
        From::Backspace => NamedKey::Backspace,
        From::Delete => NamedKey::Delete,
        From::Up => NamedKey::Up,
        From::Down => NamedKey::Down,
        From::Left => NamedKey::Left,
        From::Right => NamedKey::Right,
        From::Home => NamedKey::Home,
        From::End => NamedKey::End,
        From::PageUp => NamedKey::PageUp,
        From::PageDown => NamedKey::PageDown,
        From::Insert => NamedKey::Insert,
        From::Menu => NamedKey::Menu,
        From::F1 => NamedKey::F1,
        From::F2 => NamedKey::F2,
        From::F3 => NamedKey::F3,
        From::F4 => NamedKey::F4,
        From::F5 => NamedKey::F5,
        From::F6 => NamedKey::F6,
        From::F7 => NamedKey::F7,
        From::F8 => NamedKey::F8,
        From::F9 => NamedKey::F9,
        From::F10 => NamedKey::F10,
        From::F11 => NamedKey::F11,
        From::F12 => NamedKey::F12,
        From::Dead | From::Process => return None,
        key if is_held(key) => return None,
        _ => NamedKey::Other,
    })
}

/// Whether a key does nothing alone.
fn is_held(key: shell::NamedKey) -> bool {
    use shell::NamedKey as From;
    matches!(
        key,
        From::Shift
            | From::Control
            | From::Alt
            | From::AltGraph
            | From::Meta
            | From::CapsLock
            | From::NumLock
            | From::ScrollLock
    )
}

/// What a key that goes down or up is for the scene, and what it types if nothing uses it.
pub(super) fn key(k: &shell::Key) -> Option<(Input, Option<Input>)> {
    if is_held(k.named) && !k.repeat {
        let input = Input::HeldKey {
            is_alt: k.named == shell::NamedKey::Alt,
            pressed: k.pressed,
            modifiers: modifiers(k.modifiers),
        };
        return Some((input, None));
    }
    let named = named(k.named)?;
    let typed = k.text.chars().next().filter(|c| !c.is_control());
    let (text, base) = match named {
        NamedKey::Character if typed.is_none() => (&*k.character, &*k.base),
        NamedKey::Character => (&*k.text, &*k.base),
        NamedKey::Space => (" ", " "),
        _ => ("", ""),
    };
    let key = Key {
        named,
        text: Str::new(text),
        base: Str::new(base),
        modifiers: modifiers(k.modifiers),
        repeated: k.repeat,
        command: k.shortcut,
    };
    if !k.pressed {
        return Some((Input::KeyUp { time: k.time, key }, None));
    }
    let typed = typed.filter(|_| !k.shortcut);
    Some((
        Input::Key { time: k.time, key },
        typed.map(|_| Input::Text(Str::new(&k.text))),
    ))
}

/// How many characters are before a place in a text.
fn characters(text: &str, bytes: usize) -> u32 {
    let mut end = bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].chars().count() as u32
}

/// Where a character starts.
fn bytes(text: &str, characters: u32) -> usize {
    let mut starts = text.char_indices().map(|(at, _)| at);
    starts.nth(characters as usize).unwrap_or(text.len())
}

/// What an input method does, for the field whose text it was told.
pub(super) fn ime(event: &shell::Ime, field: &str) -> Input {
    let range = |text: &str, part: &Range<usize>| {
        (characters(text, part.start), characters(text, part.end))
    };
    match event {
        shell::Ime::Preedit {
            text,
            cursor,
            replace,
        } => Input::Compose {
            text: Str::new(text),
            over: replace.as_ref().map(|part| range(field, part)),
            selection: cursor.as_ref().map(|part| range(text, part)),
        },
        shell::Ime::Commit { text, replace } => {
            let text = Str::new(text);
            match replace.as_ref().map(|part| range(field, part)) {
                Some((from, to)) => Input::Replace { from, to, text },
                None => Input::Text(text),
            }
        }
        shell::Ime::Select(selected) => {
            let (from, to) = range(field, selected);
            Input::Select(from, to)
        }
    }
}

pub(super) fn text_input(state: &TextInputState) -> shell::TextInput {
    use mosaic_abi::InputKind;
    use shell::Purpose;
    let (at, size) = state.caret;
    let text = state.text.as_str();
    shell::TextInput {
        caret: shell::Rect::new(at.x, at.y, size.width, size.height),
        purpose: match state.kind {
            InputKind::Text => Purpose::Text,
            InputKind::Email => Purpose::Email,
            InputKind::Url => Purpose::Url,
            InputKind::Phone => Purpose::Phone,
            InputKind::Number => Purpose::Number,
            InputKind::Decimal => Purpose::Decimal,
            InputKind::Search => Purpose::Search,
            InputKind::Password | InputKind::NewPassword => Purpose::Password,
            InputKind::OneTimeCode => Purpose::OneTimeCode,
            InputKind::Name => Purpose::Name,
            InputKind::Username => Purpose::Username,
            InputKind::GivenName => Purpose::GivenName,
            InputKind::FamilyName => Purpose::FamilyName,
            InputKind::Organization => Purpose::Organization,
            InputKind::Street => Purpose::Street,
            InputKind::City => Purpose::City,
            InputKind::Region => Purpose::Region,
            InputKind::PostalCode => Purpose::PostalCode,
            InputKind::Country => Purpose::Country,
            InputKind::CardName => Purpose::CardName,
            InputKind::CardNumber => Purpose::CardNumber,
            InputKind::CardExpiry => Purpose::CardExpiry,
            InputKind::CardCode => Purpose::CardCode,
        },
        multiline: state.multiline,
        enter_submits: state.enter_submits,
        text: text.to_owned(),
        selection: (
            bytes(text, state.selection.0),
            bytes(text, state.selection.1),
        ),
    }
}

pub(super) fn cursor(cursor: mosaic_abi::Cursor) -> shell::Cursor {
    use mosaic_abi::Cursor;
    match cursor {
        Cursor::Auto | Cursor::Arrow => shell::Cursor::Arrow,
        Cursor::Pointer => shell::Cursor::Pointer,
        Cursor::Text => shell::Cursor::Text,
        Cursor::Grab => shell::Cursor::Grab,
        Cursor::Grabbing => shell::Cursor::Grabbing,
        Cursor::Crosshair => shell::Cursor::Crosshair,
        Cursor::Move => shell::Cursor::Move,
        Cursor::ResizeHorizontal => shell::Cursor::ResizeHorizontal,
        Cursor::ResizeVertical => shell::Cursor::ResizeVertical,
        Cursor::ResizeDiagonalUp => shell::Cursor::ResizeRising,
        Cursor::ResizeDiagonalDown => shell::Cursor::ResizeFalling,
        Cursor::NotAllowed => shell::Cursor::NotAllowed,
        Cursor::Wait => shell::Cursor::Wait,
        Cursor::Hidden => shell::Cursor::Hidden,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_type() {
        let press = |named, character: &str, text: &str, shortcut| shell::Key {
            pressed: true,
            named,
            character: character.into(),
            base: character.to_lowercase(),
            text: text.into(),
            shortcut,
            ..shell::Key::default()
        };
        let both = |k: &shell::Key| {
            let (input, typed) = key(k)?;
            let Input::Key { key, .. } = input else {
                panic!("a key")
            };
            let typed = typed.map(|input| match input {
                Input::Text(text) => text.as_str().to_owned(),
                _ => panic!("a text"),
            });
            assert_eq!(key.base.as_str(), key.text.as_str().to_lowercase());
            Some((key.named, key.text.as_str().to_owned(), typed))
        };
        let character = shell::NamedKey::Character;
        let a = both(&press(character, "A", "A", false)).unwrap();
        assert_eq!(a, (NamedKey::Character, "A".into(), Some("A".into())));
        // A shortcut types nothing, but says what it would.
        let copy = both(&press(character, "C", "", true)).unwrap();
        assert_eq!(copy, (NamedKey::Character, "C".into(), None));
        let space = both(&press(shell::NamedKey::Space, "", " ", false)).unwrap();
        assert_eq!(space, (NamedKey::Space, " ".into(), Some(" ".into())));
        // Enter is a line only for a field that wants lines: the scene knows.
        let enter = both(&press(shell::NamedKey::Enter, "", "\r", false)).unwrap();
        assert_eq!(enter, (NamedKey::Enter, String::new(), None));
    }

    #[test]
    fn keys_that_are_let_go() {
        let up = shell::Key {
            named: shell::NamedKey::Character,
            character: "A".into(),
            base: "a".into(),
            ..shell::Key::default()
        };
        let Some((Input::KeyUp { key: up, .. }, None)) = key(&up) else {
            panic!("a key that is let go, and types nothing")
        };
        assert_eq!((up.named, up.base.as_str()), (NamedKey::Character, "a"));
    }

    #[test]
    fn keys_that_do_nothing_alone() {
        let held = |named, repeat| {
            let one = shell::Key {
                named,
                repeat,
                pressed: true,
                ..shell::Key::default()
            };
            match key(&one)? {
                (
                    Input::HeldKey {
                        is_alt,
                        pressed: true,
                        ..
                    },
                    None,
                ) => Some(is_alt),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(held(shell::NamedKey::Alt, false), Some(true));
        assert_eq!(held(shell::NamedKey::AltGraph, false), Some(false));
        assert_eq!(held(shell::NamedKey::Shift, false), Some(false));
        assert_eq!(held(shell::NamedKey::Alt, true), None);
        assert_eq!(held(shell::NamedKey::Dead, false), None);
    }

    #[test]
    fn places_in_texts() {
        let text = "aä𝄞b";
        assert_eq!(
            [0, 1, 3, 7, 8, 99].map(|b| characters(text, b)),
            [0, 1, 2, 3, 4, 4]
        );
        // Inside of a character is before it.
        assert_eq!(characters(text, 5), 2);
        assert_eq!(
            [0, 1, 2, 3, 4, 9].map(|c| bytes(text, c)),
            [0, 1, 3, 7, 8, 8]
        );
        let commit = shell::Ime::Commit {
            text: "x".into(),
            replace: Some(1..7),
        };
        let input = ime(&commit, text);
        assert!(matches!(input, Input::Replace { from: 1, to: 3, .. }));
        let again = shell::Ime::Preedit {
            text: "ä𝄞".into(),
            cursor: Some(2..6),
            replace: Some(1..7),
        };
        let Input::Compose {
            over, selection, ..
        } = ime(&again, text)
        else {
            panic!("composing")
        };
        assert_eq!((over, selection), (Some((1, 3)), Some((1, 2))));
    }
}
