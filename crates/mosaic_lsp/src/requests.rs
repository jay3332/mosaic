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

const PLAIN: &[(&str, Plain)] = &[
    ("documentSymbol", symbols::of_document),
    ("foldingRange", folding::reply),
    ("selectionRange", selection::reply),
    ("formatting", formatting::whole),
    ("rangeFormatting", formatting::range),
    ("onTypeFormatting", formatting::on_type),
    ("documentColor", colors::reply),
    ("colorPresentation", colors::presentations),
    ("signatureHelp", signature::reply),
];

/// About one place, for which only the declaration around it is checked.
const AROUND: &[(&str, Checked)] = &[
    ("hover", hover::reply),
    ("definition", definition::reply),
    ("typeDefinition", definition::of_type),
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

/// Answers a request.
pub fn reply(server: &mut Answers, method: &str, params: &Json, stop: &AtomicBool) -> Reply {
    let Some(method) = method.strip_prefix("textDocument/") else {
        return match method {
            "workspace/symbol" => symbols::of_workspace(server, params, stop),
            "workspace/textDocumentContent" => content(params),
            "completionItem/resolve" => Ok(server.offered.resolve(params)),
            "mosaic/preview" => {
                let target = target(server, params)?;
                let mut previews = std::mem::take(&mut server.previews);
                let reply = preview::reply(&question(server, target, params, stop), &mut previews);
                server.previews = previews;
                reply
            }
            _ => Err(unknown(method)),
        };
    };
    let plain = PLAIN.iter().find(|(name, _)| *name == method);
    let around = AROUND.iter().find(|(name, _)| *name == method);
    let checked = CHECKED.iter().find(|(name, _)| *name == method);
    let is_tokens = matches!(method, "semanticTokens/full" | "semanticTokens/full/delta");
    let is_known = plain.is_some() || around.is_some() || checked.is_some();
    if !is_known && !is_tokens && method != "completion" {
        return Err(unknown(&format!("textDocument/{method}")));
    }
    let target = target(server, params)?;
    if method == "completion" {
        let before = std::mem::take(&mut server.offered);
        let (reply, offered) = {
            let question = question(server, target, params, stop);
            completion::reply(&question, &before)?
        };
        server.offered = offered;
        return Ok(reply);
    }
    if let Some((_, answer)) = plain {
        return answer(&question(server, target, params, stop));
    }
    if let Some((_, answer)) = around {
        let offset = question(server, target, params, stop).offset()?;
        let at = Span::new(target.file, offset, offset);
        let analysis = server.packages.at(target).around(at, stop)?;
        return answer(&question(server, target, params, stop), &analysis);
    }
    let analysis = server.packages.at(target).near(target.file, stop)?;
    if let Some((_, answer)) = checked {
        return answer(&question(server, target, params, stop), &analysis);
    }
    let data = tokens::whole(&question(server, target, params, stop), &analysis)?;
    let before = params.get("previousResultId").and_then(Json::as_str);
    Ok(server.colored.reply(uri(params)?, before, data))
}

fn unknown(method: &str) -> Problem {
    Problem::Unknown(format!("`{method}` isn't there"))
}

fn target(server: &mut Answers, params: &Json) -> Result<Target, Problem> {
    let uri = uri(params)?;
    let target = match server.documents.get(uri) {
        Some(document) => server.packages.find(document),
        None => server.packages.given(uri),
    };
    target.ok_or_else(|| Problem::Invalid(format!("`{uri}` isn't open")))
}

fn question<'a>(
    server: &'a mut Answers,
    target: Target,
    params: &'a Json,
    stop: &'a AtomicBool,
) -> Question<'a> {
    let project = server.packages.at(target).snapshot();
    Question {
        client: &server.client,
        packages: &server.packages,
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
