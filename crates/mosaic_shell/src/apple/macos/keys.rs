//! What a key event says.

use objc2_app_kit::{NSEvent, NSEventModifierFlags};

use super::super::keys::{Typed, only_text, plain, with_text};
use super::super::now;
use crate::event::Key;
use crate::key::{Modifiers, Physical, base_character, from_mac};

/// The modifier keys held during an event.
pub(super) fn modifiers(event: &NSEvent) -> Modifiers {
    // SAFETY: a plain query.
    let flags = unsafe { event.modifierFlags() };
    let has = |flag| flags.contains(flag);
    Modifiers {
        shift: has(NSEventModifierFlags::NSEventModifierFlagShift),
        control: has(NSEventModifierFlags::NSEventModifierFlagControl),
        alt: has(NSEventModifierFlags::NSEventModifierFlagOption),
        meta: has(NSEventModifierFlags::NSEventModifierFlagCommand),
    }
}

/// Control with Tab or Escape, for which the system has uses of its own if the program lets it.
pub(super) fn is_focus_shortcut(event: &NSEvent) -> bool {
    // SAFETY: only events of keys have a code.
    let code = || from_mac(unsafe { event.keyCode() });
    super::is_key_down(event)
        && modifiers(event).control
        && matches!(code(), Physical::Tab | Physical::Escape)
}

fn without_text(event: &NSEvent, pressed: bool) -> Key {
    // SAFETY: plain queries.
    let (code, time) = unsafe { (event.keyCode(), event.timestamp() * 1000.0) };
    plain(from_mac(code), modifiers(event), pressed, time)
}

/// A letter that nobody has typed, together with other keys.
pub(super) fn letter(physical: Physical, letter: char, held: Modifiers, pressed: bool) -> Key {
    let base = letter.to_string();
    let typed = match held.shift {
        true => letter.to_uppercase().to_string(),
        false => base.clone(),
    };
    let typed = Typed {
        all: typed.clone(),
        shift: typed.clone(),
        option: typed,
        base,
    };
    with_text(plain(physical, held, pressed, now()), typed)
}

/// Reads a press or release.
pub(super) fn key(event: &NSEvent, pressed: bool) -> Key {
    // SAFETY: only used for events that have these.
    let (all, shift, option, plain, repeat) = unsafe {
        let kept = NSEventModifierFlags::NSEventModifierFlagShift
            | NSEventModifierFlags::NSEventModifierFlagOption
            | NSEventModifierFlags::NSEventModifierFlagCapsLock;
        (
            event.characters(),
            event.charactersIgnoringModifiers(),
            event.charactersByApplyingModifiers(NSEventModifierFlags(
                event.modifierFlags().0 & kept.0,
            )),
            event.charactersByApplyingModifiers(NSEventModifierFlags(0)),
            event.isARepeat(),
        )
    };
    let mut key = without_text(event, pressed);
    key.repeat = pressed && repeat;
    let text = |t: Option<objc2::rc::Retained<objc2_foundation::NSString>>| {
        t.map(|t| t.to_string()).unwrap_or_default()
    };
    let base = base_character(&only_text(&text(plain)), key.physical);
    let typed = Typed {
        all: text(all),
        shift: text(shift),
        option: text(option),
        base,
    };
    with_text(key, typed)
}

/// Which modifier key an event is about, and whether it is held now. None for other keys, such as Fn.
pub(super) fn modifier_key(event: &NSEvent) -> Option<Key> {
    // The bits for the keys on both sides, which the headers call `NX_DEVICELSHIFTKEYMASK` and so on.
    const SIDES: [(Physical, usize); 8] = [
        (Physical::ControlLeft, 0x1),
        (Physical::ShiftLeft, 0x2),
        (Physical::ShiftRight, 0x4),
        (Physical::MetaLeft, 0x8),
        (Physical::MetaRight, 0x10),
        (Physical::AltLeft, 0x20),
        (Physical::AltRight, 0x40),
        (Physical::ControlRight, 0x2000),
    ];
    let mut key = without_text(event, true);
    // SAFETY: a plain query.
    let flags = unsafe { event.modifierFlags() };
    if key.physical == Physical::CapsLock {
        // It says only whether it is on.
        key.pressed = flags.contains(NSEventModifierFlags::NSEventModifierFlagCapsLock);
        return Some(key);
    }
    let side = SIDES.iter().find(|s| s.0 == key.physical)?;
    // Events of programs, such as one for remote control, may only have the bit for both.
    let (both, all) = match key.physical {
        Physical::ShiftLeft | Physical::ShiftRight => (0x2 | 0x4, key.modifiers.shift),
        Physical::MetaLeft | Physical::MetaRight => (0x8 | 0x10, key.modifiers.meta),
        Physical::AltLeft | Physical::AltRight => (0x20 | 0x40, key.modifiers.alt),
        _ => (0x1 | 0x2000, key.modifiers.control),
    };
    key.pressed = flags.0 & side.1 != 0 || (all && flags.0 & both == 0);
    Some(key)
}
