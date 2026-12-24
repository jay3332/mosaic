//! The user's language, from the environment.

/// The first of the user's languages as a BCP 47 tag.
pub(super) fn language() -> String {
    let get = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    let locale = get("LC_ALL")
        .or_else(|| get("LC_MESSAGES"))
        .or_else(|| get("LANG"));
    // As in gettext: LANGUAGE counts unless the locale is "C".
    match locale.as_deref().and_then(tag) {
        Some(from_locale) => get("LANGUAGE")
            .and_then(|list| list.split(':').find_map(tag))
            .unwrap_or(from_locale),
        None => "en".into(),
    }
}

/// `pt_BR.UTF-8@modifier` as `pt-BR`. None for "C" and "POSIX".
fn tag(locale: &str) -> Option<String> {
    let (name, modifier) = locale.split_once('@').unwrap_or((locale, ""));
    let name = name.split('.').next().unwrap_or("");
    if name.is_empty() || name == "C" || name == "POSIX" {
        return None;
    }
    let mut parts = name.split('_');
    let mut tag = parts.next()?.to_ascii_lowercase();
    match modifier {
        "latin" => tag.push_str("-Latn"),
        "cyrillic" => tag.push_str("-Cyrl"),
        "devanagari" => tag.push_str("-Deva"),
        _ => {}
    }
    for part in parts {
        tag.push('-');
        tag.push_str(part);
    }
    tag.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        .then_some(tag)
}

#[cfg(test)]
mod tests {
    use super::tag;

    #[test]
    fn locales_become_tags() {
        assert_eq!(tag("pt_BR.UTF-8").as_deref(), Some("pt-BR"));
        assert_eq!(tag("sr_RS@latin").as_deref(), Some("sr-Latn-RS"));
        assert_eq!(tag("de").as_deref(), Some("de"));
        assert_eq!(tag("de_DE@euro").as_deref(), Some("de-DE"));
        assert_eq!(tag("C.UTF-8"), None);
        assert_eq!(tag("POSIX"), None);
        assert_eq!(tag("../../etc"), None);
    }
}
