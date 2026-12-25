//! Names with letters that ASCII doesn't have: some can be written in two ways, and some look like those of another
//! script. Such names look the same and are different ones.

use std::collections::HashMap;
use std::iter::Peekable;
use std::slice::Iter;

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};

use super::Parser;
use crate::ast::{Item, ItemKind, Module};
use crate::compose::{composed, without_accents};
use crate::token::{Token, TokenKind as T};

/// A name, with all its places in the file.
struct Name<'a> {
    text: &'a str,
    places: Vec<Span>,
    /// Whether it is the name of a declaration here that no other file can see.
    is_private: bool,
    /// How many `let`, `var` and `for` around the current place give this name.
    bound: u32,
    /// Whether it means something at one of its places that another file can know, too.
    is_shared: bool,
}

/// What is known inside of a bracket, or at the top of the file.
#[derive(Default)]
struct Level {
    /// Names that hold here.
    bound: Vec<usize>,
    /// Names that hold from the next statement on.
    next: Vec<usize>,
    /// Names that hold in the block after the current head.
    block: Vec<usize>,
    /// In `with { … }`, `needs { … }` and `import a.{ … }`, where a name is that of something else.
    is_list: bool,
}

/// The names of a file, while its tokens are looked through.
struct Names<'a, 'm> {
    all: Vec<Name<'a>>,
    by_text: HashMap<&'a str, usize>,
    levels: Vec<Level>,
    items: Peekable<Iter<'m, Item>>,
}

impl<'a> Names<'a, '_> {
    /// The place of `text` in the list.
    fn index(&mut self, text: &'a str) -> usize {
        *self.by_text.entry(text).or_insert_with(|| {
            self.all.push(Name {
                text,
                places: Vec::new(),
                is_private: false,
                bound: 0,
                is_shared: false,
            });
            self.all.len() - 1
        })
    }

    fn bind(&mut self, names: Vec<usize>) {
        for name in &names {
            self.all[*name].bound += 1;
        }
        if let Some(level) = self.levels.last_mut() {
            level.bound.extend(names);
        }
    }

    /// Follows the brackets, so that it is known where a variable has its name.
    fn pass(&mut self, before: T, token: Token) {
        let Some(level) = self.levels.last_mut() else {
            return;
        };
        if before == T::Semi || token.newline_before && ends_statement(before, token.kind) {
            let names = std::mem::take(&mut level.next);
            self.bind(names);
        }
        match token.kind {
            T::LParen | T::LBracket | T::StrOpen => self.levels.push(Level::default()),
            T::LBrace => {
                let names = std::mem::take(&mut self.levels.last_mut().expect("one is open").block);
                self.levels.push(Level {
                    is_list: matches!(before, T::With | T::Needs | T::Dot),
                    ..Level::default()
                });
                self.bind(names);
            }
            T::RParen | T::RBracket | T::RBrace | T::StrClose if self.levels.len() > 1 => {
                for name in self.levels.pop().into_iter().flat_map(|l| l.bound) {
                    self.all[name].bound -= 1;
                }
            }
            _ => {}
        }
    }

    /// Whether all that the name at `tokens[i]` can mean there is in this file.
    fn is_own(&mut self, name: usize, tokens: &[Token], i: usize) -> bool {
        let at = tokens[i].span.start;
        while self.items.next_if(|item| item.span.end <= at).is_some() {}
        let Some(item) = self.items.peek().filter(|item| item.span.start <= at) else {
            return false;
        };
        let level = self.levels.last_mut().expect("one is open");
        if level.is_list {
            return false;
        }
        if own_name(item).is_some_and(|own| own.start == at) {
            return !item.exported;
        }
        let kind = |i: Option<usize>| i.and_then(|i| tokens.get(i)).map_or(T::Eof, |t| t.kind);
        match kind(i.checked_sub(1)) {
            T::For => level.block.push(name),
            T::Let | T::Var => {
                // In `if let a = b { … }` it holds in the block, otherwise after the statement.
                let before = kind(i.checked_sub(2));
                if matches!(before, T::If | T::While | T::Comma) {
                    level.block.push(name);
                } else {
                    level.next.push(name);
                }
            }
            // A member, or a declaration in a declaration.
            T::Dot | T::QuestionDot | T::Func | T::Const | T::Case => return false,
            T::When | T::Key | T::Expect | T::Assert | T::Raw | T::Where => {}
            before if before.is_contextual() => return false,
            _ => {
                // In others, such as `extend`, names can be those of members in another file.
                let is_known = own_name(item).is_some()
                    || matches!(
                        item.kind,
                        ItemKind::Service(_) | ItemKind::Test(_) | ItemKind::App(_)
                    );
                let name = &self.all[name];
                // In front of `:` it is a parameter, a field, a property or an argument.
                return kind(Some(i + 1)) != T::Colon
                    && (name.bound > 0 || name.is_private && is_known);
            }
        }
        true
    }
}

/// Whether a line break between these two ends a statement. Where that isn't sure it doesn't, and a fix asks once more.
fn ends_statement(before: T, next: T) -> bool {
    let is_value = |kind: T| {
        kind.is_name()
            || matches!(
                kind,
                T::Number | T::Char | T::Color | T::Str | T::True | T::False | T::None
            )
    };
    let is_end = is_value(before)
        || matches!(
            before,
            T::StrEnd | T::RParen | T::RBracket | T::RBrace | T::Question
        );
    let is_start = is_value(next)
        || next == T::StrStart
        || next.is_keyword() && !matches!(next, T::Is | T::In | T::Else);
    is_end && is_start
}

/// Where the name is that an item gives to the other items of its file, for the usual kinds.
fn own_name(item: &Item) -> Option<Span> {
    Some(match &item.kind {
        ItemKind::Const(it) => it.name.span,
        ItemKind::Func(it) => it.name.span,
        ItemKind::Struct(it) => it.name.span,
        ItemKind::Enum(it) => it.name.span,
        ItemKind::Alias(it) => it.name.span,
        ItemKind::Trait(it) => it.name.span,
        ItemKind::Component(it) => it.name.span,
        _ => return None,
    })
}

/// Greek and Cyrillic letters that are drawn like a Latin one, or nearly so. Unicode's list of confusable characters has
/// some more, such as `α`, `γ`, `σ` and `г`, whose shapes differ in the fonts that code is shown in.
const LIKE_LATIN: [&str; 2] = [
    "ΑΒΕΖΗΙΚΜΝΟΡΤΥΧϜϹϺͿινορυϲϳ",
    "АВЕКМНОРСТУХЅІЈҮӀԌԚԜѴЬӘӔаеорсухѕіјһүӏԁԛԝѵәӕ",
];

/// The first letter of `text` that is Cyrillic or Greek, if others are Latin and all like it look so too, and the name of
/// its script. `Δx` and `λ_max` can't be taken for other names. Some signs for the sounds of a language aren't in the
/// ranges; none of them looks like an ordinary letter.
fn mixed(text: &str) -> Option<(char, &'static str)> {
    let is_latin = |c: char| {
        matches!(c, 'A'..='Z' | 'a'..='z' | 'ª' | 'º' | '\u{c0}'..='\u{2b8}' | '\u{1e00}'..='\u{1eff}'
            | '\u{2c60}'..='\u{2c7f}' | '\u{a722}'..='\u{a7ff}' | '\u{fb00}'..='\u{fb06}' | '\u{ff21}'..='\u{ff3a}'
            | '\u{ff41}'..='\u{ff5a}')
    };
    let script = |c: char| match c {
        '\u{370}'..='\u{3e1}' | '\u{3f0}'..='\u{3ff}' | '\u{1f00}'..='\u{1fff}' | '\u{2126}' => {
            Some("Greek")
        }
        '\u{400}'..='\u{52f}'
        | '\u{1c80}'..='\u{1c8f}'
        | '\u{2de0}'..='\u{2dff}'
        | '\u{a640}'..='\u{a69f}' => Some("Cyrillic"),
        _ => None,
    };
    let looks_latin = |c: char| {
        let letter = without_accents(c);
        LIKE_LATIN.iter().any(|all| all.contains(letter))
    };
    let found = text.chars().find_map(|c| Some((c, script(c)?)))?;
    let mut others = text.chars().filter(|c| script(*c).is_some());
    (text.chars().any(is_latin) && others.all(looks_latin)).then_some(found)
}

impl Parser<'_> {
    /// Warns about names that look like others, once for each. This has to be the last look at the file: a fix is only
    /// certain if nothing else is wrong.
    pub(super) fn report_letters(&mut self, module: &Module) {
        if self.names_beyond_ascii.is_empty() {
            return;
        }
        let mut spans = std::mem::take(&mut self.names_beyond_ascii)
            .into_iter()
            .peekable();
        let mut names = Names {
            all: Vec::new(),
            by_text: HashMap::new(),
            levels: vec![Level::default()],
            items: module.items.iter().peekable(),
        };
        for item in module.items.iter().filter(|item| !item.exported) {
            if let Some(text) = own_name(item).map(|span| self.slice(span))
                && !text.is_ascii()
            {
                let name = names.index(text);
                names.all[name].is_private = true;
            }
        }
        let mut before = T::Eof;
        for (i, token) in self.tokens.iter().enumerate() {
            names.pass(before, *token);
            before = token.kind;
            while spans.next_if(|s| s.end < token.span.end).is_some() {}
            // After a quote that is missing, a name can have become a piece of text.
            let is_name = token.kind.is_name() || token.kind == T::StrName;
            if let Some(span) = spans.next_if(|s| is_name && s.end == token.span.end) {
                let name = names.index(self.slice(span));
                let is_own = names.is_own(name, &self.tokens, i);
                names.all[name].is_shared |= !is_own;
                names.all[name].places.push(span);
            }
        }
        let is_right = !self.diagnostics.iter().any(Diagnostic::is_error);
        self.warn_about(names.all, is_right);
    }

    fn warn_about(&mut self, names: Vec<Name>, is_right: bool) {
        let better: Vec<_> = names.iter().map(|name| composed(name.text)).collect();
        // Two names must not become one.
        let mut forms: HashMap<&str, usize> = HashMap::new();
        for (name, better) in names.iter().zip(&better) {
            *forms
                .entry(better.as_deref().unwrap_or(name.text))
                .or_default() += 1;
        }
        for (name, better) in names.iter().zip(&better) {
            let Some(first) = name.places.first() else {
                continue;
            };
            if let Some(better) = better {
                let mut warning = Diagnostic::warning(
                    "syntax.character",
                    *first,
                    format!("this name isn't in the composed form, so it isn't the name `{better}` that it looks like"),
                )
                .note("Some letters can be written in several ways that look the same, such as one with an accent.");
                if name.is_shared {
                    warning =
                        warning.note("Other files that use the name have to be changed as well.");
                }
                let is_twice = forms[better.as_str()] > 1;
                if is_twice {
                    warning = warning.note("The file has another name that would become the same.");
                }
                // The sign for Kelvin becomes a letter of ASCII, and those names weren't looked at.
                let is_free = !is_twice && !better.is_ascii();
                let status = if is_right && is_free && !name.is_shared {
                    FixStatus::Certain
                } else {
                    FixStatus::Likely
                };
                let edits = name.places.iter().map(|span| Edit {
                    span: *span,
                    text: better.clone(),
                });
                self.report(warning.fix_edits(
                    status,
                    "write it in the composed form everywhere in this file",
                    edits.collect(),
                ));
            }
            if let Some((c, script)) = mixed(name.text) {
                self.report(
                    Diagnostic::warning(
                        "syntax.character",
                        *first,
                        format!(
                            "this name has Latin letters, and {script} ones that look like them, such as `{c}`, U+{:04X}",
                            u32::from(c)
                        ),
                    )
                    .note("It is another name than the one with Latin letters alone."),
                );
            }
        }
    }
}
