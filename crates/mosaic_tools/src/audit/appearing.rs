//! What appears at the pointer or with the focus, as 1.4.13 has it: whether it stays while the pointer is on it, and whether Escape closes it.
//! That is a layer, or a text at the pointer that lies on something else.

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
use super::views::{Area, around, contents, inside, meet, role, text};
use super::walk::whereabouts;
use crate::stage::Stage;

/// Within this time something appears or goes away again, in ms.
const SOON: f64 = 1500.0;

/// What has appeared is still there after this time, if nobody does anything.
const LATER: f64 = 5000.0;

/// Code that goes on more often than this has no end when time passes, so nobody waits [`LATER`] for it.
const OFTEN: f64 = 100.0;

/// So often a place in the source is tried. Not everything that it makes shows something.
const TRIES: usize = 3;

/// What to do.
const ESCAPE: &str = "Give the `Layer` an `on dismiss` that closes it.";
const LAYER: &str = "Show it in a `Layer` with `hover_only: true`, which Escape closes and the pointer can go onto.";
const HOVER: &str = "Close it a while after the pointer has left, and not while it is on what is in the layer. `Tooltip` does that for a \
                     few words, and a `Layer` with `hover_only: true` for anything else.";

const STAY: &str =
    "Keep it as long as the pointer or the focus is there. People need different times to read.";

/// What makes something appear.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum By {
    Pointer,
    Focus,
}

/// How often places in the source were tried, in all states: where the program makes a view, and where the library or the program does.
pub(super) type Tried = HashMap<(Span, Option<Span>, By), usize>;

/// Puts the pointer on whatever may react to it, and gives the focus to what had it on the way with Tab. The window may be another one
/// after that. `settled` are the places of what appears as it should, or with neither of both.
pub(super) fn look(
    stage: &mut Stage,
    stops: &[NodeId],
    tried: &mut Tried,
    found: &mut Vec<Seen>,
    settled: &mut Vec<(&'static str, Span)>,
) {
    let start = whereabouts(stage.session());
    let may_show = what_may_show(stage.session().scene(), stops);
    if !open(stage.session()).is_empty() {
        if leave(stage.session()).is_err() {
            return;
        }
        for layer in open(stage.session()) {
            settled.extend(place(stage, Some(layer)).map(|span| ("1.4.13", span)));
        }
    }
    for (node, by) in may_show {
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
                } else {
                    settled.extend(span.map(|span| ("1.4.13", span)));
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
    let texts = shown_texts(stage.session().scene());
    let never_rests = stage.session().goes_on_within(OFTEN);
    if !show(stage.session(), node, by)? {
        return Ok(None);
    }
    // A message comes and goes at its own time.
    let new = |session: &mut Session| -> Vec<NodeId> {
        let now = open(session).into_iter();
        let now = now.filter(|layer| !still.contains(layer));
        let scene = session.scene();
        now.filter(|layer| !tells(scene, *layer)).collect()
    };
    let came = new(stage.session());
    let Some(first) = came.first() else {
        return match by {
            By::Pointer => try_texts(stage, node, &texts),
            By::Focus => Ok(None),
        };
    };
    let span = place(stage, Some(*first));
    let mut fades = false;
    if !never_rests {
        stage.session().advance(LATER)?;
        fades = new(stage.session()).is_empty();
        if fades {
            leave(stage.session())?;
            show(stage.session(), node, by)?;
        }
    }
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
    let at = match by {
        By::Pointer => "at the pointer",
        By::Focus => "with the focus",
    };
    if fades {
        let message = format!("what appears here {at} goes away by itself after a while");
        return Ok(Some((span, Some((message, STAY.to_owned())))));
    }
    let has_to_close = has_to_close(stage.session().scene(), &came);
    let mut stays = false;
    if has_to_close {
        press_escape(stage.session())?;
        stays = !new(stage.session()).is_empty();
    }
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

/// The same for texts that are no layer, once the pointer is there. `before` are those from before that.
fn try_texts(stage: &mut Stage, node: NodeId, before: &[NodeId]) -> Result<Option<Came>, Trap> {
    let covering = |session: &mut Session| on_something(session.scene(), node, before);
    let Some(first) = covering(stage.session()).first().copied() else {
        return Ok(None);
    };
    let span = place(stage, Some(first));
    let is_new = |scene: &Scene| {
        let now = shown_texts(scene);
        now.iter().any(|text| !before.contains(text))
    };
    let mut goes = false;
    if let Some((at, size)) = stage.session().scene().visible_words(first) {
        let middle = Point::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
        point(stage.session(), PointerAction::Move, middle);
        stage.session().advance(SOON)?;
        goes = !is_new(stage.session().scene());
    }
    leave(stage.session())?;
    // What stays has another reason, and so has what doesn't come a second time.
    if is_new(stage.session().scene()) || !show(stage.session(), node, By::Pointer)? {
        return Ok(None);
    }
    if covering(stage.session()).is_empty() {
        return Ok(None);
    }
    press_escape(stage.session())?;
    let stays = !covering(stage.session()).is_empty();
    let message = match (goes, stays) {
        (true, true) => {
            "the text that appears here at the pointer covers something and isn't closed by Escape, and it goes away when the pointer moves onto it"
        }
        (true, false) => {
            "the text that appears here at the pointer goes away when the pointer moves onto it"
        }
        (false, true) => {
            "the text that appears here at the pointer covers something and isn't closed by Escape"
        }
        (false, false) => return Ok(Some((span, None))),
    };
    let wrong = (message.to_owned(), LAYER.to_owned());
    Ok(Some((span, Some(wrong))))
}

fn press_escape(session: &mut Session) -> Result<(), Trap> {
    let escape = Keys {
        named: NamedKey::Escape,
        text: String::new(),
        modifiers: Modifiers::default(),
    };
    session.act(&Action::Press(escape))?;
    session.advance(SOON)
}

/// The texts that can be seen, without those in layers.
pub(super) fn shown_texts(scene: &Scene) -> Vec<NodeId> {
    let layers: Vec<NodeId> = scene.open_layers().collect();
    let all = inside(scene, scene.root(), &layers).into_iter();
    all.filter(|node| scene.is_placed(*node) && !text(scene, *node).is_empty())
        .filter(|node| scene.visible_part(*node).is_some() && !is_clear(scene, *node))
        .collect()
}

/// Whether nothing of a view is painted, however large it is.
fn is_clear(scene: &Scene, node: NodeId) -> bool {
    around(scene, node).any(|outer| scene.prop(outer, PropId::Opacity) == Value::F32(0.0))
}

/// The texts that weren't there before and lie on something that was: a text, a field, or a picture in the view that the pointer is on. Not
/// on a picture that has texts in front of it anyway, and without messages, which are read out.
fn on_something(scene: &Scene, pointed: NodeId, before: &[NodeId]) -> Vec<NodeId> {
    let new = shown_texts(scene).into_iter();
    let new: Vec<NodeId> = new.filter(|text| !before.contains(text)).collect();
    if new.is_empty() {
        return new;
    }
    let area = |node: &NodeId| scene.visible_words(*node);
    let texts: Vec<Area> = before.iter().filter_map(area).collect();
    let is_free = |picture: &Area| !texts.iter().any(|text| meet(text, picture));
    let layers: Vec<NodeId> = scene.open_layers().collect();
    let all = inside(scene, scene.root(), &layers).into_iter();
    let others = all.filter(|node| scene.is_placed(*node) && !is_clear(scene, *node));
    let others = others.filter_map(|node| {
        let area = area(&node)?;
        let counts = match scene.kind(node)? {
            NodeKind::TextInput => true,
            NodeKind::Image | NodeKind::Canvas => {
                around(scene, node).any(|outer| outer == pointed) && is_free(&area)
            }
            _ => false,
        };
        counts.then_some(area)
    });
    let under: Vec<Area> = texts.iter().copied().chain(others).collect();
    let covers =
        |text: &NodeId| area(text).is_some_and(|area| under.iter().any(|other| meet(&area, other)));
    new.into_iter()
        .filter(|text| !around(scene, *text).any(|outer| is_message(scene, outer)))
        .filter(covers)
        .collect()
}

/// Whether a view is read out when it changes.
pub(super) fn is_message(scene: &Scene, node: NodeId) -> bool {
    let is_live = match scene.prop(node, PropId::Live) {
        Value::Enum(live) => live != Live::Off as u8,
        _ => false,
    };
    is_live || matches!(role(scene, node), Role::Alert | Role::Status)
}

fn open(session: &mut Session) -> Vec<NodeId> {
    session.scene().open_layers().collect()
}

/// Takes the pointer out of the window and the focus from everything.
pub(super) fn leave(session: &mut Session) -> Result<(), Trap> {
    session.scene().focus(None, false);
    point(session, PointerAction::Leave, Point::default());
    session.advance(SOON)
}

pub(super) fn point(session: &mut Session, action: PointerAction, position: Point) {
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

/// Whether there is a message in a layer, such as what is wrong with something that was entered.
fn tells(scene: &Scene, layer: NodeId) -> bool {
    let mut parts = inside(scene, layer, &[]).into_iter();
    parts.any(|node| is_message(scene, node))
}

/// Whether there has to be a way to close it: it covers something.
fn has_to_close(scene: &Scene, layers: &[NodeId]) -> bool {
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
