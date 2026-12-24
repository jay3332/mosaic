//! The same thing elsewhere in a document, and where it is changed.

use std::collections::HashSet;
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::DefinitionKind;
use mosaic_syntax::ast::{Expr, ExprKind, StmtKind};

use crate::analysis::Analysis;
use crate::hover::name_at;
use crate::protocol::{Reply, range};
use crate::question::Question;
use crate::walk::{Node, visit};

/// Answers `textDocument/documentHighlight`.
pub fn reply(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let Some((_, id)) = name_at(analysis, question, question.offset()?) else {
        return Ok(Json::Null);
    };
    let mut written: HashSet<Span> = HashSet::new();
    let definition = analysis.definition(id);
    if !matches!(
        definition.kind,
        DefinitionKind::Module | DefinitionKind::Component
    ) {
        written.insert(definition.span);
    }
    visit(&question.parsed().module, &mut |node| {
        if let Node::Stmt(stmt) = node
            && let StmtKind::Assign { target, .. } = &stmt.kind
        {
            written.extend(changed(target));
        }
    });
    let file = question.file();
    let found = analysis.index().references_to(id);
    let found = found.filter(|span| span.file == file && !span.is_empty());
    let found = found.map(|span| {
        let kind = if written.contains(&span) { 3 } else { 2 };
        obj! { "range" => range(question.source(), span), "kind" => kind }
    });
    Ok(Json::Arr(found.collect()))
}

/// The name of what an assignment changes: `a.b[1] = c` changes `b`.
fn changed(target: &Expr) -> Option<Span> {
    match &target.kind {
        ExprKind::Name(_) => Some(target.span),
        ExprKind::Member { name, .. } => Some(name.span),
        ExprKind::Index(of, _) | ExprKind::Paren(of) => changed(of),
        _ => None,
    }
}
