//! The languages of the program, and which one the person gets.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use mosaic_ir::locale::DEFAULT_LANGUAGE;
use mosaic_locale::{Languages, Locale, data};

use super::{Look, Runtime};
use crate::Value;

/// What is known about languages. Most programs never ask.
#[derive(Default)]
pub(super) struct Speech {
    languages: OnceCell<Rc<Languages>>,
    /// What the person prefers, with the `Locale` for it.
    chosen: RefCell<Option<(String, Value)>>,
}

impl Runtime {
    /// Whether the layout of a window runs from right to left. That is a matter of the language that the program shows, and not of that of the
    /// system: a program that only knows English looks the same everywhere.
    pub(super) fn is_right_to_left(&self, look: Look) -> bool {
        look.rtl.unwrap_or_else(|| {
            let is_one = |tag: &&str| Locale::new("", tag).is_right_to_left();
            let own = self.own_languages();
            // Most programs have none of these, and never need the tables.
            match own.iter().filter(|tag| is_one(tag)).count() {
                0 => false,
                all if all == own.len() => true,
                _ => is_one(&self.languages().choose(&[self.wanted()]).as_str()),
            }
        })
    }

    /// The language that the person wants. Tests have the program's own, so that they say the same on every computer.
    fn wanted(&self) -> &str {
        match self.is_test {
            true => self.own_languages()[0],
            false => self.platform.language(),
        }
    }
}

impl Runtime {
    /// The languages of the program, with everything that there is about them.
    pub(crate) fn languages(&self) -> Rc<Languages> {
        let make = || Rc::new(data::whole(&self.own_languages()));
        self.speech.languages.get_or_init(make).clone()
    }

    fn own_languages(&self) -> Vec<&str> {
        match self.program.languages.as_slice() {
            [] => vec![DEFAULT_LANGUAGE],
            all => all.iter().map(|tag| tag.as_str()).collect(),
        }
    }

    /// The `Locale` of the surroundings: the program's language that is nearest to those of the person.
    pub(super) fn locale(&self) -> Value {
        let wanted = self.wanted();
        let mut chosen = self.speech.chosen.borrow_mut();
        if let Some((of, locale)) = &*chosen
            && of == wanted
        {
            return locale.clone();
        }
        let tag = self.languages().choose(&[wanted]);
        let locale = Value::structure([Value::str(&tag)]);
        *chosen = Some((wanted.into(), locale.clone()));
        locale
    }
}
