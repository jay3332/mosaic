//! The parameters of a call while it is being written.

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::{Called, Parameter};
use mosaic_syntax::ast::{Arg, ArgKind, ExprKind};
use mosaic_syntax::token::TokenKind;

use crate::analysis::Analysis;
use crate::declared::{default_of, docs, short};
use crate::protocol::{Problem, Reply, markdown};
use crate::question::Question;
use crate::walk::{Node, visit};

/// Answers `textDocument/signatureHelp`.
pub fn reply(question: &Question) -> Reply {
    let offset = question.offset()?;
    let mut found = None;
    for at in places(question, offset) {
        let looked = Analysis::here(question.project.clone(), at, question.stop);
        found = Some(looked.ok_or(Problem::Canceled)?);
        if found.as_ref().is_some_and(|(_, here)| here.call.is_some()) {
            break;
        }
    }
    let Some((analysis, here)) = found else {
        return Ok(Json::Null);
    };
    let Some(called) = &here.call else {
        return Ok(Json::Null);
    };
    let active = active(question, &analysis, called, offset);
    let mut label = Label::default();
    let definition = analysis
        .index()
        .definition_at(called.name.file, called.name.start);
    label.add(analysis.text(called.name));
    label.add("(");
    let own = called.params.iter().take(called.own_params);
    // What every view has is shown when it is used.
    let shared = active.filter(|i| *i >= called.own_params);
    let shown = own.chain(shared.and_then(|i| called.params.get(i)));
    let mut parts = Vec::new();
    let mut active_shown = None;
    for (i, param) in shown.enumerate() {
        if i > 0 {
            label.add(", ");
        }
        if active == Some(i) || (i == called.own_params && shared.is_some()) {
            active_shown = Some(parts.len());
        }
        let start = label.units;
        label.add(&text(&analysis, param));
        let docs = param.definition.map(|id| docs(&analysis, id));
        let docs = docs.unwrap_or_default();
        parts.push(obj! {
            "label" => vec![start, label.units],
            "documentation" => match docs.is_empty() {
                true => Json::Null,
                false => markdown(docs),
            },
        });
    }
    for event in called.events.iter().take(called.own_events) {
        if !parts.is_empty() || event.name != called.events[0].name {
            label.add(", ");
        }
        label.add(&format!("on {}", event.name));
    }
    label.add(")");
    if let Some(gives) = called.gives.map(|ty| analysis.show(ty)) {
        label.add(&format!(" -> {gives}"));
    }
    let docs = definition.map(|id| docs(&analysis, id)).unwrap_or_default();
    // A number behind the last one says that none is meant.
    let active = active_shown.unwrap_or(parts.len());
    let signature = obj! {
        "label" => label.text,
        "documentation" => match docs.is_empty() {
            true => Json::Null,
            false => markdown(docs),
        },
        "parameters" => parts,
        "activeParameter" => active,
    };
    Ok(obj! {
        "signatures" => vec![signature],
        "activeSignature" => 0,
        "activeParameter" => active,
    })
}

/// `busy: bool = false`, with the type that it has in this call.
/// Where to look for a call around a position.
fn places(question: &Question, offset: u32) -> Vec<Span> {
    let at = |start: u32, end: u32| Span::new(question.file(), start, end);
    let tokens = question.parsed().tokens.iter().rev();
    let mut before = tokens.filter(|token| token.span.end <= offset && !token.span.is_empty());
    match before.next() {
        // After its parentheses a call is over, and the one around it goes on.
        Some(token) if token.kind == TokenKind::RParen && token.span.end == offset => {
            vec![at(offset, offset + 1)]
        }
        // A call that isn't closed yet ends with its last token.
        Some(token)
            if matches!(
                token.kind,
                TokenKind::Comma | TokenKind::LParen | TokenKind::Colon
            ) && token.span.end < offset =>
        {
            vec![at(offset, offset), at(token.span.end, token.span.end)]
        }
        _ => vec![at(offset, offset)],
    }
}

fn text(analysis: &Analysis, param: &Parameter) -> String {
    let mut text = param.name.to_string();
    if let Some(ty) = param.ty {
        if !text.is_empty() {
            text.push_str(": ");
        }
        text.push_str(&analysis.show(ty));
    }
    if param.is_optional {
        let default = default_of(&analysis.project, param.declared);
        text.push_str(" = ");
        text.push_str(default.map_or("…", |span| short(analysis.text(span))));
    }
    text
}

/// The parameter whose value stands at a position, or would.
fn active(question: &Question, analysis: &Analysis, called: &Called, offset: u32) -> Option<usize> {
    let mut args: &[Arg] = &[];
    visit(&question.parsed().module, &mut |node| {
        if let Node::Expr(expr) = node
            && let ExprKind::Call(call) = &expr.kind
            && call.args_span == Some(called.parens)
        {
            args = call.args.as_deref().unwrap_or_default();
        }
    });
    let mut params = called.params.iter();
    let next = || {
        let mut own = called.params.iter().take(called.own_params);
        own.position(|param| !param.is_given)
    };
    let arg = args.iter().find(|arg| {
        // A space after `gap:` still belongs to it, up to the next comma.
        let text = question.text();
        let after = text.get(arg.span.end as usize..offset as usize);
        arg.span.touches(offset) || after.is_some_and(|t| t.trim().is_empty())
    });
    match arg.map(|arg| &arg.kind) {
        Some(ArgKind::Value {
            name: Some(name), ..
        }) => params.position(|param| param.name == name.name),
        Some(ArgKind::Value { value, .. }) => {
            let arguments = &analysis.index().arguments;
            let of = arguments.iter().find(|(span, _)| *span == value.span);
            let Some((_, of)) = of else {
                // It is still being written, and can become a name.
                return next();
            };
            let declared = analysis.definition(*of).span;
            params.position(|param| param.declared == declared)
        }
        Some(_) => None,
        None => next(),
    }
}

/// Text with its length as the protocol counts it.
#[derive(Default)]
struct Label {
    text: String,
    units: usize,
}

impl Label {
    fn add(&mut self, text: &str) {
        self.text.push_str(text);
        self.units += text.encode_utf16().count();
    }
}
