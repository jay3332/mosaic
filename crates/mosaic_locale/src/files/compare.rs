//! What a language has of the texts of a program, and what is wrong with that.

use std::cmp::{Ordering, Reverse};
use std::collections::{HashMap, HashSet};

use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, Edit, FixStatus, Span};
use mosaic_package::toml::quote;

use super::message::{Hole, Message, Part};
use super::read::{Case, Entry, File, Forms, Said};
use super::texts::{Shown, Texts, Used};
use super::{FILE, FORM, MISSING, UNKNOWN, UNUSED, listed, plural};
use crate::data;

/// How many places a message shows.
const PLACES: usize = 4;

/// How far a language has the texts of a program.
#[derive(Clone, Debug)]
pub struct State<'a> {
    /// The texts that need a translation.
    pub texts: usize,
    /// Those of them that have none, with the places that lack it.
    pub missing: Vec<Vec<&'a Used>>,
    /// Entries whose text isn't in the program.
    pub unused: Vec<Unused<'a>>,
}

/// An entry whose text isn't in the program, or not in the component for which it is.
#[derive(Clone, Debug)]
pub struct Unused<'a> {
    /// The entry.
    pub entry: &'a Entry,
    /// What it was before the program changed, probably.
    pub near: Option<Near<'a>>,
}

/// A text without a translation that is nearly the same as one that isn't used.
#[derive(Clone, Debug)]
pub struct Near<'a> {
    /// The text.
    pub used: &'a Used,
    /// The names of its holes, old and new, if nothing else is different.
    pub renamed: Option<Vec<(&'a Hole, &'a Hole)>>,
}

/// The files that a language takes translations from: its own, and for `de-AT` also that of `de`.
fn chain<'a>(file: &'a File, files: &'a [File]) -> Vec<&'a File> {
    let tags: Vec<&str> = files.iter().map(|file| file.tag.as_str()).collect();
    let mut chain = vec![file];
    while let Some(above) = data::above(&chain[chain.len() - 1].tag, &tags)
        && let Some(above) = files.iter().find(|file| file.tag == above)
        && chain.len() < files.len()
    {
        chain.push(above);
    }
    chain
}

/// The translation that a place in the program gets in a language, from its file or from those that stand above it. Nothing if the text of
/// the program is shown.
pub fn translation<'a>(files: &'a [File], tag: &str, used: &Used) -> Option<&'a Said> {
    said(&files_for(files, tag), used)
}

/// The files that a language takes translations from, the nearest first. It needs none of its own: a library may have only `de.toml`, and
/// the program speaks `de-AT`.
pub fn files_for<'a>(files: &'a [File], tag: &str) -> Vec<&'a File> {
    let plain = data::plain(tag);
    let own = files.iter().find(|file| data::plain(&file.tag) == plain);
    let near = || {
        let tags: Vec<&str> = files.iter().map(|file| file.tag.as_str()).collect();
        let near = data::above(tag, &tags)?;
        files.iter().find(|file| file.tag == near)
    };
    own.or_else(near)
        .map_or_else(Vec::new, |file| chain(file, files))
}

/// The first translation for a place in the program that one of [`files_for`] a language has.
pub fn said<'a>(files: &[&'a File], used: &Used) -> Option<&'a Said> {
    let mut found = files.iter().filter_map(|file| file.translation(used));
    found.next().map(|entry| &entry.said)
}

/// Compares a file with the texts of a program. `files` are all of them, because `de-AT` has only what differs from `de`.
pub fn compare<'a>(texts: &'a Texts, file: &'a File, files: &'a [File]) -> State<'a> {
    let chain = chain(file, files);
    let to_translate = texts.to_translate();
    let count = to_translate.len();
    let mut missing: Vec<Vec<&Used>> = Vec::new();
    for places in to_translate {
        let has_none = |used: &&Used| {
            let mut files = chain.iter();
            files.all(|file| file.translation(used).is_none() && !file.is_wrong(used))
        };
        let lacking: Vec<&Used> = places.into_iter().filter(has_none).collect();
        if !lacking.is_empty() {
            missing.push(lacking);
        }
    }

    let is_used = |entry: &&Entry| {
        let mut places = texts.places(entry.scope.as_deref(), &entry.text);
        places.next().is_some()
    };
    let unused: Vec<&Entry> = file
        .entries()
        .iter()
        .filter(|entry| !is_used(entry))
        .collect();
    // Only what is nearly the same as something missing can have been that before.
    let mut words = Words::default();
    let mut left: Vec<Left> = Vec::new();
    if !unused.is_empty() {
        left.extend(missing.iter().flatten().map(|used| {
            let text = used.text.to_string();
            let words = words.of(&text);
            Left { used, text, words }
        }));
    }
    let unused = unused.into_iter().map(|entry| {
        let near = near(entry, &left, &mut words);
        if let Some(near) = &near {
            left.retain(|l| l.used.text != near.used.text || l.used.scope != near.used.scope);
        }
        Unused { entry, near }
    });
    let unused = unused.collect();
    State {
        texts: count,
        missing,
        unused,
    }
}

/// A text without a translation.
struct Left<'a> {
    used: &'a Used,
    text: String,
    words: Vec<u32>,
}

/// Numbers for words, because thousands of texts may be compared with thousands of others.
#[derive(Default)]
struct Words(HashMap<String, u32>);

impl Words {
    /// The words of a text, sorted.
    fn of(&mut self, text: &str) -> Vec<u32> {
        let words = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty());
        let mut numbers: Vec<u32> = words
            .map(|word| {
                let next = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
                *self.0.entry(word.to_lowercase()).or_insert(next)
            })
            .collect();
        numbers.sort_unstable();
        numbers
    }
}

/// How many of the words of two texts are in both, of 1000.
fn shared(a: &[u32], b: &[u32]) -> usize {
    let (mut i, mut j, mut count) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => (i, j, count) = (i + 1, j + 1, count + 1),
        }
    }
    2000 * count / (a.len() + b.len()).max(1)
}

fn near<'a>(entry: &'a Entry, left: &[Left<'a>], words: &mut Words) -> Option<Near<'a>> {
    let of = |left: &Left<'a>| Near {
        used: left.used,
        renamed: None,
    };
    // The component has another name now.
    if let Some(same) = left.iter().find(|left| left.used.text == entry.text) {
        return Some(of(same));
    }
    let in_scope = |left: &&Left| entry.scope.is_none() || entry.scope == left.used.scope;
    for left in left.iter().filter(in_scope) {
        if let Some(names) = renamed(&entry.text, &left.used.text) {
            return Some(Near {
                used: left.used,
                renamed: Some(names),
            });
        }
    }
    // A third of the words may be new. In a short text, some letters.
    let text = entry.text.to_string();
    let own = words.of(&text);
    let best = left
        .iter()
        .filter(in_scope)
        .map(|left| (shared(&own, &left.words), left))
        .filter(|(share, _)| *share >= 667)
        // The first one of several.
        .min_by_key(|(share, _)| Reverse(*share));
    if let Some((_, left)) = best {
        return Some(of(left));
    }
    let is_short = |words: &[u32]| words.len() < 3;
    let short = || {
        left.iter()
            .filter(in_scope)
            .filter(|left| is_short(&own) && is_short(&left.words))
    };
    let near = closest(&text, short().map(|left| left.text.as_str()))?;
    short().find(|left| left.text == near).map(of)
}

/// The old and new names of holes, if nothing else is different.
fn renamed<'a>(old: &'a Message, new: &'a Message) -> Option<Vec<(&'a Hole, &'a Hole)>> {
    if old.parts().len() != new.parts().len() {
        return None;
    }
    let mut names: Vec<(&Hole, &Hole)> = Vec::new();
    for parts in old.parts().iter().zip(new.parts()) {
        match parts {
            (Part::Hole(old), Part::Hole(new)) => match names.iter().find(|(name, _)| *name == old)
            {
                Some((_, known)) if *known != new => return None,
                Some(_) => {}
                None => names.push((old, new)),
            },
            (old, new) if old != new => return None,
            _ => {}
        }
    }
    // Two holes that are one now are more than a new name.
    let is_twice =
        |(i, (_, new)): (usize, &(&Hole, &Hole))| names[..i].iter().any(|(_, n)| n == new);
    if names.iter().enumerate().any(is_twice) {
        return None;
    }
    names.retain(|(old, new)| old != new);
    // Something has to be left of the text.
    (!names.is_empty() && old.has_letters()).then_some(names)
}

/// What is wrong with a tag such as `de-AT`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagProblem {
    /// What is wrong.
    pub message: String,
    /// What to write instead: the tag, and what language that is.
    pub better: Option<(String, &'static str)>,
}

impl TagProblem {
    /// The message of the checker. Whoever can change the tag adds a fix.
    pub fn diagnostic(&self, at: Span) -> Diagnostic {
        let error = Diagnostic::error(UNKNOWN, at, &self.message);
        match &self.better {
            Some((tag, name)) => error.note(format!("{name} is `{tag}`")),
            None => error,
        }
    }
}

/// Looks whether a tag is that of a language, and written as it should be.
pub fn tag_problem(tag: &str) -> Option<TagProblem> {
    let parts: Vec<&str> = tag.split(['-', '_']).collect();
    let better = |tag: String| {
        let name = data::english_name(&tag)?;
        Some((tag, name))
    };
    let Some(language) = data::language_of(&parts.join("-")) else {
        return Some(TagProblem {
            message: format!("`{tag}` isn't a language"),
            better: meant(&parts.join("-").to_lowercase()).and_then(|tag| better(tag.to_owned())),
        });
    };
    let region = parts[1..].iter().find(|part| matches!(part.len(), 2 | 3));
    let region = region.map(|part| part.to_uppercase());
    if let Some(region) = region.filter(|region| !data::is_region(region)) {
        return Some(TagProblem {
            message: format!("`{region}` isn't a region"),
            better: (region == "UK")
                .then(|| better(format!("{language}-GB")))
                .flatten(),
        });
    }
    let well = parts.iter().enumerate().map(|(i, part)| match part.len() {
        _ if i == 0 => part.to_lowercase(),
        4 => part[..1].to_uppercase() + &part[1..].to_lowercase(),
        2 | 3 => part.to_uppercase(),
        _ => (*part).to_owned(),
    });
    let well = well.collect::<Vec<_>>().join("-");
    (well != tag).then(|| TagProblem {
        message: format!("the tag of this language isn't written `{tag}`"),
        better: better(well),
    })
}

/// The language that somebody means with a word in lower case: `german`, `deutsch`, or `gr`, which is Greece.
fn meant(word: &str) -> Option<&'static str> {
    let is = |name: Option<&str>| name.is_some_and(|name| name.to_lowercase() == word);
    let named = data::languages().find(|tag| is(data::english_name(tag)) || is(data::name(tag)));
    let spoken = || data::language_of_region(&word.to_uppercase());
    let near = || {
        let names: Vec<(String, &str)> = data::languages()
            .filter_map(|tag| Some((data::english_name(tag)?.to_lowercase(), tag)))
            .collect();
        let near = closest(word, names.iter().map(|(name, _)| name.as_str()))?;
        names
            .iter()
            .find(|(name, _)| name == near)
            .map(|(_, tag)| *tag)
    };
    named
        .or_else(spoken)
        .or_else(|| near().filter(|_| word.len() > 3))
}

/// What is wrong with the names of files: languages that nobody knows, and those that are there twice.
pub fn names(files: &[File]) -> Vec<Diagnostic> {
    let mut problems = Vec::new();
    let mut seen: HashMap<Option<String>, &File> = HashMap::new();
    for file in files {
        let start = Span::new(file.file, 0, 0);
        if let Some(problem) = tag_problem(&file.tag) {
            problems.push(problem.diagnostic(start));
        } else if let Some(first) = seen.insert(data::plain(&file.tag), file) {
            let message = format!("`{}` and `{}` are the same language", first.tag, file.tag);
            problems.push(Diagnostic::error(FILE, start, message));
        }
    }
    problems
}

/// What is missing in the languages of a program, and what they have without using it. [`File::read`] finds the mistakes in each file, and
/// [`names`] those in their names. `own` is the language in which the program is written.
pub fn problems(texts: &Texts, files: &[File], own: &str) -> Vec<Diagnostic> {
    let mut problems = Vec::new();
    let mut seen = HashSet::new();
    for file in files {
        if tag_problem(&file.tag).is_some() || !seen.insert(data::plain(&file.tag)) {
            continue;
        }
        let state = compare(texts, file, files);
        let is_own = data::language_of(&file.tag) == data::language_of(own);
        // What `de` lacks isn't said again for `de-AT`.
        if !is_own && chain(file, files).len() == 1 && !state.missing.is_empty() {
            problems.push(missing(&state, &file.tag));
        }
        let mut renamed = HashSet::new();
        for unused in &state.unused {
            problems.push(unused_problem(unused, texts, file, &mut renamed));
        }
    }
    different_forms(texts, files, &mut problems);
    problems
}

fn missing(state: &State, tag: &str) -> Diagnostic {
    let (count, all) = (state.missing.len(), state.texts);
    let are = if count == 1 { "isn't" } else { "aren't" };
    let texts = if all == 1 { "text" } else { "texts" };
    let language = data::english_name(tag).unwrap_or(tag);
    let first = state.missing[0][0].at;
    let message = format!("{count} of {all} {texts} {are} in {language}");
    let mut warning = Diagnostic::warning(MISSING, first, message);
    for places in state.missing[1..].iter().take(PLACES - 1) {
        warning = warning.label(places[0].at, "this one too");
    }
    warning.note(format!(
        "`mosaic languages {tag}` shows them all, for translating them"
    ))
}

fn unused_problem(
    unused: &Unused,
    texts: &Texts,
    file: &File,
    renamed: &mut HashSet<(Option<String>, Message)>,
) -> Diagnostic {
    let entry = unused.entry;
    let elsewhere = texts.places(None, &entry.text).next();
    let message = match (&entry.scope, elsewhere) {
        (Some(scope), Some(_)) => format!("`{scope}` doesn't have this text"),
        _ => "this text isn't in the program".to_owned(),
    };
    let warning = Diagnostic::warning(UNUSED, entry.key, message);
    let Some(near) = &unused.near else {
        return match elsewhere {
            Some(used) => warning.label(used.at, "it is here"),
            None => warning,
        };
    };
    let Some(names) = &near.renamed else {
        let is_same = near.used.text == entry.text;
        return warning.label(
            near.used.at,
            match (is_same, &near.used.scope) {
                (true, Some(scope)) => format!("it is here, in `{scope}`"),
                (true, None) => "it is here".to_owned(),
                _ => "this one is nearly the same, and has no translation".to_owned(),
            },
        );
    };
    let text = &near.used.text;
    let warning = warning.label(near.used.at, format!("here it is `{text}`"));
    let scope = entry.scope.as_deref();
    if file.entry(scope, text).is_some() || !renamed.insert((entry.scope.clone(), text.clone())) {
        return warning;
    }
    let new = |hole: &Hole| {
        let new = names.iter().find(|(old, _)| *old == hole);
        new.map_or(hole, |(_, new)| *new).clone()
    };
    let edits = entry.written.iter().filter_map(|(at, message)| {
        let changed = message.with_holes(new);
        (changed != *message).then(|| Edit {
            span: *at,
            text: quote(&changed.to_string()),
        })
    });
    let changes = names.iter().map(|(old, new)| format!("`{old}` `{new}`"));
    let title = format!("call {}", listed(changes, "and"));
    warning.fix_edits(FixStatus::Certain, title, edits.collect())
}

/// Reports texts that are the same for all numbers in one language, and in another one not.
fn different_forms(texts: &Texts, files: &[File], problems: &mut Vec<Diagnostic>) {
    /// The language, the number and its exact forms, for each text with forms.
    type WithForms<'a> =
        HashMap<(Option<&'a str>, &'a Message), Vec<(&'a str, &'a Hole, Shown, Vec<u64>)>>;
    let mut with_forms: WithForms = HashMap::new();
    for file in files {
        for entry in file.entries() {
            if let Some((by, shown, exact)) = number_forms(texts, entry) {
                let key = (entry.scope.as_deref(), &entry.text);
                with_forms
                    .entry(key)
                    .or_default()
                    .push((&file.tag, by, shown, exact));
            }
        }
    }
    let mut known: HashMap<(&str, &str, Shown, Vec<u64>), bool> = HashMap::new();
    for file in files {
        for entry in file.entries() {
            let Said::Text(said) = &entry.said else {
                continue;
            };
            let others = with_forms.get(&(entry.scope.as_deref(), &entry.text));
            let other = others
                .into_iter()
                .flatten()
                .find(|(other, by, shown, exact)| {
                    said.holes().any(|hole| hole == *by)
                        && *known
                            .entry((&file.tag, *other, *shown, exact.clone()))
                            .or_insert_with(|| plural::needs_too(&file.tag, other, *shown, exact))
                });
            if let Some((other, by, shown, _)) = other {
                let name = |tag: &'_ str| data::english_name(tag).unwrap_or(tag).to_owned();
                let forms = plural::needed(&file.tag, *shown);
                let forms = listed(forms.iter().map(|n| format!("`{}`", n.form.name())), "and");
                let message = format!(
                    "in {}, `{by}` has forms here, and {} needs them too: {forms}",
                    name(other),
                    name(&file.tag),
                );
                problems.push(Diagnostic::error(FORM, entry.value, message));
            }
        }
    }
}

/// The number that a translation has forms for, how it is shown, and the exact ones of the forms.
fn number_forms<'a>(texts: &'a Texts, entry: &'a Entry) -> Option<(&'a Hole, Shown, Vec<u64>)> {
    let Said::Forms(Forms { by, cases }) = &entry.said else {
        return None;
    };
    let mut places = texts.places(entry.scope.as_deref(), &entry.text);
    let (by, shown) = match by {
        Some(by) => (by, places.find_map(|used| used.shown(by))?),
        None => places.find_map(|used| match used.numbers.as_slice() {
            [only] => Some((&only.hole, only.shown)),
            _ => None,
        })?,
    };
    let mut exact = Vec::new();
    let mut has_forms = false;
    for (case, _) in cases {
        match case {
            Case::Exactly(number) => exact.push(*number),
            Case::Form(_) => has_forms = true,
            Case::Named(_) => return None,
        }
    }
    has_forms.then_some((by, shown, exact))
}
