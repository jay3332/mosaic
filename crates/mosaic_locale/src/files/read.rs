//! What a file with translations says.

use std::collections::HashMap;

use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, FileId, FixStatus, Span};
use mosaic_package::toml::{self, Kind, Table, Value, quote};
use mosaic_package::toml_places::{Form as Written, form};

use super::edit::is_name;
use super::message::{Hole, Message, Part};
use super::plural::{self, Example, Needed};
use super::texts::{Shown, Texts, Used};
use super::{FILE, FORM, HOLE, MARK, listed};
use crate::{Form, data};

/// A file with the translations of one language.
#[derive(Clone, Debug)]
pub struct File {
    /// The language, by the name of the file: `de`, `de-AT`.
    pub tag: String,
    /// Where its text is.
    pub file: FileId,
    /// The translations, in the order of the file.
    entries: Vec<Entry>,
    /// The entries of each text.
    places: HashMap<Message, Vec<usize>>,
    /// The texts whose translation has a mistake, with their scopes. They aren't among the entries, but they aren't missing either.
    wrong: Vec<(Option<String>, Message)>,
}

/// A text with its translation.
#[derive(Clone, Debug)]
pub struct Entry {
    /// `[DoorStatus]`: the component, function, type, service or constant in which it counts. `None` is everywhere.
    pub scope: Option<String>,
    /// The text as it is in the program.
    pub text: Message,
    /// The translation.
    pub said: Said,
    /// Where the text is.
    pub key: Span,
    /// Where the translation is.
    pub value: Span,
    /// Everything in it that can have holes, with its place.
    pub(super) written: Vec<(Span, Message)>,
}

/// A translation, or a part of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// `""`: there is none yet.
    Nothing,
    /// A text with holes of the program's text.
    Text(Message),
    /// One of several.
    Forms(Forms),
}

/// Translations of which something chooses one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forms {
    /// `{ "$count" = { … } }`: the number that chooses. `None` is what the program gives with `by`, or the only number.
    pub by: Option<Hole>,
    /// The forms, in the order of the file.
    pub cases: Vec<(Case, Said)>,
}

/// When a form is taken.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Case {
    /// For exactly this number, before all others.
    Exactly(u64),
    /// For numbers with this form in the language.
    Form(Form),
    /// For this case of what is given with `by`: `female`, `true`, and `other` for all that aren't there.
    Named(String),
}

impl Case {
    /// As it is in a file.
    pub fn name(&self) -> String {
        match self {
            Case::Exactly(number) => number.to_string(),
            Case::Form(form) => form.name().to_owned(),
            Case::Named(name) => name.clone(),
        }
    }
}

impl Said {
    /// Whether nothing of it is missing.
    pub fn is_done(&self) -> bool {
        match self {
            Said::Nothing => false,
            Said::Text(_) => true,
            Said::Forms(forms) => {
                !forms.cases.is_empty() && forms.cases.iter().all(|(_, said)| said.is_done())
            }
        }
    }
}

impl File {
    /// Reads a file. `tag` is its name without `.toml`. What has a mistake is left out, and everything else is there.
    ///
    /// The texts of the program tell which holes are numbers, and what `by` gives. Of an entry that isn't among them, only what can be
    /// known without the program is checked.
    pub fn read(tag: &str, file: FileId, text: &str, texts: &Texts) -> (File, Vec<Diagnostic>) {
        let (table, problems) = toml::read(file, text);
        let mut reader = Reader {
            tag,
            text,
            texts,
            needed: Vec::new(),
            problems,
            read: File {
                tag: tag.to_owned(),
                file,
                entries: Vec::new(),
                places: HashMap::new(),
                wrong: Vec::new(),
            },
            written: Vec::new(),
        };
        reader.scope(&table, None);
        (reader.read, reader.problems)
    }

    /// The translations, in the order of the file.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entry of a text in exactly this scope.
    pub fn entry(&self, scope: Option<&str>, text: &Message) -> Option<&Entry> {
        let places = self.places.get(text)?;
        let mut entries = places.iter().map(|i| &self.entries[*i]);
        entries.find(|entry| entry.scope.as_deref() == scope)
    }

    /// Whether there is a translation for a place in the program that has a mistake, which is told already.
    pub(super) fn is_wrong(&self, used: &Used) -> bool {
        let is_here = |scope: &Option<String>| scope.is_none() || *scope == used.scope;
        let mut wrong = self.wrong.iter();
        wrong.any(|(scope, text)| *text == used.text && is_here(scope))
    }

    /// The translation for a place in the program, if there is one that is finished and fits. One for its scope comes first.
    pub fn translation(&self, used: &Used) -> Option<&Entry> {
        let fits = |entry: &&Entry| entry.said.is_done() && used.fits(&entry.said);
        let in_scope = || self.entry(Some(used.scope.as_deref()?), &used.text);
        in_scope()
            .filter(fits)
            .or_else(|| self.entry(None, &used.text).filter(fits))
    }
}

struct Reader<'a> {
    tag: &'a str,
    text: &'a str,
    texts: &'a Texts,
    /// The forms for numbers, by how they are shown.
    needed: Vec<(Shown, Vec<Needed>)>,
    problems: Vec<Diagnostic>,
    read: File,
    /// Of the entry that is read now.
    written: Vec<(Span, Message)>,
}

/// What a translation is checked with.
#[derive(Clone)]
struct Around<'a> {
    /// The text of the program.
    text: &'a Message,
    /// The same with what the checker knows about it.
    used: Option<&'a Used>,
    /// Whether forms for `by` are further out.
    is_by_done: bool,
    /// Numbers that have forms further out.
    numbers: Vec<Hole>,
    /// A hole that may be left out, because the form is for only one number: "One file".
    said: Option<Hole>,
    /// The same if nobody can know here which hole that is.
    one_is_said: bool,
    /// Why another number still has to be there: "in Russian, `one` is for 1, 21, 31, …".
    also: Option<String>,
}

impl Reader<'_> {
    fn error(&mut self, code: &'static str, at: Span, message: impl Into<String>) {
        self.problems.push(Diagnostic::error(code, at, message));
    }

    fn language(&self) -> &str {
        data::english_name(self.tag).unwrap_or(self.tag)
    }

    fn scope(&mut self, table: &Table, scope: Option<&str>) {
        for entry in &table.entries {
            let is_scope = is_name(&entry.key) && form(self.text, entry) != Written::Inline;
            match &entry.value.kind {
                Kind::Table(inside) if is_scope => {
                    if scope.is_none() {
                        self.scope(inside, Some(&entry.key));
                    } else {
                        self.error(
                            FILE,
                            entry.span,
                            "a header names one component, function, type, service or constant, and nothing in it",
                        );
                    }
                }
                // `[Settings]` and `"Settings" = …` are the same key in TOML, so under the header the text has no name.
                _ => match scope {
                    Some(scope) if entry.key.is_empty() => self.entry(entry, scope, None),
                    _ => self.entry(entry, &entry.key, scope),
                },
            }
        }
    }

    fn entry(&mut self, entry: &toml::Entry, text: &str, scope: Option<&str>) {
        self.written.clear();
        if text.is_empty() {
            self.error(FILE, entry.span, "there is no text to translate here");
            return;
        }
        let Some(text) = self.message(text, entry.span) else {
            return;
        };
        if let Some(before) = self.read.entry(scope, &text) {
            let first = before.key;
            let error = Diagnostic::error(FILE, entry.span, "this text is there twice");
            self.problems.push(error.label(first, "it is here too"));
            return;
        }
        // The same text may be at a place where it has numbers and at one where it has none.
        let says_most = |used: &&Used| (!used.cases.is_empty(), used.numbers.len());
        let used = self.texts.places(scope, &text).max_by_key(says_most);
        let around = Around {
            text: &text,
            used,
            is_by_done: false,
            numbers: Vec::new(),
            said: None,
            one_is_said: false,
            also: None,
        };
        let Some(said) = self.said(&entry.value, &around) else {
            self.read.wrong.push((scope.map(str::to_owned), text));
            return;
        };
        let place = self.read.entries.len();
        self.read
            .places
            .entry(text.clone())
            .or_default()
            .push(place);
        self.read.entries.push(Entry {
            scope: scope.map(str::to_owned),
            text,
            said,
            key: entry.span,
            value: entry.value.span,
            written: std::mem::take(&mut self.written),
        });
    }

    fn message(&mut self, text: &str, at: Span) -> Option<Message> {
        let Ok(message) = Message::read(text) else {
            let error = "a `${` needs a `}`. One that is only text is written `\\\\${`";
            self.error(HOLE, at, error);
            return None;
        };
        self.written.push((at, message.clone()));
        Some(message)
    }

    fn said(&mut self, value: &Value, around: &Around) -> Option<Said> {
        match &value.kind {
            Kind::Str(text) if text.is_empty() => Some(Said::Nothing),
            Kind::Str(text) => {
                let message = self.message(text, value.span)?;
                let are_right = self.holes(&message, value.span, around);
                let are_closed = self.marks(&message, value.span, around.text);
                (are_right && are_closed).then_some(Said::Text(message))
            }
            Kind::Table(table) if table.entries.is_empty() => Some(Said::Nothing),
            Kind::Table(table) => self.forms(table, value.span, around).map(Said::Forms),
            _ => {
                let what = value.describe();
                let message =
                    format!("a translation is a string or a table of forms, and this is {what}");
                self.error(FILE, value.span, message);
                None
            }
        }
    }

    fn forms(&mut self, table: &Table, at: Span, around: &Around) -> Option<Forms> {
        let hole = |entry: &toml::Entry| Message::read(&entry.key).ok()?.as_hole().cloned();
        let named = table.entries.iter().find_map(|e| Some((e, hole(e)?)));
        let Some((entry, by)) = named else {
            let cases = self.cases(table, at, None, around)?;
            return Some(Forms { by: None, cases });
        };
        if table.entries.len() > 1 {
            let message = format!(
                "`{by}` with its forms stands alone. What else has forms goes into each of them"
            );
            self.error(FORM, entry.span, message);
            return None;
        }
        if !around.text.holes().any(|hole| *hole == by) {
            self.unknown_hole(&by, entry.span, None, around.text);
            return None;
        }
        let known = around.used;
        if known.is_some_and(|used| used.shown(&by).is_none()) {
            self.error(
                FORM,
                entry.span,
                format!("`{by}` isn't a whole number, so it has no forms"),
            );
            return None;
        }
        if around.numbers.contains(&by) {
            self.error(
                FORM,
                entry.span,
                format!("`{by}` has forms further out already"),
            );
            return None;
        }
        let Kind::Table(inside) = &entry.value.kind else {
            let message =
                format!("`{by}` needs forms: `{{ \"{by}\" = {{ one = \"…\", other = \"…\" }} }}`");
            self.error(FORM, entry.value.span, message);
            return None;
        };
        self.written
            .push((entry.span, Message::new([Part::Hole(by.clone())])));
        let cases = self.cases(inside, entry.value.span, Some(&by), around)?;
        Some(Forms {
            by: Some(by),
            cases,
        })
    }

    /// The forms of a table: those of a number, or those for `by`.
    fn cases(
        &mut self,
        table: &Table,
        at: Span,
        by: Option<&Hole>,
        around: &Around,
    ) -> Option<Vec<(Case, Said)>> {
        let is_plain =
            |entry: &toml::Entry| number(&entry.key).is_some() || Form::named(&entry.key).is_some();
        let is_by = match around.used {
            _ if by.is_some() || around.is_by_done => false,
            Some(used) => !used.cases.is_empty(),
            // No number has forms with other names.
            None => !table.entries.iter().all(is_plain),
        };
        if is_by {
            return self.cases_of_by(table, at, around);
        }
        let by = match by {
            Some(by) => Some(by.clone()),
            None => self.only_number(at, around)?,
        };
        self.cases_of_number(table, at, by, around)
    }

    /// The number that has forms where none is named. If the program isn't known there may be none in the answer.
    fn only_number(&mut self, at: Span, around: &Around) -> Option<Option<Hole>> {
        let holes: Vec<&Hole> = match around.used {
            Some(used) => used.numbers.iter().map(|number| &number.hole).collect(),
            None => around.text.holes().collect(),
        };
        let left = |hole: &&&Hole| !around.numbers.contains(hole);
        let holes: Vec<&Hole> = holes.iter().filter(left).copied().collect();
        match (holes.as_slice(), around.used) {
            ([only], _) => Some(Some((*only).clone())),
            ([], _) => {
                let error =
                    Diagnostic::error(FORM, at, "this text has no number that could have forms");
                let note = "forms can also belong to what the program gives with `.by(…)`";
                self.problems.push(error.note(note));
                None
            }
            (_, None) => Some(None),
            ([first, ..], _) => {
                let names = listed(holes.iter().map(|hole| format!("`{hole}`")), "and");
                let error = Diagnostic::error(
                    FORM,
                    at,
                    format!("{names} are numbers, so one has to be named"),
                );
                let note = format!("`{{ \"{first}\" = {{ one = \"…\", other = \"…\" }} }}`");
                self.problems.push(error.note(note));
                None
            }
        }
    }

    fn cases_of_by(
        &mut self,
        table: &Table,
        at: Span,
        around: &Around,
    ) -> Option<Vec<(Case, Said)>> {
        let known: &[String] = around.used.map_or(&[], |used| &used.cases);
        let around = Around {
            is_by_done: true,
            ..around.clone()
        };
        let mut cases = Vec::new();
        let mut are_right = true;
        for entry in &table.entries {
            let key = &entry.key;
            if !known.is_empty() && !known.contains(key) && key != "other" {
                are_right = false;
                let names = listed(known.iter().map(|name| format!("`{name}`")), "and");
                let error = Diagnostic::error(
                    FORM,
                    entry.span,
                    format!("the program gives no `{key}` with `by`"),
                );
                self.problems
                    .push(match closest(key, known.iter().map(String::as_str)) {
                        Some(near) => error.fix(
                            FixStatus::Likely,
                            format!("write `{near}`"),
                            entry.span,
                            near,
                        ),
                        None => error.note(format!("it gives {names}")),
                    });
                continue;
            }
            match self.said(&entry.value, &around) {
                Some(said) => cases.push((Case::Named(key.clone()), said)),
                None => are_right = false,
            }
        }
        if !are_right {
            return None;
        }
        let has = |name: &str| cases.iter().any(|(case, _)| case.name() == name);
        let missing = known.iter().filter(|name| !has(name));
        let missing = listed(missing.map(|name| format!("`{name}`")), "and");
        if !missing.is_empty() && !has("other") {
            let error = Diagnostic::error(FORM, at, format!("there is no form for {missing}"));
            self.problems
                .push(error.note("`other` is for all that aren't there"));
        }
        Some(cases)
    }

    fn cases_of_number(
        &mut self,
        table: &Table,
        at: Span,
        by: Option<Hole>,
        around: &Around,
    ) -> Option<Vec<(Case, Said)>> {
        let shown = by.as_ref().zip(around.used);
        let shown = shown.and_then(|(by, used)| used.shown(by));
        // Of a text that the program doesn't have, that isn't known.
        let needed = self.needed(shown.unwrap_or(Shown::Whole));
        let mut cases = Vec::new();
        let mut are_right = true;
        for entry in &table.entries {
            let case = match (number(&entry.key), Form::named(&entry.key)) {
                (Some(number), _) => Case::Exactly(number),
                (_, Some(form)) if self.is_form(form, entry.span) => Case::Form(form),
                (_, Some(_)) => {
                    are_right = false;
                    continue;
                }
                _ => {
                    are_right = false;
                    self.unknown_form(&entry.key, entry.span);
                    continue;
                }
            };
            let around = self.around_case(&case, by.as_ref(), &needed, around);
            match self.said(&entry.value, &around) {
                Some(said) => cases.push((case, said)),
                None => are_right = false,
            }
        }
        if !are_right {
            return None;
        }
        self.missing_forms(&cases, &needed, at);
        Some(cases)
    }

    /// The forms that the language has for numbers that are shown like this.
    fn needed(&mut self, shown: Shown) -> Vec<Needed> {
        if let Some((_, needed)) = self.needed.iter().find(|(known, _)| *known == shown) {
            return needed.clone();
        }
        let needed = plural::needed(self.tag, shown);
        self.needed.push((shown, needed.clone()));
        needed
    }

    /// What counts in a form of a number.
    fn around_case<'a>(
        &self,
        case: &Case,
        by: Option<&Hole>,
        needed: &[Needed],
        around: &Around<'a>,
    ) -> Around<'a> {
        let mut around = around.clone();
        around.numbers.extend(by.cloned());
        let needed = needed.iter().find(|n| Case::Form(n.form) == *case);
        if matches!(case, Case::Exactly(_)) || needed.is_some_and(Needed::is_for_one) {
            around.said = by.cloned();
            around.one_is_said = by.is_none();
        } else if let (Some(needed), Case::Form(Form::Zero | Form::One | Form::Two)) =
            (needed, case)
        {
            // Whoever knows only English doesn't expect that.
            around.also = Some(format!(
                "in {}, `{}` is for {}",
                self.language(),
                case.name(),
                needed.examples(),
            ));
        }
        around
    }

    fn known_forms(&self) -> String {
        let forms = plural::all(self.tag);
        listed(forms.iter().map(|form| format!("`{}`", form.name())), "and")
    }

    fn unknown_form(&mut self, key: &str, at: Span) {
        let error = Diagnostic::error(FORM, at, format!("a number has no form `{key}`"));
        let known = plural::all(self.tag);
        self.problems
            .push(match closest(key, known.iter().map(|form| form.name())) {
                Some(near) => error.fix(FixStatus::Likely, format!("write `{near}`"), at, near),
                None => error.note(format!(
                    "in {}, it has {}, and exact numbers such as `0`",
                    self.language(),
                    self.known_forms()
                )),
            });
    }

    /// Whether the language has a form for numbers.
    fn is_form(&mut self, form: Form, at: Span) -> bool {
        let known = plural::all(self.tag);
        if known.contains(&form) {
            return true;
        }
        let language = self.language();
        let message = format!("{language} has no form `{}` for numbers", form.name());
        let error = Diagnostic::error(FORM, at, message);
        self.problems.push(if known.len() == 1 {
            error.note(format!(
                "a text in {language} is the same for all numbers, so it needs no forms"
            ))
        } else {
            error.note(format!("it has {}", self.known_forms()))
        });
        false
    }

    /// Reports numbers for which nothing is said.
    fn missing_forms(&mut self, cases: &[(Case, Said)], needed: &[Needed], at: Span) {
        let has = |case: Case| cases.iter().any(|(c, _)| *c == case);
        // One that has three numbers here has many more.
        let all_are_exact = |needed: &Needed| {
            let is_exact = |n: &Example| n.value.is_some_and(|n| has(Case::Exactly(n)));
            needed.numbers.len() < 3 && needed.numbers.iter().all(is_exact)
        };
        let lacking: Vec<&Needed> = needed
            .iter()
            .filter(|needed| !has(Case::Form(needed.form)) && !all_are_exact(needed))
            .collect();
        let Some(first) = lacking.first() else {
            return;
        };
        let message = format!(
            "{} needs the form `{}`, for {}",
            self.language(),
            first.form.name(),
            first.examples(),
        );
        let mut error = Diagnostic::error(FORM, at, message);
        for needed in &lacking[1..] {
            error = error.note(format!(
                "and `{}`, for {}",
                needed.form.name(),
                needed.examples()
            ));
        }
        self.problems.push(error);
    }

    /// Whether a translation has only holes of the text. Those that it leaves out are a warning.
    fn holes(&mut self, said: &Message, at: Span, around: &Around) -> bool {
        let is_known = |hole: &Hole| around.text.holes().any(|known| known == hole);
        let unknown: Vec<&Hole> = said.holes().filter(|hole| !is_known(hole)).collect();
        for hole in &unknown {
            self.unknown_hole(hole, at, Some(said), around.text);
        }
        if !unknown.is_empty() {
            return false;
        }
        let mut missing: Vec<&Hole> = Vec::new();
        for hole in around.text.holes() {
            let is_there = said.holes().any(|there| there == hole) || missing.contains(&hole);
            if !is_there && around.said.as_ref() != Some(hole) {
                missing.push(hole);
            }
        }
        if missing.is_empty() || (around.one_is_said && missing.len() == 1) {
            return true;
        }
        let names = listed(missing.iter().map(|hole| format!("`{hole}`")), "and");
        let warning = Diagnostic::warning(HOLE, at, format!("this translation leaves out {names}"));
        let is_number = missing.iter().any(|hole| around.numbers.contains(hole));
        self.problems.push(match &around.also {
            Some(also) if is_number => warning.note(also.clone()),
            _ => warning,
        });
        true
    }

    /// `said` is the text that has the hole, if it isn't the name of a number with forms.
    fn unknown_hole(&mut self, hole: &Hole, at: Span, said: Option<&Message>, text: &Message) {
        let error = Diagnostic::error(HOLE, at, format!("the text has no `{hole}`"));
        let known: Vec<&Hole> = text.holes().collect();
        // In languages without spaces, the next word becomes a part of the name.
        let begins = |name: &&Hole| name.is_name() && hole.code().starts_with(name.code());
        let longest = known
            .iter()
            .copied()
            .filter(begins)
            .max_by_key(|name| name.code().len());
        if let (Some(name), Some(said)) = (longest, said) {
            let rest = &hole.code()[name.code().len()..];
            let status = if rest.starts_with(|c: char| c.is_ascii()) {
                FixStatus::Likely
            } else {
                FixStatus::Certain
            };
            let parts = said.parts().iter().flat_map(|part| match part {
                Part::Hole(h) if h == hole => {
                    vec![Part::Hole(name.clone()), Part::Text(rest.to_owned())]
                }
                part => vec![part.clone()],
            });
            let new = quote(&Message::new(parts).to_string());
            let title = format!("write `${{{}}}{rest}`", name.code());
            self.problems.push(error.fix(status, title, at, new));
            return;
        }
        let near = match known.as_slice() {
            [only] => Some(*only),
            _ => {
                let near = closest(hole.code(), known.iter().map(|hole| hole.code()));
                known.iter().find(|hole| Some(hole.code()) == near).copied()
            }
        };
        self.problems.push(match near {
            Some(near) => {
                let new = match said {
                    Some(said) => {
                        said.with_holes(|h| if h == hole { near.clone() } else { h.clone() })
                    }
                    None => Message::new([Part::Hole(near.clone())]),
                };
                let title = format!("use `{near}`");
                error.fix(FixStatus::Likely, title, at, quote(&new.to_string()))
            }
            None if known.is_empty() => {
                error.note("it has no holes, so a translation can't have any")
            }
            None => {
                let names = listed(known.iter().map(|hole| format!("`{hole}`")), "and");
                error.note(format!("it has {names}"))
            }
        });
    }

    /// Whether the marks of a translation are those of the text, each closed after what was opened in it.
    fn marks(&mut self, said: &Message, at: Span, text: &Message) -> bool {
        let opened = |part: &Part| match part {
            Part::Open(n) => Some(*n),
            _ => None,
        };
        let known: Vec<u32> = text.parts().iter().filter_map(opened).collect();
        let mut open: Vec<u32> = Vec::new();
        let mut seen: Vec<u32> = Vec::new();
        for part in said.parts() {
            let wrong = match part {
                Part::Open(n) if !known.contains(n) => format!("the text has no `<{n}>`"),
                Part::Open(n) if seen.contains(n) => format!("`<{n}>` is there twice"),
                Part::Open(n) if let Some(last) = open.last() => {
                    format!("`<{n}>` stands inside of `<{last}>`, and a part has one style")
                }
                Part::Open(n) => {
                    open.push(*n);
                    seen.push(*n);
                    continue;
                }
                Part::Close(n) => match open.pop() {
                    Some(last) if last == *n => continue,
                    Some(last) => format!("`<{last}>` has to be closed before `</{n}>`"),
                    None => format!("`</{n}>` closes nothing"),
                },
                _ => continue,
            };
            self.error(MARK, at, wrong);
            return false;
        }
        if let Some(n) = open.last() {
            self.error(
                MARK,
                at,
                format!("`<{n}>` isn't closed: `</{n}>` is missing"),
            );
            return false;
        }
        let missing = known.iter().filter(|n| !seen.contains(n));
        let missing = listed(missing.map(|n| format!("`<{n}>`")), "and");
        if !missing.is_empty() {
            let message = format!("this translation leaves out {missing}");
            self.problems.push(Diagnostic::warning(MARK, at, message));
        }
        true
    }
}

/// The number of a form such as `0`.
fn number(key: &str) -> Option<u64> {
    let is_number = !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit());
    is_number.then(|| key.parse().ok()).flatten()
}
