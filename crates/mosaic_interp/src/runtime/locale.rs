//! The languages of the program, and which one the person gets.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use mosaic_ir::locale::DEFAULT_LANGUAGE;
use mosaic_locale::{Languages, data};

use super::Runtime;
use crate::Value;

/// What is known about languages. Most programs never ask.
#[derive(Default)]
pub(super) struct Speech {
    languages: OnceCell<Rc<Languages>>,
    /// What the person prefers, with the `Locale` for it.
    chosen: RefCell<Option<(String, Value)>>,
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

    /// The `Locale` of the surroundings: the program's language that is nearest to those of the person. Tests have the program's own
    /// language, so that they say the same on every computer.
    pub(super) fn locale(&self) -> Value {
        let wanted = match self.is_test {
            true => self.own_languages()[0],
            false => self.platform.language(),
        };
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
