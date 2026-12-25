//! Functions of the standard library that write texts in the language of somebody.
//!
//! With known arguments they give what the program gives, so that examples can be run. What nobody knows is any text, as wide as it wants.
//!
//! The language of somebody is one of the program's, with any region. Texts of the program are then the ones of each language, with when they
//! are shown.

use std::rc::Rc;

use mosaic_base::Span;
use mosaic_ir::locale::{DEFAULT_LANGUAGE, LANGUAGE_INDEX};
use mosaic_ir::{Func, Program, StructId, TyId, TypeTable};
use mosaic_locale::compile::{Base, bases};
use mosaic_locale::{Languages, Locale, choose, data, decimal};
use mosaic_solver::{Formula, Rational};

use super::unknown::Ask;
use super::{Leaf, Machine};
use crate::math::{Range, is_false, is_true};
use crate::text::{Kind, Text};
use crate::value::{List, Value};

/// The languages of the program, for choosing between texts.
pub(crate) struct Speech {
    /// The tag that a locale has whose person says nothing about a region.
    tags: Vec<String>,
    /// How tags lead to languages.
    bases: Vec<Base>,
}

impl Speech {
    pub(crate) fn new(program: &Program) -> Self {
        let own = languages_of(program);
        let rules = data::rules(&own);
        Self {
            tags: own
                .iter()
                .map(|tag| choose(&rules, &own, &[tag]).tag)
                .collect(),
            bases: bases(&own),
        }
    }

    /// The place of the language for a tag, as [`LANGUAGE_INDEX`] finds it.
    fn language(&self, tag: &str) -> usize {
        let of = |base: &&Base| {
            let rest = tag.strip_prefix(base.base.as_str());
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
        };
        let Some(base) = self.bases.iter().find(of) else {
            return 0;
        };
        // Two letters or digits are enough to know a region.
        let region = tag[base.base.len()..].get(1..3).unwrap_or_default();
        let is_of = |(_, all): &&(usize, Vec<String>)| {
            all.iter().any(|known| known.get(..2) == Some(region))
        };
        let other = base.regions.iter().find(is_of);
        other.map_or(base.usual, |(index, _)| *index)
    }

    /// What the program calls the language with this tag: `zh-Hans` where a locale has `zh`. A tag with a region stays as it is.
    pub(crate) fn name(&self, program: &Program, tag: &str) -> String {
        let place = self.tags.iter().position(|known| known == tag);
        let name = place.and_then(|place| program.languages.get(place));
        name.map_or(tag, |name| name.as_str()).to_owned()
    }

    /// What tags with a region begin with that lead to a language, and to others with the same base.
    fn base(&self, language: usize) -> Option<&Base> {
        let of = |base: &&Base| {
            base.usual == language || base.regions.iter().any(|(index, _)| *index == language)
        };
        self.bases.iter().find(of)
    }
}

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

fn languages_of(program: &Program) -> Vec<&str> {
    match program.languages.as_slice() {
        [] => vec![DEFAULT_LANGUAGE],
        all => all.iter().map(|tag| tag.as_str()).collect(),
    }
}

/// The places of all languages of a program.
pub(crate) fn all_languages(program: &Program) -> std::ops::Range<usize> {
    0..languages_of(program).len()
}

impl Machine<'_> {
    /// Calls one of these functions. `None` for others, and where only the type says what comes out.
    pub(super) fn on_locale(&mut self, name: &str, args: &[Value], ret: TyId) -> Option<Value> {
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
        if let Some(value) = self.in_each_language(name, &known, ret) {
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
        let read = || Rc::new(data::whole(&languages_of(self.program)));
        self.languages.get_or_init(read).clone()
    }

    fn speech(&self) -> Rc<Speech> {
        let make = || Rc::new(Speech::new(self.program));
        self.speech.get_or_init(make).clone()
    }

    /// Whether a struct is the `Locale` of the standard library.
    pub(super) fn is_locale(&self, id: StructId) -> bool {
        let mut known = self.program.lang.structs.iter();
        known.any(|(name, known)| *known == id && *name == "Locale")
    }

    /// A `Locale` from outside. Whoever makes one asks for the nearest language of the program, so it is one of those that are looked at, with
    /// any region.
    pub(super) fn any_locale(&mut self, path: &str, exists: &Formula) -> Value {
        let path: Rc<str> = format!("{path}.tag").into();
        let speech = self.speech();
        let tag = match self.leaf(&path, None, Ask::Text) {
            Some(Some(Leaf::Text(tag))) => Text::constant(&tag),
            Some(_) => Text::constant(&self.usual_tag()),
            None => {
                let which = self.one_of(&path, self.spoken.len(), None);
                let has_region = self.g.cx.boolean(&format!("{path} has a region"));
                // Examples do without it, if they can.
                self.g.cx.usual.push(!&has_region);
                let region = self
                    .texts
                    .outside(&mut self.g.cx, &format!("region of {path}"));
                let mut all = self.spoken.clone().map(|index| {
                    let plain = Text::constant(&speech.tags[index]);
                    let Some(base) = speech.base(index) else {
                        return plain;
                    };
                    let start = Text::constant(&format!("{}-", base.base));
                    Text::either(&has_region, Text::joined([start, region.clone()]), plain)
                });
                let own = all.next().expect("at least one language");
                let others: Vec<_> = all.zip(&which[1..]).collect();
                let others = others.into_iter().rev();
                others.fold(own, |rest, (tag, when)| Text::either(when, tag, rest))
            }
        };
        self.tags.push(path.clone());
        let tag = self.known_later(path, TypeTable::STR, exists.clone(), Value::Str(tag));
        Value::parts(vec![tag])
    }

    /// Whether a value from outside is the tag of a locale.
    pub(crate) fn is_tag(&self, path: &str) -> bool {
        self.tags.iter().any(|tag| **tag == *path)
    }

    /// The tag of the program's own language.
    pub(crate) fn own_tag(&self) -> String {
        self.speech().tags[0].clone()
    }

    /// The simplest tag among those that somebody may have here.
    pub(crate) fn usual_tag(&self) -> String {
        self.speech().tags[self.spoken.start].clone()
    }

    /// Whether anything that was looked at depends on the language.
    pub(crate) fn speaks(&self) -> bool {
        !self.tags.is_empty()
    }

    /// The tag of another language than an example has, to see whether that matters.
    pub(crate) fn other_tag(&self) -> Option<String> {
        self.speech().tags.get(1).cloned()
    }

    /// What [`LANGUAGE_INDEX`] gives, without going through its code for every region.
    pub(super) fn language_index(&mut self, func: &Func, args: &[Value]) -> Option<Value> {
        let [tag] = args else { return None };
        if func.name != LANGUAGE_INDEX || func.span != Span::default() {
            return None;
        }
        let Value::Str(tag) = self.settle(tag) else {
            return None;
        };
        self.index_for(&tag)
    }

    fn index_for(&mut self, tag: &Text) -> Option<Value> {
        let index = |index: usize| Some(Value::Num((index as i64).into()));
        match tag.kind() {
            Kind::Either(when, a, b, _) => {
                let (a, b) = (self.index_for(a)?, self.index_for(b)?);
                Some(self.join(when, a, b))
            }
            Kind::Const(tag) => index(self.speech().language(tag)),
            Kind::Joined(parts) => {
                let speech = self.speech();
                let start = parts.first()?.as_const()?.strip_suffix('-')?;
                let base = speech.bases.iter().find(|base| base.base == start)?;
                let mut result = index(base.usual)?;
                for (other, _) in &base.regions {
                    let why = self.g.cx.note("which region somebody is in");
                    let is_there = self.g.cx.loose_truth(why);
                    result = self.join(&is_there, index(*other)?, result);
                }
                Some(result)
            }
            _ => None,
        }
    }

    /// What a function gives if only the language isn't known, which is one of a few.
    fn in_each_language(&mut self, name: &str, args: &[Value], ret: TyId) -> Option<Value> {
        let (Value::Str(tag), others) = args.split_last()? else {
            return None;
        };
        let with = |m: &mut Self, tag: &Text| {
            let mut args = others.to_vec();
            args.push(Value::Str(tag.clone()));
            m.on_locale(name, &args, ret)
        };
        match tag.kind() {
            Kind::Either(when, a, b, _) => {
                let [a, b] = [a, b].map(|tag| with(self, tag));
                if a.is_none() && b.is_none() {
                    return None;
                }
                let [a, b] = [a, b].map(|value| {
                    value.unwrap_or_else(|| self.any(&format!("what `{name}` gives"), ret))
                });
                Some(self.join(when, a, b))
            }
            // No region changes where lines begin.
            Kind::Joined(parts) if name == "locale_right_to_left" => {
                let start = parts.first()?.as_const()?.strip_suffix('-')?;
                with(self, &Text::constant(start))
            }
            _ => None,
        }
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
