//! Texts in the language of somebody: the functions of the library that need tables, and the tables that a program gets for them.
//!
//! The tables are one text of the program, which goes with every call. In it is only what the functions read that are in the program, so
//! one that has none of them has no tables either.

use mosaic_ir::{Expr, TyId, locale};
use mosaic_locale::data;

use super::Fun;
use super::constant::named_text;
use super::value::{Fx, Val};
use crate::items::Item;
use crate::{Cx, Output};

/// The name of the constant with the tables.
const NAME: &str = "mos_languages";

/// The function of the runtime for one of the library, and whether it gets the tables.
const FUNCTIONS: &[(&str, &str, bool)] = &[
    ("ago_text", "mos_ago_text", true),
    ("compact_text", "mos_compact_text", true),
    ("date_text", "mos_date_text", true),
    ("dates_text", "mos_dates_text", true),
    ("days_ago_text", "mos_days_ago_text", true),
    ("decimal", "mos_decimal", false),
    ("duration_text", "mos_duration_text", true),
    ("list_text", "mos_list_text", true),
    ("locale_first_weekday", "mos_locale_first_weekday", true),
    ("locale_has_24_hours", "mos_locale_has_24_hours", true),
    ("locale_is_weekend", "mos_locale_is_weekend", true),
    ("locale_name", "mos_locale_name", true),
    ("locale_right_to_left", "mos_locale_right_to_left", true),
    ("locale_tag", "mos_locale_tag", true),
    ("moment_text", "mos_moment_text", true),
    ("money_digits", "mos_money_digits", false),
    ("money_text", "mos_money_text", true),
    ("month_text", "mos_month_text", true),
    ("number_text", "mos_number_text", true),
    ("percent_text", "mos_percent_text", true),
    ("read_number", "mos_read_number", true),
    ("time_text", "mos_time_text", true),
    ("times_text", "mos_times_text", true),
    ("unit_text", "mos_unit_text", true),
    ("weekday_text", "mos_weekday_text", true),
];

fn find(name: &str) -> Option<&'static (&'static str, &'static str, bool)> {
    let at = FUNCTIONS
        .binary_search_by_key(&name, |entry| entry.0)
        .ok()?;
    Some(&FUNCTIONS[at])
}

/// The line where a file has the tables, until every call is known. No text of a program can be a line by itself.
pub(crate) const PLACE: &str = "@languages\n";

/// Writes the tables into the files that need them.
pub(crate) fn add_languages(cx: &Cx, output: &mut Output) {
    let calls = cx.language_calls.lock().expect("no panics");
    let calls: Vec<&str> = calls.iter().copied().collect();
    let words: Vec<&str> = if calls.contains(&"unit_text") {
        locale::words(cx.program).into_iter().collect()
    } else {
        Vec::new()
    };
    let mut made = None;
    for file in &mut output.files {
        let Some(at) = file.text.find(&["\n", PLACE].concat()) else {
            continue;
        };
        let text = made.get_or_insert_with(|| {
            let tags = cx.program.languages.iter().map(|tag| tag.as_str());
            let packed = data::packed(&tags.collect::<Vec<_>>(), &calls, &words);
            named_text(NAME, &packed.text())
        });
        let at = at + 1;
        file.text.replace_range(at..at + PLACE.len(), text);
    }
}

impl<'p> Fun<'_, 'p> {
    /// A call of a function that knows languages.
    pub(crate) fn locale_intrinsic(
        &mut self,
        name: &str,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Option<Val> {
        let (own, function, has_tables) = find(name)?;
        let vals = self.looked(args);
        let more = if *has_tables {
            (self.cx.language_calls.lock().expect("no panics")).insert(own);
            format!(", {}", self.languages())
        } else {
            String::new()
        };
        Some(self.call_of(function, &vals, &more, e.ty, Fx::NONE))
    }

    /// The text with the tables.
    fn languages(&mut self) -> String {
        self.needs.add(Item::Languages);
        format!("MOS_STR({NAME})")
    }
}

impl Cx<'_> {
    /// The tables of the languages, for a call of the function of this name in [`FUNCTIONS`] that a component or a window makes.
    pub(crate) fn languages_for(&self, name: &'static str) -> String {
        self.language_calls.lock().expect("no panics").insert(name);
        format!("MOS_STR({NAME})")
    }

    /// `mos_here()`, the fact `locale` of the surroundings, a [`mosaic_ir::CellKind::Environment`]: what somebody has set in the system, as a
    /// `Locale` of the library. It stays the same as long as the program runs.
    pub(crate) fn define_locale_here(&self, out: &mut crate::file::Pieces, ty: TyId) {
        let mut needs = crate::items::Needs::default();
        needs.add(Item::Languages);
        let name = self.ty(&mut needs, ty).to_owned();
        out.need_all(self, &needs);
        out.push_function(&format!(
            "static const {name} *mos_here(void) {{\n  static {name} here;\n  static bool is_known;\n  \
             if (!is_known) here = ({name}){{mos_locale_here(MOS_STR({NAME}))}}, is_known = true;\n  return &here;\n}}\n"
        ));
    }
}
