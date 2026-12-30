//! What is typed into a field for a password stays in the program: tools hear `•••`, wherever it has gone from there. See
//! [`Secrets`](mosaic_interp::tools::Secrets). So does what says in a request who somebody is: see [`without_secrets`].

use std::collections::HashSet;

use mosaic_interp::tools::{
    Action, Given, HIDDEN, Handed, Session, hide_secrets, is_credential, without_secrets,
};
use mosaic_live::{Changed, Difference, Moment, Sent};
use mosaic_scene::{NamedKey, NodeId};

/// The word of [`STATES`](mosaic_live::STATES) for a field with a password.
pub(crate) const SECRET: &str = "secret";

/// Takes passwords and credentials out of everything that is said about a program.
pub fn hide(session: &Session, moment: &mut Moment) {
    let secrets = session.secrets();
    let hide = |text: &mut String| hide_secrets(&secrets, text);
    hide(&mut moment.name);
    for window in &mut moment.windows {
        hide(&mut window.name);
        hide(&mut window.title);
    }
    if let Some(refused) = &mut moment.refused {
        hide(&mut refused.why);
    }
    if let Some(waited) = &mut moment.waited {
        waited.open.iter_mut().for_each(|open| hide(&mut open.what));
    }
    for view in &mut moment.views {
        for text in [
            &mut view.id,
            &mut view.label,
            &mut view.text,
            &mut view.value,
            &mut view.placeholder,
            &mut view.hint,
        ] {
            hide(text);
        }
        if let Some(item) = &mut view.item {
            hide(&mut item.label);
        }
    }
    for instance in &mut moment.state {
        // A path has the keys of items.
        hide(&mut instance.name);
        hide(&mut instance.path);
        for cell in &mut instance.cells {
            hide(&mut cell.value);
        }
    }
    let problems = moment.problems.iter_mut();
    problems.for_each(|problem| hide(&mut problem.message));
    let made_up = moment.made_up.iter_mut();
    made_up.for_each(|(_, value)| hide(value));
    moment.waits_for.iter_mut().for_each(hide);
    moment.printed.iter_mut().for_each(hide);
    moment
        .changed
        .iter_mut()
        .for_each(|one| changed(one, &hide));
    sent(&mut moment.sent, &hide);
    let happened = moment.happened.iter_mut();
    happened.for_each(|happened| hide(&mut happened.what));
    for line in &mut moment.log {
        hide(&mut line.what);
        hide(&mut line.data);
        // It can have been hidden when it was noted.
        if line.data.contains(HIDDEN) {
            line.again = 0;
        }
        line.why.iter_mut().for_each(hide);
        line.changed.iter_mut().for_each(|one| changed(one, &hide));
        sent(&mut line.sent, &hide);
    }
    if let Some(stop) = &mut moment.stop {
        hide(&mut stop.message);
        stop.hint.iter_mut().for_each(hide);
    }
}

fn changed(changed: &mut Changed, hide: &dyn Fn(&mut String)) {
    hide(&mut changed.name);
    hide(&mut changed.path);
    for part in &mut changed.parts {
        hide(&mut part.at);
        let is_hidden = is_credential(&part.at);
        let hide = |text: &mut String| match is_hidden {
            true => HIDDEN.clone_into(text),
            false => hide(text),
        };
        match &mut part.kind {
            Difference::Other { from, to } => {
                hide(from);
                hide(to);
            }
            Difference::New { items, .. } | Difference::Gone { items, .. } => {
                items.iter_mut().for_each(hide);
            }
        }
    }
}

fn sent(all: &mut Vec<Sent>, hide: &dyn Fn(&mut String)) {
    for sent in &mut *all {
        hide(&mut sent.name);
        hide(&mut sent.path);
        hide(&mut sent.event);
    }
    // One for each key, so their number would say how long it is. A field with a `selection` sends two in turn.
    let mut known = HashSet::new();
    all.retain_mut(|sent| {
        if !sent.event.contains(HIDDEN) {
            return true;
        }
        sent.before = 0;
        known.insert((sent.path.clone(), sent.event.clone()))
    });
}

/// How an action is written without what is typed or set by it. Nothing for one that does neither.
pub(crate) fn without_text(action: &Action) -> Option<String> {
    Some(match action {
        Action::Type(None, _) => format!("type {HIDDEN}"),
        Action::Type(Some(target), _) => format!("type {target} {HIDDEN}"),
        Action::Paste(None, Handed::Text(_)) => format!("paste {HIDDEN}"),
        Action::Paste(Some(target), Handed::Text(_)) => format!("paste {target} {HIDDEN}"),
        Action::Drop(target, Handed::Text(_)) => format!("drop {target} {HIDDEN}"),
        Action::Press(_) if types_sign(action) => format!("press {HIDDEN}"),
        Action::Hold(_) if types_sign(action) => format!("hold {HIDDEN}"),
        Action::Release(_) if types_sign(action) => format!("release {HIDDEN}"),
        Action::Set(cell, _) => format!("set {cell} {HIDDEN}"),
        _ => return None,
    })
}

/// Whether the key of an action types something.
fn types_sign(action: &Action) -> bool {
    let key = action.key();
    key.is_some_and(|keys| keys.named == NamedKey::Character)
}

/// Whether an action types into a field for a password. Ask before it is done.
pub(crate) fn types_secret(session: &mut Session, action: &Action) -> bool {
    let views = match action {
        Action::Type(Some(target), _) | Action::Paste(Some(target), Handed::Text(_)) => {
            let mut views = session.find(target);
            if let mosaic_live::Named::Text(text) = super::named(target).0 {
                views.extend(session.fields(&text));
            }
            views
        }
        Action::Type(None, _) | Action::Paste(None, Handed::Text(_)) => {
            session.scene().focused().into_iter().collect()
        }
        _ if types_sign(action) => session.scene().focused().into_iter().collect(),
        _ => return false,
    };
    views.into_iter().any(|view| has_field(session, view))
}

/// Whether a view is a field for a password, or has one inside.
fn has_field(session: &mut Session, view: NodeId) -> bool {
    let inside: Vec<NodeId> = session.scene().children(view).collect();
    session.is_secret(view) || inside.into_iter().any(|view| has_field(session, view))
}

/// Whether an action has a password in it, whatever it is typed into or set. Ask after it was done.
pub(super) fn has_secret(session: &Session, action: &Action) -> bool {
    let text = match action {
        Action::Type(_, text)
        | Action::Paste(_, Handed::Text(text))
        | Action::Drop(_, Handed::Text(text)) => text.clone(),
        Action::Set(_, Given::Json(value)) => value.to_string(),
        _ => return false,
    };
    without_secrets(&session.secrets(), &text) != text.as_str()
}

/// Does something with a session as [`Session::act`] does it, and says also how the action is written for others.
pub(crate) fn act_aloud(
    session: &mut Session,
    action: &Action,
) -> (Result<(), mosaic_interp::Trap>, String) {
    let types = types_secret(session, action);
    let done = session.act(action);
    (done, aloud(session, action, types))
}

/// How an action that was done is written for others. `types_secret` is what [`types_secret`] said before it.
pub(crate) fn aloud(session: &Session, action: &Action, types_secret: bool) -> String {
    let text = match types_secret || has_secret(session, action) {
        true => without_text(action),
        false => None,
    };
    text.unwrap_or_else(|| action.to_string())
}
