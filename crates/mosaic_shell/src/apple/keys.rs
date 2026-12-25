//! What a key on a keyboard means: the same on both systems.

use crate::event::Key;
use crate::key::{Modifiers, NamedKey, Physical, named_from_physical};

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

/// What a key types.
pub(super) struct Typed {
    /// With all keys that are held.
    pub(super) all: String,
    /// With Shift only.
    pub(super) shift: String,
    /// With Shift and Option.
    pub(super) option: String,
    /// As in [`Key::base`].
    pub(super) base: String,
}

/// Adds what a key types.
pub(super) fn with_text(mut key: Key, typed: Typed) -> Key {
    if !matches!(key.named, NamedKey::Character | NamedKey::Space) {
        return key;
    }
    let (own, with_option) = (only_text(&typed.shift), only_text(&typed.option));
    if key.named == NamedKey::Character {
        key.base = typed.base;
    }
    let typed = only_text(&typed.all);
    let space = key.named == NamedKey::Space;
    if key.shortcut || key.modifiers.control {
        if space {
            return key;
        }
        key.character = if with_option.is_empty() {
            own
        } else {
            with_option
        };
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
