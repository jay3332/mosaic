//! Keys by their names, as in `control+shift+z`.

use mosaic_scene::{Key, Modifiers, NamedKey, Str, System};

const NAMED: [(&str, NamedKey); 14] = [
    ("enter", NamedKey::Enter),
    ("tab", NamedKey::Tab),
    ("space", NamedKey::Space),
    ("escape", NamedKey::Escape),
    ("backspace", NamedKey::Backspace),
    ("delete", NamedKey::Delete),
    ("up", NamedKey::Up),
    ("down", NamedKey::Down),
    ("left", NamedKey::Left),
    ("right", NamedKey::Right),
    ("home", NamedKey::Home),
    ("end", NamedKey::End),
    ("page_up", NamedKey::PageUp),
    ("page_down", NamedKey::PageDown),
];

/// The key with a name, or the one that types a character.
pub(crate) fn key_called(name: &str) -> Result<Key, String> {
    let mut modifiers = Modifiers::default();
    let mut rest = name;
    while let Some((modifier, after)) = rest.split_once('+').filter(|(_, after)| !after.is_empty())
    {
        match modifier {
            "shift" => modifiers.shift = true,
            "control" => modifiers.control = true,
            "alt" => modifiers.alt = true,
            "meta" => modifiers.meta = true,
            _ => return Err(format!("there is no key {modifier}")),
        }
        rest = after;
    }
    let named = NAMED.iter().find(|(name, _)| *name == rest);
    let named = named.map_or(NamedKey::Character, |(_, key)| *key);
    let text = match named {
        NamedKey::Character => rest,
        NamedKey::Space => " ",
        _ => "",
    };
    let command = if crate::turns::system() == System::Apple {
        modifiers.meta
    } else {
        modifiers.control
    };
    Ok(Key {
        named,
        text: Str::new(text),
        base: Str::new(&text.to_lowercase()),
        modifiers,
        repeated: false,
        command,
    })
}
