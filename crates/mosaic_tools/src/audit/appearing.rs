//! What appears at the pointer or with the focus, as 1.4.13 has it: whether it stays while the pointer is on it, and whether Escape closes it.

use std::collections::HashMap;

use mosaic_abi::{EventId, Live, NodeKind, PropId, Role};
use mosaic_base::Span;
use mosaic_interp::Trap;
use mosaic_interp::tools::{Action, Keys, Session, Target};
use mosaic_scene::{
    AssistAction, Button, Input, Modifiers, NamedKey, NodeId, Point, PointerAction, PointerKind,
    Scene, Value,
};

use super::running::{Seen, place};
use super::views::{around, contents, inside, meet, role};
use super::walk::whereabouts;
use crate::stage::Stage;

/// Within this time something appears or goes away again, in ms.
const SOON: f64 = 1500.0;

/// So often a place in the source is tried. Not everything that it makes shows something.
const TRIES: usize = 3;

/// What to do.
const ESCAPE: &str = "Give the `Layer` an `on dismiss` that closes it.";
const HOVER: &str = "Close it a while after the pointer has left, and not while it is on what is in the layer. `Tooltip` does that for a \
                     few words, and a `Layer` with `hover_only: true` for anything else.";

/// What makes something appear.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum By {
    Pointer,
    Focus,
}

/// How often places in the source were tried, in all states: where the program makes a view, and where the library or the program does.
pub(super) type Tried = HashMap<(Span, Option<Span>, By), usize>;

/// Puts the pointer on whatever may react to it, and gives the focus to what had it on the way with Tab. The window may be another one
/// after that.
pub(super) fn look(stage: &mut Stage, stops: &[NodeId], tried: &mut Tried, found: &mut Vec<Seen>) {
    let start = whereabouts(stage.session());
    for (node, by) in what_may_show(stage.session().scene(), stops) {
        if !stage.session().scene().is_placed(node) {
            continue;
        }
        let Some(own) = place(stage, Some(node)) else {
            continue;
        };
        let key = (own, stage.session().source_of(node), by);
        let times = tried.entry(key).or_default();
        if *times >= TRIES {
            continue;
        }
        *times += 1;
        match try_one(stage, node, by) {
            Ok(None) => {}
            Ok(Some((span, wrong))) => {
                *times = TRIES;
                if let Some((message, change)) = wrong {
                    found.push(Seen::of("1.4.13", message, &change, span.or(Some(own))));
                }
            }
            Err(_) => return,
        }
        if whereabouts(stage.session()) != start {
            return;
        }
    }
}

/// The views that something may appear for, those with a tooltip first.
fn what_may_show(scene: &Scene, stops: &[NodeId]) -> Vec<(NodeId, By)> {
    let has_hint = |node: NodeId| {
        let mut parts = scene.children(node);
        parts.any(|part| {
            scene.kind(part) == Some(NodeKind::Layer)
                && scene.prop(part, PropId::HoverOnly) == Value::Bool(true)
        })
    };
    let hears = |node: NodeId, event: EventId| {
        has_hint(node) || scene.listens(node, event) || scene.is_asked_about(node)
    };
    let all = inside(scene, scene.root(), &[]).into_iter();
    let pointed = all
        .filter(|node| hears(*node, EventId::Hover))
        .map(|node| (node, By::Pointer));
    let stops = stops.iter().copied().filter(|stop| scene.is_placed(*stop));
    let focused = stops
        .filter(|stop| around(scene, *stop).any(|node| hears(node, EventId::Focus)))
        .map(|node| (node, By::Focus));
    let mut all: Vec<(NodeId, By)> = pointed.chain(focused).collect();
    all.sort_by_key(|(node, _)| !around(scene, *node).any(has_hint));
    all
}

/// Where the program makes what has appeared, and what is wrong with it, with what to do about that.
type Came = (Option<Span>, Option<(String, String)>);

/// Nothing if nothing has appeared. The error is that the program has stopped.
fn try_one(stage: &mut Stage, node: NodeId, by: By) -> Result<Option<Came>, Trap> {
    let before = open(stage.session());
    leave(stage.session())?;
    // What comes or goes by itself has nothing to do with it.
    let still = open(stage.session());
    if still.iter().any(|layer| !before.contains(layer)) {
        return Ok(None);
    }
    if !show(stage.session(), node, by)? {
        return Ok(None);
    }
    let new = |session: &mut Session| -> Vec<NodeId> {
        let now = open(session).into_iter();
        now.filter(|layer| !still.contains(layer)).collect()
    };
    let came = new(stage.session());
    let Some(first) = came.first() else {
        return Ok(None);
    };
    let span = place(stage, Some(*first));
    let mut goes = false;
    if by == By::Pointer
        && let Some(at) = place_in(stage.session().scene(), *first)
    {
        point(stage.session(), PointerAction::Move, at);
        stage.session().advance(SOON)?;
        goes = new(stage.session()).is_empty();
        leave(stage.session())?;
        show(stage.session(), node, by)?;
    }
    let came = new(stage.session());
    // The second time it isn't there, so it came by itself just then, as a message does.
    if came.is_empty() {
        return Ok(None);
    }
    let has_to_close = has_to_close(stage.session().scene(), &came);
    let mut stays = false;
    if has_to_close {
        let escape = Keys {
            named: NamedKey::Escape,
            text: String::new(),
            modifiers: Modifiers::default(),
        };
        stage.session().act(&Action::Press(escape))?;
        stage.session().advance(SOON)?;
        stays = !new(stage.session()).is_empty();
    }
    let at = match by {
        By::Pointer => "at the pointer",
        By::Focus => "with the focus",
    };
    let (message, change) = match (goes, stays) {
        (true, true) => (
            "what appears here at the pointer covers something and isn't closed by Escape, and it goes away when the pointer moves onto it"
                .to_owned(),
            [ESCAPE, HOVER].join(" "),
        ),
        (true, false) => (
            "what appears here at the pointer goes away when the pointer moves onto it".to_owned(),
            HOVER.to_owned(),
        ),
        (false, true) => (
            format!("what appears here {at} covers something and isn't closed by Escape"),
            ESCAPE.to_owned(),
        ),
        (false, false) => return Ok(Some((span, None))),
    };
    Ok(Some((span, Some((message, change)))))
}

fn open(session: &mut Session) -> Vec<NodeId> {
    session.scene().open_layers().collect()
}

/// Takes the pointer out of the window and the focus from everything.
fn leave(session: &mut Session) -> Result<(), Trap> {
    session.scene().focus(None, false);
    point(session, PointerAction::Leave, Point::default());
    session.advance(SOON)
}

fn point(session: &mut Session, action: PointerAction, position: Point) {
    session.input(Input::Pointer {
        // The scene takes its own time then.
        time: f64::NAN,
        action,
        position,
        kind: PointerKind::Mouse,
        id: 0,
        button: Button::Primary,
        pressure: 0.0,
        modifiers: Modifiers::default(),
    });
}

/// Does what may make something appear. False if nobody could do it now.
fn show(session: &mut Session, node: NodeId, by: By) -> Result<bool, Trap> {
    match by {
        By::Pointer => {
            if let Err(trap) = session.act(&Action::Hover(Target::View(node))) {
                return match session.stopped() {
                    Some(_) => Err(trap),
                    // Something is in front of it.
                    None => Ok(false),
                };
            }
        }
        By::Focus => {
            if !session.scene().is_placed(node) {
                return Ok(false);
            }
            // A tooltip doesn't come if the program moves the focus.
            session.input(Input::Assist {
                node: node.to_u64(),
                action: AssistAction::Focus,
            });
        }
    }
    session.advance(SOON)?;
    Ok(true)
}

/// A place in a layer that says something.
fn place_in(scene: &Scene, layer: NodeId) -> Option<Point> {
    let (at, size) = contents(scene, layer, &[]).into_iter().next()?;
    Some(Point::new(
        at.x + size.width / 2.0,
        at.y + size.height / 2.0,
    ))
}

/// Whether there has to be a way to close it: it covers something, and doesn't say what is wrong with something that was entered.
fn has_to_close(scene: &Scene, layers: &[NodeId]) -> bool {
    let mut parts = layers.iter().flat_map(|layer| inside(scene, *layer, &[]));
    let is_said = |node: NodeId| match scene.prop(node, PropId::Live) {
        Value::Enum(live) => live != Live::Off as u8,
        _ => false,
    };
    if parts.any(|node| is_said(node) || matches!(role(scene, node), Role::Alert | Role::Status)) {
        return false;
    }
    // The layer itself is larger by the distance to what it belongs to.
    let bubbles = layers.iter().flat_map(|layer| scene.children(*layer));
    let bubbles: Vec<_> = bubbles
        .filter_map(|part| scene.visible_part(part))
        .collect();
    let covered = contents(scene, scene.root(), layers);
    covered
        .iter()
        .any(|area| bubbles.iter().any(|bubble| meet(area, bubble)))
}
