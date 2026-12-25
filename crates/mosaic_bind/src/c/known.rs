//! What is known about a function besides its types: from its comment, from words and comments in the declaration, and from
//! attributes.
//!
//! All of this is evidence, not proof. [`decide`](super::decide) weighs it.

use std::collections::HashMap;
use std::rc::Rc;

use super::comments::Sources;
use super::lexer::Tokens;
use super::said::{self, Said, Way, sentences};
use super::tree::{Access, Func, Header};

/// A function with all that is known about it.
pub(super) struct Known<'h> {
    pub func: &'h Func<'h>,
    /// The parts of its name: `sqlite3`, `column`, `text`.
    pub words: Vec<String>,
    pub said: Rc<Said>,
    /// Whether the comment is that of a function before, which already shows it.
    pub is_shared: bool,
    pub is_deprecated: bool,
    /// The names of the parameters, in the declaration or else in the comment. Empty if nobody says one.
    pub names: Vec<String>,
    /// What the comment calls them when it shows a call: `sqlite3_txn_state(D,S)`. Empty if it shows none.
    letters: Vec<String>,
    /// What the declaration itself has for each parameter.
    written: Vec<Written>,
    /// Sentences that are about this function and not about another one with the same comment.
    sentences: Vec<Vec<String>>,
    /// Which parameters are `NULL` when a macro of the library calls it:
    /// `#define lua_tonumber(L,i) lua_tonumberx(L,(i),NULL)`.
    nulls: Vec<usize>,
    /// The comment above, if it is the title of several functions and not about one: "basic stack manipulation".
    pub section: Option<Rc<str>>,
}

/// A parameter in the text of the header.
#[derive(Clone, Default, Debug)]
struct Written {
    /// The words, with those that mean nothing to the compiler, such as `_Out_`.
    words: Vec<String>,
    comment: String,
}

/// What happens with something that a function gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Fate {
    /// The caller has to free it, with one of these functions if the comment names any.
    Free(Vec<String>),
    /// It belongs to the library.
    Stay,
    Unsaid,
}

/// Finds out about all functions of a library.
pub(super) fn all<'h>(
    tree: &'h Header<'h>,
    funcs: &[&'h Func<'h>],
    sources: &mut Sources,
) -> Vec<Known<'h>> {
    let mut out: Vec<Known<'h>> = Vec::with_capacity(funcs.len());
    let mut nulls = nulls(tree, funcs);
    // Where the group of functions begins that share a comment, and what it says.
    let mut group = 0;
    for func in funcs {
        let written = sources.lines(tree, func.from, func.to).join("\n");
        let parts = params(&written, func.name);
        let text = sources.of(tree, func.from, func.to);
        // The last comment of `f(Display* /* display */);` is a name.
        let is_name_only = parts.iter().any(|it| it.comment == text.trim());
        let mut said = said::read(if is_name_only { "" } else { text });
        let mut names: Vec<String> = func
            .sig
            .params
            .iter()
            .map(|param| param.name.to_owned())
            .collect();
        if let Some((more, given)) = sources.declaring(tree, func.from.file, func.name) {
            if said.text.is_empty() {
                said = said::read(&more);
            }
            for (name, given) in names
                .iter_mut()
                .zip(given)
                .filter(|(name, _)| name.is_empty())
            {
                *name = given;
            }
        }
        let is_empty = said == Said::default();
        // A function right below another one, without an empty line.
        let is_shared = is_empty
            && out.last().is_some_and(|last: &Known<'_>| {
                last.func.from.file == func.from.file
                    && last.func.to.line < func.from.line
                    && (last.func.to.line + 1..func.from.line)
                        .all(|line| !sources.is_empty(tree, super::lexer::At { line, ..func.from }))
            });
        if !is_shared {
            group = out.len();
        }
        let said = if is_shared {
            Rc::clone(&out[group].said)
        } else {
            Rc::new(said)
        };
        // `Display* /* display */, unsigned long* /* pixels */`, as Xlib writes them.
        for (i, part) in parts.iter().enumerate().take(names.len()) {
            if names[i].is_empty() && is_name(&part.comment) && !names.contains(&part.comment) {
                names[i].clone_from(&part.comment);
            }
        }
        let is_deprecated = func.said.is_deprecated
            || said.is_deprecated
            || (written.split(|c: char| !c.is_alphanumeric() && c != '_'))
                .any(|word| word.contains("DEPRECATED"));
        out.push(Known {
            func,
            words: super::decide::parts(func.name),
            letters: letters(&said.text, func.name, names.len()),
            said,
            is_shared,
            is_deprecated,
            names,
            written: parts,
            sentences: Vec::new(),
            nulls: nulls.remove(func.name).unwrap_or_default(),
            section: None,
        });
    }
    let mut from = 0;
    while from < out.len() {
        let mut to = from + 1;
        while out.get(to).is_some_and(|it| it.is_shared) {
            to += 1;
        }
        let group: Vec<&str> = out[from..to].iter().map(|it| it.func.name).collect();
        let section = sources.section(tree, out[from].func.from);
        let section = section.filter(|text| group.len() >= SECTION && is_section(text, &group));
        let section: Option<Rc<str>> = section.map(Into::into);
        let all: Vec<Vec<String>> = sentences(&out[from].said.text)
            .map(|sentence| {
                sentence
                    .split_whitespace()
                    .map(|word| word.trim_end_matches([',', '.', ';']).to_owned())
                    .collect()
            })
            .collect();
        for it in &mut out[from..to] {
            let name = it.func.name;
            let is_for = |sentence: &&Vec<String>| {
                let mut named = sentence.iter().filter_map(|word| {
                    let called = word.split('(').next().unwrap_or("");
                    group.iter().find(|name| **name == called)
                });
                let first = named.next();
                first.is_none_or(|first| *first == name) || named.any(|other| *other == name)
            };
            it.sentences = all.iter().filter(is_for).cloned().collect();
            it.section.clone_from(&section);
        }
        from = to;
    }
    out
}

/// How many functions a title is for at least. A comment above two can be about the first.
const SECTION: usize = 3;

/// Whether a comment is a title: one line that names none of the functions.
fn is_section(text: &str, names: &[&str]) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '*');
    text.len() < 100
        && !text.contains(". ")
        && !text
            .split(|c| !is_word(c))
            .any(|word| names.contains(&word))
}

/// Which parameters macros give `NULL`, for each function that they call.
fn nulls<'h>(tree: &'h Header<'h>, funcs: &[&'h Func<'h>]) -> HashMap<&'h str, Vec<usize>> {
    let funcs: HashMap<&str, &Func<'_>> = funcs.iter().map(|func| (func.name, *func)).collect();
    let mut out: HashMap<&str, Vec<usize>> = HashMap::new();
    for it in tree
        .macros
        .iter()
        .filter(|it| it.is_function && it.value.contains('0') | it.value.contains("NULL"))
    {
        let read = Tokens::read(it.value);
        let words: Vec<&str> = read.tokens.iter().map(|token| token.text).collect();
        for (at, word) in words.iter().enumerate() {
            if let Some(func) = funcs.get(word)
                && let Some(args) = arguments(&words[at + 1..])
                && args.len() == func.sig.params.len()
            {
                let is_null = |(i, arg): &(usize, &[&str])| {
                    let bare: Vec<&str> = arg
                        .iter()
                        .copied()
                        .filter(|word| !matches!(*word, "(" | ")" | "void" | "*"))
                        .collect();
                    matches!(bare.as_slice(), ["NULL" | "0" | "nullptr"])
                        && tree.inner(&func.sig.params[*i].ty).is_some()
                };
                let all = args.into_iter().enumerate().filter(is_null).map(|(i, _)| i);
                out.entry(func.name).or_default().extend(all);
            }
        }
    }
    out
}

/// The arguments of a call, whose `(` is the first word.
fn arguments<'a, 'b>(words: &'b [&'a str]) -> Option<Vec<&'b [&'a str]>> {
    let mut out = Vec::new();
    let (mut depth, mut from) = (0, 1);
    for (i, word) in words.iter().enumerate() {
        match *word {
            "(" => depth += 1,
            ")" => depth -= 1,
            _ => {}
        }
        if depth == 0 || depth == 1 && *word == "," {
            out.push(&words[from.min(i)..i]);
            from = i + 1;
        }
        if depth == 0 {
            return (i > 0).then_some(out);
        }
    }
    None
}

/// The names in the first call of a function that a text shows, if it has as many as the function takes.
fn letters(text: &str, name: &str, count: usize) -> Vec<String> {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    let calls = text.match_indices(name).filter_map(|(at, _)| {
        let inside = text[at + name.len()..].strip_prefix('(')?;
        let inside = &inside[..inside.find(')')?];
        let all: Vec<String> = inside.split(',').map(|it| it.trim().to_owned()).collect();
        let is_call = !text[..at].ends_with(is_part)
            && all.len() == count
            && all
                .iter()
                .all(|it| !it.is_empty() && it.chars().all(is_part));
        is_call.then_some(all)
    });
    calls.into_iter().next().unwrap_or_default()
}

/// Whether a comment behind the type of a parameter is a name for it, and doesn't say something about it.
fn is_name(comment: &str) -> bool {
    const OTHER: &[&str] = &[
        "in", "out", "inout", "optional", "unused", "nullable", "opt", "const", "null", "reserved",
        "void", "input", "output", "ignored",
    ];
    comment.starts_with(|c: char| c.is_ascii_alphabetic())
        && comment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !OTHER.contains(&comment.to_lowercase().as_str())
}

/// The parameters of a function as they are written.
fn params(text: &str, name: &str) -> Vec<Written> {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    let inside = text.match_indices(name).find_map(|(at, _)| {
        let after = &text[at + name.len()..];
        let is_word = !text[..at].ends_with(is_part) && !after.starts_with(is_part);
        let after = after.trim_start_matches(|c: char| c == ')' || c.is_whitespace());
        after.strip_prefix('(').filter(|_| is_word)
    });
    let Some(mut rest) = inside else {
        return Vec::new();
    };
    let mut out = vec![Written::default()];
    let mut depth = 0;
    // Whether the line of the last comma goes on: a comment here is about the parameter before it.
    let mut is_same_line = false;
    while let Some(c) = rest.chars().next() {
        if let Some(end) = match () {
            () if rest.starts_with("/*") => Some(rest.find("*/").map_or(rest.len(), |end| end + 2)),
            () if rest.starts_with("//") => Some(rest.find('\n').unwrap_or(rest.len())),
            () => None,
        } {
            let last = out.len() - 1;
            let place = last - usize::from(is_same_line && out[last].words.is_empty() && last > 0);
            let comment = rest[2..end]
                .trim_end_matches("*/")
                .trim_matches(['*', '!', '<', '/', ' ', '\n']);
            out[place].comment.push_str(comment);
            rest = &rest[end..];
            continue;
        }
        if is_part(c) {
            let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
            if let Some(last) = out.last_mut() {
                last.words.push(rest[..end].to_owned());
            }
            rest = &rest[end..];
            continue;
        }
        match c {
            '(' | '[' => depth += 1,
            ')' if depth == 0 => break,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(Written::default());
                is_same_line = true;
            }
            '\n' => is_same_line = false,
            _ => {}
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

const NUMBERS: &[&str] = &[
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
];

/// The position in `3rd` or `third`, from 0.
fn position(word: &str, count: usize) -> Option<usize> {
    if let Some(i) = NUMBERS.iter().position(|number| *number == word) {
        return Some(i);
    }
    if word == "last" || word == "final" {
        return count.checked_sub(1);
    }
    let end = word.find(|c: char| !c.is_ascii_digit())?;
    matches!(&word[end..], "st" | "nd" | "rd" | "th").then_some(())?;
    word[..end].parse::<usize>().ok()?.checked_sub(1)
}

/// A word in lower case, without what is around it: `*ppDb,` is `ppdb`.
fn plain(word: &str) -> String {
    let is_part = |c: char| c.is_alphanumeric() || c == '_';
    word.trim_matches(|c| !is_part(c)).to_lowercase()
}

impl Known<'_> {
    /// Where a sentence is about a parameter: by its name, or as "the third argument".
    fn mentions(&self, sentence: &[String], i: usize) -> Option<usize> {
        let name = self.names[i].to_lowercase();
        let words: Vec<String> = sentence.iter().map(|word| plain(word)).collect();
        // `a` and `in` are words of their own too.
        if name.len() > 2
            || !name.is_empty()
                && sentence
                    .iter()
                    .any(|word| word.contains(&format!("`{}`", self.names[i])))
        {
            if let Some(at) = words.iter().position(|word| *word == name) {
                return Some(at);
            }
        } else if !name.is_empty()
            && !matches!(
                name.as_str(),
                "a" | "i" | "in" | "to" | "is" | "of" | "on" | "at" | "by" | "no" | "as"
            )
            && let Some(at) = sentence
                .iter()
                .position(|word| word.trim_matches(['*', ',', '`']) == self.names[i])
        {
            return Some(at);
        }
        // "If S is NULL", but not "A call". More than a letter is mostly a name that is known already.
        if let Some(letter) = self.letters.get(i).filter(|it| it.len() < 3 && **it != "I")
            && let Some(at) = sentence.iter().position(|word| word == letter)
            && (at > 0 || letter != "A")
        {
            return Some(at);
        }
        let count = self.names.len();
        for (at, word) in words.iter().enumerate() {
            if position(word, count) != Some(i) {
                continue;
            }
            // "the third and the fourth argument"
            let between = |word: &str| {
                position(word, count).is_some() || matches!(word, "and" | "or" | "the" | "")
            };
            let Some(noun) = (at + 1..words.len()).find(|k| !between(&words[*k])) else {
                continue;
            };
            if !matches!(
                words[noun].trim_end_matches('s'),
                "argument" | "parameter" | "param" | "arg"
            ) {
                continue;
            }
            if !self.is_of_other(&sentence[noun + 1..]) {
                return Some(noun);
            }
        }
        None
    }

    /// Whether "the first argument" goes on with `of each callback` or `to sqlite3_free()`.
    fn is_of_other(&self, rest: &[String]) -> bool {
        if !rest
            .first()
            .is_some_and(|word| word == "to" || word == "of" || word == "passed")
        {
            return false;
        }
        let nouns = rest.iter().skip(1).take(4).map(String::as_str);
        let nouns: Vec<&str> = nouns
            .take_while(|word| !matches!(*word, "is" | "are"))
            .collect();
        if nouns.iter().any(|word| {
            matches!(
                plain(word).as_str(),
                "callback" | "hook" | "handler" | "invocation" | "destructor"
            )
        }) {
            return true;
        }
        if let Some(called) = nouns.iter().find(|word| word.contains('(')) {
            return called.split('(').next() != Some(self.func.name);
        }
        false
    }

    /// Everything that is said about a parameter, each as words, with the place of its name. What is only about it has none.
    fn about(&self, i: usize) -> Vec<(Vec<String>, Option<usize>)> {
        let words = |text: &str| {
            text.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<String>>()
        };
        let name = &self.names[i];
        let mut out: Vec<(Vec<String>, Option<usize>)> = Vec::new();
        if let Some(written) = self.written.get(i).filter(|it| !it.comment.is_empty()) {
            out.push((words(&written.comment), None));
        }
        for param in self
            .said
            .params
            .iter()
            .filter(|it| !name.is_empty() && it.name == *name)
        {
            out.extend(sentences(&param.text).map(|text| (words(text), None)));
        }
        for sentence in &self.sentences {
            if let Some(at) = self.mentions(sentence, i) {
                out.push((sentence.clone(), Some(at)));
            }
        }
        out
    }

    /// Which way the value behind a pointer goes, if something says it.
    pub(super) fn way(&self, i: usize) -> Option<Way> {
        let number = i as u32 + 1;
        if let Some((access, ..)) = self
            .func
            .said
            .access
            .iter()
            .find(|(_, at, _)| *at == number)
        {
            return Some(match access {
                Access::Read => Way::In,
                Access::Write => Way::Out,
                Access::ReadWrite => Way::Both,
            });
        }
        if let Some(way) = self
            .written
            .get(i)
            .and_then(|it| it.words.iter().find_map(|word| annotation(word)))
        {
            return Some(way);
        }
        if let Some(way) = self
            .said
            .params
            .iter()
            .find(|it| it.name == self.names[i])
            .and_then(|it| it.way)
        {
            return Some(way);
        }
        // `int *x_return`, as X11 says it.
        if self.names[i].ends_with("_return") || self.names[i].ends_with("_ret") {
            return Some(Way::Out);
        }
        const BOTH: &[&str] = &[
            "on input",
            "on entry",
            "upon entry",
            "in/out",
            "in, out",
            "input/output",
            "must be initialized",
            "should be initialized",
            "must contain",
            "should contain",
            "is updated",
            "are updated",
            "will be updated",
            "is advanced",
            "is incremented",
            "must be set",
            "must point to",
            "previous value",
            "is modified",
            "initially",
        ];
        const OUT: &[&str] = &[
            "out:",
            "is set",
            "are set",
            "set to",
            "will be set",
            "filled",
            "fills",
            "stored in",
            "stores",
            "store the",
            "to store",
            "for storing",
            "store ",
            "receive",
            "receives",
            "written to",
            "written into",
            "writes",
            "is written",
            "written here",
            "write",
            "returned in",
            "returned through",
            "returned via",
            "is returned",
            "are returned",
            "return the",
            "[out]",
            "will contain",
            "will hold",
            "where to put",
            "output",
            "is made to point",
            "placed in",
            "placed into",
            "gets",
            "on return",
            "on output",
            "on exit",
            "upon exit",
            "you don't care",
            "you're not interested",
            "you are not interested",
        ];
        let mut out = None;
        for (words, _) in self.about(i) {
            let text = words.join(" ").to_lowercase();
            if BOTH.iter().any(|says| text.contains(says)) {
                return Some(Way::Both);
            }
            if OUT.iter().any(|says| text.contains(says)) {
                out = Some(Way::Out);
            }
        }
        out
    }

    /// Whether a pointer can be `NULL`, if something says it.
    pub(super) fn can_be_none(&self, i: usize) -> Option<bool> {
        if let Some(said) = self.func.sig.params[i].can_be_null {
            return Some(said);
        }
        if let Some(nonnull) = &self.func.said.nonnull
            && (nonnull.is_empty() || nonnull.contains(&(i as u32 + 1)))
        {
            return Some(false);
        }
        if self.nulls.contains(&i) {
            return Some(true);
        }
        let words = self.written.get(i).map_or(&[][..], |it| &it.words);
        if let Some(word) = words.iter().find(|word| annotation(word).is_some()) {
            return Some(word.contains("opt"));
        }
        let mut can = None;
        let others = self
            .names
            .iter()
            .enumerate()
            .filter(|(k, name)| *k != i && name.len() > 1);
        let others: Vec<String> = others.map(|(_, name)| name.to_lowercase()).collect();
        for (words, at) in self.about(i) {
            match says_null(&words, at, &others) {
                Some(false) => return Some(false),
                Some(true) => can = Some(true),
                None => {}
            }
        }
        can
    }

    /// Whether something says that a pointer is for more than one value. A pointer to a byte is, where bytes are meant.
    pub(super) fn is_many(&self, i: usize, is_byte: bool) -> bool {
        let words = self.written.get(i).map_or(&[][..], |it| &it.words);
        words.iter().any(|word| {
            word.contains("reads_") || word.contains("writes_") || word.contains("_ecount")
        }) || self.about(i).iter().any(|(words, at)| {
            // Near its name: another parameter of the sentence can be the array.
            let from = at.map_or(0, |at| at.saturating_sub(5));
            let to = at.map_or(words.len(), |at| (at + 8).min(words.len()));
            words[from..to].iter().any(|word| {
                let word = plain(word);
                matches!(
                    word.trim_end_matches('s'),
                    "array" | "buffer" | "element" | "vector" | "matrix" | "list"
                ) || is_byte && word == "bytes"
            })
        })
    }

    /// What happens with what comes back: the result, or the value of parameter `i`.
    pub(super) fn fate(&self, i: Option<usize>) -> Fate {
        let mut all: Vec<Vec<String>> = Vec::new();
        if let Some(i) = i {
            all.extend(self.about(i).into_iter().map(|(words, _)| words));
        }
        // A sentence before can say what "it" is.
        all.extend(self.sentences.iter().cloned());
        all.extend(
            sentences(&self.said.returns)
                .map(|text| text.split_whitespace().map(str::to_owned).collect()),
        );
        const STAY: &[&str] = &[
            "not free",
            "not be freed",
            "not be released",
            "not release",
            "don't free",
            "never free",
            "static string",
            "a static ",
            "static ascii",
            "statically",
            "owned by",
            "managed by",
            "belongs to",
            "remains valid",
            "valid until",
            "automatically freed",
            "need not be freed",
            "about freeing",
            "internal storage",
            "not be modified or freed",
            "do not call free",
            "is a pointer to a static",
        ];
        const OURS: &[&str] = &[
            "owned by the caller",
            "owned by caller",
            "owned by you",
            "owned by the application",
            "belongs to the caller",
            "belongs to you",
        ];
        const FREE: &[&str] = &[
            "free",
            "freed",
            "freeing",
            "release",
            "released",
            "deallocate",
            "deallocated",
            "delete",
            "destroy",
            "close",
        ];
        const NEW: &[&str] = &[
            "newly allocated",
            "new allocated",
            "newly-allocated",
            "allocated string",
            "is allocated",
            "obtained from",
        ];
        let mut fate = Fate::Unsaid;
        for words in all {
            let text = words.join(" ").to_lowercase();
            // "The caller should not SDL_free() the returned string."
            let is_kept = words.windows(2).any(|two| {
                matches!(plain(&two[0]).as_str(), "not" | "never" | "don't")
                    && two[1].to_lowercase().contains("free")
            });
            let is_ours = OURS.iter().any(|says| text.contains(says));
            if !is_ours && (is_kept || STAY.iter().any(|says| text.contains(says))) {
                return Fate::Stay;
            }
            let called = words.iter().filter_map(|word| word.split_once('('));
            let called: Vec<String> = called
                .map(|(name, _)| {
                    name.trim_matches(|c: char| !c.is_alphanumeric() && c != '_')
                        .to_owned()
                })
                .filter(|name| !name.is_empty() && name != self.func.name)
                .collect();
            let has_free = words
                .iter()
                .any(|word| FREE.contains(&plain(word).as_str()))
                || called
                    .iter()
                    .any(|name| name.to_lowercase().contains("free"));
            let is_duty = [
                "must", "should", "caller", "need", "with", "using", "calling", "passing",
                "passed", "use ", "avoid", "please",
            ];
            if is_ours || has_free && is_duty.iter().any(|says| text.contains(says)) {
                match &mut fate {
                    Fate::Free(by) => by.extend(called),
                    _ => fate = Fate::Free(called),
                }
            } else if fate == Fate::Unsaid && NEW.iter().any(|says| text.contains(says)) {
                fate = Fate::Free(Vec::new());
            }
        }
        if fate != Fate::Unsaid || i.is_some() {
            return fate;
        }
        // What functions of C do, those with the same name in a library do too.
        let name = self.func.name.to_lowercase();
        let is_like = |all: &[&str]| all.iter().any(|like| name.ends_with(like));
        if is_like(&["strdup", "strndup"]) {
            let own = |copy: &str| self.func.name.replace(copy, "free");
            Fate::Free(vec![own("strdup"), own("strndup")])
        } else if is_like(&[
            "strchr",
            "strrchr",
            "strstr",
            "strcasestr",
            "strpbrk",
            "getenv",
        ]) {
            Fate::Stay
        } else {
            Fate::Unsaid
        }
    }

    /// Whether the comment says that a function only looks something up: "Get the joystick with this number."
    pub(super) fn only_finds(&self) -> bool {
        let first = self.sentences.first().and_then(|words| words.first());
        let first = first.map_or(String::new(), |word| word.to_lowercase());
        matches!(
            first.trim_end_matches('s'),
            "get" | "find" | "return" | "retrieve" | "look" | "query"
        ) && !self.is_new()
    }

    /// Whether the comment says that the end of something is also that of others, which it calls `noun`.
    pub(super) fn ends_all(&self, noun: &str) -> bool {
        self.sentences.iter().any(|words| {
            let words: Vec<String> = words.iter().map(|word| plain(word)).collect();
            let is_duty = words.iter().any(|word| {
                matches!(
                    word.as_str(),
                    "should" | "must" | "before" | "not" | "if" | "application"
                )
            });
            let is_end = |word: &String| {
                matches!(
                    word.trim_end_matches('s'),
                    "free" | "destroy" | "delete" | "close" | "release" | "deallocate"
                )
            };
            !is_duty
                && words.iter().enumerate().any(|(i, word)| {
                    word.trim_end_matches('s') == noun
                        && words[i.saturating_sub(4)..i].iter().any(is_end)
                })
        })
    }

    /// Whether the result, or what parameter `i` gets, is called new.
    pub(super) fn is_new(&self) -> bool {
        let text = self.said.returns.to_lowercase();
        // "Creates a new curl session handle with the same options"
        let makes = self.sentences.first().is_some_and(|words| {
            let first = words.first().map_or("", String::as_str).to_lowercase();
            matches!(
                first.trim_end_matches('s'),
                "create" | "allocate" | "duplicate"
            ) && words.iter().take(4).any(|word| word == "new")
        });
        makes
            || ["new ", "newly", "created", "is opened"]
                .iter()
                .any(|says| text.contains(says))
    }

    /// Whether a sentence of the comment has all of these in it.
    pub(super) fn says(&self, all: &[&str]) -> bool {
        self.sentences.iter().any(|words| {
            let text = words.join(" ");
            all.iter().all(|part| text.contains(part))
        })
    }

    /// Whether the library has it on Windows only.
    pub(super) fn is_for_windows(&self) -> bool {
        let first = self.said.text.split("\n\n").next().unwrap_or("");
        let text = first.to_lowercase();
        text.contains("only on windows")
            || text.contains("windows only")
            || text.contains("windows-only")
    }

    /// Whether the comment says that a function copies what it is given, or counts one more owner.
    pub(super) fn keeps_nothing(&self) -> bool {
        const SAYS: &[&str] = &[
            "copied",
            "copies",
            "a copy",
            "reference count",
            "adds a reference",
            "refcount",
        ];
        let text = self.said.text.to_lowercase();
        SAYS.iter().any(|says| text.contains(says))
    }

    /// Whether a function takes over what it is given.
    pub(super) fn takes_over(&self) -> bool {
        const SAYS: &[&str] = &[
            "takes ownership",
            "take ownership",
            "takes over ownership",
            "ownership of",
            "ownership is",
            "steals",
        ];
        let text = self.said.text.to_lowercase();
        SAYS.iter().any(|says| text.contains(says))
    }

    /// The word for a parameter without a name: "The second argument is the index of …".
    pub(super) fn noun(&self, i: usize) -> Option<String> {
        self.sentences.iter().find_map(|sentence| {
            let at = self.mentions(sentence, i)?;
            // "whether or not Z is …" says little.
            if self
                .letters
                .get(i)
                .is_some_and(|letter| *letter == sentence[at])
            {
                return None;
            }
            let words: Vec<String> = sentence[at + 1..].iter().map(|word| plain(word)).collect();
            let start = words.iter().position(|word| word == "is")?;
            // "to each of these"
            (start < 6 && matches!(words.get(start + 1)?.as_str(), "the" | "a" | "an"))
                .then_some(())?;
            let rest = &words[start + 2..];
            let end = rest.iter().position(|word| {
                matches!(
                    word.as_str(),
                    "of" | "to"
                        | "for"
                        | "that"
                        | "which"
                        | "in"
                        | "on"
                        | "with"
                        | "from"
                        | "containing"
                        | "passed"
                        | ""
                )
            });
            let noun = rest[..end.unwrap_or(rest.len())].last()?;
            (noun.len() > 1 && noun.chars().all(char::is_alphanumeric)).then(|| noun.clone())
        })
    }
}

/// A word such as `_Out_` or `_In_opt_`, which tools of Microsoft read, and others that say the same.
fn annotation(word: &str) -> Option<Way> {
    match word {
        "OUT" | "__out" | "_Outref_" => return Some(Way::Out),
        "IN" | "__in" => return Some(Way::In),
        "INOUT" | "__inout" => return Some(Way::Both),
        _ => {}
    }
    let starts = |start: &str| word.starts_with(start);
    if starts("_Inout_") {
        Some(Way::Both)
    } else if starts("_Out_") || starts("_Outptr_") || starts("_COM_Outptr_") {
        Some(Way::Out)
    } else {
        starts("_In_").then_some(Way::In)
    }
}

/// Whether words say that a parameter can be `NULL`, which is mentioned at `at`, or is what all of them are about. `others`
/// are the other parameters.
fn says_null(words: &[String], at: Option<usize>, others: &[String]) -> Option<bool> {
    let words: Vec<String> = words.iter().map(|word| plain(word)).collect();
    // "zProc may be 0"
    let is_null = |i: usize| match words[i].as_str() {
        "null" | "nullptr" | "null-pointer" => true,
        "0" | "zero" => i > 0 && matches!(words[i - 1].as_str(), "be" | "if" | "or"),
        _ => false,
    };
    let has = |all: &[&str]| words.iter().any(|word| all.contains(&word.as_str()));
    let nulls: Vec<usize> = (0..words.len()).filter(|i| is_null(*i)).collect();
    if has(&["non-null", "nonnull"]) && has(&["must", "be"]) && nulls.is_empty() {
        return Some(false);
    }
    let mut can = None;
    for null in nulls {
        let before = &words[null.saturating_sub(5)..null];
        let modal = before.iter().position(|word| {
            matches!(
                word.as_str(),
                "must"
                    | "should"
                    | "may"
                    | "can"
                    | "shall"
                    | "cannot"
                    | "can't"
                    | "mustn't"
                    | "never"
            )
        });
        let is_refused = modal.is_some_and(|modal| {
            matches!(
                before[modal].as_str(),
                "cannot" | "can't" | "mustn't" | "never"
            ) || before[modal..].iter().any(|word| word == "not")
        });
        if is_refused || has(&["undefined", "misuse", "crash", "crashes"]) {
            return Some(false);
        }
        // "the format of desired, if obtained is NULL", but not "where the book is, or NULL"
        let is_between =
            |word: &&String| matches!(word.as_str(), "is" | "are" | "was" | "be" | "can" | "may");
        let subject = words[..null].iter().rev().find(|word| !is_between(word));
        if subject.is_some_and(|word| others.contains(word))
            && words
                .get(null.wrapping_sub(1))
                .is_some_and(|word| is_between(&word))
        {
            continue;
        }
        let holds = match at {
            // What a function gives can be `NULL` too.
            None => !before.iter().any(|word| {
                matches!(
                    word.as_str(),
                    "returns" | "return" | "returned" | "set" | "error"
                )
            }),
            Some(at) if at < null => {
                null - at < 12
                    && words[at..null]
                        .iter()
                        .any(|word| matches!(word.as_str(), "is" | "are" | "be" | "was"))
                    && !words[at..null]
                        .iter()
                        .any(|word| word.starts_with("return") || word == "set")
            }
            Some(at) => {
                at - null < 12
                    && words[null.saturating_sub(5)..at].iter().any(|word| {
                        matches!(
                            word.as_str(),
                            "pass" | "passed" | "passing" | "given" | "use" | "used" | "specify"
                        )
                    })
            }
        };
        if holds {
            can = Some(true);
        }
    }
    can
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::c::{lexer::Tokens, parse};

    /// Asks something about a function with a comment. The comment is about the first of them.
    fn ask<T>(comment: &str, code: &str, ask: impl Fn(&Known<'_>) -> T) -> T {
        // As the preprocessor leaves it.
        let mut parts = code.split("/*");
        let mut bare = parts.next().unwrap_or("").to_owned();
        bare.extend(
            parts
                .filter_map(|part| part.split_once("*/"))
                .map(|(_, code)| code),
        );
        let bare = bare.replace("_Out_ ", "").replace("_In_opt_ ", "");
        let read = Tokens::read(&bare);
        let tree = parse::parse(&read);
        let func = tree.funcs.first().unwrap_or_else(|| panic!("{code}"));
        let said = Rc::new(said::read(comment));
        let words = |text: &str| {
            text.split_whitespace()
                .map(|word| word.trim_end_matches([',', '.', ';']).to_owned())
                .collect()
        };
        let known = Known {
            func,
            words: crate::c::decide::parts(func.name),
            is_shared: false,
            is_deprecated: false,
            names: func
                .sig
                .params
                .iter()
                .map(|param| param.name.to_owned())
                .collect(),
            letters: letters(&said.text, func.name, func.sig.params.len()),
            written: params(code, func.name),
            nulls: Vec::new(),
            section: None,
            sentences: sentences(&said.text).map(words).collect(),
            said,
        };
        ask(&known)
    }

    #[test]
    fn which_way() {
        for (comment, code, wanted) in [
            ("", "void f(int *w);", None),
            (
                "Sets the width. The width is stored in *w.",
                "void f(int *w);",
                Some(Way::Out),
            ),
            (
                "Upon entry, w is the size. Upon exit, w is set.",
                "void f(int *w);",
                Some(Way::Both),
            ),
            (
                "\\param w a pointer filled in with the width",
                "void f(int *w);",
                Some(Way::Out),
            ),
            ("\\param[in,out] w it", "void f(int *w);", Some(Way::Both)),
            (
                "The 1st argument is set. ",
                "void f(int *w);",
                Some(Way::Out),
            ),
            (
                "The 1st argument of the callback is set. ",
                "void f(int *w);",
                None,
            ),
            (
                "The first argument to g() is set. ",
                "void f(int *w);",
                None,
            ),
            ("", "void f(int *w /* OUT: width */);", Some(Way::Out)),
            (
                "",
                "void f(\n  int *w, /* OUT: width */\n  int h);",
                Some(Way::Out),
            ),
            ("", "void f(_Out_ int *w);", Some(Way::Out)),
            (
                "",
                "void f(int *w) __attribute__((access(read_write, 1)));",
                Some(Way::Both),
            ),
        ] {
            assert_eq!(
                ask(comment, code, |it| it.way(0)),
                wanted,
                "{comment} {code}"
            );
        }
    }

    #[test]
    fn which_can_be_none() {
        for (comment, wanted) in [
            ("", None),
            ("Calls it.", None),
            ("If call is NULL, nothing happens.", Some(true)),
            (
                "If the callback of the 1st argument to f() is not NULL, then it is called.",
                Some(true),
            ),
            ("The call can be NULL.", Some(true)),
            ("The call must not be NULL.", Some(false)),
            ("If call is NULL the behavior is undefined.", Some(false)),
            (
                "NULL can safely be passed as the `call` or `h` parameter.",
                Some(true),
            ),
            ("Returns the thing of call or NULL if there is none.", None),
            ("\\param call what to call, or NULL", Some(true)),
            (
                "f(C) calls it. If C is NULL, then nothing happens.",
                Some(true),
            ),
            ("The call may be 0.", Some(true)),
            ("The call gives 0.", None),
            ("\\param call what to call, cannot be NULL", Some(false)),
        ] {
            assert_eq!(
                ask(comment, "void f(int *call);", |it| it.can_be_none(0)),
                wanted,
                "{comment}"
            );
        }
        assert_eq!(
            ask(
                "",
                "void f(int *a, int *b) __attribute__((nonnull(1)));",
                |it| it.can_be_none(0)
            ),
            Some(false)
        );
        assert_eq!(
            ask("", "void f(_In_opt_ int *a);", |it| it.can_be_none(0)),
            Some(true)
        );
    }

    #[test]
    fn what_happens_with_it() {
        let free = |by: &[&str]| Fate::Free(by.iter().map(|it| (*it).to_owned()).collect());
        for (comment, wanted) in [
            ("", Fate::Unsaid),
            ("The caller must free it with x_free().", free(&["x_free"])),
            ("Returns a new allocated string.", free(&[])),
            ("The string is static. Do not free it.", Fate::Stay),
            (
                "The caller should not x_free() the returned string.",
                Fate::Stay,
            ),
            ("\\returns a text that must be freed", free(&[])),
        ] {
            assert_eq!(
                ask(comment, "char *f(int a);", |it| it.fate(None)),
                wanted,
                "{comment}"
            );
        }
        let noun = |text: &str| ask(text, "int f(int, const char *);", |it| it.noun(0));
        assert_eq!(
            noun("The first argument is the index of the parameter.").as_deref(),
            Some("index")
        );
        assert_eq!(
            noun("The first argument to f() is a zero-based index.").as_deref(),
            Some("index")
        );
        assert_eq!(noun("The first argument is set."), None);
    }

    #[test]
    fn what_macros_give() {
        let text = "int f(void *a, int b, int *c);
#define g(a) f((a), 0, NULL)
#define h(a) (f(((void *)0), (1, 2), (a)) + f(0
#define i f(0, 0, 0)
";
        let read = Tokens::read(text);
        let tree = parse::parse(&read);
        let funcs: Vec<&Func<'_>> = tree.funcs.iter().collect();
        assert_eq!(nulls(&tree, &funcs)["f"], [2, 0]);
        for words in [
            &[][..],
            &["a"],
            &["("],
            &[")"],
            &["(", ","],
            &["(", "(", ")"],
        ] {
            assert_eq!(arguments(words), None, "{words:?}");
        }
        let words = ["(", ")", "(", "a", ")"];
        assert_eq!(arguments(&words), Some(vec![&[][..]]));
        assert_eq!(arguments(&words[2..]), Some(vec![&["a"][..]]));
    }

    #[test]
    fn broken_declarations() {
        for text in [
            "",
            "f",
            "f(",
            "(f)(",
            "f(/*",
            "f(a, // é",
            "f(,,/* a */",
            "f)(",
            "é f(é, /* é */ é)",
        ] {
            _ = params(text, "f");
        }
        let all = params(
            "int (f)(int (*a)(int, int), /* A. */\n  /* B. */ _Out_ int b[2])",
            "f",
        );
        assert_eq!(all.len(), 2);
        assert_eq!(
            (all[0].comment.as_str(), all[1].comment.as_str()),
            ("A.", "B.")
        );
        assert_eq!(all[1].words, ["_Out_", "int", "b", "2"]);
    }
}
