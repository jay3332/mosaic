//! Handlers for clicks that do nothing.
//!
//! `Link` of the library says when it was pressed, and most programs don't want to know that. All that its handler does then is to send on an event that
//! nobody handles. The script would have to be there for that, although browsers follow links by themselves. A `Button` that is a link is the same, but for
//! its event, which somebody has to handle: it gets a handler without anything in it.

use std::collections::HashSet;

use mosaic_abi::{Address, EventId, PropId};
use mosaic_ir::{
    CompId, Const, Expr, ExprKind, FuncBody, FuncId, Handler, HandlerEvent, Program, StmtKind,
};

use super::element::{constant, has};
use super::plan::Plan;

/// The event of its component that a function sends and does nothing else, and what it sends.
pub(super) fn sends(program: &Program, id: FuncId) -> Option<(u32, &[Expr])> {
    let FuncBody::Expr(body) = &program.funcs[id].body else {
        return None;
    };
    let mut e: &Expr = body;
    loop {
        e = match &e.kind {
            ExprKind::Block(stmts, Some(value)) if stmts.is_empty() => value,
            ExprKind::Block(stmts, None) => match &**stmts {
                [stmt] => match &stmt.kind {
                    StmtKind::Expr(only) => only,
                    _ => return None,
                },
                _ => return None,
            },
            ExprKind::Emit(event, args) => return Some((*event, args)),
            _ => return None,
        }
    }
}

/// Whether there is nothing in a function.
fn is_empty(program: &Program, id: FuncId) -> bool {
    let FuncBody::Expr(body) = &program.funcs[id].body else {
        return false;
    };
    let mut e: &Expr = body;
    loop {
        e = match &e.kind {
            ExprKind::Block(stmts, value) if stmts.is_empty() => match value {
                Some(value) => value,
                None => return true,
            },
            ExprKind::Const(_) => return true,
            _ => return false,
        }
    }
}

/// The functions of handlers for clicks without which everything would be the same.
pub(super) fn silent(plan: &Plan<'_>) -> HashSet<FuncId> {
    let mut out = HashSet::new();
    let is_click = |handler: &&Handler| handler.event == HandlerEvent::Scene(EventId::Click);
    // Handlers that a call adds to a view run after its own.
    let mut uses = plan.uses.iter();
    if uses.any(|of| of.usage.outer_handlers.iter().any(|one| is_click(&one))) {
        return out;
    }
    let program = plan.program;
    let heard = heard(plan);
    let does_nothing = |comp: CompId, id: FuncId| {
        sends(program, id).is_some_and(|(event, args)| {
            let is_plain = |arg: &Expr| matches!(arg.kind, ExprKind::Local(_) | ExprKind::Const(_));
            args.iter().all(is_plain) && !heard.contains(&(comp, event))
        })
    };
    // Without a link, or with one that can lead nowhere, a click would go to what is around, if that wants it.
    let mut others = Vec::new();
    let mut takes_clicks = false;
    for of in &plan.nodes {
        let address = constant(&of.style, PropId::Href).map(|e| &e.kind);
        let leads_somewhere = match address {
            Some(ExprKind::Const(Const::Str(address))) => {
                Some(Address::read(address.as_str()).is_some())
            }
            _ => None,
        };
        let is_link = has(&of.style, PropId::Href) && leads_somewhere != Some(false);
        takes_clicks |= is_link && of.element.tag != "a";
        for handler in of.node.handlers.iter().filter(is_click) {
            if !does_nothing(of.comp, handler.func) {
                takes_clicks = true;
            } else if is_link && leads_somewhere == Some(true) {
                out.insert(handler.func);
            } else {
                others.push(handler.func);
            }
        }
    }
    if !takes_clicks {
        out.extend(others);
    }
    out
}

/// The events of components that somebody handles. A handler that only sends on another event counts if somebody handles that one.
fn heard(plan: &Plan<'_>) -> HashSet<(CompId, u32)> {
    let mut heard = HashSet::new();
    let mut sent = Vec::new();
    for of in &plan.uses {
        for handler in &of.usage.handlers {
            let HandlerEvent::Comp(event) = handler.event else {
                continue;
            };
            let event = (of.usage.comp, event);
            match sends(plan.program, handler.func) {
                Some((next, _)) => sent.push((event, (of.comp, next))),
                None if is_empty(plan.program, handler.func) => {}
                None => {
                    heard.insert(event);
                }
            }
        }
    }
    loop {
        let before = heard.len();
        for (event, next) in &sent {
            if heard.contains(next) {
                heard.insert(*event);
            }
        }
        if heard.len() == before {
            return heard;
        }
    }
}
