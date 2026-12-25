//! Functions of the standard library that write texts in the language of somebody.
//!
//! With known arguments they give what the program gives, so that examples can be run. What nobody knows is any text, as wide as it wants.

use std::rc::Rc;

use mosaic_locale::{Languages, Locale, data, decimal};
use mosaic_solver::Rational;

use super::Machine;
use crate::math::{Range, is_false, is_true};
use crate::value::{List, Value};

/// Calls a method of [`Languages`] with arguments of these kinds, if all of them are known.
macro_rules! call {
    ($args:ident, $languages:ident.$name:ident $($kind:ident)*) => {{
        let mut args = $args.iter();
        $languages.$name($($kind(args.next()?)?),*)
    }};
}

fn float(value: &Value) -> Option<f64> {
    match value {
        Value::Num(term) => term.as_constant().map(Rational::to_f64),
        _ => None,
    }
}

fn int(value: &Value) -> Option<i32> {
    match value {
        Value::Num(term) => i32::try_from(term.as_constant()?.to_i64()?).ok(),
        _ => None,
    }
}

fn text(value: &Value) -> Option<&str> {
    match value {
        Value::Str(text) => text.as_const(),
        _ => None,
    }
}

fn truth(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(is) if is_true(is) => Some(true),
        Value::Bool(is) if is_false(is) => Some(false),
        _ => None,
    }
}

impl Machine<'_> {
    /// Calls one of these functions. `None` for others, and where only the type says what comes out.
    pub(super) fn on_locale(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let is_one = name.ends_with("_text")
            || name.starts_with("locale_")
            || matches!(name, "decimal" | "money_digits" | "read_number");
        if !is_one {
            return None;
        }
        let known: Vec<Value> = args.iter().map(|arg| self.settle(arg)).collect();
        if let Some(value) = self.in_a_language(name, &known) {
            return Some(value);
        }
        // Programs look something up with these, or count with them.
        let most = match name {
            "locale_first_weekday" => 6,
            "money_digits" => 4,
            _ => return None,
        };
        let why = self.g.cx.note(format!("what `{name}` gives"));
        Some(Value::Num(self.g.cx.loose_int(why, Range::new(0, most))))
    }

    /// The languages of the program with everything about them.
    fn languages(&self) -> Rc<Languages> {
        let read = || {
            let tags = self.program.languages.iter().map(|tag| tag.as_str());
            Rc::new(data::whole(&tags.collect::<Vec<_>>()))
        };
        self.languages.get_or_init(read).clone()
    }

    /// What a function gives for arguments that are all known.
    fn in_a_language(&self, name: &str, args: &[Value]) -> Option<Value> {
        let number = |value: i32| Some(Value::Num(i64::from(value).into()));
        // These need no language.
        match name {
            "decimal" => return Some(Value::string(&decimal(float(&args[0])?, int(&args[1])?))),
            "money_digits" => return number(Locale::money_digits(text(&args[0])?) as i32),
            _ => text(args.last()?)?,
        };
        let l = self.languages();
        let written = match name {
            "ago_text" => call!(args, l.ago_text float int int int int int int int text),
            "compact_text" => call!(args, l.compact_text text text),
            "date_text" => call!(args, l.date_text int int int int text),
            "dates_text" => call!(args, l.dates_text int int int int int int int text),
            "days_ago_text" => call!(args, l.days_ago_text int int int int int int int text),
            "duration_text" => call!(args, l.duration_text float int int text),
            "list_text" => {
                let Value::List(List::Known(items)) = &args[0] else {
                    return None;
                };
                let items: Option<Vec<&str>> = items.iter().map(text).collect();
                l.list_text(&items?, truth(&args[1])?, text(&args[2])?)
            }
            "locale_first_weekday" => return number(call!(args, l.locale_first_weekday text)),
            "locale_has_24_hours" => {
                return Some(Value::truth(call!(args, l.locale_has_24_hours text)));
            }
            "locale_is_weekend" => {
                return Some(Value::truth(call!(args, l.locale_is_weekend int text)));
            }
            "locale_name" => call!(args, l.locale_name text),
            "locale_right_to_left" => {
                return Some(Value::truth(call!(args, l.locale_right_to_left text)));
            }
            "locale_tag" => call!(args, l.locale_tag text),
            "moment_text" => call!(args, l.moment_text int int int int int int text),
            "money_text" => call!(args, l.money_text text text text),
            "month_text" => call!(args, l.month_text int int text),
            "number_text" => call!(args, l.number_text text text),
            "percent_text" => call!(args, l.percent_text text text),
            "read_number" => {
                let read = call!(args, l.read_number text text);
                return Some(read.map_or_else(Value::none, |t| Value::some(Value::string(&t))));
            }
            "time_text" => call!(args, l.time_text int int int truth text),
            "times_text" => call!(args, l.times_text int int int int text),
            "unit_text" => call!(args, l.unit_text text text int text),
            "weekday_text" => call!(args, l.weekday_text int int text),
            _ => return None,
        };
        Some(Value::string(&written))
    }
}
