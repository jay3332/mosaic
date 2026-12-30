//! Keys by their names, as in `control+shift+z`.

use mosaic_scene::{Key, Modifiers, NamedKey, Str, System};

const NAMED: [(&str, NamedKey); 28] = [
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
    ("insert", NamedKey::Insert),
    ("menu", NamedKey::Menu),
    ("f1", NamedKey::F1),
    ("f2", NamedKey::F2),
    ("f3", NamedKey::F3),
    ("f4", NamedKey::F4),
    ("f5", NamedKey::F5),
    ("f6", NamedKey::F6),
    ("f7", NamedKey::F7),
    ("f8", NamedKey::F8),
    ("f9", NamedKey::F9),
    ("f10", NamedKey::F10),
    ("f11", NamedKey::F11),
    ("f12", NamedKey::F12),
];

/// The key with a name, or the one that types a character. Some keyboards have keys that type several letters, but not of this alphabet.
pub(crate) fn key_called(name: &str) -> Result<Key, String> {
    key_on(crate::turns::system(), name)
}

fn key_on(system: System, name: &str) -> Result<Key, String> {
    let mut modifiers = Modifiers::default();
    let mut rest = name;
    while let Some((modifier, after)) = rest.split_once('+').filter(|(_, after)| !after.is_empty())
    {
        match modifier {
            "shift" => modifiers.shift = true,
            "control" => modifiers.control = true,
            "alt" => modifiers.alt = true,
            "meta" => modifiers.meta = true,
            _ => return Err(unknown(modifier)),
        }
        rest = after;
    }
    let named = NAMED.iter().find(|(name, _)| *name == rest);
    if rest.is_empty() || named.is_none() && rest.len() > 1 && rest.is_ascii() {
        return Err(unknown(rest));
    }
    let named = named.map_or(NamedKey::Character, |(_, key)| *key);
    let text = match named {
        NamedKey::Character => rest,
        NamedKey::Space => " ",
        _ => "",
    };
    let command = if system == System::Apple {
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

fn unknown(name: &str) -> String {
    let names: Vec<&str> = NAMED.iter().map(|(name, _)| *name).collect();
    format!(
        "there is no key \"{name}\"; it is a character or one of {}, after shift+, control+, alt+ or meta+",
        names.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_what_is_none() {
        let key =
            |name: &str| key_on(System::Other, name).map(|key| (key.named, key.text.to_string()));
        assert_eq!(key("f5"), Ok((NamedKey::F5, String::new())));
        assert_eq!(key("shift+insert"), Ok((NamedKey::Insert, String::new())));
        assert_eq!(key("control++"), Ok((NamedKey::Character, "+".to_owned())));
        assert_eq!(key("لا"), Ok((NamedKey::Character, "لا".to_owned())));
        for name in ["F5", "f13", "Enter", "shift+pageup", "ctrl+a", ""] {
            let why = key(name).unwrap_err();
            assert!(
                why.starts_with("there is no key") && why.contains("page_up"),
                "{why}"
            );
        }
    }
}
