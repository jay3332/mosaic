//! What must not leave a program when somebody else looks at it: what is typed into a field for a password, and every other text that has
//! it.
//!
//! A person sees a dot for each letter, or the letters if they want to. A tool always gets the same three dots in their place, also in a
//! picture, so that nobody can count the letters. For that, [`Scene::at_rest`] puts other texts into the nodes, lays them out, and puts
//! everything back.
//!
//! This is there so that no tool gets a password by accident. Whoever may use a program could make it show one in another form, letter by
//! letter for example, and nothing here finds that.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt::Write;
use std::rc::Rc;

use mosaic_abi::{InputKind, NodeKind, PropId};

use crate::canvas::Labels;
use crate::edit::{self, Handles, InputNode};
use crate::glyphs::QuickMap;
use crate::look::case;
use crate::node::{Content, Flags};
use crate::text::{Block, SpanNode, TextNode};
use crate::{NodeId, Scene, Str};

/// What stands in place of a text that nobody else may read.
pub const COVERED: &str = "•••";

/// So many texts are remembered that somebody has typed. A program can still have them when the field is gone.
const MOST: usize = 16;

/// A secret with so many letters is found in the middle of a text too. A shorter one would be in almost every text.
const LEAST: usize = 4;

/// What was typed into fields for passwords, and other texts that are to be kept like that. All clones are the same.
#[derive(Clone, Default)]
pub struct Secrets(Rc<RefCell<All>>);

/// What a scene needs of [`Secrets`]. It has them behind this, so that programs without tools have nothing of them inside.
pub(crate) trait Keep {
    /// A field for a password has this text now, or gets it.
    fn note(&self, field: NodeId, text: &Str);

    /// See [`Secrets::cover`].
    fn cover(&self, text: &str) -> Option<String>;
}

#[derive(Default)]
struct All {
    /// The last one was typed last.
    typed: Vec<Typed>,
    others: Vec<String>,
    /// All of them for looking them up. Made when somebody does.
    index: Option<Index>,
}

struct Typed {
    field: NodeId,
    /// What is in the field, or was at last.
    now: Str,
    /// The longest text that began like that, from before somebody took letters away.
    longest: Str,
}

#[derive(Default)]
struct Index {
    /// Those that a text can be.
    whole: HashSet<String>,
    /// Those that can be in a text, by their first four bytes, the longest first.
    inside: QuickMap<u32, Vec<String>>,
}

impl Secrets {
    /// Texts that the program has for fields for passwords, in place of those that were told here before.
    pub fn set_others(&self, others: Vec<String>) {
        let mut all = self.0.borrow_mut();
        if all.others != others {
            all.others = others;
            all.index = None;
        }
    }

    /// A text as others may read it: with [`COVERED`] in place of each secret, also where that is written as in a program or in an address.
    /// Nothing if there is no secret in it.
    pub fn cover(&self, text: &str) -> Option<String> {
        self.0.cover(text)
    }
}

impl Keep for RefCell<All> {
    fn note(&self, field: NodeId, text: &Str) {
        if text.is_empty() {
            return;
        }
        let mut all = self.borrow_mut();
        // Each letter that is typed makes a new text of the one before.
        let goes_on = |typed: &Typed| {
            let is_longer = text.starts_with(&*typed.longest);
            typed.field == field && (is_longer || typed.longest.starts_with(&**text))
        };
        let mut longest = text.clone();
        if let Some(at) = all.typed.iter().rposition(goes_on) {
            let before = all.typed.remove(at);
            if before.longest.len() > text.len() {
                longest = before.longest;
            }
        }
        if all.typed.len() == MOST {
            all.typed.remove(0);
        }
        let now = text.clone();
        all.typed.push(Typed {
            field,
            now,
            longest,
        });
        all.index = None;
    }

    fn cover(&self, text: &str) -> Option<String> {
        let mut all = self.borrow_mut();
        if text.is_empty() || all.typed.is_empty() && all.others.is_empty() {
            return None;
        }
        if all.index.is_none() {
            let typed = all
                .typed
                .iter()
                .flat_map(|typed| [&typed.now, &typed.longest]);
            let others = all.others.iter().map(String::as_str);
            let index = Index::of(typed.map(|text| &**text).chain(others));
            all.index = Some(index);
        }
        all.index.as_ref()?.cover(text)
    }
}

impl Index {
    fn of<'a>(secrets: impl Iterator<Item = &'a str>) -> Self {
        let mut index = Self::default();
        for secret in secrets.filter(|secret| !secret.is_empty()) {
            if !index.whole.insert(secret.to_owned()) || secret.chars().count() < LEAST {
                continue;
            }
            let mut forms = vec![secret.to_owned(), written(secret), in_address(secret)];
            forms.dedup();
            for form in forms {
                if let Some(start) = start_of(form.as_bytes()) {
                    index.inside.entry(start).or_default().push(form);
                }
            }
        }
        for forms in index.inside.values_mut() {
            forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
        }
        index
    }

    fn cover(&self, text: &str) -> Option<String> {
        if self.whole.contains(text) {
            return Some(COVERED.to_owned());
        }
        let mut covered = String::new();
        let (mut at, mut from) = (0, 0);
        while at < text.len() {
            match self.secret_at(text, at) {
                Some(len) => {
                    covered.push_str(&text[from..at]);
                    covered.push_str(COVERED);
                    at += len;
                    from = at;
                }
                None => at += 1,
            }
        }
        (from > 0).then(|| covered + &text[from..])
    }

    /// How many bytes from there on are a secret.
    fn secret_at(&self, text: &str, at: usize) -> Option<usize> {
        let rest = &text.as_bytes()[at..];
        if rest[0] == b'"'
            && let Some(len) = literal(rest)
            && self.whole.contains(&*read(&text[at + 1..at + len - 1]))
        {
            return Some(len);
        }
        let forms = self.inside.get(&start_of(rest)?)?;
        let form = forms
            .iter()
            .find(|form| rest.starts_with(form.as_bytes()))?;
        Some(form.len())
    }
}

fn start_of(text: &[u8]) -> Option<u32> {
    text.first_chunk().map(|start| u32::from_ne_bytes(*start))
}

/// The length of a text in quotes that begins here, with the quotes.
fn literal(from: &[u8]) -> Option<usize> {
    let mut at = 1;
    loop {
        match from.get(at)? {
            b'"' => return Some(at + 1),
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
}

/// What a text in quotes says.
fn read(literal: &str) -> Cow<'_, str> {
    if !literal.contains('\\') {
        return Cow::Borrowed(literal);
    }
    let mut out = String::new();
    let mut letters = literal.chars();
    while let Some(letter) = letters.next() {
        out.push(match letter {
            '\\' => match letters.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some(other) => other,
                None => break,
            },
            other => other,
        });
    }
    Cow::Owned(out)
}

/// A text as it is written between quotes.
fn written(text: &str) -> String {
    let quoted = format!("{text:?}");
    quoted[1..quoted.len() - 1].to_owned()
}

/// A text as it is written in an address.
fn in_address(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'-' | b'.' | b'_' | b'~' => out.push(byte.into()),
            _ if byte.is_ascii_alphanumeric() => out.push(byte.into()),
            _ => drop(write!(out, "%{byte:02X}")),
        }
    }
    out
}

/// What was there before other texts took its place.
#[derive(Default)]
pub(crate) struct Covered {
    contents: Vec<(u32, Content)>,
    drawings: Vec<(u32, Labels)>,
    handles: Option<Handles>,
}

impl Covered {
    pub fn is_empty(&self) -> bool {
        self.contents.is_empty() && self.drawings.is_empty()
    }

    /// Nodes that layout has to look at.
    pub fn changed(&self) -> impl Iterator<Item = u32> + '_ {
        let is_text = |content: &Content| !matches!(content, Content::Span(_));
        let nodes = self.contents.iter();
        nodes
            .filter(move |(_, content)| is_text(content))
            .map(|(ix, _)| *ix)
    }
}

impl Scene {
    /// From now on, whoever looks at the scene [at rest](Self::at_rest) sees nothing of what stands in fields for passwords, and nothing else that
    /// `secrets` has. What is in such fields is noted there.
    pub fn keep_secrets(&mut self, secrets: &Secrets) {
        self.secrets = Some(secrets.0.clone());
    }

    /// A text as others may read it, after [`keep_secrets`](Self::keep_secrets).
    pub fn covered<'a>(&self, text: &'a str) -> Cow<'a, str> {
        let covered = self
            .secrets
            .as_ref()
            .and_then(|secrets| secrets.cover(text));
        covered.map_or(Cow::Borrowed(text), Cow::Owned)
    }

    /// Whether nobody else may read what is in a view, because it is a field for a password, also while it shows the letters.
    pub fn is_covered(&self, node: NodeId) -> bool {
        let ix = self.secrets.as_ref().and_then(|_| self.nodes.find(node));
        ix.is_some_and(|ix| self.is_secret(ix))
    }

    fn is_secret(&self, ix: u32) -> bool {
        let Content::Input(input) = &self.nodes[ix].content else {
            return false;
        };
        let kind = self.value(ix, PropId::Input);
        let kind = case(&kind, InputKind::from_u8, InputKind::Text);
        input.secure || matches!(kind, InputKind::Password | InputKind::NewPassword)
    }

    /// Notes a text that is in a field or comes into it, if that is one for a password and somebody wants to know it.
    pub(crate) fn note_secret(&self, ix: u32, text: &Str) {
        if let Some(secrets) = &self.secrets
            && self.is_secret(ix)
        {
            secrets.note(self.nodes.id(ix), text);
        }
    }

    /// Puts other texts in place of those that nobody else may read. Layout has to run after that.
    pub(crate) fn cover(&mut self) -> Covered {
        let mut before = Covered::default();
        let Some(secrets) = self.secrets.clone() else {
            return before;
        };
        let nodes: Vec<u32> = self.nodes.alive().collect();
        for ix in nodes {
            let node = &self.nodes[ix];
            if !node.has(Flags::ATTACHED) {
                continue;
            }
            match node.kind {
                NodeKind::TextInput => self.cover_field(ix, &*secrets, &mut before),
                NodeKind::Text => self.cover_text(ix, &*secrets, &mut before),
                NodeKind::Canvas => {
                    if let Content::Canvas(drawing) = &mut self.nodes[ix].content
                        && let Some(was) = drawing.cover(&*secrets, self.fonts.get_mut())
                    {
                        before.drawings.push((ix, was));
                    }
                }
                _ => {}
            }
        }
        if !before.is_empty() {
            // They show where a text ends.
            before.handles = Some(self.edit.take_handles());
        }
        before
    }

    fn cover_field(&mut self, ix: u32, secrets: &dyn Keep, before: &mut Covered) {
        let Content::Input(input) = &self.nodes[ix].content else {
            return;
        };
        let text = input.text();
        let covered = match self.is_secret(ix) {
            true => (!text.is_empty()).then(|| COVERED.to_owned()),
            false => secrets.cover(text),
        };
        if let Some(covered) = covered {
            let new = Content::Input(Box::new(input.with_text(&covered)));
            let was = std::mem::replace(&mut self.nodes[ix].content, new);
            before.contents.push((ix, was));
            edit::update_paragraph(self, ix);
        }
    }

    fn cover_text(&mut self, ix: u32, secrets: &dyn Keep, before: &mut Covered) {
        let Content::Text(text) = &self.nodes[ix].content else {
            return;
        };
        let children = self.nodes[ix].children.for_layout().iter();
        let spans = children.filter_map(|&child| match &self.nodes[child].content {
            Content::Span(span) => Some((child, &**span)),
            _ => None,
        });
        let spans: Vec<(u32, &SpanNode)> = spans.collect();
        let mut parts: Vec<Cow<'_, str>> = match spans.is_empty() {
            true => vec![Cow::Borrowed(&*text.text)],
            false => spans
                .iter()
                .map(|(_, span)| Cow::Borrowed(&*span.text))
                .collect(),
        };
        let mut is_covered = false;
        for part in &mut parts {
            if let Some(covered) = secrets.cover(part) {
                is_covered = true;
                *part = Cow::Owned(covered);
            }
        }
        // It can also begin in one span and end in another.
        if let (true, Some(covered)) = (parts.len() > 1, secrets.cover(&parts.concat())) {
            is_covered = true;
            parts.fill(Cow::Borrowed(""));
            parts[0] = Cow::Owned(covered);
        }
        if !is_covered {
            return;
        }
        let mut new = vec![];
        match spans.is_empty() {
            true => new.push((ix, Content::Text(Box::new(text.with_text(&parts[0]))))),
            false => {
                for ((span, node), part) in spans.iter().zip(&parts) {
                    new.push((*span, Content::Span(Box::new(node.with_text(part)))));
                }
                new.push((ix, Content::Text(Box::new(text.with_text(&text.text)))));
            }
        }
        for (ix, new) in new {
            let was = std::mem::replace(&mut self.nodes[ix].content, new);
            before.contents.push((ix, was));
        }
        self.update_paragraph(ix);
    }

    /// Puts everything back. Layout has to run after that.
    pub(crate) fn uncover(&mut self, before: Covered) {
        for (ix, content) in before.contents {
            self.nodes[ix].content = content;
        }
        for (ix, was) in before.drawings {
            if let Content::Canvas(drawing) = &mut self.nodes[ix].content {
                drawing.uncover(was);
            }
        }
        if let Some(handles) = before.handles {
            self.edit.put_handles(handles);
        }
    }
}

impl InputNode {
    /// The same with another text, which nobody edits.
    fn with_text(&self, text: &str) -> Self {
        Self {
            value: text.into(),
            placeholder: self.placeholder.clone(),
            multiline: self.multiline,
            secure: self.secure,
            direction: self.direction,
            placeholder_color: self.placeholder_color,
            caret_color: self.caret_color,
            selection_color: self.selection_color,
            block: Block::default(),
            editor: None,
        }
    }
}

impl TextNode {
    /// The same with another text, of which nothing is selected.
    fn with_text(&self, text: &str) -> Self {
        Self {
            text: text.into(),
            max_lines: self.max_lines,
            overflow: self.overflow,
            wrap: self.wrap,
            direction: self.direction,
            underline: self.underline,
            strikethrough: self.strikethrough,
            selected: (0, 0),
            block: Block::default(),
        }
    }
}

impl SpanNode {
    fn with_text(&self, text: &str) -> Self {
        Self {
            text: text.into(),
            ..*self
        }
    }
}
