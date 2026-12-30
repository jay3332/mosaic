//! What Android's numbers for keys and pointers mean. Nothing here needs Android, so the tests run everywhere.

use crate::event::{Button, Buttons, Key, Pointer, PointerKind, PointerPhase};
use crate::geometry::Point;
use crate::key::{Modifiers, NamedKey, Physical, base_character, from_evdev, named_from_physical};
use crate::options::{Purpose, TextInput};

/// The modifier keys in the state that comes with events.
pub(crate) fn modifiers(meta: i32) -> Modifiers {
    const SHIFT: i32 = 0x1;
    const ALT: i32 = 0x2;
    const ALT_LEFT: i32 = 0x10;
    const ALT_RIGHT: i32 = 0x20;
    const CONTROL: i32 = 0x1000;
    const META: i32 = 0x1_0000;
    Modifiers {
        shift: meta & SHIFT != 0,
        control: meta & CONTROL != 0,
        // The right one is AltGr in the layouts that come with the system.
        alt: meta & ALT_LEFT != 0 || meta & (ALT | ALT_RIGHT) == ALT,
        meta: meta & META != 0,
    }
}

/// Where a key is. Keys that a program presses say only what they mean.
fn physical(code: i32, scan: i32) -> Physical {
    let known = u32::try_from(scan).map_or(Physical::Unidentified, from_evdev);
    if known != Physical::Unidentified {
        return known;
    }
    // By their number as USB usages.
    let usage = match code {
        4 => 0xf4,
        7 => 0x27,
        8..=16 => code - 8 + 0x1e,
        19 => 0x52,
        20 => 0x51,
        21 => 0x50,
        22 => 0x4f,
        29..=54 => code - 29 + 0x04,
        61 => 0x2b,
        62 => 0x2c,
        66 => 0x28,
        67 => 0x2a,
        92 => 0x4b,
        93 => 0x4e,
        111 => 0x29,
        112 => 0x4c,
        122 => 0x4a,
        123 => 0x4d,
        _ => 0,
    };
    Physical::from_code(usage as u8)
}

/// What a key means that types nothing.
fn named(code: i32) -> Option<NamedKey> {
    use NamedKey as N;
    Some(match code {
        4 => N::Back,
        19 => N::Up,
        20 => N::Down,
        21 => N::Left,
        22 => N::Right,
        // The middle of a cross of arrows, as on remote controls.
        23 | 66 | 160 => N::Enter,
        57 => N::Alt,
        58 => N::AltGraph,
        59 | 60 => N::Shift,
        61 => N::Tab,
        62 => N::Space,
        67 => N::Backspace,
        82 => N::Menu,
        92 => N::PageUp,
        93 => N::PageDown,
        111 => N::Escape,
        112 => N::Delete,
        113 | 114 => N::Control,
        115 => N::CapsLock,
        116 => N::ScrollLock,
        117 | 118 => N::Meta,
        120 => N::PrintScreen,
        121 => N::Pause,
        122 => N::Home,
        123 => N::End,
        124 => N::Insert,
        125 => N::Forward,
        131..=142 => N::function((code - 131) as u32),
        143 => N::NumLock,
        _ => return None,
    })
}

/// What the keys of the number pad mean while Num Lock is off.
fn number_pad(code: i32) -> Option<NamedKey> {
    use NamedKey as N;
    Some(match code {
        144 => N::Insert,
        145 => N::End,
        146 => N::Down,
        147 => N::PageDown,
        148 => N::Left,
        150 => N::Right,
        151 => N::Home,
        152 => N::Up,
        153 => N::PageUp,
        158 => N::Delete,
        _ => return None,
    })
}

/// A key as the activity tells it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RawKey<'a> {
    pub(crate) down: bool,
    pub(crate) code: i32,
    pub(crate) scan: i32,
    /// What it types with all modifier keys, and with an accent before.
    pub(crate) typed: &'a str,
    /// What it types without them, except Shift.
    pub(crate) own: &'a str,
    /// What it types without any other key.
    pub(crate) plain: &'a str,
    pub(crate) dead: bool,
    pub(crate) meta: i32,
    pub(crate) repeat: bool,
    pub(crate) time: f64,
}

/// None for keys that are better left to the system.
pub(crate) fn key(raw: &RawKey) -> Option<Key> {
    let physical = physical(raw.code, raw.scan);
    let modifiers = modifiers(raw.meta);
    let types = !raw.typed.is_empty() || !raw.own.is_empty();
    let named = named(raw.code)
        .or_else(|| raw.dead.then_some(NamedKey::Dead))
        .or_else(|| types.then_some(NamedKey::Character))
        .or_else(|| number_pad(raw.code))
        .or_else(|| named_from_physical(physical))?;
    let mut key = Key {
        pressed: raw.down,
        named,
        physical,
        repeat: raw.down && raw.repeat,
        shortcut: modifiers.shortcut(),
        modifiers,
        time: raw.time,
        ..Key::default()
    };
    let plain = !(modifiers.control || modifiers.alt || modifiers.meta);
    if matches!(named, NamedKey::Character | NamedKey::Space) && plain && raw.down {
        key.text = raw.typed.to_owned();
    }
    key.character = match named {
        NamedKey::Character if plain && !raw.typed.is_empty() => raw.typed.to_owned(),
        NamedKey::Character | NamedKey::Dead => raw.own.to_owned(),
        _ => String::new(),
    };
    if matches!(named, NamedKey::Character | NamedKey::Dead) {
        key.base = base_character(raw.plain, physical);
    }
    Some(key)
}

/// A finger, pen or mouse as the activity tells it. Positions are in pixels of the screen.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RawPointer {
    pub(crate) phase: i32,
    pub(crate) tool: i32,
    pub(crate) id: i32,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) pressure: f32,
    pub(crate) tilt: f32,
    pub(crate) orientation: f32,
    pub(crate) buttons: i32,
    pub(crate) button: i32,
    pub(crate) meta: i32,
    pub(crate) time: f64,
}

/// How a pen leans to the right and towards the user, in degrees, from its angle to the screen's normal and the direction of its tip.
fn lean(tilt: f32, orientation: f32) -> (f32, f32) {
    let (r, z) = tilt.sin_cos();
    let (x, y) = (-orientation).sin_cos();
    ((x * r).atan2(z).to_degrees(), (y * r).atan2(z).to_degrees())
}

fn button(number: i32) -> Option<Button> {
    Some(match number {
        1 => Button::Primary,
        // The second button of a mouse, and the first of a pen.
        2 | 32 => Button::Secondary,
        4 | 64 => Button::Middle,
        8 => Button::Back,
        16 => Button::Forward,
        _ => return None,
    })
}

/// `held` are the buttons of the mouse or pen, which are kept from one call to the next.
pub(crate) fn pointer(raw: &RawPointer, scale: f32, held: &mut Buttons) -> Pointer {
    const STYLUS: i32 = 2;
    const MOUSE: i32 = 3;
    const ERASER: i32 = 4;
    let kind = match raw.tool {
        STYLUS | ERASER => PointerKind::Pen,
        MOUSE => PointerKind::Mouse,
        _ => PointerKind::Touch,
    };
    let phase = match raw.phase {
        1 => PointerPhase::Down,
        2 => PointerPhase::Up,
        3 => PointerPhase::Leave,
        4 => PointerPhase::Cancel,
        _ => PointerPhase::Move,
    };
    // A finger has one, whatever others do meanwhile.
    let mut finger = Buttons::default();
    finger.set(Button::Primary, phase == PointerPhase::Move);
    let held = if kind == PointerKind::Touch {
        &mut finger
    } else {
        held
    };
    let mut changed = None;
    match phase {
        PointerPhase::Down => {
            let pen =
                (kind == PointerKind::Pen && raw.buttons & 32 != 0).then_some(Button::Secondary);
            let which = button(raw.button).or(pen).unwrap_or(Button::Primary);
            held.set(which, true);
            changed = Some(which);
        }
        PointerPhase::Up => {
            // A pen is lifted with the button it was put down with.
            let secondary = kind == PointerKind::Pen && held.has(Button::Secondary);
            let which = button(raw.button)
                .or(secondary.then_some(Button::Secondary))
                .unwrap_or(Button::Primary);
            held.set(which, false);
            changed = Some(which);
        }
        PointerPhase::Leave | PointerPhase::Cancel => *held = Buttons::default(),
        PointerPhase::Move => {}
    }
    let pressed = held.any();
    Pointer {
        kind,
        id: if kind == PointerKind::Mouse {
            0
        } else {
            raw.id.max(0) as u32 + 1
        },
        phase,
        position: Point::new(raw.x / scale, raw.y / scale),
        button: changed,
        buttons: *held,
        pressure: match (pressed, kind) {
            (false, _) => 0.0,
            (true, PointerKind::Mouse) => 0.5,
            (true, _) if raw.pressure > 0.0 => raw.pressure.min(1.0),
            (true, _) => 0.5,
        },
        tilt: if kind == PointerKind::Pen {
            lean(raw.tilt, raw.orientation)
        } else {
            (0.0, 0.0)
        },
        eraser: raw.tool == ERASER,
        modifiers: modifiers(raw.meta),
        time: raw.time,
    }
}

/// `EditorInfo.inputType` and `EditorInfo.imeOptions` for a field: which keyboard, and what its Enter key looks like.
pub(crate) fn editor(input: &TextInput) -> (i32, i32) {
    const TEXT: i32 = 1;
    const NUMBER: i32 = 2;
    const PHONE: i32 = 3;
    const WORDS: i32 = 0x2000;
    const SENTENCES: i32 = 0x4000;
    const CORRECT: i32 = 0x8000;
    const LINES: i32 = 0x2_0000;
    let kind = match input.purpose {
        Purpose::Text => TEXT | SENTENCES | CORRECT,
        Purpose::Search => TEXT,
        Purpose::Email => TEXT | 0x20,
        Purpose::Url => TEXT | 0x10,
        Purpose::Name | Purpose::GivenName | Purpose::FamilyName | Purpose::CardName => {
            TEXT | 0x60 | WORDS
        }
        // Postal addresses.
        Purpose::Organization
        | Purpose::Street
        | Purpose::City
        | Purpose::Region
        | Purpose::Country => TEXT | 0x70 | WORDS,
        // In capital letters.
        Purpose::PostalCode => TEXT | 0x70 | 0x1000,
        // Without suggestions.
        Purpose::Username => TEXT | 0x8_0000,
        // A date.
        Purpose::CardExpiry => 0x4 | 0x10,
        Purpose::Password => TEXT | 0x80,
        Purpose::Phone => PHONE,
        // With a sign.
        Purpose::Number => NUMBER | 0x1000,
        Purpose::Decimal => NUMBER | 0x1000 | 0x2000,
        Purpose::OneTimeCode | Purpose::CardNumber | Purpose::CardCode => NUMBER,
    };
    let lines = input.multiline && kind & 0xf == TEXT;
    let enter = match input.purpose {
        _ if lines && input.enter_submits => 4,
        // The key keeps starting a new line.
        _ if lines => 0x4000_0000,
        Purpose::Search => 3,
        Purpose::Url => 2,
        _ => 6,
    };
    (if lines { kind | LINES } else { kind }, enter)
}

/// The number of a pointer shape in `PointerIcon`.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn cursor(cursor: crate::options::Cursor) -> i32 {
    use crate::options::Cursor as C;
    match cursor {
        C::Arrow => 1000,
        C::Pointer => 1002,
        C::Wait => 1004,
        C::Crosshair => 1007,
        C::Text => 1008,
        C::NotAllowed => 1012,
        C::Move => 1013,
        C::ResizeHorizontal => 1014,
        C::ResizeVertical => 1015,
        C::ResizeRising => 1016,
        C::ResizeFalling => 1017,
        C::Grab => 1020,
        C::Grabbing => 1021,
        C::Hidden => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press<'a>(code: i32, scan: i32, typed: &'a str, meta: i32) -> RawKey<'a> {
        RawKey {
            down: true,
            code,
            scan,
            typed,
            own: typed,
            plain: typed,
            meta,
            ..RawKey::default()
        }
    }

    // These tests run on the machine of the developer, and on a Mac shortcuts have another key.
    #[cfg(not(target_vendor = "apple"))]
    #[test]
    fn letters_and_shortcuts() {
        let q = key(&press(45, 16, "Q", 0x41)).unwrap();
        assert_eq!(
            (q.named, &*q.text, &*q.character, &*q.base, q.physical),
            (NamedKey::Character, "Q", "Q", "q", Physical::KeyQ)
        );
        assert!(q.modifiers.shift && !q.shortcut);
        const CONTROL_LEFT: i32 = 0x3000;
        // Android gives no character with Control, and the letter without.
        let raw = RawKey {
            typed: "",
            own: "c",
            plain: "c",
            ..press(31, 46, "", CONTROL_LEFT)
        };
        let copy = key(&raw).unwrap();
        assert_eq!(
            (&*copy.character, &*copy.base, &*copy.text, copy.shortcut),
            ("c", "c", "", true)
        );
        // On a Russian layout, too.
        let copy = key(&RawKey {
            own: "С",
            plain: "с",
            ..raw
        })
        .unwrap();
        assert_eq!((&*copy.character, &*copy.base), ("С", "c"));
        let space = key(&press(62, 57, " ", 0)).unwrap();
        assert_eq!(
            (space.named, &*space.character, &*space.text),
            (NamedKey::Space, "", " ")
        );
        let up = key(&RawKey {
            down: false,
            repeat: true,
            ..press(45, 16, "q", 0)
        })
        .unwrap();
        assert_eq!((&*up.text, up.pressed, up.repeat), ("", false, false));
    }

    #[test]
    fn keys_of_on_screen_keyboards_have_no_place() {
        let back = key(&press(67, 0, "", 0)).unwrap();
        assert_eq!(
            (back.named, back.physical),
            (NamedKey::Backspace, Physical::Backspace)
        );
        assert_eq!(key(&press(29, 0, "a", 0)).unwrap().physical, Physical::KeyA);
        assert_eq!(
            key(&press(7, 0, "0", 0)).unwrap().physical,
            Physical::Digit0
        );
        assert_eq!(
            key(&press(16, 0, "9", 0)).unwrap().physical,
            Physical::Digit9
        );
        assert_eq!(key(&press(4, 0, "", 0)).unwrap().named, NamedKey::Back);
    }

    #[test]
    fn number_pad_and_unknown_keys() {
        assert_eq!(key(&press(146, 80, "", 0)).unwrap().named, NamedKey::Down);
        let two = key(&press(146, 80, "2", 0x20_0000)).unwrap();
        assert_eq!(
            (two.named, &*two.text, two.physical),
            (NamedKey::Character, "2", Physical::Numpad2)
        );
        // A button of a game controller belongs to the system.
        assert!(key(&press(96, 0x130, "", 0)).is_none());
        assert_eq!(key(&press(141, 87, "", 0)).unwrap().named, NamedKey::F11);
    }

    #[test]
    fn accents_wait() {
        let raw = RawKey {
            own: "´",
            dead: true,
            ..press(75, 13, "", 0)
        };
        let accent = key(&raw).unwrap();
        assert_eq!(
            (accent.named, &*accent.character, &*accent.text),
            (NamedKey::Dead, "´", "")
        );
    }

    #[test]
    fn alt_gr_is_not_alt() {
        assert!(modifiers(0x12).alt);
        assert!(!modifiers(0x22).alt);
        assert!(modifiers(0x32).alt);
        assert!(modifiers(0x2).alt);
    }

    #[test]
    fn fingers_and_mice() {
        let mut held = Buttons::default();
        let raw = RawPointer {
            phase: 1,
            tool: 1,
            id: 0,
            x: 30.0,
            y: 60.0,
            pressure: 1.4,
            ..RawPointer::default()
        };
        let down = pointer(&raw, 3.0, &mut held);
        assert_eq!(
            (down.kind, down.id, down.position),
            (PointerKind::Touch, 1, Point::new(10.0, 20.0))
        );
        assert_eq!(
            (down.button, down.buttons.0, down.pressure),
            (Some(Button::Primary), 1, 1.0)
        );
        let moved = pointer(&RawPointer { phase: 0, ..raw }, 3.0, &mut held);
        assert_eq!((moved.button, moved.buttons.0), (None, 1));
        let up = pointer(&RawPointer { phase: 2, ..raw }, 3.0, &mut held);
        assert_eq!(
            (up.button, up.buttons.0, up.pressure),
            (Some(Button::Primary), 0, 0.0)
        );
        assert_eq!(held, Buttons::default());

        let mouse = RawPointer {
            tool: 3,
            ..RawPointer::default()
        };
        let right = RawPointer {
            phase: 1,
            button: 2,
            buttons: 2,
            ..mouse
        };
        assert_eq!(
            pointer(&right, 1.0, &mut held).button,
            Some(Button::Secondary)
        );
        let drag = pointer(
            &RawPointer {
                buttons: 2,
                ..mouse
            },
            1.0,
            &mut held,
        );
        assert_eq!((drag.id, drag.buttons.0, drag.pressure), (0, 2, 0.5));
        assert_eq!(
            pointer(
                &RawPointer {
                    phase: 2,
                    button: 2,
                    ..mouse
                },
                1.0,
                &mut held
            )
            .buttons
            .0,
            0
        );
        assert_eq!(pointer(&mouse, 1.0, &mut held).pressure, 0.0);
    }

    #[test]
    fn pens_lean_and_have_a_button() {
        let mut held = Buttons::default();
        // Its tip points up and to the left, so it leans down and to the right.
        let quarter = std::f32::consts::FRAC_PI_4;
        let raw = RawPointer {
            tool: 2,
            tilt: quarter,
            orientation: -quarter,
            pressure: 0.3,
            ..RawPointer::default()
        };
        let hover = pointer(&raw, 1.0, &mut held);
        assert_eq!((hover.pressure, hover.buttons.0), (0.0, 0));
        assert!(
            hover.tilt.0 > 30.0 && (hover.tilt.0 - hover.tilt.1).abs() < 0.01,
            "{:?}",
            hover.tilt
        );
        let up = pointer(
            &RawPointer {
                orientation: 0.0,
                ..raw
            },
            1.0,
            &mut held,
        );
        assert!(
            up.tilt.0.abs() < 0.01 && (up.tilt.1 - 45.0).abs() < 0.01,
            "{:?}",
            up.tilt
        );
        let down = pointer(
            &RawPointer {
                phase: 1,
                buttons: 32,
                ..raw
            },
            1.0,
            &mut held,
        );
        assert_eq!((down.button, down.pressure), (Some(Button::Secondary), 0.3));
        // The button was let go before.
        assert_eq!(
            pointer(&RawPointer { phase: 2, ..raw }, 1.0, &mut held).button,
            Some(Button::Secondary)
        );
        assert_eq!(held, Buttons::default());
        assert!(pointer(&RawPointer { tool: 4, ..raw }, 1.0, &mut held).eraser);
    }

    #[test]
    fn keyboards_for_fields() {
        let field = |purpose, multiline| {
            editor(&TextInput {
                purpose,
                multiline,
                ..TextInput::default()
            })
        };
        assert_eq!(field(Purpose::Text, true), (0x2_c001, 0x4000_0000));
        assert_eq!(field(Purpose::Password, false), (0x81, 6));
        assert_eq!(field(Purpose::Search, false), (1, 3));
        // Numbers have no lines.
        assert_eq!(field(Purpose::Decimal, true), (0x3002, 6));
        let chat = TextInput {
            multiline: true,
            enter_submits: true,
            ..TextInput::default()
        };
        assert_eq!(editor(&chat), (0x2_c001, 4));
    }
}
