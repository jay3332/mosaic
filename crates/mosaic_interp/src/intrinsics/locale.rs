//! Numbers, dates and lists as people write them in their language.

use mosaic_locale::decimal;

use super::Intrinsic::Now;
use super::Table;
use crate::Value;

/// A function of [`mosaic_locale::Languages`] by its name, which it also has in the standard library, with the kinds of its arguments.
macro_rules! of_languages {
    ($name:ident $($kind:ident)*) => {
        (stringify!($name), Now(|cx, args| {
            let mut args = args.iter();
            let mut next = || args.next().expect("the checker counts them");
            Ok(cx.languages().$name($(argument!($kind next())),*).into())
        }))
    };
}

macro_rules! argument {
    (int $value:expr) => {
        $value.as_int() as i32
    };
    (float $value:expr) => {
        $value.as_float()
    };
    (bool $value:expr) => {
        $value.as_bool()
    };
    (text $value:expr) => {
        $value.as_str()
    };
}

pub(super) const TABLE: &Table = &[
    of_languages!(ago_text float int int int int int int int text),
    of_languages!(compact_text text text),
    of_languages!(date_text int int int int text),
    of_languages!(dates_text int int int int int int int text),
    of_languages!(days_ago_text int int int int int int int text),
    (
        "decimal",
        Now(|_, a| Ok(decimal(a[0].as_float(), a[1].as_int() as i32).into())),
    ),
    of_languages!(duration_text float int int text),
    (
        "list_text",
        Now(|cx, a| {
            let items: Vec<Value> = a[0].as_list().iter().collect();
            let items: Vec<&str> = items.iter().map(|item| &**item.as_str()).collect();
            let text = (cx.languages()).list_text(&items, a[1].as_bool(), a[2].as_str());
            Ok(text.into())
        }),
    ),
    of_languages!(locale_first_weekday text),
    of_languages!(locale_has_24_hours text),
    of_languages!(locale_is_weekend int text),
    of_languages!(locale_name text),
    of_languages!(locale_right_to_left text),
    of_languages!(locale_tag text),
    of_languages!(moment_text int int int int int int text),
    ("money_digits", Now(|_, a| Ok(digits(a[0].as_str())))),
    of_languages!(money_text text text text),
    of_languages!(month_text int int text),
    of_languages!(number_text text text),
    of_languages!(percent_text text text),
    (
        "read_number",
        Now(|cx, a| {
            let read = cx.languages().read_number(a[0].as_str(), a[1].as_str());
            Ok(read.map(Value::from).into())
        }),
    ),
    of_languages!(time_text int int int bool text),
    of_languages!(times_text int int int int text),
    of_languages!(unit_text text text int text),
    of_languages!(weekday_text int int text),
];

fn digits(currency: &str) -> Value {
    Value::Int(mosaic_locale::Locale::money_digits(currency) as i64)
}
