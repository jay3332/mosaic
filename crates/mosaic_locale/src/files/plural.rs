//! Which forms the texts of a language need.

use super::texts::Shown;
use crate::{Form, Locale, data};

/// The whole numbers that are looked at. A million has a form of its own in French and Spanish, which may be left out, because hardly
/// anybody writes one with all its digits.
const MOST: usize = 1000;

/// A form that a language has for numbers that are shown in some way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needed {
    /// The form.
    pub form: Form,
    /// The first numbers that have it, at most three.
    pub numbers: Vec<Example>,
}

/// A number as a text shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Example {
    /// The number, if it is a whole one. The exact forms are for those.
    pub value: Option<u64>,
    /// As English writes it, such as `1.0` or `1.2K`.
    pub text: String,
}

impl Needed {
    /// Whether the form is for only one number. Then a text needn't show it: "One file".
    pub fn is_for_one(&self) -> bool {
        self.numbers.len() == 1
    }

    /// `1, 21, 31, …`
    pub fn examples(&self) -> String {
        let numbers: Vec<&str> = self.numbers.iter().map(|n| n.text.as_str()).collect();
        let more = if numbers.len() < 3 { "" } else { ", …" };
        numbers.join(", ") + more
    }
}

/// The forms for numbers in a language. Nothing for one without a table.
pub fn needed(tag: &str, shown: Shown) -> Vec<Needed> {
    let mut found: Vec<Needed> = Vec::new();
    for (number, form) in examples(shown).into_iter().zip(forms(tag, shown)) {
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

/// Numbers that have all the forms that there are, from the smallest on.
fn examples(shown: Shown) -> Vec<Example> {
    let whole = |number: usize| Example {
        value: Some(number as u64),
        text: number.to_string(),
    };
    match shown {
        Shown::Whole | Shown::Digits(0) => (0..=MOST).map(whole).collect(),
        Shown::Digits(digits) => {
            let digits = digits as usize;
            // Rules look at the last two digits, and at whether there are others than 0.
            let ends = if digits == 1 { 0..10 } else { 0..100 };
            let whole = (0..=12).chain([20, 21, 22, 25, 100, 101, 102, 111, 1000]);
            whole
                .flat_map(|whole| {
                    ends.clone().map(move |end| Example {
                        value: (end == 0).then_some(whole),
                        text: format!("{whole}.{end:0digits$}"),
                    })
                })
                .collect()
        }
        Shown::Short => {
            let short = |(letter, power): (char, u32)| {
                let tenths = (10..100).chain([100, 110, 120, 210, 220, 250, 1000, 1010, 1110]);
                tenths.map(move |tenths: u64| Example {
                    value: Some(tenths * 10u64.pow(power - 1)),
                    text: match tenths % 10 {
                        0 => format!("{}{letter}", tenths / 10),
                        rest => format!("{}.{rest}{letter}", tenths / 10),
                    },
                })
            };
            let powers = [('K', 3), ('M', 6), ('B', 9), ('T', 12)];
            let large = powers.into_iter().flat_map(short);
            (0..MOST).map(whole).chain(large).collect()
        }
    }
}

/// The forms of the [`examples`].
fn forms(tag: &str, shown: Shown) -> Vec<Form> {
    let Some(table) = data::table(tag) else {
        return Vec::new();
    };
    let locale = Locale::new(table, tag);
    let form = |number: Example| match (shown, number.value) {
        (Shown::Short, Some(value)) => locale.form_compact(&value.to_string()),
        _ => locale.form(&number.text),
    };
    examples(shown).into_iter().map(form).collect()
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
pub(super) fn needs_too(tag: &str, other: &str, shown: Shown, exact: &[u64]) -> bool {
    let (own, others) = (forms(tag, shown), forms(other, shown));
    if own.is_empty() || others.is_empty() {
        return false;
    }
    let values: Vec<Option<u64>> = examples(shown).iter().map(|e| e.value).collect();
    let is_low = |i: usize| matches!(values[i], Some(0 | 1));
    let is_exact = |i: usize| values[i].is_some_and(|value| exact.contains(&value));
    let all = 0..values.len();
    let Some(two) = values.iter().position(|value| *value == Some(2)) else {
        return false;
    };
    let is_other = |i: usize| own[i] != own[two];
    if all
        .clone()
        .any(|i| (!is_low(i) || is_exact(i)) && is_other(i))
    {
        return true;
    }
    let mut low = all
        .clone()
        .filter(|i| is_low(*i) && !is_exact(*i) && others[*i] != others[two])
        .peekable();
    all.clone().all(|i| is_low(i) || others[i] == others[two])
        && low.peek().is_some()
        && low.all(is_other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tag: &str, shown: Shown) -> Vec<Form> {
        needed(tag, shown).iter().map(|n| n.form).collect()
    }

    fn numbers(tag: &str, shown: Shown, form: Form) -> Vec<String> {
        let found = needed(tag, shown).into_iter().find(|n| n.form == form);
        let numbers = found.map_or_else(Vec::new, |needed| needed.numbers);
        numbers.into_iter().map(|number| number.text).collect()
    }

    #[test]
    fn languages_need_their_forms() {
        let forms = |tag| names(tag, Shown::Whole);
        assert_eq!(forms("en"), [Form::One, Form::Other]);
        assert_eq!(forms("ja"), [Form::Other]);
        // Millions and fractions have other forms.
        assert_eq!(forms("fr"), [Form::One, Form::Other]);
        assert_eq!(forms("ru"), [Form::One, Form::Few, Form::Many]);
        assert_eq!(forms("ar"), Form::ALL);
        assert_eq!(all("ru"), [Form::One, Form::Few, Form::Many, Form::Other]);
        let one = |tag| numbers(tag, Shown::Whole, Form::One);
        assert_eq!(one("en"), ["1"]);
        assert_eq!(one("ru"), ["1", "21", "31"]);
        assert_eq!(one("fr"), ["0", "1"]);
        assert_eq!(needed("tlh", Shown::Whole), []);
    }

    #[test]
    fn digits_change_the_forms() {
        // "1.0 stars", and in French "1,5 étoile".
        assert_eq!(names("en", Shown::Digits(1)), [Form::Other]);
        assert_eq!(names("en", Shown::Digits(0)), [Form::One, Form::Other]);
        assert_eq!(names("fr", Shown::Digits(1)), [Form::One, Form::Other]);
        let one = |tag, digits| numbers(tag, Shown::Digits(digits), Form::One);
        assert_eq!(one("fr", 1), ["0.0", "0.1", "0.2"]);
        assert_eq!(names("ru", Shown::Digits(2)), [Form::Other]);
        // Here 1.0 is 1.
        assert_eq!(one("tr", 1), ["1.0"]);
        assert_eq!(one("tr", 2), ["1.00"]);
        assert_eq!(one("lv", 2), ["0.01", "0.21", "0.31"]);
    }

    #[test]
    fn short_numbers_have_forms_of_their_own() {
        assert_eq!(names("en", Shown::Short), [Form::One, Form::Other]);
        // "1 million de fichiers"
        let forms = [Form::One, Form::Many, Form::Other];
        assert_eq!(names("fr", Shown::Short), forms);
        assert_eq!(
            numbers("fr", Shown::Short, Form::Many),
            ["1M", "1.1M", "1.2M"]
        );
        // 1.2K is 1200, and nothing stands after a point.
        let forms = [Form::One, Form::Few, Form::Many];
        assert_eq!(names("ru", Shown::Short), forms);
    }

    #[test]
    fn examples_have_all_forms() {
        // Compared with many more numbers.
        for tag in data::languages() {
            let locale = Locale::new(data::table(tag).expect("a table"), tag);
            for digits in 1..=3 {
                let found = names(tag, Shown::Digits(digits));
                for number in (0..30_000).chain((30_000..1_200_000).step_by(997)) {
                    let part = 10u32.pow(digits);
                    let (whole, end) = (number / part, number % part);
                    let text = format!("{whole}.{end:0digits$}", digits = digits as usize);
                    let form = locale.form(&text);
                    assert!(found.contains(&form), "{tag} {text}: {}", form.name());
                }
            }
            let found = names(tag, Shown::Short);
            for number in (0..3_000u64).chain((1..1000).map(|n| n * n * n * 12_345)) {
                let form = locale.form_compact(&number.to_string());
                assert!(found.contains(&form), "{tag} {number}: {}", form.name());
            }
        }
    }

    #[test]
    fn forms_of_one_language_tell_about_others() {
        let needs_too = |tag, other, exact: &[u64]| needs_too(tag, other, Shown::Whole, exact);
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

    #[test]
    fn forms_with_digits_tell_about_others() {
        let needs_too = |tag, other| needs_too(tag, other, Shown::Digits(1), &[]);
        assert!(!needs_too("de", "en") && !needs_too("de", "fr"));
        assert!(needs_too("fr", "en") && needs_too("fr", "de"));
    }
}
