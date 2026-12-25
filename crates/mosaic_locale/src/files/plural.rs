//! Which forms the texts of a language need.

use crate::{Form, Locale, data};

/// The numbers that are looked at. A million has a form of its own in French and Spanish, which may be left out, because it is rare.
const MOST: usize = 1000;

/// A form that a language has for whole numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needed {
    /// The form.
    pub form: Form,
    /// The first numbers that have it, at most three.
    pub numbers: Vec<usize>,
}

impl Needed {
    /// The number, if the form is for only one. Then a text needn't show it: "One file".
    pub fn only(&self) -> Option<usize> {
        match self.numbers.as_slice() {
            [number] => Some(*number),
            _ => None,
        }
    }
}

/// The forms for whole numbers in a language, except those that begin with a million. Nothing for one without a table.
pub fn needed(tag: &str) -> Vec<Needed> {
    let mut found: Vec<Needed> = Vec::new();
    for (number, form) in of_numbers(tag).into_iter().enumerate() {
        match found.iter_mut().find(|needed| needed.form == form) {
            Some(needed) if needed.numbers.len() < 3 => needed.numbers.push(number),
            Some(_) => {}
            None => found.push(Needed {
                form,
                numbers: vec![number],
            }),
        }
    }
    found.sort_by_key(|needed| needed.form as u8);
    found
}

/// The form of each number from 0 on.
fn of_numbers(tag: &str) -> Vec<Form> {
    let Some(table) = data::table(tag) else {
        return Vec::new();
    };
    let locale = Locale::new(table, tag);
    (0..=MOST)
        .map(|number| locale.form(&number.to_string()))
        .collect()
}

/// All forms of a language, also those for fractions and millions.
pub(super) fn all(tag: &str) -> Vec<Form> {
    data::table(tag).map_or(Form::ALL.into(), |table| {
        Locale::new(table, tag).forms().collect()
    })
}

/// Whether one text for all numbers is wrong in a language, because another language has forms for them.
///
/// Whoever writes `one` and `other` in English says that 1 comes, and then German needs both too. Whoever writes `one`, `few` and `many`
/// in Polish may do so only because Polish wants all of them: perhaps the program shows 1 with a text of its own, and it never comes.
/// So 0 and 1 count only if there is no other reason for having forms. Exact numbers always count.
pub(super) fn needs_too(tag: &str, other: &str, exact: &[u64]) -> bool {
    let (own, others) = (of_numbers(tag), of_numbers(other));
    if own.is_empty() || others.is_empty() {
        return false;
    }
    let is_exact = |number: &usize| exact.contains(&(*number as u64));
    let exact = exact
        .iter()
        .filter_map(|number| usize::try_from(*number).ok());
    let first = own[2];
    if (2..=MOST)
        .chain(exact.filter(|number| *number <= MOST))
        .any(|number| own[number] != first)
    {
        return true;
    }
    let low: Vec<usize> = (0..2)
        .filter(|number| !is_exact(number) && others[*number] != others[2])
        .collect();
    others[2..].iter().all(|form| *form == others[2])
        && !low.is_empty()
        && low.iter().all(|number| own[*number] != first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_need_their_forms() {
        let forms = |tag| needed(tag).iter().map(|n| n.form).collect::<Vec<_>>();
        assert_eq!(forms("en"), [Form::One, Form::Other]);
        assert_eq!(forms("ja"), [Form::Other]);
        // Millions and fractions have other forms.
        assert_eq!(forms("fr"), [Form::One, Form::Other]);
        assert_eq!(forms("ru"), [Form::One, Form::Few, Form::Many]);
        assert_eq!(forms("ar"), Form::ALL);
        assert_eq!(all("ru"), [Form::One, Form::Few, Form::Many, Form::Other]);
        let one = |tag| needed(tag).into_iter().find(|n| n.form == Form::One);
        assert_eq!(one("en").and_then(|one| one.only()), Some(1));
        assert_eq!(one("ru").map(|one| one.numbers), Some(vec![1, 21, 31]));
        assert_eq!(one("fr").map(|one| one.numbers), Some(vec![0, 1]));
        assert_eq!(needed("tlh"), []);
    }

    #[test]
    fn forms_of_one_language_tell_about_others() {
        assert!(needs_too("de", "en", &[]));
        assert!(needs_too("ru", "en", &[]) && needs_too("ar", "en", &[]));
        assert!(!needs_too("ja", "en", &[0]));
        // The program may show 1 with another text.
        assert!(!needs_too("de", "ru", &[]) && !needs_too("de", "pl", &[]));
        assert!(needs_too("de", "pl", &[1]) && needs_too("de", "ja", &[1]));
        assert!(needs_too("pl", "ru", &[]) && needs_too("ru", "ja", &[0]));
        // In French, 0 has the form of 1, and nobody knows which of them comes.
        assert!(!needs_too("de", "fr", &[]) && needs_too("fr", "de", &[]));
        // "No files" and "5 files" have the same form in German, and in French not.
        assert!(!needs_too("de", "ja", &[0]) && needs_too("fr", "ja", &[0]));
        assert!(!needs_too("de", "tlh", &[]) && !needs_too("tlh", "de", &[]));
    }
}
