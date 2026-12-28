//! Which request is answered by what.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::Project;

use crate::analysis::Analysis;
use crate::answers::Answers;
use crate::packages::Target;
use crate::protocol::{Problem, Reply, uri};
use crate::question::Question;
use crate::{
    actions, colors, completion, definition, folding, formatting, highlight, hints, hover, preview,
    references, rename, selection, signature, symbols, tokens,
};

/// A request that needs only the files.
type Plain = fn(&Question) -> Reply;
/// A request that needs to know what the names in a file mean.
type Checked = fn(&Question, &Arc<Analysis>) -> Reply;

/// About one place, for which only the declaration around it is checked.
const AROUND: &[(&str, Checked)] = &[
    ("hover", hover::reply),
    ("definition", definition::reply),
    ("typeDefinition", definition::of_type),
];

const PLAIN: &[(&str, Plain)] = &[
    ("documentSymbol", symbols::of_document),
    ("foldingRange", folding::reply),
    ("selectionRange", selection::reply),
    ("formatting", formatting::whole),
    ("rangeFormatting", formatting::range),
    ("onTypeFormatting", formatting::on_type),
    ("documentColor", colors::reply),
    ("colorPresentation", colors::presentations),
];

/// About a whole file, or more.
const CHECKED: &[(&str, Checked)] = &[
    ("references", references::reply),
    ("documentHighlight", highlight::reply),
    ("prepareRename", rename::prepare),
    ("rename", rename::reply),
    ("codeAction", actions::reply),
    ("inlayHint", hints::reply),
    ("semanticTokens/range", tokens::range),
];

/// Answers a request about one place, or about what completion has offered. `None` for all others. This is all that a page asks, and
/// what [`reply`] answers besides isn't in its module.
pub fn reply_here(
    answers: &mut Answers,
    method: &str,
    params: &Json,
    stop: &AtomicBool,
) -> Option<Reply> {
    let of_document = method.strip_prefix("textDocument/");
    let around = AROUND.iter().find(|(name, _)| of_document == Some(name));
    Some(match (method, around) {
        ("workspace/textDocumentContent", _) => content(params),
        ("completionItem/resolve", _) => Ok(answers.offered.resolve(params)),
        ("textDocument/completion", _) => complete(answers, params, stop),
        ("textDocument/signatureHelp", _) => target(answers, params)
            .and_then(|target| signature::reply(&question(answers, target, params, stop))),
        (_, Some((_, answer))) => target(answers, params).and_then(|target| {
            let offset = question(answers, target, params, stop).offset()?;
            let at = Span::new(target.file, offset, offset);
            let analysis = answers.packages.at(target).around(at, stop)?;
            answer(&question(answers, target, params, stop), &analysis)
        }),
        _ => return None,
    })
}

/// Answers a request.
pub fn reply(answers: &mut Answers, method: &str, params: &Json, stop: &AtomicBool) -> Reply {
    if let Some(reply) = reply_here(answers, method, params, stop) {
        return reply;
    }
    let Some(of_document) = method.strip_prefix("textDocument/") else {
        return match method {
            "workspace/symbol" => symbols::of_workspace(answers, params, stop),
            "mosaic/preview" => {
                let target = target(answers, params)?;
                let mut previews = std::mem::take(&mut answers.previews);
                let reply = preview::reply(&question(answers, target, params, stop), &mut previews);
                answers.previews = previews;
                reply
            }
            _ => Err(unknown(method)),
        };
    };
    let plain = PLAIN.iter().find(|(name, _)| *name == of_document);
    let checked = CHECKED.iter().find(|(name, _)| *name == of_document);
    let is_tokens = matches!(
        of_document,
        "semanticTokens/full" | "semanticTokens/full/delta"
    );
    if plain.is_none() && checked.is_none() && !is_tokens {
        return Err(unknown(method));
    }
    let target = target(answers, params)?;
    if let Some((_, answer)) = plain {
        return answer(&question(answers, target, params, stop));
    }
    let analysis = answers.packages.at(target).near(target.file, stop)?;
    if let Some((_, answer)) = checked {
        return answer(&question(answers, target, params, stop), &analysis);
    }
    let data = tokens::whole(&question(answers, target, params, stop), &analysis)?;
    let before = params.get("previousResultId").and_then(Json::as_str);
    Ok(answers.colored.reply(uri(params)?, before, data))
}

fn complete(answers: &mut Answers, params: &Json, stop: &AtomicBool) -> Reply {
    let target = target(answers, params)?;
    let before = std::mem::take(&mut answers.offered);
    let (reply, offered) = {
        let question = question(answers, target, params, stop);
        completion::reply(&question, &before)?
    };
    answers.offered = offered;
    Ok(reply)
}

/// The problem with a request that nobody knows.
pub fn unknown(method: &str) -> Problem {
    Problem::Unknown(format!("`{method}` isn't there"))
}

fn target(answers: &mut Answers, params: &Json) -> Result<Target, Problem> {
    let uri = uri(params)?;
    let target = match answers.documents.get(uri) {
        Some(document) => answers.packages.find(document),
        None => answers.packages.given(uri),
    };
    target.ok_or_else(|| Problem::Invalid(format!("`{uri}` isn't open")))
}

fn question<'a>(
    answers: &'a mut Answers,
    target: Target,
    params: &'a Json,
    stop: &'a AtomicBool,
) -> Question<'a> {
    let project = answers.packages.at(target).snapshot();
    Question {
        client: &answers.client,
        packages: &answers.packages,
        target,
        project,
        params,
        stop,
    }
}

/// The text of a file of the library.
fn content(params: &Json) -> Reply {
    let address = params.get("uri").and_then(Json::as_str).unwrap_or_default();
    let shown = crate::uri::to_std(address);
    let library = Project::new();
    let file = shown.and_then(|shown| library.find(&shown));
    let file = file.ok_or_else(|| Problem::Invalid(format!("there is no `{address}`")))?;
    Ok(obj! { "text" => &*library.sources().file(file).text })
}
