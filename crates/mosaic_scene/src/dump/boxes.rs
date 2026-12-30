//! Views and texts that don't fit where they are, and texts on top of each other.

use mosaic_abi::{Axis, Extent, NodeKind, Overflow, Sticky};
use mosaic_layout::Rect;
use mosaic_paint::IRect;

use super::problems::{Found, ProblemKind};
use super::sight::{Sight, union};
use crate::access::paragraph;
use crate::node::Content;

/// So much may be beyond an edge, for rounding.
const SLACK: f32 = 1.0;

/// Letters of two texts have to be in each other by more than this, up and down and to the side, to get in each other's
/// way.
const TOUCH: f32 = 2.0;

/// Finds texts that end before they are over, without a sign of that.
pub(super) fn cut_texts(sight: &Sight<'_>, out: &mut Vec<Found>) {
    for n in 0..sight.all.len() {
        let seen = &sight.all[n];
        let node = sight.node(n);
        let Content::Text(text) = &node.content else {
            continue;
        };
        if seen.lines.is_empty() || seen.is_moving {
            continue;
        }
        // Nobody misses a space.
        if paragraph(sight.scene, node).trim().is_empty() {
            continue;
        }
        let paragraph = text.block.paragraph.borrow();
        if paragraph.is_truncated() && text.overflow != Overflow::Ellipsis {
            let line = paragraph.lines().last().map_or(0.0, |line| line.height());
            out.push(Found::new(ProblemKind::CutText, n, line, 0.0));
            continue;
        }
        if text.overflow == Overflow::Clip {
            let [_, right, _, left] = sight.geometry().insets(node);
            let width = node.rect().width - left - right;
            let widest = paragraph.lines().iter().map(|line| line.width());
            let beyond = widest.fold(0.0, f32::max) - width;
            if beyond > SLACK {
                out.push(Found::new(ProblemKind::CutText, n, beyond, 0.0));
                continue;
            }
        }
        let lines = &sight.lines[seen.lines.clone()];
        let Some(ink) = lines.iter().copied().reduce(|a, b| union(&a, &b)) else {
            continue;
        };
        if let Some((by, cutter)) = cut_by(sight, n, ink) {
            out.push(Found::new(ProblemKind::CutText, n, by, 0.0).with(cutter));
        }
    }
}

/// Finds words that go on in the next line, because the text is too narrow for them.
pub(super) fn broken_words(sight: &Sight<'_>, out: &mut Vec<Found>) {
    for n in 0..sight.all.len() {
        let seen = &sight.all[n];
        let node = sight.node(n);
        let Content::Text(text) = &node.content else {
            continue;
        };
        if seen.lines.is_empty() || seen.is_moving {
            continue;
        }
        let block = text.block.paragraph.borrow();
        let mut broken = block.broken_words().peekable();
        if broken.peek().is_none() {
            continue;
        }
        let letters: Vec<char> = paragraph(sight.scene, node).chars().collect();
        let word = broken.find_map(|(word, at)| {
            let is_meant = letters.get(word.clone()).is_some_and(should_fit);
            is_meant.then_some([word.start..at, at..word.end])
        });
        if let Some(parts) = word {
            // A word in more lines is worse.
            let mut found =
                Found::new(ProblemKind::BrokenWord, n, 1.0 + broken.count() as f32, 0.0);
            found.parts = Some(parts.map(|part| letters[part].iter().collect()));
            out.push(found);
        }
    }
}

/// Whether people expect to see a word in one piece. The address of a page or a key of many letters has to break
/// somewhere, and so do languages that don't have spaces between their words.
fn should_fit(word: &[char]) -> bool {
    /// More than nearly every word of a language that writes long ones, and every number.
    const LONG: usize = 24;
    let runs_on = |c: &char| matches!(c, '\u{e00}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{1950}'..='\u{1aaf}' | '\u{a9e0}'..='\u{aadf}');
    word.len() <= LONG && !word.iter().any(runs_on)
}

/// How much of something in a view, given in px from its corner, can never be seen because a view around it cuts it,
/// and which one does. Nothing if none of it can.
fn cut_by(sight: &Sight<'_>, n: usize, ink: Rect) -> Option<(f32, usize)> {
    let mut ink = ink;
    let mut at = n;
    for outer in sight.around(n) {
        let r = sight.node(at).rect();
        ink = Rect::new(ink.x + r.x, ink.y + r.y, ink.width, ink.height);
        at = outer;
        let node = sight.node(outer);
        if !node.clips() {
            continue;
        }
        let inside = inside(sight, outer);
        let (mut x, mut y) = (true, true);
        if node.kind == NodeKind::Scroll {
            match node.layout.axis {
                Axis::Horizontal => x = false,
                Axis::Vertical => y = false,
                Axis::Both => return None,
            }
        }
        let beyond_x = (inside.x - ink.x).max(ink.right() - inside.right());
        let beyond_y = (inside.y - ink.y).max(ink.bottom() - inside.bottom());
        // Something that is out of sight altogether waits there on purpose, like the next page of several.
        if (x && beyond_x >= ink.width) || (y && beyond_y >= ink.height) {
            return None;
        }
        let beyond = f32::max(
            if x { beyond_x } else { 0.0 },
            if y { beyond_y } else { 0.0 },
        );
        if beyond > SLACK {
            return Some((beyond, outer));
        }
        if node.kind == NodeKind::Scroll {
            // The rest is up to the scroll.
            return None;
        }
    }
    None
}

/// The box of a view without its borders, from its corner.
pub(super) fn inside(sight: &Sight<'_>, n: usize) -> Rect {
    let node = sight.node(n);
    let b = &node.layout.border;
    let (left, right) = if node.is_rtl() {
        (b.end, b.start)
    } else {
        (b.start, b.end)
    };
    let r = node.rect();
    Rect::new(
        left,
        b.top,
        (r.width - left - right).max(0.0),
        (r.height - b.top - b.bottom).max(0.0),
    )
}

/// Finds views that reach out of what is around them, or out of the window. `out` has the cut texts already.
pub(super) fn outside(sight: &Sight<'_>, out: &mut Vec<Found>) {
    let cut: Vec<(usize, usize)> = out
        .iter()
        .filter(|found| found.kind == ProblemKind::CutText)
        .filter_map(|found| Some((found.at, found.other?)))
        .collect();
    let window = sight.scene.window_size();
    for n in 0..sight.all.len() {
        let seen = &sight.all[n];
        let node = sight.node(n);
        if seen.is_moving {
            continue;
        }
        if node.is_layer() && !seen.is_tilted {
            let s = sight.scene.window.scale;
            let r = seen.found.edges;
            let beyond = -(r.left.min(r.top) as f32) / s;
            let beyond = beyond
                .max(r.right as f32 / s - window.width)
                .max(r.bottom as f32 / s - window.height);
            if beyond > SLACK && seen.ink.is_some() {
                out.push(Found::new(ProblemKind::Outside, n, beyond, 0.0));
            }
        }
        let own = sight.own_box(n);
        let (mut x, mut y) = (true, true);
        if node.kind == NodeKind::Scroll {
            x = node.layout.axis == Axis::Vertical;
            y = node.layout.axis == Axis::Horizontal;
        }
        let stands_out = is_flat(sight, n);
        let mut beyond_it: Vec<(f32, usize, Side, usize)> = Vec::new();
        for child in sight.children(n) {
            let inner = &sight.all[child];
            let r = sight.node(child).rect();
            let Some(ink) = inner.ink.filter(|_| !inner.is_moving) else {
                continue;
            };
            let has_use =
                inner.has_words || (child..inner.end).any(|inside| sight.all[inside].is_used());
            // Decoration may stick out, and pictures may be cut.
            if !has_use && (node.kind == NodeKind::Box || node.clips()) {
                continue;
            }
            // One reason is enough.
            let is_cut = cut.iter().any(|&(text, by)| {
                (child..inner.end).contains(&text) && (by..sight.all[by].end).contains(&n)
            });
            if is_cut {
                continue;
            }
            // A layout that puts something out by the same on both sides means it: rows that reach to the edges of a card.
            let beyond = -r.x;
            if node.kind == NodeKind::Custom
                && beyond > 0.0
                && (r.right() - own.width - beyond).abs() <= SLACK
            {
                continue;
            }
            // Its box has to be outside, and what can be seen of it. A box is only as large as it is told to be, and
            // letters may reach a little out of theirs.
            let sides = [
                (x, -r.x, -(r.x + ink.x), Side::Left),
                (y, -r.y, -(r.y + ink.y), Side::Top),
                (
                    x,
                    r.right() - own.width,
                    r.x + ink.right() - own.width,
                    Side::Right,
                ),
                (
                    y,
                    r.bottom() - own.height,
                    r.y + ink.bottom() - own.height,
                    Side::Bottom,
                ),
            ];
            // The next page of several waits next to what can be seen.
            let is_away =
                r.x >= own.width || r.y >= own.height || r.right() <= 0.0 || r.bottom() <= 0.0;
            if node.clips() && is_away {
                continue;
            }
            // The one inside says the same.
            let is_meant = stands_out && !is_flat(sight, child);
            let room = is_meant.then(|| room_for(sight, n, child, &ink)).flatten();
            for (counts, by, seen_by, side) in sides {
                let (beyond, of) = match (&room, side) {
                    (Some(room), Side::Top) => (room.above, room.of),
                    (Some(room), Side::Bottom) => (room.below, room.of),
                    _ => (by.min(seen_by), n),
                };
                if counts && beyond > SLACK {
                    beyond_it.push((beyond, child, side, of));
                }
            }
        }
        // The one that reaches furthest, or of those that lie on something.
        beyond_it.sort_by(|one, other| other.0.total_cmp(&one.0));
        let met = lies_on(sight, n, &beyond_it);
        let worst = match met {
            Some((child, _)) => beyond_it.iter().find(|one| one.1 == child),
            None => beyond_it.first(),
        };
        if let Some(&(by, child, side, of)) = worst {
            let mut found = Found::new(ProblemKind::Outside, child, by, 0.0).with(of);
            found.side = Some(side);
            found.over = met.map(|(_, over)| over);
            out.push(found);
        }
    }
}

/// Finds which of the children that stand out of the view `n` has words or controls where something else is already, so that one of both can't be read or
/// used, and what that is. A view that has a position of its own is meant to lie on others.
fn lies_on(
    sight: &Sight<'_>,
    n: usize,
    children: &[(f32, usize, Side, usize)],
) -> Option<(usize, usize)> {
    if children.is_empty() || sight.node(n).kind == NodeKind::Custom {
        return None;
    }
    let touch = (TOUCH * sight.scene.window.scale).ceil() as i32;
    let own = sight.whole_box(n, &sight.own_box(n));
    let is_out = |r: &IRect| {
        (own.left - r.left).max(r.right - own.right) > touch
            || (own.top - r.top).max(r.bottom - own.bottom) > touch
    };
    let mut areas: Vec<(usize, IRect)> = Vec::new();
    for &(_, child, ..) in children {
        // It can stand out on two sides.
        if areas.iter().any(|(known, _)| *known == child) {
            continue;
        }
        let inside = child..sight.all[child].end;
        let all = inside.flat_map(|at| words_and_uses(sight, at));
        areas.extend(all.filter(is_out).map(|r| (child, r)));
    }
    let end = sight.all[n].end;
    let window = sight.outermost(n);
    (window..sight.all[window].end).find_map(|at| {
        let seen = &sight.all[at];
        let is_part = (n..end).contains(&at) || (at < n && seen.end >= end);
        if is_part || seen.is_moving || seen.is_tilted {
            return None;
        }
        // Something without words that is painted later hides what is there.
        let is_picture = matches!(
            sight.node(at).kind,
            NodeKind::Image | NodeKind::Icon | NodeKind::Canvas
        );
        let hides = at >= end && (is_picture || sight.covers(at));
        let hides = hides.then(|| sight.visible_box(at, &sight.own_box(at)));
        let there: Vec<IRect> = words_and_uses(sight, at).into_iter().chain(hides).collect();
        let is_met = |area: &IRect| {
            there.iter().any(|other| {
                let both = area.intersect(other);
                let is_large = both.width() as i32 > touch && both.height() as i32 > touch;
                !both.is_empty() && is_large && is_out(&both)
            })
        };
        let met = areas.iter().filter(|(_, area)| is_met(area));
        let mut met = met.filter(|(child, _)| !is_meant(sight, *child, at));
        met.next().map(|(child, _)| (*child, at))
    })
}

/// Where a view itself has words or can be used, in pixels of the window.
fn words_and_uses(sight: &Sight<'_>, n: usize) -> Vec<IRect> {
    let seen = &sight.all[n];
    let is_seen = !is_clear(sight, n);
    let lines = sight.lines[seen.lines.clone()].iter().copied();
    let lines = lines.filter(|_| is_seen);
    let own = seen.is_used().then(|| sight.own_box(n));
    lines.chain(own).map(|r| sight.visible_box(n, &r)).collect()
}

/// Whether two views are meant to be on top of each other: they are in different children of a `Box`, or one of them, or something around only that, has
/// a position of its own.
fn is_meant(sight: &Sight<'_>, a: usize, b: usize) -> bool {
    let is_placed = |at: usize| {
        let node = sight.node(at);
        let (by, part) = (&node.look.offset, &node.look.offset_part);
        node.look.z != 0
            || node.layout.sticky != Sticky::Off
            || [by.x, by.y, part.x, part.y].iter().any(|by| *by != 0.0)
    };
    let only_around = |n: usize, other: usize| {
        std::iter::once(n)
            .chain(sight.around(n))
            .take_while(|&at| !(at..sight.all[at].end).contains(&other))
            .any(is_placed)
    };
    let mut around = sight.around(a);
    let both = around.find(|&at| (at..sight.all[at].end).contains(&b));
    both.is_some_and(|at| sight.node(at).kind == NodeKind::Box)
        || only_around(a, b)
        || only_around(b, a)
}

/// Whether a view has no height because the program says so, for itself or for all that is in it or around it. Whatever is in it stands
/// out of it on purpose, so that it moves nothing. One that has only lost its height to others isn't meant.
pub(super) fn is_flat(sight: &Sight<'_>, n: usize) -> bool {
    let height = |at: usize| sight.node(at).base_layout().height;
    let is_low = |at: usize| sight.own_box(at).height <= 0.0;
    let is_told = |at: usize| matches!(height(at), Extent::Px(height) if height <= 0.0);
    if !is_low(n) {
        return false;
    }
    let mut around = std::iter::once(n).chain(sight.around(n));
    let first = around.find(|&at| !is_low(at) || matches!(height(at), Extent::Px(_)));
    if first.is_some_and(is_told) {
        return true;
    }
    // Or it has the height of what is in it.
    let follows = |at: usize| matches!(height(at), Extent::Auto | Extent::Hug);
    let mut work = vec![n];
    while let Some(at) = work.pop() {
        if !is_low(at) || !(is_told(at) || follows(at)) {
            return false;
        }
        if !is_told(at) {
            let before = work.len();
            work.extend(sight.children(at));
            if work.len() == before {
                return false;
            }
        }
    }
    true
}

/// The space for what stands out of a view without a height.
struct Room {
    /// The view that has this space, or the window.
    of: usize,
    /// How far it isn't enough, in px.
    above: f32,
    below: f32,
}

/// Where something stands that stands out of a view without a height: up to what cuts it off, scrolls it or has an edge that can be
/// seen, or up to the window. `ink` is where it paints something. Nothing if something else is there already.
fn room_for(sight: &Sight<'_>, n: usize, child: usize, ink: &Rect) -> Option<Room> {
    let has_edge = |at: usize| sight.node(at).clips() || sight.is_painted(at);
    let of = sight.around(n).find(|&at| has_edge(at));
    let of = of.unwrap_or_else(|| sight.outermost(n));
    let area = sight.whole_box(child, ink);
    if is_taken(sight, n, of, &area) {
        return None;
    }
    let s = sight.scene.window.scale;
    let node = sight.node(of);
    // A layer without an edge is only a place in the window.
    let mut limits = match has_edge(of) {
        true => sight.whole_box(of, &inside(sight, of)),
        false => sight.scene.window.pixels(),
    };
    let scroll = node
        .scroll()
        .filter(|_| node.layout.axis != Axis::Horizontal);
    if let Some(scroll) = scroll {
        // Only what counts as its content can be scrolled to.
        limits.top = limits.top.saturating_sub((scroll.offset.y * s) as i32);
        let height = scroll.content.height.max(inside(sight, of).height);
        limits.bottom = limits.top.saturating_add((height * s) as i32);
    }
    let mut room = Room {
        of,
        above: limits.top.saturating_sub(area.top) as f32 / s,
        below: area.bottom.saturating_sub(limits.bottom) as f32 / s,
    };
    let is_cut = |at: usize| {
        let r = sight.whole_box(at, &sight.own_box(at));
        let is_there = r.top < limits.bottom && r.bottom > limits.top;
        is_there && (r.top < limits.top || r.bottom > limits.bottom)
    };
    // What isn't there at all waits there on purpose, and `cut_texts` knows about texts of which only a part is there.
    let mut all = child..sight.all[child].end;
    if node.clips() && scroll.is_none() && !all.any(|at| sight.all[at].is_used() && is_cut(at)) {
        (room.above, room.below) = (0.0, 0.0);
    }
    Some(room)
}

/// Whether something else in a view is where something stands that stands out of another one, so that both are on top of each other. With
/// `z` or `sticky` that is meant.
fn is_taken(sight: &Sight<'_>, n: usize, around: usize, area: &IRect) -> bool {
    let is_raised = |at: usize| {
        let node = sight.node(at);
        node.look.z > 0 || node.layout.sticky != Sticky::Off
    };
    let between = std::iter::once(n).chain(sight.around(n));
    if between.take_while(|&at| at != around).any(is_raised) {
        return false;
    }
    let touch = (TOUCH * sight.scene.window.scale).ceil() as i32;
    let meets = |at: usize, r: &Rect| {
        let both = sight.visible_box(at, r).intersect(area);
        !both.is_empty() && both.width() as i32 > touch && both.height() as i32 > touch
    };
    let end = sight.all[n].end;
    (around..sight.all[around].end).any(|at| {
        let seen = &sight.all[at];
        let is_part = (n..end).contains(&at) || (at < n && seen.end >= end);
        if is_part || seen.is_moving {
            return false;
        }
        // A color behind it is a picture for it, and one in front hides it.
        let is_in_the_way = seen.is_used() || (at >= end && sight.is_painted(at));
        (is_in_the_way && meets(at, &sight.own_box(at)))
            || sight.lines[seen.lines.clone()]
                .iter()
                .any(|line| meets(at, line))
    })
}

/// An edge of a box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }
}

/// Finds texts whose letters are on top of each other.
pub(super) fn overlaps(sight: &Sight<'_>, out: &mut Vec<Found>) {
    struct Line {
        n: usize,
        layer: usize,
        area: IRect,
    }
    let mut lines: Vec<Line> = Vec::new();
    for n in 0..sight.all.len() {
        let seen = &sight.all[n];
        if seen.lines.is_empty() || seen.is_moving || seen.is_tilted || is_clear(sight, n) {
            continue;
        }
        let layer = sight.outermost(n);
        for line in &sight.lines[seen.lines.clone()] {
            let area = sight.visible_box(n, line);
            if !area.is_empty() {
                lines.push(Line { n, layer, area });
            }
        }
    }
    lines.sort_by_key(|line| line.area.top);
    let touch = (TOUCH * sight.scene.window.scale).ceil() as i32;
    let mut pairs: Vec<(usize, usize, i32)> = Vec::new();
    // Lines that reach as far down as those that are next.
    let mut open: Vec<usize> = Vec::new();
    for at in 0..lines.len() {
        let line = &lines[at];
        open.retain(|&other| lines[other].area.bottom > line.area.top + touch);
        for &other in &open {
            let other = &lines[other];
            let both = line.area.intersect(&other.area);
            let (width, height) = (both.width() as i32, both.height() as i32);
            let is_far = both.is_empty() || width <= touch || height <= touch;
            if is_far || other.n == line.n || other.layer != line.layer {
                continue;
            }
            let (first, second) = (line.n.min(other.n), line.n.max(other.n));
            if is_covered(sight, first, &both) {
                continue;
            }
            let by = width.min(height);
            match pairs
                .iter_mut()
                .find(|(a, b, _)| (*a, *b) == (first, second))
            {
                Some((.., most)) => *most = by.max(*most),
                None => pairs.push((first, second, by)),
            }
        }
        open.push(at);
    }
    for (first, second, by) in pairs {
        let by = by as f32 / sight.scene.window.scale;
        out.push(Found::new(ProblemKind::Overlap, second, by, 0.0).with(first));
    }
}

/// Whether a part of a view looks different while a layer is open, which hides it or throws a shadow on it.
pub(super) fn is_behind_layer(sight: &Sight<'_>, n: usize, area: &IRect) -> bool {
    is_covered(sight, n, area) || is_shaded(sight, n, area)
}

/// Whether the shadow of a layer in front of a view falls on a part of it.
pub(super) fn is_shaded(sight: &Sight<'_>, n: usize, area: &IRect) -> bool {
    let after = sight.all[sight.outermost(n)].end;
    (after..sight.all.len()).any(|later| {
        let own = sight.own_box(later);
        let shadows = sight.node(later).look.shadow.iter();
        let mut shadows = shadows
            .flat_map(|all| all.iter())
            .filter(|shadow| !shadow.inset && shadow.color & 0xff != 0);
        shadows.any(|shadow| {
            let by = shadow.spread + shadow.blur.max(0.0) * 1.5;
            let (width, height) = (own.width + 2.0 * by, own.height + 2.0 * by);
            let falls = Rect::new(shadow.x - by, shadow.y - by, width, height);
            let falls = sight.whole_box(later, &falls);
            width > 0.0 && height > 0.0 && !falls.intersect(area).is_empty()
        })
    })
}

/// Whether nobody sees the letters of a text or a field, because they have no color.
fn is_clear(sight: &Sight<'_>, n: usize) -> bool {
    let node = sight.node(n);
    let mut children = node.children.for_layout().iter();
    let nodes = &sight.scene.nodes;
    // A span has its own.
    node.inherited.color & 0xff == 0 && !children.any(|&ix| nodes[ix].kind == NodeKind::Span)
}

/// Whether something painted after a view hides a part of it, given in pixels of the window: also a layer in front of it.
fn is_covered(sight: &Sight<'_>, n: usize, area: &IRect) -> bool {
    (sight.all[n].end..sight.all.len()).any(|later| {
        sight.covers(later) && {
            let own = sight.own_box(later);
            sight.visible_box(later, &own).contains(area)
        }
    })
}

/// Finds containers that take up space for nothing.
pub(super) fn empty(sight: &Sight<'_>, out: &mut Vec<Found>) {
    /// Less than this is a place for something that isn't always there, like a mark in a menu.
    const PLACE: f32 = 32.0;
    let mut n = 0;
    while n < sight.all.len() {
        let seen = &sight.all[n];
        let node = sight.node(n);
        let is_container = matches!(
            node.kind,
            NodeKind::Row
                | NodeKind::Column
                | NodeKind::Box
                | NodeKind::Grid
                | NodeKind::Flow
                | NodeKind::Scroll
        );
        let own = sight.own_box(n);
        let is_large = own.width.min(own.height) >= 8.0 && own.width.max(own.height) > PLACE;
        let is_empty = is_container && is_large && !seen.is_moving && is_blank(sight, n);
        if !is_empty {
            n += 1;
            continue;
        }
        if !has_reason(sight, n) {
            let mut found = Found::new(ProblemKind::Empty, n, own.width.min(own.height), 0.0);
            found.other = (seen.parent != n).then_some(seen.parent);
            out.push(found);
        }
        // What is inside is empty for the same reason.
        n = seen.end;
    }
}

/// Whether there is nothing in a view, although it looks as if there should be.
fn is_blank(sight: &Sight<'_>, n: usize) -> bool {
    let seen = &sight.all[n];
    let mut inside = n + 1..seen.end;
    if inside.any(|at| sight.is_painted(at) || sight.all[at].ink.is_some()) {
        return false;
    }
    // A color alone is a picture. Space for something inside means that something should be there.
    let pad = &sight.node(n).layout.pad;
    let has_pad = pad.top + pad.bottom > 0.0 && pad.start + pad.end > 0.0;
    !sight.is_painted(n) || has_pad
}

/// Whether an empty view does something else than to show what is inside.
fn has_reason(sight: &Sight<'_>, n: usize) -> bool {
    let node = sight.node(n);
    let seen = &sight.all[n];
    if n == 0 || seen.is_hidden || (n..seen.end).any(|at| sight.node(at).events != 0) {
        return true;
    }
    // Space that others leave, or that keeps them apart.
    let style = node.base_layout();
    let auto = mosaic_abi::Extent::Auto;
    let is_spacer = node.kind == NodeKind::Box
        && style.fill > 0.0
        && style.width == auto
        && style.height == auto;
    let is_item = sight.tree.get(sight.scene.nodes.id(seen.ix)).is_some();
    is_spacer || is_item || has_layer(sight, seen.ix)
}

/// Whether there is a layer directly in a view, which is there for its place then.
fn has_layer(sight: &Sight<'_>, ix: u32) -> bool {
    let nodes = &sight.scene.nodes;
    nodes
        .children(ix)
        .iter()
        .any(|&child| nodes[child].is_layer())
}
