//! What somebody does with a program: as actions are written, and as they are sent, where views have numbers.

use mosaic_interp::tools::{Action, Given, Keys, Session, Target};
use mosaic_live::{Act, Named, Refused};
use mosaic_scene::{Modifiers, NamedKey, NodeId, Point, Size};

use super::{Origin, secrets, state};

/// The views that a name can mean, in the order of the screen.
pub(super) fn find(session: &mut Session, named: &Named) -> Vec<NodeId> {
    match named {
        Named::Role(role, label) => session.find(&Target::Role(*role, label.clone())),
        Named::Id(id) => session.find(&Target::Id(id.clone())),
        Named::Text(text) => session.find(&Target::Text(text.clone())),
        Named::Field(text) => session.fields(text),
    }
}

/// How to ask for the views that a target can mean, and which one of them it means: the first, the second, …
pub fn named(target: &Target) -> (Named, Option<usize>) {
    match target {
        Target::Role(role, label) => (Named::Role(*role, label.clone()), None),
        Target::Id(id) => (Named::Id(id.clone()), None),
        Target::Text(text) => (Named::Text(text.clone()), None),
        Target::Nth(target, nth) => (named(target).0, Some(*nth)),
        // Nobody can write this one.
        Target::View(node) => (Named::Id(node.to_u64().to_string()), None),
    }
}

/// An action as it is sent, for a view that was found before if it is about one. Nothing for one that only waits, or that needs a view and
/// has none.
pub fn act_of(action: &Action, view: Option<u64>) -> Option<Act> {
    let by = |by: &Point| [by.x, by.y];
    Some(match action {
        Action::Click(_) => Act::Click {
            view: view?,
            times: 1,
        },
        Action::DoubleClick(_) => Act::Click {
            view: view?,
            times: 2,
        },
        Action::ContextMenu(_) => Act::ContextMenu(view?),
        Action::Hover(_) => Act::Hover(view?),
        Action::Focus(_) => Act::Focus(view?),
        Action::Type(target, text) => Act::Type {
            view: match target {
                Some(_) => Some(view?),
                None => None,
            },
            text: text.clone(),
        },
        Action::Press(keys) => Act::Press(sent(keys)),
        Action::Shortcut(key, shift) => Act::Press(mosaic_live::Keys {
            key: key.clone(),
            shift: *shift,
            command: true,
            ..mosaic_live::Keys::default()
        }),
        Action::Drag(_, far) => Act::Drag {
            view: view?,
            by: by(far),
        },
        Action::Scroll(_, far) => Act::Scroll {
            view: view?,
            by: by(far),
        },
        Action::Wait(_) | Action::WaitFor(..) => return None,
        Action::Resize(size) => Act::Resize([size.width, size.height]),
        Action::Back => Act::Back,
        Action::Set(cell, value) => Act::Set {
            cell: cell.clone(),
            value: match value {
                Given::Json(json) => json.clone(),
                // Nobody can write this one.
                Given::Data(_) => return None,
            },
        },
    })
}

fn sent(keys: &Keys) -> mosaic_live::Keys {
    let Modifiers {
        shift,
        control,
        alt,
        meta,
    } = keys.modifiers;
    let key = match keys.named {
        NamedKey::Character => keys.text.clone(),
        _ => Keys {
            modifiers: Modifiers::default(),
            ..keys.clone()
        }
        .to_string(),
    };
    mosaic_live::Keys {
        key,
        shift,
        control,
        alt,
        meta,
        command: false,
    }
}

/// An action as the session does it.
fn action_of(act: &Act) -> Result<Action, String> {
    let on = |view: &u64| match NodeId::from_u64(*view) {
        Some(view) => Ok(Target::View(view)),
        None => Err(format!("no view has the number {view}")),
    };
    let far = |by: &[f32; 2]| Point::new(by[0], by[1]);
    Ok(match act {
        Act::Click { view, times: 1 } => Action::Click(on(view)?),
        Act::Click { view, times: 2 } => Action::DoubleClick(on(view)?),
        Act::Click { times, .. } => return Err(format!("nobody clicks {times} times")),
        Act::ContextMenu(view) => Action::ContextMenu(on(view)?),
        Act::Hover(view) => Action::Hover(on(view)?),
        Act::Focus(view) => Action::Focus(on(view)?),
        Act::Type { view, text } => Action::Type(view.as_ref().map(on).transpose()?, text.clone()),
        Act::Press(keys) if keys.command => Action::Shortcut(keys.key.clone(), keys.shift),
        Act::Press(keys) => {
            let plain = Keys::parse(&keys.key).map_err(|wrong| wrong.0)?;
            Action::Press(Keys {
                modifiers: Modifiers {
                    shift: keys.shift,
                    control: keys.control,
                    alt: keys.alt,
                    meta: keys.meta,
                },
                ..plain
            })
        }
        Act::Drag { view, by } => Action::Drag(on(view)?, far(by)),
        Act::Scroll { view, by } => Action::Scroll(on(view)?, far(by)),
        Act::Resize([width, height]) => Action::Resize(Size::new(*width, *height)),
        Act::Back => Action::Back,
        Act::Set { cell, value } => Action::Set(cell.clone(), Given::Json(value.clone())),
    })
}

/// What came of an action.
#[derive(Clone, Debug, Default)]
pub struct Acted {
    /// Why it wasn't done.
    pub refused: Option<Refused>,
    /// What was typed or set is a password.
    pub is_secret: bool,
}

/// Does something with the window of a session, and says why if that can't be done. If the program stops because of it, that is said by
/// itself.
pub fn act(session: &mut Session, origin: Origin<'_>, act: &Act) -> Acted {
    let mut is_secret = false;
    let refused = try_to(session, origin, act, &mut is_secret);
    Acted { refused, is_secret }
}

fn try_to(
    session: &mut Session,
    origin: Origin<'_>,
    act: &Act,
    is_secret: &mut bool,
) -> Option<Refused> {
    let refused = |why: String| Refused {
        why,
        ..Refused::default()
    };
    let action = match action_of(act) {
        Ok(Action::Set(name, value)) => {
            state::find(session, origin, &name).map(|cell| Action::Set(cell, value))
        }
        other => other,
    };
    let action = match action {
        Ok(action) => action,
        Err(why) => return Some(refused(why)),
    };
    *is_secret = secrets::types_secret(session, &action);
    let done = session.act(&action);
    *is_secret |= secrets::sets_secret(session, &action);
    let Err(trap) = done else {
        return None;
    };
    if session.stopped().is_some() {
        return None;
    }
    // The first line says what is wrong, and others what is on the screen.
    let why = trap.message().lines().next().unwrap_or_default();
    let refusal = refused(why.trim_end_matches(". On the screen are:").to_owned());
    let view = match act {
        Act::Click { view, .. }
        | Act::ContextMenu(view)
        | Act::Hover(view)
        | Act::Focus(view)
        | Act::Drag { view, .. }
        | Act::Scroll { view, .. }
        | Act::Type {
            view: Some(view), ..
        } => NodeId::from_u64(*view),
        _ => None,
    };
    let Some(view) = view else {
        return Some(refusal);
    };
    let is_gone = session.find(&Target::View(view)).is_empty();
    let scene = session.scene();
    let middle = scene
        .visible_part(view)
        .map(|(at, size)| Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0));
    let hit = middle.and_then(|middle| scene.view_at(middle));
    Some(Refused {
        hit: super::around(session, hit),
        is_gone,
        ..refusal
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every action does the same when it is sent.
    #[test]
    fn actions_come_back() {
        let text = "click \"Save\"; double_click #a; context_menu #a; hover button \"x\"; focus \"a\"; type \"b\"; \
                    type #a \"b\"; press enter; press shift+a; press control+alt+page_down; press \"+\"; \
                    shortcut s; drag \"a\" 10,20; scroll \"a\" 30; resize 390x844; back; set count 5";
        let number = 1 << 32 | 7;
        let view = Target::View(NodeId::from_u64(number).expect("a view can have it"));
        for action in Action::parse_all(text).expect("these are actions") {
            let act = act_of(&action, Some(number)).expect("it doesn't only wait");
            let back = action_of(&act).expect("it can be done");
            // Only the view has a number now.
            let same = match action {
                Action::Click(_) => Action::Click(view.clone()),
                Action::DoubleClick(_) => Action::DoubleClick(view.clone()),
                Action::ContextMenu(_) => Action::ContextMenu(view.clone()),
                Action::Hover(_) => Action::Hover(view.clone()),
                Action::Focus(_) => Action::Focus(view.clone()),
                Action::Drag(_, by) => Action::Drag(view.clone(), by),
                Action::Scroll(_, by) => Action::Scroll(view.clone(), by),
                Action::Type(Some(_), text) => Action::Type(Some(view.clone()), text),
                other => other,
            };
            assert_eq!(back, same);
        }
    }
}
