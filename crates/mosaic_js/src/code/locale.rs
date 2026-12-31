//! Texts in the language of somebody: the functions of the library that need tables, and the tables that a script gets for them.
//!
//! A program that uses any has one constant with its languages, `speech(rules, tables)`. In it is only what the functions read that it calls.

use std::collections::BTreeSet;

use mosaic_base::{Span, Symbol};
use mosaic_ir::locale::{DEFAULT_LANGUAGE, words};
use mosaic_ir::{CellId, Program, TyId};
use mosaic_locale::data;

use super::Gen;
use crate::Entry;
use crate::js::{self, Item, Var};

/// What a script uses of its languages.
pub(super) struct Speech {
    /// The constant with them.
    var: Var,
    /// The functions that it calls, by their names in the library.
    calls: BTreeSet<&'static str>,
}

/// The function of the runtime for one of the library, and whether it takes a locale. Others take all languages.
const FUNCTIONS: &[(&str, &str, bool)] = &[
    ("ago_text", "agoText", true),
    ("compact_text", "compactText", true),
    ("date_text", "dateText", true),
    ("dates_text", "datesText", true),
    ("days_ago_text", "daysAgoText", true),
    ("duration_text", "durationText", true),
    ("list_text", "listText", true),
    ("locale_first_weekday", "firstWeekday", true),
    ("locale_has_24_hours", "has24Hours", true),
    ("locale_is_weekend", "isWeekend", true),
    ("locale_name", "localeName", false),
    ("locale_right_to_left", "isRightToLeft", true),
    ("locale_tag", "localeTag", false),
    ("moment_text", "momentText", true),
    ("money_digits", "moneyDigits", false),
    ("money_text", "moneyText", true),
    ("month_text", "monthText", true),
    ("number_text", "numberText", true),
    ("percent_text", "percentText", true),
    ("read_number", "typedNumber", true),
    ("time_text", "timeText", true),
    ("times_text", "timesText", true),
    ("unit_text", "unitText", true),
    ("weekday_text", "weekdayText", true),
];

impl Gen<'_> {
    /// A call of a function that needs tables. The locale is the last argument of each.
    pub(super) fn locale_intrinsic(
        &mut self,
        name: &str,
        args: &mut Vec<js::Expr>,
        at: Span,
    ) -> Option<js::Expr> {
        let (name, function, takes_locale) = FUNCTIONS.iter().find(|(own, ..)| *own == name)?;
        let languages = self.languages();
        self.speech.as_mut()?.calls.insert(name);
        if *takes_locale {
            let tag = args.pop()?;
            args.push(self.call("localeOf", vec![languages, tag], at));
        } else {
            args.push(languages);
        }
        Some(self.call(function, std::mem::take(args), at))
    }

    /// The constant with the languages of the program.
    fn languages(&mut self) -> js::Expr {
        if self.speech.is_none() {
            self.speech = Some(Speech {
                var: self.var("languages"),
                calls: BTreeSet::new(),
            });
        }
        let speech = self.speech.as_ref().expect("it was just made");
        speech.var.into()
    }

    /// Reads the fact `locale` of the surroundings: what somebody has set in the browser. A test always has the language of the program, and so have the pages of
    /// a site in one language: what they show is the same for everybody, so it can be in the HTML.
    pub(super) fn locale_cell(&mut self, id: CellId, ty: TyId, name: &str) -> js::Expr {
        let is_site = (self.program.app.as_ref()).is_some_and(|app| app.site.is_some());
        let is_of_page =
            is_site && self.program.languages.len() < 2 && self.options.entry == Entry::App;
        if is_of_page || self.options.entry == Entry::Tests {
            let tag = js::Expr::str(own_language(self.program));
            let value = self.struct_of(ty, vec![tag]);
            return self.save(name, value);
        }
        let tag = self.var("tag");
        let value = self.struct_of(ty, vec![tag.into()]);
        let make = js::Func::giving(vec![tag], value);
        let args = vec![self.languages(), make.into()];
        let here = self.call("localeHere", args, Span::default());
        self.fact_cell(id, name, here)
    }

    /// Reads the fact `fonts` of the surroundings. There is no page in a test where fonts could arrive.
    pub(super) fn fonts_cell(&mut self, id: CellId, name: &str) -> js::Expr {
        if self.options.entry == Entry::Tests {
            return js::Expr::int(0);
        }
        let here = self.call("fontsHere", Vec::new(), Span::default());
        self.fact_cell(id, name, here)
    }

    /// Reads the fact `storage_problem` of the surroundings. In a test, everything can be stored.
    pub(super) fn storage_cell(&mut self, id: CellId, name: &str) -> js::Expr {
        if self.options.entry == Entry::Tests {
            return js::Expr::Undefined;
        }
        let here = self.call("storageHere", Vec::new(), Span::default());
        self.fact_cell(id, name, here)
    }

    /// Reads the fact `typing` of the surroundings.
    pub(super) fn typing_cell(&mut self, id: CellId, name: &str) -> js::Expr {
        self.hears_of_focus();
        let here = self.call("typingHere", Vec::new(), Span::default());
        self.fact_cell(id, name, here)
    }

    /// A cell for `here`, which the runtime keeps, and the component follows if something depends on it.
    fn fact_cell(&mut self, id: CellId, name: &str, here: js::Expr) -> js::Expr {
        let bit = self.cells().bits(id).map_or(0, |(_, bits)| bits);
        let here = if bit == 0 {
            here
        } else {
            let args = vec![
                self.owner(),
                here,
                js::Expr::int(1),
                js::Expr::int(bit.into()),
            ];
            self.call("follow", args, Span::default())
        };
        self.save(name, here).member("_v")
    }

    /// Puts the constant with the languages in front of everything else, if something uses it.
    pub(super) fn add_languages(&mut self) {
        let Some(Speech { var, calls }) = self.speech.take() else {
            return;
        };
        let languages: Vec<&str> = (self.program.languages.iter())
            .map(|language| language.as_str())
            .collect();
        let calls: Vec<&str> = calls.into_iter().collect();
        let words: Vec<&str> = if calls.contains(&"unit_text") {
            words(self.program).into_iter().collect()
        } else {
            Vec::new()
        };
        let packed = data::packed(&languages, &calls, &words);
        let tables = (packed.tables.iter())
            .map(|(tag, table)| js::Expr::Array(vec![js::Expr::str(tag), js::Expr::str(table)]));
        let rules = js::Expr::str(&(packed.rules + &packed.regions));
        let value = vec![rules, js::Expr::Array(tables.collect())];
        let item = Item {
            var,
            value: self.call("speech", value, Span::default()),
            at: Span::default(),
            pure: true,
        };
        self.script.items.insert(0, item);
    }
}

/// The language that a program is written in.
pub(super) fn own_language(program: &Program) -> &'static str {
    (program.languages.first()).map_or(DEFAULT_LANGUAGE, |language: &Symbol| language.as_str())
}
