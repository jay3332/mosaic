//! What a key on a keyboard means: the same on both systems.

use crate::event::Key;
use crate::key::{Modifiers, NamedKey, Physical, named_from_physical, shortcut_character};

/// Characters that are text, not signs for control or for arrows and the like.
fn is_text(c: char) -> bool {
    !c.is_control() && !('\u{f700}'..='\u{f8ff}').contains(&c)
}

/// Only what goes into a text field.
pub(super) fn only_text(text: &str) -> String {
    // iOS spells out keys without characters.
    if text.starts_with("UIKeyInput") {
        return String::new();
    }
    text.chars().filter(|&c| is_text(c)).collect()
}

/// A key without what it types.
pub(super) fn plain(physical: Physical, modifiers: Modifiers, pressed: bool, time: f64) -> Key {
    Key {
        pressed,
        named: named_from_physical(physical).unwrap_or(NamedKey::Character),
        physical,
        shortcut: modifiers.shortcut(),
        modifiers,
        time,
        ..Key::default()
    }
}

/// Adds what a key types: `typed` with all modifier keys, and `own` without them except Shift.
pub(super) fn with_text(mut key: Key, typed: &str, own: &str) -> Key {
    if !matches!(key.named, NamedKey::Character | NamedKey::Space) {
        return key;
    }
    let (typed, own) = (only_text(typed), only_text(own));
    let space = key.named == NamedKey::Space;
    if key.shortcut || key.modifiers.control {
        if space {
            return key;
        }
        // With Command, layouts for other scripts give Latin letters themselves, so that is asked first.
        let character = if key.shortcut && !typed.is_empty() {
            &typed
        } else {
            &own
        };
        key.character = shortcut_character(character, key.physical);
        return key;
    }
    if key.named == NamedKey::Character && typed.is_empty() {
        key.named = if own.is_empty() {
            NamedKey::Other
        } else {
            NamedKey::Dead
        };
    }
    if !space {
        // Option chooses other characters here, so it counts.
        key.character = if typed.is_empty() { own } else { typed.clone() };
    }
    if key.pressed {
        key.text = typed;
    }
    key
}
