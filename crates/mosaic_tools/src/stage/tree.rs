//! `mosaic tree`: what is on the screen, as text.
//!
//! The scene knows every view. What a component of the library is made of tells nothing to somebody who uses it, so of that, only
//! what people can read or use is left: a button is one line.

use std::fmt;

use mosaic_abi::{NodeKind, Role};
use mosaic_base::json::Json;
use mosaic_interp::tools::Target;
use mosaic_live::{Place as Source, Spot, View};
use mosaic_scene::{Line, NodeId, Place, Point, Scrolled, Size, Str};

/// How many views in a row that the program makes at the same place are written as text, such as the rows of a long list. If there are
/// only a few more, all are.
const ROWS: usize = 20;

/// A component that only keeps others apart, which their places show.
const NOTHING: &str = "Spacer";

/// What is on the screen: every view in a line, in the order in which they are painted.
///
/// ```text
/// Row 0,0 390x64 pad 16 gap 12
///   Avatar image "Ana de Vries" 16,12 40x40
///   Text "Ana de Vries" 68,20 206x24
///   Button button "Invite" 286,10 88x44  on click
/// ```
///
/// These are the name of its component or kind, its role, `#id` and words, the place of its top left corner in the window, its size
/// in px, space inside, states, and events that the program listens to. What the program doesn't make itself is left out if it
/// says nothing: what is inside a button of the library, for example.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tree {
    /// All views, each before what is inside it.
    pub lines: Vec<TreeLine>,
}

/// One view of a [`Tree`].
#[derive(Clone, Debug, PartialEq)]
pub struct TreeLine {
    /// Its number in the program, which means no other view as long as the program runs.
    pub number: u64,
    /// Everything about it. As text, that is a line without an end. Its node means nothing here, because programs count their views in ways
    /// of their own.
    pub view: Line,
    /// Where the program makes it.
    pub source: Option<Source>,
    /// The same thing in other places next to it, such as the lines of a grid.
    pub more: Option<More>,
}

/// Views that are the same as one before them, with all that is inside, but for their places.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct More {
    /// How many there are.
    pub count: usize,
    /// Where the last one is.
    pub last: Point,
}

/// A line while it isn't decided yet what is left out.
struct Draft {
    number: u64,
    view: Line,
    source: Option<Source>,
    /// The program makes it, or the file that somebody looks at.
    is_own: bool,
    is_left_out: bool,
}

impl Tree {
    /// What somebody can read of the views on a window, of which the first is the window itself.
    pub(super) fn of(views: &[View]) -> Self {
        Self::with_all(views).folded()
    }

    /// One line for several views in a row that are the same but for their places.
    pub(super) fn folded(self) -> Self {
        Self {
            lines: fold(self.lines),
        }
    }

    /// What somebody can read, with a line for each of several views in a row that are the same.
    pub(super) fn with_all(views: &[View]) -> Self {
        let drafts = views.iter().skip(1).map(|about| {
            let mut view = line_of(about);
            if !about.is_own && view.role == Role::None && &*view.name == NodeKind::TextInput.name()
            {
                // The name says so, but it will be gone.
                view.role = Role::TextField;
            }
            Draft {
                number: about.number,
                source: about.place.clone(),
                is_own: about.is_own,
                is_left_out: false,
                view,
            }
        });
        let mut drafts: Vec<Draft> = drafts.collect();
        leave_out(&mut drafts);
        join(&mut drafts);
        let mut lines: Vec<TreeLine> = Vec::new();
        // How deep the lines around the next one are in the scene.
        let mut around: Vec<usize> = Vec::new();
        for draft in drafts {
            let mut view = draft.view;
            while around.last().is_some_and(|depth| *depth >= view.depth) {
                around.pop();
            }
            if draft.is_left_out {
                continue;
            }
            around.push(view.depth);
            view.depth = around.len();
            lines.push(TreeLine {
                number: draft.number,
                view,
                source: draft.source,
                more: None,
            });
        }
        for at in 0..lines.len() {
            let is_last = lines
                .get(at + 1)
                .is_none_or(|next| next.view.depth <= lines[at].view.depth);
            shorten(&mut lines[at].view, is_last);
        }
        Self { lines }
    }

    /// The line of a view, if it has one.
    pub(crate) fn line_of(&self, view: u64) -> Option<&TreeLine> {
        let mut lines = self.lines.iter();
        lines.find(|line| line.number == view)
    }

    /// As text, with where each view is in the source at the end of its line.
    pub fn with_places(&self) -> String {
        let place = |line: &TreeLine| {
            let place = line.source.as_ref();
            place.map_or_else(String::new, |place| format!("  at {place}"))
        };
        let mut out = String::new();
        // A `String` takes everything.
        let _ = self.write(&mut out, place);
        out
    }

    /// What moves something that has no name of its own, such as the `Scroll` of a page: a view in it that nothing else is called like, and
    /// how far.
    fn scrolled_by(&self, at: usize) -> Option<String> {
        let view = &self.lines[at].view;
        let most = view.scroll?.most;
        let is_still = most.x == 0.0 && most.y == 0.0;
        if is_still || view.role != Role::None || !view.id.is_empty() {
            return None;
        }
        // Whatever is in another one moves that.
        let inside = self.lines[at + 1..].iter().take_while(|line| {
            line.view.depth > view.depth && line.view.scroll.is_none() && line.more.is_none()
        });
        let is_named = |one: &&Line| {
            let words = words_of(one);
            let same = self.lines.iter();
            let same = same.filter(|line| words_of(&line.view) == words);
            let is_there = matches!(one.place, Place::At(..));
            let is_there = is_there && !one.states.contains(&"hidden");
            is_there && !words.is_empty() && words.chars().count() <= 40 && same.count() == 1
        };
        let one = inside.map(|line| &line.view).find(is_named)?;
        let words = words_of(one).to_owned();
        let target = match one.role {
            Role::None => Target::Text(words),
            role => Target::Role(role, words),
        };
        let by = if most.y > 0.0 { "300" } else { "300,0" };
        Some(format!("{target} {by}"))
    }

    /// Writes every line, but only the first of many that come from the same place in the source.
    fn write(&self, out: &mut dyn fmt::Write, place: impl Fn(&TreeLine) -> String) -> fmt::Result {
        let lines = &self.lines;
        let end = |at: usize| {
            let depth = lines[at].view.depth;
            let inside = lines[at + 1..].iter();
            at + 1 + inside.take_while(|line| line.view.depth > depth).count()
        };
        // For each depth, the place that views come from now and how many there have been.
        let mut rows: Vec<(Option<&Source>, usize)> = Vec::new();
        let mut at = 0;
        while let Some(line) = lines.get(at) {
            let depth = line.view.depth;
            rows.resize(depth + 1, (None, 0));
            let row = &mut rows[depth];
            *row = match &line.source {
                Some(source) if row.0 == Some(source) => (row.0, row.1 + 1),
                source => (source.as_ref(), 1),
            };
            if row.1 == ROWS + 1 {
                let is_like = |next: usize| {
                    let next = lines.get(next).filter(|next| next.view.depth == depth);
                    next.is_some_and(|next| next.source == line.source)
                };
                let (mut last, mut count) = (at, 1);
                while is_like(end(last)) {
                    last = end(last);
                    count += 1;
                }
                if count > ROWS / 2 {
                    write!(out, "{}… {count} more like this", "  ".repeat(depth))?;
                    if let Place::At(at, _) = lines[last].view.place {
                        write!(out, " to {},{}", at.x, at.y)?;
                    }
                    writeln!(out)?;
                    at = end(last);
                    continue;
                }
            }
            let scrolled = self.scrolled_by(at);
            let scrolled = scrolled.map_or_else(String::new, |by| format!("  with `scroll {by}`"));
            writeln!(out, "{line}{scrolled}{}", place(line))?;
            at += 1;
        }
        Ok(())
    }
}

/// Of many views in a row that come from the same place in the source, only the first are written. [`Tree::lines`] has all.
impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, |_| String::new())
    }
}

impl fmt::Display for TreeLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.view)?;
        match &self.more {
            Some(more) => write!(
                f,
                "  and {} more to {},{}",
                more.count, more.last.x, more.last.y
            ),
            None => Ok(()),
        }
    }
}

/// What a view is called, or what is written on it.
fn words_of(view: &Line) -> &str {
    match view.label.is_empty() {
        true => &view.text,
        false => &view.label,
    }
}

/// A view as the scene writes it.
fn line_of(view: &View) -> Line {
    let point = |[x, y]: [f32; 2]| Point::new(x, y);
    Line {
        node: NodeId::from_u64(u64::MAX).expect("it isn't 0"),
        depth: view.depth as usize,
        name: Str::new(&view.name),
        role: view.role,
        id: Str::new(&view.id),
        label: view.label.clone(),
        label_is_inside: view.label_is_inside,
        text: view.text.clone(),
        value: view.value.clone(),
        placeholder: view.placeholder.clone(),
        hint: view.hint.clone(),
        place: match view.spot {
            Spot::At([x, y, width, height]) => {
                Place::At(Point::new(x, y), Size::new(width, height))
            }
            Spot::Inline => Place::Inline,
            Spot::Away => Place::Away,
            Spot::Closed => Place::Closed,
            Spot::None => Place::None,
            Spot::Space => Place::Space,
        },
        pad: view.pad,
        gap: view.gap,
        states: view.states.clone(),
        opacity: view.opacity,
        scroll: view.scroll.map(|scroll| Scrolled {
            at: point(scroll.at),
            most: point(scroll.most),
        }),
        items: view.items.clone(),
        events: view.events.clone(),
    }
}

/// Leaves out what says nothing: what components of the library are made of, and texts that the line around them has too.
fn leave_out(drafts: &mut [Draft]) {
    // Lines around the next one that stay.
    let mut around: Vec<usize> = Vec::new();
    // The depth of something that isn't there for people, so nothing of the library in it is either.
    let mut hidden: Option<usize> = None;
    for at in 0..drafts.len() {
        let (before, rest) = drafts.split_at_mut(at);
        let draft = &mut rest[0];
        let view = &draft.view;
        hidden = hidden.filter(|depth| view.depth > *depth);
        while around
            .last()
            .is_some_and(|last| before[*last].view.depth >= view.depth)
        {
            around.pop();
        }
        let is_hidden = view.states.contains(&"hidden");
        let is_closed = view.place == Place::Closed;
        let mut told = None;
        let stays = if &*view.name == NOTHING {
            false
        } else if hidden.is_some()
            || is_closed && is_hidden
            || !draft.is_own && (is_hidden || is_closed)
        {
            hidden = hidden.or(Some(view.depth));
            draft.is_own && !is_closed
        } else if !is_plain_text(view) {
            draft.is_own || !matches!(view.role, Role::None | Role::ListItem | Role::Separator)
        } else if view.text.is_empty() {
            draft.is_own
        } else {
            let mut outside = around.iter().rev();
            told = match draft.is_own {
                true => around.last().filter(|around| {
                    let around = &before[**around].view;
                    around.label_is_inside && around.label == view.text
                        || view.place == Place::Inline
                }),
                false => outside.find(|around| says(&before[**around].view, &view.text)),
            };
            told.is_none()
        };
        if let Some(told) = told {
            before[*told].view.label_is_inside = false;
        }
        draft.is_left_out = !stays;
        if stays {
            around.push(at);
        }
    }
}

/// Makes one line of a component of the library and the one thing in it that people use, such as the field of a `TextField`, and of
/// something with a role and the one text in it, such as a cell.
fn join(drafts: &mut [Draft]) {
    for at in (0..drafts.len()).rev() {
        if drafts[at].is_left_out {
            continue;
        }
        let depth = drafts[at].view.depth;
        let inside = drafts[at + 1..]
            .iter()
            .take_while(|other| other.view.depth > depth);
        let inside = at + 1..at + 1 + inside.count();
        let mut shown = inside.filter(|at| !drafts[*at].is_left_out);
        let shown: Vec<usize> = shown.by_ref().take(8).collect();
        let outer = &drafts[at];
        let is_empty =
            |view: &Line| view.role == Role::None && view.text.is_empty() && view.label.is_empty();
        if shown.is_empty() {
            drafts[at].view.label_is_inside = false;
            continue;
        }
        if let ([only], true) = (&shown[..], outer.is_own && outer.view.role != Role::None) {
            let text = &drafts[*only].view;
            let is_whole = text.states.is_empty() && text.opacity == 1.0 && text.items.is_none();
            let is_there = matches!(text.place, Place::At(..));
            if outer.view.text.is_empty() && is_plain_text(text) && is_whole && is_there {
                let text = text.text.clone();
                drafts[*only].is_left_out = true;
                drafts[at].view.text = text;
                drafts[at].view.label_is_inside = false;
            }
            continue;
        }
        if !outer.is_own || !is_empty(&outer.view) || shown.iter().any(|at| drafts[*at].is_own) {
            continue;
        }
        let mut used = shown.iter().filter(|at| !is_plain_text(&drafts[**at].view));
        let (Some(used), None) = (used.next().copied(), used.next()) else {
            continue;
        };
        let inner = drafts[used].view.clone();
        let is_said = |at: &usize| *at == used || says(&inner, &drafts[*at].view.text);
        if !shown.iter().all(is_said) {
            continue;
        }
        shown.iter().for_each(|at| drafts[*at].is_left_out = true);
        let outer = &mut drafts[at].view;
        let states = inner
            .states
            .into_iter()
            .filter(|state| !outer.states.contains(state));
        let states: Vec<_> = states.collect();
        let events = inner
            .events
            .into_iter()
            .filter(|event| !outer.events.contains(event));
        let events: Vec<_> = events.collect();
        outer.states.extend(states);
        outer.events.extend(events);
        *outer = Line {
            role: inner.role,
            label: inner.label,
            label_is_inside: false,
            text: inner.text,
            value: inner.value,
            placeholder: inner.placeholder,
            hint: inner.hint,
            scroll: inner.scroll,
            items: inner.items,
            ..outer.clone()
        };
    }
}

/// Makes one of several views in a row that are the same, with all that is inside, but for their places.
fn fold(lines: Vec<TreeLine>) -> Vec<TreeLine> {
    let place = |line: &TreeLine| match line.view.place {
        Place::At(at, _) => Some(at),
        _ => None,
    };
    let end = |at: usize| {
        let inside = lines[at + 1..]
            .iter()
            .take_while(|line| line.view.depth > lines[at].view.depth);
        at + 1 + inside.count()
    };
    let is_same = |a: usize, b: usize| {
        let (all_a, all_b) = (&lines[a..end(a)], &lines[b..end(b)]);
        let (Some(from_a), Some(from_b)) = (place(&lines[a]), place(&lines[b])) else {
            return false;
        };
        let is_same = |(a, b): (&TreeLine, &TreeLine)| {
            let moved = place(a).zip(place(b)).is_none_or(|(a, b)| {
                // Places are whole numbers here, so there can be a difference of one.
                let off = |a: f32, from_a: f32, b: f32, from_b: f32| {
                    ((a - from_a) - (b - from_b)).abs() > 1.0
                };
                off(a.x, from_a.x, b.x, from_b.x) || off(a.y, from_a.y, b.y, from_b.y)
            });
            let mut other = b.view.clone();
            if let (Place::At(at, _), Place::At(other, _)) = (a.view.place, &mut other.place) {
                *other = at;
            }
            !moved && a.view == other && a.source == b.source
        };
        all_a.len() == all_b.len() && all_a.iter().zip(all_b).all(is_same)
    };
    let mut out: Vec<TreeLine> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let mut last = at;
        let mut count = 0;
        loop {
            let next = end(last);
            if next >= lines.len()
                || lines[next].view.depth != lines[at].view.depth
                || !is_same(at, next)
            {
                break;
            }
            last = next;
            count += 1;
        }
        let mut line = lines[at].clone();
        // Two are no longer than one that says so.
        if count < 2 {
            out.push(line);
            at += 1;
            continue;
        }
        line.more = place(&lines[last]).map(|last| More { count, last });
        out.push(line);
        out.extend(lines[at + 1..end(at)].iter().cloned());
        at = end(last);
    }
    out
}

/// Whether there is nothing about a view but what is written in it.
fn is_plain_text(view: &Line) -> bool {
    view.role == Role::None
        && view.events.is_empty()
        && (view.place == Place::Inline || &*view.name == NodeKind::Text.name())
}

/// Whether a view is only a container of the language that puts others in their places.
fn is_only_place(view: &Line) -> bool {
    use NodeKind::{Box, Column, Custom, Flow, Grid, Row, Scroll};
    let kinds = [Row, Column, Box, Grid, Flow, Scroll, Custom];
    let words = [&view.label, &view.text, &view.value, &view.hint];
    view.role == Role::None
        && kinds.iter().any(|kind| *view.name == *kind.name())
        && view.id.is_empty()
        && view.events.is_empty()
        && words.into_iter().all(String::is_empty)
}

/// Whether a line has the words of a text already.
fn says(line: &Line, text: &str) -> bool {
    let all = [&line.label, &line.value, &line.hint, &line.placeholder];
    all.into_iter().any(|said| said.contains(text))
}

/// Leaves out what nobody asks for.
fn shorten(view: &mut Line, is_last: bool) {
    if is_last {
        // There is nothing that the space could be around or between.
        view.gap = 0.0;
        if view.text.is_empty() {
            view.pad = [0.0; 4];
        }
    }
    view.items = view
        .items
        .take()
        .filter(|(here, count)| !matches!(here.as_slice(), [all] if *all == (0..*count)));
    if !view.placeholder.is_empty() && view.placeholder == view.label {
        view.placeholder.clear();
    }
    if view.name == Str::new(NodeKind::Text.name()) && view.text.is_empty() && view.label.is_empty()
    {
        view.name = Str::new("Text \"\"");
    }
    if view.states.contains(&"disabled") {
        // This is how it looks.
        view.opacity = 1.0;
    }
    if let Place::At(at, size) = &mut view.place {
        *at = Point::new(at.x.round(), at.y.round());
        // Thin lines would be gone or twice as thick.
        let side = |side: f32| if side < 2.0 { side } else { side.round() };
        *size = Size::new(side(size.width), side(size.height));
    }
}

impl TreeLine {
    /// For programs, without what is inside.
    fn json(&self) -> Json {
        let view = &self.view;
        let mut fields: Vec<(String, Json)> = Vec::new();
        let mut add = |name: &str, value: Json| fields.push((name.into(), value));
        add("name", view.name.to_string().into());
        if view.role != Role::None {
            add("role", view.role.name().into());
        }
        let texts = [
            ("id", &*view.id),
            (
                "label",
                if view.label == view.text {
                    ""
                } else {
                    &view.label
                },
            ),
            ("text", &view.text),
            ("value", &view.value),
            ("placeholder", &view.placeholder),
            ("hint", &view.hint),
        ];
        for (name, text) in texts.into_iter().filter(|(_, text)| !text.is_empty()) {
            add(name, text.into());
        }
        if let Place::At(at, size) = view.place {
            add("x", number(at.x));
            add("y", number(at.y));
            add("width", number(size.width));
            add("height", number(size.height));
        }
        if view.pad != [0.0; 4] {
            add("pad", Json::Arr(view.pad.map(number).into()));
        }
        if view.gap > 0.0 {
            add("gap", number(view.gap));
        }
        if !view.states.is_empty() {
            add(
                "states",
                Json::Arr(view.states.iter().map(|state| (*state).into()).collect()),
            );
        }
        if view.opacity != 1.0 {
            add("opacity", number(view.opacity));
        }
        if let Some(scroll) = view.scroll {
            add(
                "scrolled",
                Json::Arr(vec![number(scroll.at.x), number(scroll.at.y)]),
            );
            add(
                "scrolls_to",
                Json::Arr(vec![number(scroll.most.x), number(scroll.most.y)]),
            );
        }
        if let Some((here, count)) = &view.items {
            let pairs = here
                .iter()
                .map(|part| Json::Arr(vec![part.start.into(), part.end.into()]));
            add("items", Json::Arr(pairs.collect()));
            add("items_of", (*count).into());
        }
        if !view.events.is_empty() {
            add(
                "on",
                Json::Arr(
                    view.events
                        .iter()
                        .map(|event| event.name().into())
                        .collect(),
                ),
            );
        }
        if let Some(more) = self.more {
            add("more", more.count.into());
            add(
                "more_to",
                Json::Arr(vec![number(more.last.x), number(more.last.y)]),
            );
        }
        if let Some(source) = &self.source {
            add("source", source.to_string().into());
        }
        Json::Obj(fields)
    }
}

/// With at most two digits after the point.
fn number(value: f32) -> Json {
    Json::from((f64::from(value) * 100.0).round() / 100.0)
}

impl Tree {
    /// One view with what is inside, by itself. Containers of the language that only put other views in their places are left out, and
    /// so is what nobody sees.
    pub(super) fn part(lines: &[TreeLine]) -> Self {
        let mut part: Vec<TreeLine> = Vec::new();
        // How deep the views around the next one are, before and now.
        let mut around: Vec<(usize, usize)> = Vec::new();
        let mut hidden = None;
        for (at, line) in lines.iter().enumerate() {
            let depth = line.view.depth;
            if hidden.is_some_and(|hidden| depth > hidden) {
                continue;
            }
            hidden = line.view.states.contains(&"hidden").then_some(depth);
            if hidden.is_some() {
                continue;
            }
            while around.last().is_some_and(|(before, _)| *before >= depth) {
                around.pop();
            }
            let now = around.last().map_or(0, |(_, now)| now + 1);
            let has_more = lines
                .get(at + 1)
                .is_some_and(|next| next.view.depth > depth);
            if has_more && is_only_place(&line.view) {
                continue;
            }
            around.push((depth, now));
            let mut line = line.clone();
            line.view.depth = now;
            part.push(line);
        }
        Self { lines: fold(part) }
    }

    /// For programs: a list of views, each with those `inside` it.
    pub fn json(&self) -> Json {
        fn level(lines: &[TreeLine]) -> Json {
            let mut views = Vec::new();
            let mut rest = lines;
            while let Some((first, after)) = rest.split_first() {
                let inside = after
                    .iter()
                    .take_while(|line| line.view.depth > first.view.depth);
                let (inside, others) = after.split_at(inside.count());
                let mut view = first.json();
                if let (Json::Obj(fields), false) = (&mut view, inside.is_empty()) {
                    fields.push(("inside".into(), level(inside)));
                }
                views.push(view);
                rest = others;
            }
            Json::Arr(views)
        }
        level(&self.lines)
    }
}
