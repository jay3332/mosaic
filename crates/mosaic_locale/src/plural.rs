//! Which form of a text goes with a number.

use crate::Locale;
use crate::number::is_plain;

/// The forms that languages have. What they mean differs: 21 is `One` in Russian and `Other` in English.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    /// None of them, in Arabic and Welsh.
    Zero,
    /// One, and in some languages also 21 or 0.
    One,
    /// Two of them.
    Two,
    /// A few, such as 2 to 4 in Czech.
    Few,
    /// Many, such as 5 to 20 in Polish.
    Many,
    /// All others. Every language has this one.
    Other,
}

impl Form {
    /// All forms, in the order in which tables have them.
    pub const ALL: [Form; 6] = [
        Form::Zero,
        Form::One,
        Form::Two,
        Form::Few,
        Form::Many,
        Form::Other,
    ];

    /// Its name in translations: `few`.
    pub fn name(self) -> &'static str {
        ["zero", "one", "two", "few", "many", "other"][self as usize]
    }

    /// The form with a name.
    pub fn named(name: &str) -> Option<Form> {
        Form::ALL.into_iter().find(|form| form.name() == name)
    }

    pub(crate) fn of_letter(letter: u8) -> Form {
        match letter {
            b'z' => Form::Zero,
            b'o' => Form::One,
            b'2' => Form::Two,
            b'f' => Form::Few,
            b'm' => Form::Many,
            _ => Form::Other,
        }
    }
}

/// What rules ask about a number, by the letters that CLDR uses.
struct Operands {
    /// The whole part. Of numbers with more than 18 digits, only the last ones, and something large.
    whole: u64,
    /// How many digits are shown after the point, with and without zeros at the end.
    shown: u64,
    needed: u64,
    /// Those digits as a number, with and without zeros at the end.
    fraction: u64,
    fraction_needed: u64,
    /// The power of ten that a short number such as `1.2M` leaves out.
    power: u64,
}

impl Operands {
    fn new(number: &str, power: u32) -> Operands {
        let (whole, fraction) = number
            .trim_start_matches('-')
            .split_once('.')
            .unwrap_or((number.trim_start_matches('-'), ""));
        // 1.2 with the power 6 is 1200000.
        let moved = fraction.len().min(power as usize);
        let whole = [
            whole,
            &fraction[..moved],
            &"0".repeat(power as usize - moved),
        ]
        .concat();
        let fraction = &fraction[moved..];
        let whole = whole.trim_start_matches('0');
        let last = &whole[whole.len().saturating_sub(18)..];
        let large = if last.len() < whole.len() {
            1_000_000_000_000_000_000
        } else {
            0
        };
        let short = fraction.trim_end_matches('0');
        let read = |digits: &str| digits[..digits.len().min(18)].parse().unwrap_or(0);
        Operands {
            whole: read(last) + large,
            shown: fraction.len() as u64,
            needed: short.len() as u64,
            fraction: read(fraction),
            fraction_needed: read(short),
            power: power.into(),
        }
    }

    /// `n%10=2..4,6`
    fn relation(&self, text: &str) -> bool {
        let Some((left, list)) = text.split_once('=') else {
            return false;
        };
        let (left, wanted) = match left.strip_suffix('!') {
            Some(left) => (left, false),
            None => (left, true),
        };
        let (operand, modulo) = left.split_once('%').unwrap_or((left, ""));
        let value = match operand {
            "n" if self.needed > 0 => None,
            "n" | "i" => Some(self.whole),
            "v" => Some(self.shown),
            "w" => Some(self.needed),
            "f" => Some(self.fraction),
            "t" => Some(self.fraction_needed),
            _ => Some(self.power),
        };
        let found = value.is_some_and(|value| {
            let value = modulo.parse::<u64>().map_or(value, |by| value % by.max(1));
            list.split(',').any(|range| {
                let (low, high) = range.split_once("..").unwrap_or((range, range));
                let bound = |text: &str| text.parse::<u64>().unwrap_or(u64::MAX);
                (bound(low)..=bound(high)).contains(&value)
            })
        });
        found == wanted
    }
}

/// The form for a number by rules such as `o:i=1&v=0;f:n%10=2..4&n%100!=12..14`: each form with conditions, where `&` is stronger
/// than `/`, which means "or".
fn form_by(rules: &str, number: &str, power: u32) -> Form {
    if rules.is_empty() || !is_plain(number) {
        return Form::Other;
    }
    let operands = Operands::new(number, power);
    for rule in rules.split(';') {
        let Some((form, condition)) = rule.split_once(':') else {
            continue;
        };
        if condition
            .split('/')
            .any(|all| all.split('&').all(|one| operands.relation(one)))
        {
            return Form::of_letter(form.as_bytes()[0]);
        }
    }
    Form::Other
}

impl<'a> Locale<'a> {
    /// The form of a text about this many: `1 file`, `2 files`. The number is as it is shown, since "1.0 stars" isn't "1 star".
    pub fn form(&self, number: &str) -> Form {
        form_by(self.field(b'p', 0), number, 0)
    }

    /// The form for a number that is written with [`Locale::compact`].
    pub fn form_compact(&self, number: &str) -> Form {
        let short = self.compact_parts(number);
        form_by(self.field(b'p', 0), &short.number, short.power)
    }

    /// The form of a text about a place in an order: `1st`, `2nd`.
    pub fn form_of_place(&self, number: &str) -> Form {
        form_by(self.field(b'o', 0), number, 0)
    }

    /// The forms that the language has for texts, in the order of [`Form`].
    pub fn forms(&self) -> impl Iterator<Item = Form> + use<'a> {
        let rules = self.field(b'p', 0);
        Form::ALL.into_iter().filter(move |form| {
            *form == Form::Other
                || rules.split(';').any(|rule| {
                    rule.as_bytes()
                        .first()
                        .is_some_and(|b| Form::of_letter(*b) == *form)
                })
        })
    }

    /// The rules as they stand in the table.
    #[cfg(feature = "data")]
    pub(crate) fn plural_rules(&self) -> &'a str {
        self.field(b'p', 0)
    }

    /// The one of `forms`, which are separated by `~`, that goes with a number.
    pub(crate) fn choose_form(&self, forms: &'a str, number: &str, power: u32) -> &'a str {
        if !forms.contains('~') {
            return forms;
        }
        let form = form_by(self.field(b'p', 0), number, power);
        let index = self.forms().position(|f| f == form).unwrap_or(0);
        forms.split('~').nth(index).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUSSIAN: &str = "o:v=0&i%10=1&i%100!=11;f:v=0&i%10=2..4&i%100!=12..14;m:v=0&i%10=0/v=0&i%10=5..9/v=0&i%100=11..14";
    const FRENCH: &str = "o:i=0,1;m:e=0&i!=0&i%1000000=0&v=0/e!=0..5";

    #[test]
    fn rules_are_followed() {
        let form = |number| form_by(RUSSIAN, number, 0);
        for number in ["1", "21", "101", "-1", "1000000000000000000000001"] {
            assert_eq!(form(number), Form::One, "{number}");
        }
        assert_eq!(["2", "23", "104"].map(form), [Form::Few; 3]);
        assert_eq!(
            ["0", "5", "11", "12", "111", "1000"].map(form),
            [Form::Many; 6]
        );
        assert_eq!(["1.0", "1.5", "2.2"].map(form), [Form::Other; 3]);
        assert_eq!(form_by("", "1", 0), Form::Other);
    }

    #[test]
    fn fractions_and_powers_count() {
        // Only whole numbers are `n`, whatever zeros they show.
        assert_eq!(form_by("o:n=1", "1.0", 0), Form::One);
        assert_eq!(form_by("o:n=1", "1.1", 0), Form::Other);
        assert_eq!(form_by("o:n!=1", "1.1", 0), Form::One);
        assert_eq!(form_by("o:f=10", "0.10", 0), Form::One);
        assert_eq!(form_by("o:t=1&w=1&v=2", "0.10", 0), Form::One);
        assert_eq!(
            ["0", "1.9", "1000000", "2"].map(|n| form_by(FRENCH, n, 0)),
            [Form::One, Form::One, Form::Many, Form::Other]
        );
        assert_eq!(form_by(FRENCH, "1.2", 6), Form::Many);
        assert_eq!(form_by(FRENCH, "1.2", 3), Form::Other);
    }

    #[test]
    fn languages_have_their_forms() {
        let table = format!("p{RUSSIAN}\n");
        let locale = Locale::new(&table, "ru");
        assert_eq!(
            locale.forms().collect::<Vec<_>>(),
            [Form::One, Form::Few, Form::Many, Form::Other]
        );
        assert_eq!(locale.choose_form("a~b~c~d", "3", 0), "b");
        assert_eq!(locale.choose_form("a", "3", 0), "a");
        assert_eq!(Form::named("few"), Some(Form::Few));
        assert_eq!(Form::named("lots"), None);
    }
}
