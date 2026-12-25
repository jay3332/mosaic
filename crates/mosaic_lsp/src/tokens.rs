//! Colors for names, by what they mean.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::{Definition, DefinitionKind, Meaning};
use mosaic_syntax::ast::{ExprKind, ItemKind, ThemeEntry};
use mosaic_syntax::token::TokenKind;
use mosaic_tools::position::to_editor;

use crate::analysis::Analysis;
use crate::declared::{is_phase, member_word};
use crate::protocol::Reply;
use crate::question::Question;
use crate::walk::{Node, visit};

/// The kinds of names, as the client knows them by their place in this list.
pub const TYPES: &[&str] = &[
    "namespace",
    "type",
    "enum",
    "interface",
    "struct",
    "typeParameter",
    "parameter",
    "variable",
    "property",
    "enumMember",
    "event",
    "function",
    "method",
    "keyword",
    "component",
    "state",
    "token",
    "class",
];

/// What else can be said about them, as bits.
pub const MODIFIERS: &[&str] = &["declaration", "readonly", "defaultLibrary"];

const DECLARATION: u32 = 1;
const READONLY: u32 = 2;
const LIBRARY: u32 = 4;

fn number(name: &str) -> u32 {
    let at = TYPES.iter().position(|one| *one == name);
    at.expect("a kind from the list") as u32
}

/// Answers `textDocument/semanticTokens/range`.
pub fn range(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let data = colors(question, analysis, question.span()?);
    Ok(obj! { "data" => data })
}

/// The colors of a whole document.
pub fn whole(
    question: &Question,
    analysis: &Arc<Analysis>,
) -> Result<Vec<u32>, crate::protocol::Problem> {
    let all = Span::new(question.file(), 0, question.text().len() as u32);
    Ok(colors(question, analysis, all))
}

fn colors(question: &Question, analysis: &Analysis, within: Span) -> Vec<u32> {
    let file = question.file();
    let parsed = question.parsed();
    // Words such as `state` are names in some places. The tree knows in which.
    let mut names: HashSet<Span> = HashSet::new();
    let mut plain: HashMap<Span, u32> = HashMap::new();
    visit(&parsed.module, &mut |node| {
        if let Some((_, span)) = node.name() {
            names.insert(span);
        }
        unchecked(node, &mut plain);
    });
    let index = analysis.index();
    let from = index.references.partition_point(|(s, _)| s.file < file);
    let to = index.references.partition_point(|(s, _)| s.file <= file);
    let mut references = index.references[from..to].iter().peekable();
    let is_std = |span: Span| question.project.is_std(span.file);
    let mut known: HashMap<mosaic_check::DefinitionId, (u32, u32)> = HashMap::new();
    let mut writer = Writer::new(question);
    for token in &parsed.tokens {
        let mut span = token.span;
        if token.kind == TokenKind::StrName {
            span.start += 1;
        } else if !token.kind.is_word() {
            continue;
        }
        while references.next_if(|(s, _)| s.start < span.start).is_some() {}
        if span.end < within.start || span.start > within.end {
            continue;
        }
        let mut color = plain.get(&span).map(|kind| (*kind, 0));
        while let Some((at, id)) = references.next_if(|(s, _)| s.start == span.start) {
            if at.end != span.end {
                continue;
            }
            let definition = analysis.definition(*id);
            let kind = *known
                .entry(*id)
                .or_insert_with(|| meaning(analysis, definition));
            let (kind, mut modifiers) = kind;
            if definition.span == span {
                modifiers |= DECLARATION;
            } else if is_std(definition.span) && !is_std(span) {
                modifiers |= LIBRARY;
            }
            color = Some((kind, modifiers));
        }
        // Grammars of editors can't always tell words of the language from names.
        if color.is_none() && token.kind.is_contextual() && !names.contains(&span) {
            color = Some((number("keyword"), 0));
        }
        if let Some((kind, modifiers)) = color {
            writer.add(span, kind, modifiers);
        }
    }
    writer.out
}

/// What names are that the checker doesn't know, or not yet: those in themes, apps and code with mistakes.
fn unchecked(node: Node, out: &mut HashMap<Span, u32>) {
    match node {
        Node::ThemeEntry(ThemeEntry::Group(name, _)) => {
            out.insert(name.span, number("namespace"));
        }
        Node::ThemeEntry(ThemeEntry::Token(token)) => {
            out.insert(token.name.span, number("token"));
        }
        Node::Setting(name, _) => {
            out.insert(name.span, number("property"));
        }
        Node::Item(item) => {
            if let ItemKind::App(app) = &item.kind {
                out.insert(app.name.span, number("class"));
            }
        }
        Node::Expr(expr) => {
            if let ExprKind::Call(call) = &expr.kind
                && let ExprKind::Name(name) = &call.callee.kind
            {
                let is_upper = name.as_str().starts_with(char::is_uppercase);
                let kind = if is_upper { "component" } else { "function" };
                out.insert(call.callee.span, number(kind));
            }
        }
        _ => {}
    }
}

fn meaning(analysis: &Analysis, definition: &Definition) -> (u32, u32) {
    let parent = definition.parent.map(|id| analysis.definition(id).kind);
    let is_member = parent.is_some_and(|kind| kind != DefinitionKind::Module);
    let (name, modifiers) = match definition.kind {
        DefinitionKind::Module => ("namespace", 0),
        DefinitionKind::Struct => ("struct", 0),
        DefinitionKind::Enum => ("enum", 0),
        DefinitionKind::Alias | DefinitionKind::Refinement | DefinitionKind::Opaque => ("type", 0),
        DefinitionKind::Trait => ("interface", 0),
        DefinitionKind::Const if is_member => ("property", READONLY),
        DefinitionKind::Const => ("variable", READONLY),
        DefinitionKind::Func if is_member || has_self(analysis, definition) => ("method", 0),
        DefinitionKind::Func => ("function", 0),
        DefinitionKind::Computed | DefinitionKind::Field => ("property", 0),
        DefinitionKind::Case => ("enumMember", 0),
        DefinitionKind::Service | DefinitionKind::Context => ("namespace", 0),
        DefinitionKind::Component => ("component", 0),
        DefinitionKind::Cell => match member_word(&analysis.project, definition.span) {
            Some("event") => ("event", 0),
            Some("state") => ("state", 0),
            Some("property") => ("property", 0),
            Some("token") => ("token", 0),
            None if is_phase(&analysis.project, definition.span) => ("enumMember", 0),
            _ => ("property", READONLY),
        },
        DefinitionKind::TypeParam => ("typeParameter", 0),
        DefinitionKind::Param => ("parameter", 0),
        DefinitionKind::Let => ("variable", READONLY),
        DefinitionKind::Var => ("variable", 0),
        // Templates, themes, gestures and apps.
        DefinitionKind::Other => ("class", 0),
    };
    (number(name), modifiers)
}

/// Whether a function belongs to values, also of types that have no declaration, such as lists.
fn has_self(analysis: &Analysis, definition: &Definition) -> bool {
    let Meaning::Func(id) = definition.meaning else {
        return false;
    };
    let func = &analysis.checked.program.funcs[id];
    let first = func.locals.raw.get(func.captures as usize);
    func.params > 0 && first.is_some_and(|param| param.name == "self")
}

/// Writes places as the protocol wants them: each relative to the one before.
struct Writer<'a> {
    question: &'a Question<'a>,
    line: u32,
    character: u32,
    out: Vec<u32>,
}

impl<'a> Writer<'a> {
    fn new(question: &'a Question<'a>) -> Self {
        Self {
            question,
            line: 0,
            character: 0,
            out: Vec::new(),
        }
    }

    fn add(&mut self, span: Span, kind: u32, modifiers: u32) {
        let at = to_editor(self.question.source(), span.start);
        let text = &self.question.text()[span.start as usize..span.end as usize];
        if at.line != self.line {
            self.character = 0;
        }
        let length = text.encode_utf16().count() as u32;
        let place = [at.line - self.line, at.character - self.character];
        self.out.extend(place);
        self.out.extend([length, kind, modifiers]);
        self.line = at.line;
        self.character = at.character;
    }
}

/// What clients have for their documents, to tell them only what is different.
#[derive(Debug, Default)]
pub struct Colored {
    documents: HashMap<String, (u64, Vec<u32>)>,
    last: u64,
}

impl Colored {
    /// The answer for a document: all colors, or how they differ from those that the client has.
    pub fn reply(&mut self, uri: &str, before: Option<&str>, data: Vec<u32>) -> Json {
        self.last += 1;
        let id = self.last.to_string();
        let old = self.documents.get(uri);
        let old = old.filter(|(id, _)| before == Some(id.to_string().as_str()));
        let reply = match old {
            None => obj! { "resultId" => id, "data" => data.clone() },
            Some((_, old)) => {
                let edits: Vec<Json> = difference(old, &data).into_iter().collect();
                obj! { "resultId" => id, "edits" => edits }
            }
        };
        self.documents.insert(uri.to_owned(), (self.last, data));
        reply
    }

    /// Forgets a document that was closed.
    pub fn forget(&mut self, uri: &str) {
        self.documents.remove(uri);
    }
}

fn difference(old: &[u32], new: &[u32]) -> Option<Json> {
    if old == new {
        return None;
    }
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - start;
    let ends = old.iter().rev().zip(new.iter().rev());
    let end = ends.take(most).take_while(|(a, b)| a == b).count();
    Some(obj! {
        "start" => start,
        "deleteCount" => old.len() - end - start,
        "data" => new[start..new.len() - end].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn differences() {
        let mut colored = Colored::default();
        let first = colored.reply("a", None, vec![1, 2, 3]);
        assert_eq!(first.to_string(), r#"{"resultId":"1","data":[1,2,3]}"#);
        let second = colored.reply("a", Some("1"), vec![1, 9, 9, 3]);
        let wanted = r#"{"resultId":"2","edits":[{"start":1,"deleteCount":1,"data":[9,9]}]}"#;
        assert_eq!(second.to_string(), wanted);
        let same = colored.reply("a", Some("2"), vec![1, 9, 9, 3]);
        assert_eq!(same.to_string(), r#"{"resultId":"3","edits":[]}"#);
        // It has something else than what the server remembers.
        let whole = colored.reply("a", Some("1"), vec![1]);
        assert_eq!(whole.to_string(), r#"{"resultId":"4","data":[1]}"#);
    }
}
