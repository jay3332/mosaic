//! The texts of a program that people read.

use std::collections::HashMap;

use mosaic_base::Span;

use super::message::{Hole, Message};
use super::read::Said;

/// A text of a program, at one of its places. The checker finds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Used {
    /// The text.
    pub text: Message,
    /// The component, function, type, service or constant that it is in. A file can have a translation only for it.
    pub scope: Option<String>,
    /// Where it is.
    pub at: Span,
    /// The holes with numbers that forms can go by.
    pub numbers: Vec<Number>,
    /// What `by` gives it: the cases of the enum, or `true` and `false`. Empty without `by`.
    pub cases: Vec<String>,
    /// What it is for, to tell translators: `button`, `title of the window`. May be empty.
    pub role: String,
    /// Whether it is a text of the program itself. Those of packages have translations there, which the program can replace.
    pub is_own: bool,
}

/// A hole with a number that forms can go by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Number {
    /// The hole.
    pub hole: Hole,
    /// How the number stands there.
    pub shown: Shown,
}

/// How a text shows a number. The form goes by what people read: it is "1 star" and "1.0 stars" in English.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shown {
    /// All digits of a whole number, with or without marks between the thousands.
    Whole,
    /// With this many digits after the point.
    Digits(u32),
    /// Short: `1.2M`.
    Short,
}

/// All texts of a program.
#[derive(Clone, Debug, Default)]
pub struct Texts {
    list: Vec<Used>,
    places: HashMap<Message, Vec<usize>>,
}

impl Texts {
    /// Texts in the order in which translators shall get them, which is that of the program.
    pub fn new(list: Vec<Used>) -> Texts {
        let mut places: HashMap<Message, Vec<usize>> = HashMap::new();
        for (i, used) in list.iter().enumerate() {
            places.entry(used.text.clone()).or_default().push(i);
        }
        Texts { list, places }
    }

    /// All of them, each as often as it is in the program.
    pub fn list(&self) -> &[Used] {
        &self.list
    }

    /// The places of a text. With a scope, only those in it.
    pub fn places(&self, scope: Option<&str>, text: &Message) -> impl Iterator<Item = &Used> {
        self.places
            .get(text)
            .into_iter()
            .flatten()
            .map(|i| &self.list[*i])
            .filter(move |used| scope.is_none() || used.scope.as_deref() == scope)
    }

    /// The program's own texts that have to be translated, each with its places.
    pub fn to_translate(&self) -> Vec<Vec<&Used>> {
        let mut groups = Vec::new();
        for (i, first) in self.list.iter().enumerate() {
            let places = &self.places[&first.text];
            if places[0] != i || !first.text.has_letters() {
                continue;
            }
            let own: Vec<&Used> = places
                .iter()
                .map(|i| &self.list[*i])
                .filter(|used| used.is_own)
                .collect();
            if !own.is_empty() {
                groups.push(own);
            }
        }
        groups
    }
}

impl Used {
    /// How a number is shown, if the hole has one that forms can go by.
    pub fn shown(&self, hole: &Hole) -> Option<Shown> {
        let mut numbers = self.numbers.iter();
        numbers
            .find(|number| number.hole == *hole)
            .map(|number| number.shown)
    }

    /// Whether a translation tells what to show here, whatever the values are. One with forms for `by` does so only where the program
    /// gives something with `by`.
    pub fn fits(&self, said: &Said) -> bool {
        self.fits_with(said, &self.cases)
    }

    fn fits_with(&self, said: &Said, cases: &[String]) -> bool {
        let forms = match said {
            Said::Nothing => return false,
            Said::Text(_) => return true,
            Said::Forms(forms) => forms,
        };
        let is_by = forms.by.is_none() && !cases.is_empty();
        let has = |name: &str| forms.cases.iter().any(|(case, _)| case.name() == name);
        let chooses = if is_by {
            has("other") || cases.iter().all(|case| has(case))
        } else {
            match &forms.by {
                Some(by) => self.shown(by).is_some(),
                None => self.numbers.len() == 1,
            }
        };
        let rest = if is_by { &[] } else { cases };
        chooses
            && forms
                .cases
                .iter()
                .all(|(_, said)| self.fits_with(said, rest))
    }
}
