//! What can't be hit, reached or named, and focus rings that can't be seen.

use mosaic_abi::{Address, Axis, EventId, Interaction, NodeKind, PropId, Role};
use mosaic_layout::Rect;
use mosaic_paint::IRect;

use super::boxes::{inside, is_behind_layer, is_flat};
use super::contrast::Pictures;
use super::problems::{Detail, Found, ProblemKind};
use super::sight::{Control, Sight};
use crate::Value;
use crate::geometry::When;
use crate::node::{Node, bit};
use crate::present::RING;
use crate::sheet::Group;

/// Least size of a control for a mouse and for a finger, in px.
const FOR_MOUSE: f32 = 24.0;
const FOR_FINGER: f32 = 44.0;

/// A ring with less contrast to what is around it can't be seen.
const FAINT: f32 = 1.5;

fn role(sight: &Sight<'_>, n: usize) -> Role {
    let id = sight.scene.nodes.id(sight.all[n].ix);
    sight.tree.get(id).map_or(Role::None, |item| item.role)
}

/// Whether something is a button that does its work as long as the pointer holds it, and hears of no click.
fn is_held(sight: &Sight<'_>, n: usize) -> bool {
    !sight.all[n].is_off
        && sight.node(n).listens(EventId::PointerDown)
        && role(sight, n) == Role::Button
}

/// Finds controls that are too small to hit.
pub(super) fn small(sight: &Sight<'_>, touch: bool, out: &mut Vec<Found>) {
    // A pointer in a terminal is on a whole cell, and nothing is smaller than that.
    if sight.scene.grid.is_cells() {
        return;
    }
    let needed = if touch { FOR_FINGER } else { FOR_MOUSE };
    // The boxes of all controls, in px of the window.
    let mut targets: Vec<(usize, Rect)> = Vec::new();
    for n in 0..sight.all.len() {
        if sight.all[n].is_used() || is_held(sight, n) {
            if sight.node(n).is_boxless() {
                targets.push((n, in_picture(sight, n)));
                continue;
            }
            let around = target(sight, n);
            let mut r = sight.own_box(around);
            if is_flat(sight, around) {
                // What stands out of it can be hit. Without that, nobody sees anything to hit.
                let Some(ink) = sight.all[around].ink else {
                    continue;
                };
                r = ink;
            }
            let r = sight.whole_box(around, &r);
            targets.push((n, in_px(&r, sight.scene.window.scale)));
        }
    }
    for &(n, r) in &targets {
        let seen = &sight.all[n];
        let size = r.width.min(r.height);
        // Everybody knows the thin lines between panes, and the pointer changes over them.
        if seen.is_moving || size >= needed - 0.5 || role(sight, n) == Role::Separator {
            continue;
        }
        let is_text = seen.has_words && !sight.is_painted(n) && !sight.node(n).is_boxless();
        if is_text && has_space(sight, n, &r, needed, &targets) {
            continue;
        }
        out.push(Found::new(ProblemKind::Small, n, size, needed));
    }
}

/// The box in the window around what is seen of a thing in space, which has none of its own. One that can't be seen has that of its scene.
pub(super) fn in_picture(sight: &Sight<'_>, n: usize) -> Rect {
    let geometry = sight.scene.geometry();
    geometry.window_rect(sight.all[n].ix, When::Now)
}

fn in_px(r: &IRect, scale: f32) -> Rect {
    let [left, top] = [r.left, r.top].map(|v| v as f32 / scale);
    Rect::new(
        left,
        top,
        r.width() as f32 / scale,
        r.height() as f32 / scale,
    )
}

/// The outermost view where pressing does something to a control, and to no other: a text field is often a small part
/// of what looks like one.
fn target(sight: &Sight<'_>, n: usize) -> usize {
    let mut found = n;
    for around in sight.around(n) {
        let mut inside = around + 1..sight.all[around].end;
        if inside.any(|at| at != n && sight.all[at].is_used()) {
            break;
        }
        if sight.node(around).listens(EventId::PointerDown) {
            found = around;
        }
    }
    found
}

/// Whether a small control has so much space around it that nothing else is hit instead.
fn has_space(
    sight: &Sight<'_>,
    n: usize,
    own: &Rect,
    needed: f32,
    targets: &[(usize, Rect)],
) -> bool {
    let (x, y) = (own.x + own.width / 2.0, own.y + own.height / 2.0);
    let layer = sight.outermost(n);
    let is_near = |&&(other, ref r): &&(usize, Rect)| {
        let is_related = (n..sight.all[n].end).contains(&other)
            || (other..sight.all[other].end).contains(&n)
            || sight.outermost(other) != layer;
        if is_related {
            return false;
        }
        let dx = (r.x - x).max(x - r.right()).max(0.0);
        let dy = (r.y - y).max(y - r.bottom()).max(0.0);
        dx * dx + dy * dy < needed * needed / 4.0
    };
    !targets.iter().any(|target| is_near(&target))
}

/// Finds controls that don't say what they are.
pub(super) fn nameless(sight: &Sight<'_>, out: &mut Vec<Found>) {
    for n in 0..sight.all.len() {
        let seen = &sight.all[n];
        if !(seen.is_used() || is_held(sight, n)) || seen.is_hidden {
            continue;
        }
        let id = sight.scene.nodes.id(seen.ix);
        let Some(item) = sight.tree.get(id) else {
            continue;
        };
        let is_called_by_texts = !matches!(
            item.role,
            Role::TextField | Role::SearchField | Role::Slider | Role::Stepper | Role::ComboBox
        );
        let is_named = !item.label.is_empty() || (is_called_by_texts && has_name_inside(sight, n));
        if !is_named {
            out.push(Found::new(ProblemKind::NoName, n, 0.0, 0.0));
        }
    }
}

/// Finds links whose address no target follows.
pub(super) fn lost_links(sight: &Sight<'_>, out: &mut Vec<Found>) {
    for (n, seen) in sight.all.iter().enumerate() {
        let spans = sight.scene.nodes.children(seen.ix).iter().copied();
        let spans = spans.filter(|&ix| sight.scene.nodes[ix].kind == NodeKind::Span);
        for ix in std::iter::once(seen.ix).chain(spans) {
            let to = sight.scene.value(ix, PropId::Href);
            if matches!(to, Value::Str(to) if !to.is_empty() && Address::read(&to).is_none()) {
                let mut found = Found::new(ProblemKind::Link, n, 0.0, 0.0);
                found.span = (ix != seen.ix).then_some(ix);
                out.push(found);
            }
        }
    }
}

/// Whether something in a view can be read out, like a text or a picture with a label.
fn has_name_inside(sight: &Sight<'_>, n: usize) -> bool {
    (n + 1..sight.all[n].end).any(|at| {
        let id = sight.scene.nodes.id(sight.all[at].ix);
        let item = sight.tree.get(id);
        item.is_some_and(|item| !item.label.is_empty())
    })
}

/// Finds controls whose commands have the same keys. Two for the same command are fine. Where nobody has told which one a control has, those that
/// are called the same count as that.
pub(super) fn same_keys(sight: &Sight<'_>, out: &mut Vec<Found>) {
    let place = |ix: u32| sight.all.iter().position(|seen| seen.ix == ix);
    let name = |ix: u32| {
        let item = sight.tree.get(sight.scene.nodes.id(ix))?;
        Some(item.label.clone())
    };
    for (first, second) in sight.scene.rivals() {
        let is_same = match (
            sight.scene.command_of(first),
            sight.scene.command_of(second),
        ) {
            (Some(first), Some(second)) => first == second,
            _ => name(first) == name(second),
        };
        if let (Some(at), Some(other)) = (place(second), place(first))
            && !is_same
        {
            out.push(Found::new(ProblemKind::Shortcut, at, 0.0, 0.0).with(other));
        }
    }
}

/// Finds views that only a pointer can use.
pub(super) fn unreachable(sight: &Sight<'_>, out: &mut Vec<Found>) {
    /// Those that do something. A view that only looks different under the pointer is fine.
    const EVENTS: [EventId; 7] = [
        EventId::DoubleClick,
        EventId::LongPress,
        EventId::ContextMenu,
        EventId::Drag,
        EventId::Drop,
        EventId::PointerDown,
        EventId::PointerUp,
    ];
    for n in 0..sight.all.len() {
        let seen = &sight.all[n];
        if seen.is_off || seen.is_hidden {
            continue;
        }
        let node = sight.node(n);
        let event = match seen.control {
            // Tab goes there.
            Some(control) if control.takes_keys && !control.is_skipped => None,
            // Where nothing can be done, only the program puts the focus.
            Some(control)
                if control.takes_keys
                    && (control.is_used || node.kind == NodeKind::TextInput)
                    && !is_in_group(sight, n) =>
            {
                Some(EventId::Click)
            }
            Some(_) => None,
            // It hears the keys of whatever has the focus in it, and knows which arrow keys lead there. If nothing does, there is nothing to do.
            None if is_group(sight, n) && node.listens(EventId::Key) => None,
            None => {
                let has_way = |event| event == EventId::Drop && is_pasted(sight, n);
                (EVENTS.into_iter()).find(|&event| node.listens(event) && !has_way(event))
            }
        };
        if let Some(event) = event
            && !is_reached(sight, n)
        {
            let mut found = Found::new(ProblemKind::Keyboard, n, 0.0, 0.0);
            found.event = Some(event);
            found.is_sure = !is_pulled(node, event) || !has_other_way(sight, n);
            out.push(found);
        }
    }
}

/// Whether what is dropped there can also be pasted.
fn is_pasted(sight: &Sight<'_>, n: usize) -> bool {
    let mut views = std::iter::once(n).chain(sight.all_around(n));
    views.any(|at| sight.node(at).listens(EventId::Paste))
}

/// Whether an event is about a way that the pointer goes. A button somewhere else often does the same, such as one that adds an entry
/// to a calendar, and drawing by hand has no other way.
fn is_pulled(node: &Node, event: EventId) -> bool {
    let is_followed = event == EventId::PointerDown && node.listens(EventId::PointerMove);
    event == EventId::Drag || is_followed
}

/// Whether the keyboard can do anything outside of a view.
fn has_other_way(sight: &Sight<'_>, n: usize) -> bool {
    let inside = n..sight.all[n].end;
    (0..sight.all.len()).any(|at| {
        let seen = &sight.all[at];
        let is_stop =
            |control: Control| control.is_used && control.takes_keys && !control.is_skipped;
        let is_used = seen.control.is_some_and(is_stop) || sight.node(at).listens(EventId::Key);
        !inside.contains(&at) && !seen.is_off && is_used
    })
}

/// Whether arrow keys go to the view.
fn is_in_group(sight: &Sight<'_>, n: usize) -> bool {
    sight.all_around(n).any(|at| is_group(sight, at))
}

fn is_group(sight: &Sight<'_>, n: usize) -> bool {
    let mut is_group = false;
    let ix = sight.all[n].ix;
    sight.scene.each_value(ix, Group::Meaning, |prop, value| {
        is_group |= prop == PropId::FocusGroup && matches!(value, Value::Enum(_));
    });
    is_group
}

/// Whether there is something with the keyboard focus in or around a view, or next to it, that is likely to do the
/// same.
fn is_reached(sight: &Sight<'_>, n: usize) -> bool {
    let is_stop = |at: usize| {
        let control = sight.all[at].control;
        control.is_some_and(|control| control.takes_keys && !control.is_skipped)
    };
    if (n + 1..sight.all[n].end).any(is_stop) {
        return true;
    }
    let window = sight.own_box(sight.outermost(n));
    sight.all_around(n).any(|at| {
        // Shortcuts of the whole window say nothing about one view.
        let r = sight.own_box(at);
        let is_everything = r.width * r.height > window.width * window.height * 0.9;
        is_stop(at) || (!is_everything && sight.node(at).listens(EventId::Key))
    })
}

/// Finds controls whose focus ring can't be seen, or not all of it.
pub(super) fn rings(sight: &Sight<'_>, pictures: &Pictures, out: &mut Vec<Found>) {
    let needed = RING.0 + RING.1;
    for n in 0..sight.all.len() {
        let seen = &sight.all[n];
        let node = sight.node(n);
        if !seen.takes_keys() || seen.is_moving {
            continue;
        }
        let color = node.inherited.focus_ring;
        if color & 0xff == 0 {
            // Text fields have a caret. Where only the program puts the focus and nothing can be done, it is a place to go on from.
            let is_place = seen
                .control
                .is_some_and(|control| control.is_skipped && !control.is_used)
                && !node.listens(EventId::Key);
            if node.kind != NodeKind::TextInput && !is_place && !changes_with_focus(sight, n) {
                let found = Found::new(ProblemKind::FocusRing, n, 0.0, 0.0);
                out.push(found.detail(Detail::NoRing));
            }
            continue;
        }
        // A terminal shows the focus in the cells that a view has, which needs no room around it.
        if seen.is_tilted || sight.scene.grid.is_cells() {
            continue;
        }
        // What changes itself with the focus may draw the ring inside.
        if !asks_for_focus(sight, n)
            && let Some((space, cutter)) = ring_cut(sight, n, needed)
        {
            let mut found = Found::new(ProblemKind::FocusRing, n, space.max(0.0), needed);
            found.other = Some(cutter);
            out.push(found.detail(Detail::CutRing));
            continue;
        }
        // While it is painted, it is a part of what is behind it.
        if !node.has_ring()
            && let Some(contrast) = pictures.ring(
                &sight.whole_box(n, &sight.own_box(n)),
                &seen.found.clip,
                color,
                |place| is_behind_layer(sight, n, place) || sight.is_unknown(n, place),
            )
            && contrast < FAINT
            && !changes_with_focus(sight, n)
        {
            let found = Found::new(ProblemKind::FocusRing, n, contrast, FAINT);
            out.push(found.detail(Detail::FaintRing));
        }
    }
}

/// Whether something else than a ring shows where the focus is: a rule of the view, or of one in or around it.
fn changes_with_focus(sight: &Sight<'_>, n: usize) -> bool {
    let changes = |at: usize| asks_for_focus(sight, at) || sight.node(at).listens(EventId::Focus);
    (n..sight.all[n].end).any(changes) || sight.around(n).any(changes)
}

/// Whether a rule of the view depends on its focus.
fn asks_for_focus(sight: &Sight<'_>, at: usize) -> bool {
    let asks = sight.scene.sheets.stack(sight.node(at).stack).asks.state;
    asks & (bit(Interaction::Focused) | bit(Interaction::FocusVisible)) != 0
}

/// The least space around a view, if that isn't enough for its ring, and what cuts that. `needed` is in px.
fn ring_cut(sight: &Sight<'_>, n: usize, needed: f32) -> Option<(f32, usize)> {
    let node = sight.node(n);
    // Plain rows from one edge to the other keep the line above or below them. That looks intended.
    let is_plain = node.look.radii == [0.0; 4] && !sight.has_border(n);
    let least = needed - 0.5;
    let mut r = sight.own_box(n);
    let mut at = n;
    for outer in sight.around(n) {
        let own = sight.node(at).rect();
        let by = sight.geometry().pose(sight.all[at].ix, When::Now).offset;
        let (x, y) = (r.x + own.x + by.x, r.y + own.y + by.y);
        r = Rect::new(x, y, r.width, r.height);
        at = outer;
        let node = sight.node(outer);
        let is_window = sight.all[outer].parent == outer && !node.is_layer();
        if !node.clips() && !is_window {
            continue;
        }
        let inside = inside(sight, outer);
        let mut sides = [
            (r.x - inside.x, inside.right() - r.right()),
            (r.y - inside.y, inside.bottom() - r.bottom()),
        ];
        // Along its axis, only the ends of what is in it cut something.
        if let Some(scroll) = node.scroll() {
            let axis = node.layout.axis;
            if axis != Axis::Vertical {
                sides[0].1 = scroll.content.width.max(inside.width) - r.right();
            }
            if axis != Axis::Horizontal {
                sides[1].1 = scroll.content.height.max(inside.height) - r.bottom();
            }
        }
        let has_space = |space: f32| space >= least;
        let is_full = !has_space(sides[0].0) && !has_space(sides[0].1);
        let keeps_line = has_space(sides[1].0) || has_space(sides[1].1);
        let mut worst = f32::INFINITY;
        for (before, after) in sides {
            // What isn't there at all is no problem of the ring.
            let is_outside = before < -1.0 || after < -1.0;
            if is_outside || (is_plain && (is_window || (is_full && keeps_line))) {
                continue;
            }
            worst = worst.min(before).min(after);
        }
        if worst < least {
            return Some((worst, outer));
        }
        if node.scroll().is_some() {
            return None;
        }
    }
    None
}
