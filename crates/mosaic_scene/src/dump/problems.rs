//! What a problem is, and how it is put into words.

use std::fmt::Write;

use mosaic_abi::{EventId, NodeKind, Role};

use super::boxes::Side;
use super::sight::Sight;
use super::{boxes, contrast, controls, quote, short};
use crate::node::Content;
use crate::{NodeId, Scene};

/// What [`Scene::problems`] goes by.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Checks {
    /// People use fingers, for which controls have to be larger.
    pub touch: bool,
    /// The program is for a terminal, which puts everything on whole cells. So nobody gets its sizes in px.
    pub in_cells: bool,
    /// Each view with a problem comes by itself. Otherwise the first one stands for all like it, with their number in [`Problem::more`].
    pub each: bool,
}

/// What is wrong.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum ProblemKind {
    /// Something reaches out of what is around it, or out of the window. [`Problem::over`] says whether it lies on something else there.
    Outside,
    /// Texts are on top of each other.
    Overlap,
    /// A text ends early without "…".
    CutText,
    /// A word goes on in the next line, because there is no room for it.
    BrokenWord,
    /// A control is too small to hit.
    Small,
    /// Something can hardly be told from what is behind it.
    Contrast,
    /// A control doesn't say what it is.
    NoName,
    /// Something can only be used with a pointer.
    Keyboard,
    /// A container takes up space with nothing in it.
    Empty,
    /// The focus ring can't be seen, or not all of it.
    FocusRing,
    /// The address of a link leads nowhere.
    Link,
    /// Two controls do different things with the same keys.
    Shortcut,
}

impl ProblemKind {
    /// A short name for lists.
    pub fn name(self) -> &'static str {
        match self {
            Self::Outside => "outside",
            Self::Overlap => "overlap",
            Self::CutText => "cut text",
            Self::BrokenWord => "broken word",
            Self::Small => "too small",
            Self::Contrast => "contrast",
            Self::NoName => "no name",
            Self::Keyboard => "keyboard",
            Self::Empty => "empty",
            Self::FocusRing => "focus ring",
            Self::Link => "link",
            Self::Shortcut => "shortcut",
        }
    }
}

/// Something that people will have trouble with.
#[derive(Clone, PartialEq, Debug)]
pub struct Problem {
    /// What is wrong.
    pub kind: ProblemKind,
    /// The view with the problem.
    pub node: NodeId,
    /// The other view that is part of it: what is reached out of, covered, or cuts.
    pub other: Option<NodeId>,
    /// For [`Outside`](ProblemKind::Outside), a view that is already there where it reaches to, so that one of both can't be read or used. None if
    /// that is meant, because one of them has a position of its own.
    pub over: Option<NodeId>,
    /// What was measured: a contrast, or a length in px.
    pub found: f32,
    /// The least that it should be, or for [`Outside`](ProblemKind::Outside), [`Overlap`](ProblemKind::Overlap),
    /// [`CutText`](ProblemKind::CutText) and [`BrokenWord`](ProblemKind::BrokenWord) the most, which is 0.
    pub needed: f32,
    /// How many more views have the same problem for the same reason, like the other rows of a list.
    pub more: u32,
    /// Whether it is one for certain. What a drag does, a button somewhere else may do as well, and only a person can say so.
    pub is_sure: bool,
    /// Whether it is about letters. Of a [`Contrast`](ProblemKind::Contrast), all else is an icon, or the edge of a control.
    pub is_text: bool,
    /// The problem in words, with a way to solve it: [`wrong`](Self::wrong) and [`change`](Self::change).
    pub message: String,
    /// What is wrong, as a sentence.
    pub wrong: String,
    /// What to do about it, as one or more sentences. Empty if nothing simple is known.
    pub change: String,
}

impl Problem {
    /// Problems as text, below a [`Scene::dump`].
    pub fn list(problems: &[Self]) -> String {
        if problems.is_empty() {
            return "problems: none\n".to_owned();
        }
        let mut out = String::from("problems:\n");
        for problem in problems {
            let _ = writeln!(out, "  {}: {}", problem.kind.name(), problem.message);
        }
        out
    }
}

/// What exactly is wrong, where one kind has several.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Detail {
    None,
    Letters,
    Icon,
    Outline,
    NoRing,
    FaintRing,
    CutRing,
}

/// A problem before it is put into words. Views are given by their numbers in a [`Sight`].
#[derive(Clone, Debug)]
pub(super) struct Found {
    pub kind: ProblemKind,
    pub detail: Detail,
    pub at: usize,
    pub other: Option<usize>,
    pub over: Option<usize>,
    pub found: f32,
    pub needed: f32,
    pub side: Option<Side>,
    /// The span of the text that it is about.
    pub span: Option<u32>,
    /// The color of the letters and of what is behind them.
    pub colors: Option<(u32, u32)>,
    pub event: Option<EventId>,
    /// The two parts of a word.
    pub parts: Option<[String; 2]>,
    pub is_sure: bool,
    more: u32,
}

impl Found {
    pub fn new(kind: ProblemKind, at: usize, found: f32, needed: f32) -> Self {
        Self {
            kind,
            detail: Detail::None,
            at,
            other: None,
            over: None,
            found,
            needed,
            side: None,
            span: None,
            colors: None,
            event: None,
            parts: None,
            is_sure: true,
            more: 0,
        }
    }

    pub fn with(mut self, other: usize) -> Self {
        self.other = Some(other);
        self
    }

    pub fn detail(mut self, detail: Detail) -> Self {
        self.detail = detail;
        self
    }

    /// Whether it is worse than another one of the same kind.
    fn is_worse(&self, other: &Self) -> bool {
        match self.kind {
            ProblemKind::Small | ProblemKind::Contrast => self.found < other.found,
            ProblemKind::Outside if self.over.is_some() != other.over.is_some() => {
                self.over.is_some()
            }
            _ => self.found > other.found,
        }
    }

    /// Whether both most likely have the same reason, like views made in the same place of the program, so that one
    /// change solves both.
    fn is_like(&self, other: &Self, sight: &Sight<'_>) -> bool {
        if (self.kind, self.detail) != (other.kind, other.detail) {
            return false;
        }
        let ring = |found: &Self| sight.node(found.at).inherited.focus_ring;
        match self.detail {
            Detail::NoRing => return true,
            Detail::CutRing => return self.other == other.other,
            Detail::FaintRing => return ring(self) == ring(other),
            _ => {}
        }
        if self.colors.is_some() && self.colors == other.colors && self.needed == other.needed {
            return true;
        }
        let stacks = |found: &Self| {
            let own = match found.span {
                Some(span) => sight.scene.nodes[span].stack,
                None => sight.node(found.at).stack,
            };
            (own, sight.node(sight.all[found.at].parent).stack)
        };
        stacks(self) == stacks(other)
    }
}

impl Scene {
    /// Finds what people will have trouble with, as of the last frame, first what comes first in the tree. What is
    /// behind a modal layer isn't looked at, and neither is what is just appearing, moving or disappearing.
    ///
    /// Colors are compared as they are painted. That takes about as long as painting the window two or three times.
    pub fn problems(&mut self, checks: Checks) -> Vec<Problem> {
        let mut pictures = contrast::Pictures::paint(self);
        let mut sight = Sight::new(self);
        let mut faint = contrast::faint(&sight, &pictures);
        if faint.is_none() {
            pictures.paint_marks(self);
            sight = Sight::new(self);
            faint = contrast::faint(&sight, &pictures);
        }
        let mut found = faint.unwrap_or_default();
        boxes::cut_texts(&sight, &mut found);
        boxes::broken_words(&sight, &mut found);
        if !checks.in_cells {
            boxes::outside(&sight, &mut found);
            controls::small(&sight, checks.touch, &mut found);
        }
        boxes::overlaps(&sight, &mut found);
        boxes::empty(&sight, &mut found);
        controls::nameless(&sight, &mut found);
        controls::lost_links(&sight, &mut found);
        controls::same_keys(&sight, &mut found);
        controls::unreachable(&sight, &mut found);
        controls::rings(&sight, &pictures, &mut found);
        forget_astray(&sight, &mut found);
        found.sort_by_key(|found| (found.at, found.kind));
        let mut all: Vec<Found> = Vec::new();
        for found in found {
            let mut before = all.iter_mut();
            let like = before.find(|other| !checks.each && found.is_like(other, &sight));
            let Some(first) = like else {
                all.push(found);
                continue;
            };
            let more = first.more + 1;
            if found.is_worse(first) {
                *first = found;
            }
            first.more = more;
        }
        let id = |n: usize| self.nodes.id(sight.all[n].ix);
        all.iter()
            .map(|found| {
                let (wrong, change) = words(&sight, found);
                let mut message = [wrong.as_str(), &change].join(" ").trim_end().to_owned();
                if found.more > 0 {
                    let _ = write!(message, " (And {} more like it.)", found.more);
                }
                Problem {
                    kind: found.kind,
                    node: found.span.map_or(id(found.at), |ix| self.nodes.id(ix)),
                    other: found.other.map(id),
                    over: found.over.map(id),
                    found: found.found,
                    needed: found.needed,
                    more: found.more,
                    is_sure: found.is_sure,
                    is_text: found.detail == Detail::Letters,
                    message,
                    wrong,
                    change,
                }
            })
            .collect()
    }
}

impl Scene {
    /// The drawings whose colors [nobody computes](crate::PixelFunction::Unseen), so that nothing is known about what is on them.
    pub fn unseen_pictures(&self) -> Vec<NodeId> {
        let is_unseen = |ix: &u32| {
            let content = &self.nodes[*ix].content;
            matches!(content, Content::Canvas(drawing) if drawing.is_unseen())
        };
        let all = self.nodes.alive().filter(is_unseen);
        all.map(|ix| self.nodes.id(ix)).collect()
    }
}

/// Leaves out what is only wrong because something is where it doesn't belong, like the contrast of a text that sticks
/// out of its card.
fn forget_astray(sight: &Sight<'_>, found: &mut Vec<Found>) {
    let whole = |n: usize| sight.whole_box(n, &sight.own_box(n));
    let left: Vec<(usize, bool)> = found
        .iter()
        .filter(|found| found.kind == ProblemKind::Outside)
        .map(|found| (found.other.unwrap_or(found.at), found.over.is_some()))
        .collect();
    found.retain(|found| {
        let follows = matches!(
            found.kind,
            ProblemKind::Contrast | ProblemKind::FocusRing | ProblemKind::Overlap
        );
        let is_out_of = |around: usize, at: usize| {
            (around + 1..sight.all[around].end).contains(&at) && !whole(around).contains(&whole(at))
        };
        // The text below isn't wrong if one from above lies on it, and the other problem says so.
        let is_astray = |&(around, lies_on): &(usize, bool)| {
            let below = found
                .other
                .filter(|_| lies_on && found.kind == ProblemKind::Overlap);
            is_out_of(around, found.at) || below.is_some_and(|at| is_out_of(around, at))
        };
        !follows || !left.iter().any(is_astray)
    });
}

/// What to call a view: its kind, role and words.
fn called(sight: &Sight<'_>, n: usize) -> String {
    let scene = sight.scene;
    let ix = sight.all[n].ix;
    let node = &scene.nodes[ix];
    if ix == scene.root {
        return "the window".to_owned();
    }
    let mut out = String::from(node.kind.name());
    let item = sight.tree.get(scene.nodes.id(ix));
    if let Some(item) = item
        && !matches!(item.role, Role::Text | Role::None | Role::TextField)
    {
        let _ = write!(out, " {}", item.role.name());
    }
    if let crate::Value::Str(id) = scene.value(ix, mosaic_abi::PropId::Id)
        && !id.is_empty()
    {
        let _ = write!(out, " #{id}");
    }
    let mut words = crate::access::paragraph(scene, node);
    if words.is_empty()
        && let Some(item) = item
    {
        words = item.label.clone();
    }
    if words.is_empty() {
        let mut inside = n + 1..sight.all[n].end;
        let first = inside
            .find(|&at| sight.node(at).kind == NodeKind::Text && !sight.all[at].lines.is_empty());
        if let Some(first) = first {
            let first = crate::access::paragraph(scene, sight.node(first));
            quote(&mut out, " with ", &cut(&first));
        }
    } else {
        quote(&mut out, " ", &cut(&words));
    }
    out
}

/// Enough of a text to find it.
fn cut(text: &str) -> String {
    const ENOUGH: usize = 40;
    let mut all = text.chars();
    let mut out: String = all.by_ref().take(ENOUGH).collect();
    if all.next().is_some() {
        out.push('…');
    }
    out
}

/// What is wrong, and what to do about it.
fn words(sight: &Sight<'_>, found: &Found) -> (String, String) {
    let mut out = String::new();
    let mut change = String::new();
    let me = called(sight, found.at);
    let other = found.other.map(|other| called(sight, other));
    let other = other.as_deref().unwrap_or("the window");
    let by = short(found.found);
    let least = short(found.needed);
    let node = sight.node(found.at);
    // Writing to a string never fails.
    let _ = match found.kind {
        ProblemKind::Outside => {
            let side = found.side.map_or("", Side::name);
            let edge = match side {
                "" => "the edge".to_owned(),
                side => format!("the {side} edge"),
            };
            let _ = write!(out, "{me} reaches {by}px beyond {edge} of {other}");
            if let Some(over) = found.over {
                let _ = write!(out, " and lies on {}", called(sight, over));
            }
            out.push('.');
            let is_across = matches!(found.side, Some(Side::Left | Side::Right));
            let in_row = found
                .other
                .is_some_and(|n| sight.node(n).kind == NodeKind::Row);
            change.write_str(match node.kind {
                NodeKind::Text if in_row && is_across => {
                    "Give it `fill: true`, so that it gets the space that is left and wraps."
                }
                _ if is_across && in_row => {
                    "Let something in the row shrink with `fill` or `min_width: 0px`, or use a `Flow`."
                }
                _ if is_across => "Make it narrower, or use `max_width` instead of `width`.",
                _ if found.over.is_some() => {
                    "Use `min_height` instead of `height` around it, or put it into a `Scroll`."
                }
                _ => "Put it into a `Scroll`, or don't limit the height around it.",
            })
        }
        ProblemKind::Overlap => {
            change.push_str("Put both into a `Row` or `Column`, or give one of them more space.");
            write!(out, "{me} is on top of {other}, by {by}px.")
        }
        ProblemKind::CutText if found.other.is_some() => {
            change.push_str("Give it more space, let it wrap, or use `overflow: .ellipsis`.");
            write!(out, "{by}px of {me} are cut off by {other}.")
        }
        ProblemKind::CutText => {
            change.push_str("Use `overflow: .ellipsis`, or let it wrap.");
            write!(out, "{me} ends before it is over, without a sign of that.")
        }
        ProblemKind::BrokenWord => {
            let [first, rest] = found
                .parts
                .as_ref()
                .map_or(["", ""], |parts| parts.each_ref().map(String::as_str));
            quote(&mut out, "", &format!("{first}{rest}"));
            let _ = write!(out, " in {me} has no room in one line, so");
            quote(&mut out, " ", rest);
            change.push_str("Give the text more space, let what is beside it shrink or go below it, or use `overflow: .ellipsis`.");
            out.write_str(" is below it.")
        }
        ProblemKind::Small => {
            if node.is_boxless() {
                let r = controls::in_picture(sight, found.at);
                let (w, h) = (short(r.width), short(r.height));
                let _ = write!(out, "{me} is {w}x{h}px in the picture, too small to hit.");
                let _ = write!(
                    change,
                    "Make it at least {least}px in both directions: larger itself, in a larger scene, or nearer to the camera."
                );
                return (out, change);
            }
            // As in `small`.
            let stands_out = boxes::is_flat(sight, found.at);
            let ink = sight.all[found.at].ink.filter(|_| stands_out);
            let r = ink.unwrap_or_else(|| node.rect());
            let (w, h) = (short(r.width), short(r.height));
            let _ = write!(out, "{me} is {w}x{h}px, too small to hit.");
            write!(
                change,
                "Make it at least {least}px in both directions, with `pad` or `min_width` and `min_height`."
            )
        }
        ProblemKind::Contrast => contrast_words(&mut out, &mut change, found, &me),
        ProblemKind::NoName => {
            let has_placeholder = sight
                .tree
                .get(sight.scene.nodes.id(sight.all[found.at].ix))
                .is_some_and(|item| !item.placeholder.is_empty());
            let _ = write!(out, "{me} has no name");
            if has_placeholder {
                out.push_str(", and its placeholder goes away when people type");
            }
            change.push_str("Say what it is with `label`.");
            out.write_str(".")
        }
        ProblemKind::Keyboard => {
            let event = found.event.map_or("a pointer", EventId::name);
            let _ = write!(
                out,
                "{me} listens to `{event}`, but can't be reached with the keyboard."
            );
            change.write_str(match found.is_sure {
                true => {
                    "Put a button for the same into it, or make it `focusable` and listen to `key`."
                }
                false => {
                    "If no button and no key does the same, add one, or make it `focusable` and listen to `key`."
                }
            })
        }
        ProblemKind::Link => {
            let ix = found.span.unwrap_or(sight.all[found.at].ix);
            if let crate::Value::Str(to) = sight.scene.value(ix, mosaic_abi::PropId::Href) {
                quote(&mut out, "", &cut(&to));
            }
            change.push_str(
                "A link is a place in the program, like \"/notes\", or an address with `https:`, `http:`, `mailto:`, `tel:` or `sms:`.",
            );
            write!(out, " in {me} leads nowhere.")
        }
        ProblemKind::Shortcut => {
            let item = sight.tree.get(sight.scene.nodes.id(sight.all[found.at].ix));
            let keys = item.map_or("the same keys", |item| &*item.keys);
            change.push_str("Give one of them other keys. In rows that are `focusable`, the one in the row with the focus counts.");
            write!(
                out,
                "{other} and {me} both have {keys} here, and the one that comes first counts."
            )
        }
        ProblemKind::Empty => {
            let r = node.rect();
            let (w, h) = (short(r.width), short(r.height));
            change.push_str("Say why it is empty, or leave it out.");
            write!(out, "{me} takes up {w}x{h}px with nothing in it.")
        }
        ProblemKind::FocusRing => match found.detail {
            Detail::NoRing => {
                change.push_str(
                    "Set `focus_ring` on it or around it, or change it `when focus_visible`.",
                );
                write!(out, "Nothing shows that {me} has the keyboard focus.")
            }
            Detail::FaintRing => {
                change.push_str("Use another `focus_ring` color.");
                write!(
                    out,
                    "The focus ring of {me} can hardly be seen: its contrast is {by}:1."
                )
            }
            _ => {
                let _ = write!(change, "Give {other} some `pad`.");
                write!(
                    out,
                    "{other} cuts off the focus ring of {me}, which needs {least}px around it."
                )
            }
        },
    };
    (out, change)
}

fn contrast_words(
    out: &mut String,
    change: &mut String,
    found: &Found,
    me: &str,
) -> std::fmt::Result {
    let what = match found.detail {
        Detail::Outline => "The outline of ",
        _ => "",
    };
    // Rounded down, or it could say that 4.5 is less than 4.5.
    let ratio = (found.found * 100.0).floor() / 100.0;
    let least = short(found.needed);
    let _ = write!(out, "{what}{me} has a contrast of {ratio}:1");
    if let Some((front, behind)) = found.colors {
        let _ = write!(out, " (#{:06x} on #{:06x})", front >> 8, behind >> 8);
    }
    let _ = write!(out, ", less than {least}:1.");
    if let Some((front, behind)) = found.colors
        && let Some(better) = contrast::enough(front, behind, found.needed)
    {
        let _ = write!(change, "#{:06x} would be enough.", better >> 8);
    }
    Ok(())
}
