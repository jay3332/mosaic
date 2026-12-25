//! Keys, in all the ways in which terminals have sent them since 1978.

use mosaic_scene::{Key, Modifiers, NamedKey};

use super::Sequence;

/// A key that types nothing.
pub(super) fn named(named: NamedKey) -> Key {
    Key {
        named,
        ..Key::default()
    }
}

/// A key that types a character. What it types without Shift is only known for letters.
pub(super) fn typed(c: char) -> Key {
    Key {
        named: match c {
            ' ' => NamedKey::Space,
            _ => NamedKey::Character,
        },
        text: (&*c.encode_utf8(&mut [0; 4])).into(),
        base: c.to_lowercase().collect::<String>().as_str().into(),
        modifiers: Modifiers {
            shift: c.is_uppercase(),
            ..Modifiers::default()
        },
        ..Key::default()
    }
}

pub(super) fn with_alt(mut key: Key) -> Key {
    key.modifiers.alt = true;
    key
}

/// A character with keys held.
fn with(c: char, modifiers: Modifiers) -> Key {
    let mut key = typed(c);
    key.modifiers = modifiers;
    key.command = modifiers.control;
    key
}

const CONTROL: Modifiers = Modifiers {
    shift: false,
    control: true,
    alt: false,
    meta: false,
};

/// A control character.
pub(super) fn control(b: u8) -> Key {
    let held = |key: NamedKey, modifiers: Modifiers| Key {
        modifiers,
        command: modifiers.control,
        ..named(key)
    };
    match b {
        0 => with(' ', CONTROL),
        // What Ctrl with Backspace sends.
        0x08 => held(NamedKey::Backspace, CONTROL),
        b'\t' => named(NamedKey::Tab),
        // Not what the Enter key sends, but what people let Shift with Enter send.
        b'\n' => held(
            NamedKey::Enter,
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        ),
        b'\r' => named(NamedKey::Enter),
        0x1b => named(NamedKey::Escape),
        0x7f => named(NamedKey::Backspace),
        0x1f => with('/', CONTROL),
        1..0x1b => with(char::from(b'a' + b - 1), CONTROL),
        _ => with(char::from(b + 0x40), CONTROL),
    }
}

/// What Ghostty sends for Command with Left, Right and Backspace, since that is what shells know.
pub(super) fn for_command(b: u8) -> Option<Key> {
    Some(match b {
        1 => named(NamedKey::Home),
        5 => named(NamedKey::End),
        // All before the caret, as `mosaic_scene` knows it.
        0x15 => Key {
            modifiers: Modifiers {
                shift: true,
                ..CONTROL
            },
            command: true,
            ..named(NamedKey::Backspace)
        },
        _ => return None,
    })
}

/// On a Mac, Option moves by words where Control does it elsewhere, which there changes the desktop. Terminals send Alt
/// with the arrow, or what shells know: `ESC b`, `ESC f` and `ESC d`.
pub(crate) fn by_word(key: &Key) -> Option<Key> {
    let held = key.modifiers;
    if !held.alt || held.control || held.meta {
        return None;
    }
    let name = match (key.named, &*key.base) {
        (name @ (NamedKey::Left | NamedKey::Right | NamedKey::Backspace | NamedKey::Delete), _) => {
            name
        }
        (NamedKey::Character, "b") => NamedKey::Left,
        (NamedKey::Character, "f") => NamedKey::Right,
        (NamedKey::Character, "d") => NamedKey::Delete,
        _ => return None,
    };
    Some(Key {
        modifiers: Modifiers {
            shift: held.shift,
            ..CONTROL
        },
        command: true,
        repeated: key.repeated,
        ..named(name)
    })
}

fn modifiers(number: u32) -> Modifiers {
    let bits = number.saturating_sub(1);
    Modifiers {
        shift: bits & 1 != 0,
        alt: bits & 2 != 0,
        control: bits & 4 != 0,
        // What is called Super there, and two more that hardly any keyboard has.
        meta: bits & (8 | 16 | 32) != 0,
    }
}

/// Whether Caps Lock is on.
fn has_caps_lock(number: u32) -> bool {
    number.saturating_sub(1) & 64 != 0
}

const FUNCTIONS: [NamedKey; 12] = [
    NamedKey::F1,
    NamedKey::F2,
    NamedKey::F3,
    NamedKey::F4,
    NamedKey::F5,
    NamedKey::F6,
    NamedKey::F7,
    NamedKey::F8,
    NamedKey::F9,
    NamedKey::F10,
    NamedKey::F11,
    NamedKey::F12,
];

/// The last letter of the sequences of keys without a number.
fn by_letter(letter: u8) -> Option<NamedKey> {
    Some(match letter {
        b'A' => NamedKey::Up,
        b'B' => NamedKey::Down,
        b'C' => NamedKey::Right,
        b'D' => NamedKey::Left,
        b'F' => NamedKey::End,
        b'H' => NamedKey::Home,
        b'P' => NamedKey::F1,
        b'Q' => NamedKey::F2,
        b'R' => NamedKey::F3,
        b'S' => NamedKey::F4,
        b'Z' => NamedKey::Tab,
        // The middle of the keypad.
        b'E' => NamedKey::Other,
        _ => return None,
    })
}

/// The number in the sequences that end with `~`.
fn by_number(number: u32) -> Option<NamedKey> {
    Some(match number {
        1 | 7 => NamedKey::Home,
        2 => NamedKey::Insert,
        3 => NamedKey::Delete,
        4 | 8 => NamedKey::End,
        5 => NamedKey::PageUp,
        6 => NamedKey::PageDown,
        11..=15 => FUNCTIONS[number as usize - 11],
        17..=21 => FUNCTIONS[number as usize - 12],
        23 | 24 => FUNCTIONS[number as usize - 13],
        29 => NamedKey::Menu,
        _ => return None,
    })
}

/// A key on the keypad that types something, by its number in the protocol of Kitty.
fn on_keypad(number: u32) -> Option<char> {
    Some(match number {
        57399..=57408 => char::from(b'0' + (number - 57399) as u8),
        57409 => '.',
        57410 => '/',
        57411 => '*',
        57412 => '-',
        57413 => '+',
        57415 => '=',
        57416 => ',',
        _ => return None,
    })
}

/// A key by its number in the protocol of Kitty, if it has a name.
fn by_code(code: u32) -> Option<NamedKey> {
    Some(match code {
        9 => NamedKey::Tab,
        13 | 57414 => NamedKey::Enter,
        27 => NamedKey::Escape,
        8 | 127 => NamedKey::Backspace,
        57363 => NamedKey::Menu,
        57417 => NamedKey::Left,
        57418 => NamedKey::Right,
        57419 => NamedKey::Up,
        57420 => NamedKey::Down,
        57421 => NamedKey::PageUp,
        57422 => NamedKey::PageDown,
        57423 => NamedKey::Home,
        57424 => NamedKey::End,
        57425 => NamedKey::Insert,
        57426 => NamedKey::Delete,
        57344..=63743 => NamedKey::Other,
        _ => return None,
    })
}

/// A key by its code, and what it types if the terminal says so.
fn coded(code: u32, base: u32, held: Modifiers, types: &str) -> Option<Key> {
    if let Some(c) = on_keypad(code) {
        return Some(with(c, held));
    }
    if let Some(name) = by_code(code) {
        // Keys that are only held aren't pressed for anything.
        let is_modifier = matches!(code, 57358..=57362 | 57441..=57454);
        return (!is_modifier).then(|| Key {
            modifiers: held,
            command: held.control,
            ..named(name)
        });
    }
    let c = char::from_u32(code).filter(|c| !c.is_control())?;
    let mut key = with(c, held);
    // Where the layout has other letters, shortcuts are where they are on a keyboard with Latin ones.
    let latin = char::from_u32(base).filter(char::is_ascii_graphic);
    if let Some(latin) = latin
        && !(c < '\u{250}' || ('\u{1e00}'..='\u{1eff}').contains(&c))
    {
        key.base = (&*latin.encode_utf8(&mut [0; 4])).into();
    }
    if !types.is_empty() {
        key.text = types.into();
    }
    Some(key)
}

/// What a key types if the terminal doesn't say it. `large` is what it types with Shift, if known.
fn types(code: u32, large: Option<char>, shift: bool, caps_lock: bool) -> String {
    let Some(c) = char::from_u32(code).filter(|c| !c.is_control()) else {
        return String::new();
    };
    let upper = c.to_uppercase();
    // Caps Lock only counts for letters, and Shift undoes it.
    let has_case = !upper.clone().eq([c]);
    match (shift != (caps_lock && has_case), large) {
        (true, Some(large)) => large.into(),
        (true, None) => upper.collect(),
        (false, _) => c.into(),
    }
}

/// The key of a control sequence, and whether it went up.
pub(super) fn sequence(found: &Sequence<'_>) -> Option<(Key, bool)> {
    let held = modifiers(found.number(1));
    let phase = found.part(1, 1);
    let mut key = match found.last {
        b'u' => {
            // The character with Shift, and the one at the same place on a US keyboard.
            let (large, base) = (found.part(0, 1), found.part(0, 2));
            let is_text = |c: &char| !c.is_control();
            let text = found.parts(2).filter_map(char::from_u32);
            let mut types: String = text.filter(is_text).collect();
            let code = found.number(0);
            if code == 0 {
                // Only text, from an input method.
                return (!types.is_empty()).then(|| {
                    let key = Key {
                        text: types.as_str().into(),
                        ..Key::default()
                    };
                    (key, false)
                });
            }
            if types.is_empty() {
                let large = char::from_u32(large).filter(|c| is_text(c) && !held.alt);
                let caps_lock = has_caps_lock(found.number(1));
                types = self::types(code, large, held.shift, caps_lock);
            }
            coded(code, base, held, &types)?
        }
        // As xterm sends what it calls other keys.
        b'~' if found.number(0) == 27 && found.count() >= 3 => {
            let code = found.number(2);
            coded(code, 0, held, &types(code, None, held.shift, false))?
        }
        b'~' | b'^' | b'$' | b'@' => {
            let name = by_number(found.number(0))?;
            let mut held = held;
            // As rxvt sends keys that are held.
            held.control |= matches!(found.last, b'^' | b'@');
            held.shift |= matches!(found.last, b'$' | b'@');
            Key {
                modifiers: held,
                command: held.control,
                ..named(name)
            }
        }
        b'a'..=b'd' if found.params.is_empty() => Key {
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
            ..named(by_letter(found.last - 32)?)
        },
        letter => {
            let mut key = Key {
                modifiers: held,
                command: held.control,
                ..named(by_letter(letter)?)
            };
            if letter == b'Z' {
                key.modifiers.shift = true;
            }
            key
        }
    };
    key.repeated = phase == 2;
    Some((key, phase == 3))
}

/// A key after `ESC O`, if it is one, and the length of what follows. None if there is nothing yet.
pub(super) fn application(rest: &[u8]) -> Option<(Option<Key>, usize)> {
    let digits = rest
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count()
        .min(3);
    let last = *rest.get(digits)?;
    let held = rest[..digits]
        .iter()
        .fold(0, |n, b| n * 10 + u32::from(b - b'0'));
    let held = modifiers(held);
    let key = match last {
        b'A'..=b'H' | b'P'..=b'S' | b'Z' => by_letter(last).map(named),
        b'M' => Some(named(NamedKey::Enter)),
        b'I' => Some(named(NamedKey::Tab)),
        b' ' => Some(typed(' ')),
        b'X' => Some(typed('=')),
        b'j'..=b'y' => Some(typed(char::from(last - b'j' + b'*'))),
        // As rxvt sends arrows with Ctrl.
        b'a'..=b'd' => by_letter(last - 32).map(|key| Key {
            modifiers: CONTROL,
            command: true,
            ..named(key)
        }),
        // Something else starts here.
        0x1b => return Some((None, digits)),
        _ => None,
    };
    let key = key.map(|key| match digits {
        0 => key,
        _ => Key {
            modifiers: held,
            command: held.control,
            ..key
        },
    });
    Some((key, digits + 1))
}

/// A key after `ESC [ [`.
pub(super) fn console(b: u8) -> Option<Key> {
    let at = b.checked_sub(b'A').filter(|at| *at < 5)?;
    Some(named(FUNCTIONS[usize::from(at)]))
}
