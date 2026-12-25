//! How well a name fits what somebody types.

/// The higher, the better. `None` if the name doesn't fit: the letters of the question have to be in it in this order, each at the
/// start of a word or right after the one before.
///
/// Names that are the question, or begin with it, come before those that have it in the middle, and these before those that have only
/// its letters. Shorter names come first.
pub fn score(question: &str, name: &str) -> Option<i32> {
    let length = i32::try_from(name.len().min(60)).unwrap_or(60);
    if question.is_empty() {
        return Some(-length);
    }
    if name == question {
        return Some(1000);
    }
    if name.starts_with(question) {
        return Some(800 - length);
    }
    let same_start = name
        .get(..question.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(question));
    if same_start {
        return Some(700 - length);
    }
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let is_between = |c: char| c == '_' || c == ' ';
    let question = question.chars().filter(|c| !is_between(*c));
    let question: Vec<char> = question.map(lower).collect();
    // Most names are out after this.
    let mut letters = name.chars().map(lower);
    if !question.iter().all(|c| letters.any(|d| d == *c)) {
        return None;
    }
    let mut words = Vec::new();
    let mut before = '_';
    for c in name.chars() {
        let is_start = is_between(before)
            || (c.is_uppercase() && !before.is_uppercase())
            || (c.is_numeric() && !before.is_numeric());
        if !is_between(c) {
            words.push((lower(c), is_start));
        }
        before = c;
    }
    best(&question, &words, true).map(|score| score - length)
}

/// The best way to find letters in what is left of a name. `is_first` says that none was found before.
fn best(question: &[char], name: &[(char, bool)], is_first: bool) -> Option<i32> {
    let Some((wanted, question)) = question.split_first() else {
        return Some(0);
    };
    let mut found = None;
    for (at, (c, is_start)) in name.iter().enumerate() {
        let is_next = at == 0 && !is_first;
        if c != wanted || !(*is_start || is_next) {
            continue;
        }
        let worth = match (is_next, at == 0 && is_first) {
            // Letters in a row say more than the same ones here and there.
            (true, _) => 15,
            (_, true) => 30,
            _ => 5,
        };
        let rest = best(question, &name[at + 1..], false);
        found = found.max(rest.map(|rest| rest + worth));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn what_fits() {
        for (question, name) in [
            ("", "x"),
            ("row", "Row"),
            ("cl", "count_letters"),
            ("sc", "sub_scroll"),
            ("tf", "TextField"),
            ("textf", "TextField"),
            ("t2", "trash_2"),
            ("count_l", "countLetters"),
            ("arrd", "arrow_down"),
            ("pi", "func pixel"),
        ] {
            assert!(score(question, name).is_some(), "{question} {name}");
        }
        for (question, name) in [
            ("ow", "Row"),
            ("xt", "Text"),
            ("rowx", "row"),
            ("lc", "count_letters"),
        ] {
            assert!(score(question, name).is_none(), "{question} {name}");
        }
    }

    #[test]
    fn best_first() {
        let sorted = |question: &str, names: &[&'static str]| {
            let mut names = names.to_vec();
            names.sort_by_key(|name| -score(question, name).unwrap_or(-1000));
            names
        };
        for (question, names) in [
            (
                "te",
                &[
                    "te",
                    "text",
                    "text_area",
                    "Text",
                    "TextField",
                    "tile_edge",
                    "color_text",
                ][..],
            ),
            ("tf", &["TextField", "the_first_of", "a_text_field"]),
            (
                "color",
                &["color", "colors", "ColorField", "on_color", "text_color"],
            ),
        ] {
            assert_eq!(sorted(question, names), names);
        }
    }
}
