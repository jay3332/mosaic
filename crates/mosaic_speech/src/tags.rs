//! Which voice fits a language.

/// `de` of `de-AT`, in lower case. Some systems write `de_AT`. `no` is the older name of `nb`, which voices have.
pub(crate) fn main_part(tag: &str) -> String {
    let main = tag.split(['-', '_']).next().unwrap_or("");
    match main.to_ascii_lowercase() {
        main if main == "no" => "nb".into(),
        main => main,
    }
}

fn is_same(a: &str, b: &str) -> bool {
    a.replace('_', "-")
        .eq_ignore_ascii_case(&b.replace('_', "-"))
}

/// The place of the best language for a text: the same one, or else the same from another region. One of another language never is.
pub(crate) fn best<'a>(wanted: &str, all: impl Iterator<Item = &'a str> + Clone) -> Option<usize> {
    let main = main_part(wanted);
    (all.clone().position(|tag| is_same(tag, wanted)))
        .or_else(|| all.clone().position(|tag| is_same(tag, &main)))
        .or_else(|| all.clone().position(|tag| main_part(tag) == main))
}

#[cfg(test)]
mod tests {
    use super::best;

    #[test]
    fn the_nearest_language_is_found() {
        let of = |wanted, all: &[&'static str]| best(wanted, all.iter().copied());
        assert_eq!(of("de-AT", &["en-US", "de-DE", "de-AT"]), Some(2));
        assert_eq!(of("de-AT", &["de-DE", "de"]), Some(1));
        assert_eq!(of("de-AT", &["en-US", "de-DE"]), Some(1));
        assert_eq!(of("en-us", &["en_GB", "en_US"]), Some(1));
        assert_eq!(of("fr", &["en-US", "de-DE"]), None);
        assert_eq!(of("no", &["da-DK", "nb-NO"]), Some(1));
        // Low German isn't German.
        assert_eq!(of("nds", &["nd", "de"]), None);
    }
}
