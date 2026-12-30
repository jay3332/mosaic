//! What is different between two versions of a window: views, what they say, how they look, their sizes and problems.

use std::collections::{HashMap, HashSet};

use mosaic_abi::{Affects, PropId, Role, ValueKind};
use mosaic_base::Span;
use mosaic_paint::Pixmap;
use mosaic_scene::{Line, NodeId, Place, Point, Size, Value};

use super::align::{Item, align};
use crate::stage::{Stage, Tree, called, parts};
use crate::why::{names, value};

/// What a [`Difference`](super::Difference) is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum What {
    /// The program stops, or doesn't any more.
    Stop,
    /// People have trouble with something, or don't any more.
    Problem,
    /// A view is new or gone.
    View,
    /// What a view says: its words, its value, and states such as `disabled`.
    Words,
    /// An event that a view listens to.
    Event,
    /// Something that people can do.
    Action,
    /// An event that the component sends.
    Sends,
    /// The value of a state.
    State,
    /// How a view looks: a property, as [`Why`](crate::why::Why) explains it.
    Look,
    /// Its size or place, if nothing else that is different explains that.
    Size,
    /// Something in the picture that isn't any of the others.
    Picture,
}

impl What {
    /// The name for programs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Problem => "problem",
            Self::View => "view",
            Self::Words => "words",
            Self::Event => "event",
            Self::Action => "action",
            Self::Sends => "sends",
            Self::State => "state",
            Self::Look => "look",
            Self::Size => "size",
            Self::Picture => "picture",
        }
    }
}

/// A place in one of the versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum At {
    Old(Span),
    New(Span),
}

/// A difference in one window.
#[derive(Clone, Debug)]
pub(super) struct Found {
    /// The view as an action would name it. Empty for the whole window.
    pub view: String,
    /// There are this many views of which the same is true, from the same place in the source.
    pub views: usize,
    pub what: What,
    /// What about it: `background`, `text`, `click`.
    pub name: String,
    pub from: Option<String>,
    pub to: Option<String>,
    /// Where the view is made.
    pub at: Option<At>,
    /// Every place that has a part in it: where the component is used whose outermost view this is, and so on.
    pub places: Vec<At>,
}

/// Two versions of a window side by side.
pub(super) struct Both {
    pub found: Vec<Found>,
    /// The views of the new version for those of the old one.
    pub nodes: HashMap<NodeId, NodeId>,
    /// Views of the new version that say something else, or react to other events.
    pub told: HashSet<NodeId>,
}

impl Both {
    /// Whether a view of the new version is in the old one, too.
    pub fn is_shared(&self, node: NodeId) -> bool {
        self.nodes.values().any(|shared| *shared == node)
    }
}

impl Found {
    /// Something about the whole window.
    pub fn whole(what: What, name: &str, from: Option<String>, to: Option<String>) -> Self {
        Self {
            view: String::new(),
            views: 1,
            what,
            name: name.to_owned(),
            from,
            to,
            at: None,
            places: Vec::new(),
        }
    }

    /// Whether both say the same, perhaps about several views that are made at one place. Rows of a list have other words each.
    pub fn is_like(&self, other: &Self) -> bool {
        let is_same_text = (&self.from, &self.to) == (&other.from, &other.to)
            || self.what == What::Words && self.at.is_some();
        (self.what, &self.name, self.at) == (other.what, &other.name, other.at)
            && is_same_text
            && (self.at.is_some() || self.view == other.view)
    }

    /// Adds it to others, or counts it there.
    fn add_to(self, all: &mut Vec<Self>) {
        match all.iter_mut().find(|other| other.is_like(&self)) {
            Some(other) => other.views += self.views,
            None => all.push(self),
        }
    }
}

/// The scale for pictures with a function that computes each pixel.
const COARSE: f32 = 0.25;

/// What takes long to compare, because the window is painted for it.
#[derive(Clone, Copy)]
pub(super) struct With {
    /// What people will have trouble with.
    pub problems: bool,
    /// The picture, where nothing else is different.
    pub picture: bool,
}

impl With {
    pub const ALL: Self = Self {
        problems: true,
        picture: true,
    };
}

/// Compares what two versions show now in all of their windows. The windows of both stages change by that.
pub(super) fn compare(old: &mut Stage, new: &mut Stage, with: With) -> Both {
    let mut both = Both {
        found: Vec::new(),
        nodes: HashMap::new(),
        told: HashSet::new(),
    };
    match (old.stop(), new.stop()) {
        (None, None) => {}
        (was, is) => {
            // What is on the screen then is only a part.
            let (from, to) = (
                was.map(|stop| stop.message),
                is.as_ref().map(|stop| stop.message.clone()),
            );
            if from != to {
                let mut found = Found::whole(What::Stop, "stops", from, to);
                let place = |stage: &mut Stage| {
                    let trap = stage.session().stopped()?.clone();
                    let (span, _) = trap.places(|span| stage.is_own(span))?;
                    Some(span)
                };
                found.at = match is {
                    Some(_) => place(new).map(At::New),
                    None => place(old).map(At::Old),
                };
                both.found.push(found);
            }
            return both;
        }
    }
    let (before, after) = (old.session().windows(), new.session().windows());
    for (was, is) in before.iter().zip(&after) {
        old.session().use_window(*was);
        new.session().use_window(*is);
        window(old, new, with, &mut both);
    }
    let (count_before, count_after) = (before.len(), after.len());
    for window in before.iter().skip(count_after) {
        old.session().use_window(*window);
        let name = Some(old.name());
        both.found
            .push(Found::whole(What::View, "window", name, None));
    }
    for window in after.iter().skip(count_before) {
        new.session().use_window(*window);
        let name = Some(new.name());
        both.found
            .push(Found::whole(What::View, "window", None, name));
    }
    for (stage, windows) in [(old, before), (new, after)] {
        if let Some(first) = windows.first() {
            stage.session().use_window(*first);
        }
    }
    both
}

/// The views of one version.
struct Side {
    /// Every view of the scene. The first is the window.
    all: Vec<Line>,
    items: Vec<Item>,
    /// What `mosaic tree` tells about them.
    tree: Tree,
    /// For each view the line of the tree that is about it: its own, or that of something around it.
    told: Vec<Option<usize>>,
    /// Whether that is its own.
    is_told: Vec<bool>,
}

impl Side {
    fn of(stage: &mut Stage) -> Self {
        let tree = stage.every_view();
        let session = stage.session();
        let shown = session.component();
        let program = session.program().clone();
        let all = session.lines(&mut |comps| {
            let comps = comps.iter().filter(|comp| Some(**comp) != shown);
            let names: Vec<&str> = comps
                .map(|comp| program.comps[*comp].name.as_str())
                .collect();
            (!names.is_empty()).then(|| mosaic_scene::Called {
                name: mosaic_scene::Str::new(&names.join(" ")),
                closed: false,
            })
        });
        let lines = tree.lines.iter().enumerate();
        let lines: HashMap<u64, usize> = lines.map(|(at, line)| (line.number, at)).collect();
        let mut around: Vec<usize> = Vec::new();
        let mut items: Vec<Item> = Vec::new();
        let mut told: Vec<Option<usize>> = Vec::new();
        let mut is_told = Vec::new();
        for (at, line) in all.iter().enumerate() {
            while around
                .last()
                .is_some_and(|last| all[*last].depth >= line.depth)
            {
                around.pop();
            }
            let words = if line.label.is_empty() {
                &line.text
            } else {
                &line.label
            };
            items.push(Item {
                around: around.last().copied(),
                name: line.name.to_string(),
                role: if line.role == Role::None {
                    ""
                } else {
                    line.role.name()
                },
                id: line.id.to_string(),
                words: words.clone(),
            });
            let own = lines.get(&line.node.to_u64()).copied();
            is_told.push(own.is_some());
            told.push(own.or_else(|| told[*around.last()?]));
            around.push(at);
        }
        Self {
            all,
            items,
            tree,
            told,
            is_told,
        }
    }

    fn is_visible(&self, at: usize) -> bool {
        !matches!(self.all[at].place, Place::Closed | Place::None)
    }

    /// What to call a view, or the one around it that somebody knows.
    fn name(&self, at: usize) -> String {
        self.told[at].map_or_else(String::new, |line| called(&self.tree.lines[line].view))
    }

    /// Where the view is made that somebody knows, and all that has a part in it, from the inside to the outside. For a view of the
    /// library, it is the component there that the program uses.
    fn places(&self, stage: &mut Stage, at: usize) -> (Option<Span>, Vec<Span>) {
        let line = self.told[at].map(|line| &self.tree.lines[line]);
        let node = line.and_then(|line| NodeId::from_u64(line.number));
        let node = node.unwrap_or(self.all[at].node);
        let mut places = stage.session().sources_of(node);
        let mut next = self.all.iter().position(|line| line.node == node);
        let is_own = |stage: &Stage, places: &[Span]| {
            places.iter().copied().find(|place| stage.is_own(*place))
        };
        while let Some(around) = next.and_then(|at| self.items[at].around)
            && is_own(stage, &places).is_none()
        {
            places.extend(stage.session().sources_of(self.all[around].node));
            next = Some(around);
        }
        let place = (line.is_some())
            .then(|| stage.session().source_of(node))
            .flatten()
            .filter(|place| stage.is_own(*place));
        (place.or_else(|| is_own(stage, &places)), places)
    }

    /// The nearest view around one that `is` true of.
    fn around(&self, at: usize, is: impl Fn(usize) -> bool) -> Option<usize> {
        let mut next = self.items[at].around;
        while let Some(at) = next.filter(|at| !is(*at)) {
            next = self.items[at].around;
        }
        next
    }
}

/// Collects differences about views, with their names and places.
struct Finder<'a> {
    old: &'a Side,
    new: &'a Side,
    /// For each new view the old one.
    pairs: &'a [Option<usize>],
    found: Vec<Found>,
    /// Lines of the new tree that say something else, or react to other events.
    told: HashSet<usize>,
}

impl Finder<'_> {
    fn add(
        &mut self,
        stage: &mut Stage,
        at: usize,
        what: What,
        name: &str,
        from: Option<String>,
        to: Option<String>,
    ) {
        let (place, places) = self.new.places(stage, at);
        let found = Found {
            view: self.new.name(at),
            views: 1,
            what,
            name: name.to_owned(),
            from,
            to,
            at: place.map(At::New),
            places: places.into_iter().map(At::New).collect(),
        };
        found.add_to(&mut self.found);
    }

    fn add_gone(&mut self, stage: &mut Stage, at: usize) {
        let (place, places) = self.old.places(stage, at);
        let name = self.old.name(at);
        let found = Found {
            view: name.clone(),
            views: 1,
            what: What::View,
            name: String::new(),
            from: Some(String::new()),
            to: None,
            at: place.map(At::Old),
            places: places.into_iter().map(At::Old).collect(),
        };
        found.add_to(&mut self.found);
    }
}

/// Compares the windows that both stages are about now.
fn window(old: &mut Stage, new: &mut Stage, with: With, both: &mut Both) {
    let (before, after) = (Side::of(old), Side::of(new));
    let pairs = align(&before.items, &after.items);
    let mut of_old = vec![None; before.all.len()];
    for (is, was) in pairs.iter().enumerate() {
        if let Some(was) = was {
            of_old[*was] = Some(is);
            both.nodes.insert(before.all[*was].node, after.all[is].node);
        }
    }
    let mut finder = Finder {
        old: &before,
        new: &after,
        pairs: &pairs,
        found: Vec::new(),
        told: HashSet::new(),
    };
    finder.views(old, new, &of_old);
    finder.words(new);
    finder.looks(old, new);
    let is_moved_by = |found: &Found| match found.what {
        What::View | What::Words => true,
        What::Look => found.name.split(", ").any(|name| {
            names::props(name)
                .iter()
                .any(|prop| prop.affects() == Affects::Layout)
        }),
        _ => false,
    };
    if !finder.found.iter().any(is_moved_by) {
        finder.sizes(new);
    }
    let size = |stage: &mut Stage| stage.session().scene().window_size();
    let (was, is) = (size(old), size(new));
    if was != is {
        let height = |size: Size| Some(format!("{}px", size.height));
        finder
            .found
            .push(Found::whole(What::Size, "height", height(was), height(is)));
    }
    if !finder.found.is_empty() {
        // Where nothing else is different, people have the same trouble.
        if with.problems {
            finder.problems(old, new);
        }
    } else if with.picture {
        finder.picture(old, new);
    }
    for (line, told) in after.all.iter().zip(&after.told) {
        if told.is_some_and(|told| finder.told.contains(&told)) {
            both.told.insert(line.node);
        }
    }
    for found in finder.found {
        found.add_to(&mut both.found);
    }
}

impl Finder<'_> {
    /// Views that only one version shows, each with all that is inside.
    fn views(&mut self, old: &mut Stage, new: &mut Stage, of_old: &[Option<usize>]) {
        let (before, after, pairs) = (self.old, self.new, self.pairs);
        // Whether each view is there in both versions. The window always is.
        let stays = |is: usize| {
            pairs[is].is_some_and(|was| before.is_visible(was) == after.is_visible(is)) || is == 0
        };
        let stayed = |was: usize| of_old[was].is_some_and(stays) || was == 0;
        for at in 1..before.all.len() {
            let is_gone = before.is_told[at] && before.is_visible(at) && !stayed(at);
            if is_gone
                && before
                    .around(at, |at| before.is_told[at])
                    .is_none_or(stayed)
            {
                self.add_gone(old, at);
            }
        }
        for at in 1..after.all.len() {
            let is_new = after.is_told[at] && after.is_visible(at) && !stays(at);
            if is_new && after.around(at, |at| after.is_told[at]).is_none_or(stays) {
                self.add(new, at, What::View, "", None, Some(String::new()));
            }
        }
    }

    /// Views in both versions that people see.
    fn shared(&self) -> Vec<(usize, usize)> {
        let pairs = self.pairs.iter().enumerate();
        let pairs = pairs.filter_map(|(is, was)| Some(((*was)?, is)));
        pairs
            .filter(|(was, is)| self.old.is_visible(*was) && self.new.is_visible(*is))
            .collect()
    }

    fn words(&mut self, new: &mut Stage) {
        for (was, is) in self.shared() {
            if !(self.old.is_told[was] && self.new.is_told[is]) {
                continue;
            }
            let line = |side: &Side, at: usize| {
                side.told[at].map(|line| side.tree.lines[line].view.clone())
            };
            let (Some(before), Some(after)) = (line(self.old, was), line(self.new, is)) else {
                continue;
            };
            if before.name != after.name {
                self.add(
                    new,
                    is,
                    What::View,
                    "made with",
                    Some(before.name.to_string()),
                    Some(after.name.to_string()),
                );
            }
            if before.role != after.role {
                let (from, to) = (before.role.name(), after.role.name());
                self.add(
                    new,
                    is,
                    What::Words,
                    "role",
                    Some(from.to_owned()),
                    Some(to.to_owned()),
                );
            }
            if before.events != after.events || !parts(&before, &after).is_empty() {
                self.told.extend(self.new.told[is]);
            }
            for part in parts(&before, &after) {
                // It is a property, too.
                if part.name != "opacity" {
                    self.add(
                        new,
                        is,
                        What::Words,
                        part.name,
                        Some(part.from),
                        Some(part.to),
                    );
                }
            }
            for event in before
                .events
                .iter()
                .filter(|event| !after.events.contains(event))
            {
                self.add(
                    new,
                    is,
                    What::Event,
                    event.name(),
                    Some(String::new()),
                    None,
                );
            }
            for event in after
                .events
                .iter()
                .filter(|event| !before.events.contains(event))
            {
                self.add(
                    new,
                    is,
                    What::Event,
                    event.name(),
                    None,
                    Some(String::new()),
                );
            }
        }
    }

    /// Properties with other values. What a view has from the one around it is told there.
    fn looks(&mut self, old: &mut Stage, new: &mut Stage) {
        for (was, is) in self.shared() {
            // Something that is disabled now looks like that.
            let line = |side: &Side, at: usize| {
                side.told[at].map(|line| side.tree.lines[line].view.clone())
            };
            if let (Some(before), Some(after)) = (line(self.old, was), line(self.new, is))
                && parts(&before, &after)
                    .iter()
                    .any(|part| part.name == "states")
            {
                continue;
            }
            // The nearest view around it that is in both versions.
            let around = self.new.around(is, |at| self.pairs[at].is_some());
            let around = around.and_then(|is| Some((self.pairs[is]?, is)));
            let mut values = |prop: PropId, (was, is): (usize, usize)| -> (Value, Value) {
                let was = old.session().scene().prop(self.old.all[was].node, prop);
                let is = new.session().scene().prop(self.new.all[is].node, prop);
                (was, is)
            };
            // Properties of one kind that change alike are told as one, such as `pad`.
            let mut told: Vec<(Vec<PropId>, String, String)> = Vec::new();
            for prop in PropId::ALL
                .iter()
                .copied()
                .filter(|prop| !is_told_otherwise(*prop))
            {
                let (from, to) = values(prop, (was, is));
                if from == to {
                    continue;
                }
                if prop.inherited()
                    && let Some(around) = around
                    && values(prop, around) == (from.clone(), to.clone())
                {
                    continue;
                }
                let (from, mut to) = (value::written(prop, &from), value::written(prop, &to));
                if from == to {
                    // Pictures have other numbers each time, and the picture of the window shows what is in them.
                    if !matches!(prop.kind(), ValueKind::Motion | ValueKind::Transition) {
                        continue;
                    }
                    to.push_str(", but another one");
                }
                let is_like = |(props, a, b): &&mut (Vec<PropId>, String, String)| {
                    names::family(props[0]) == names::family(prop)
                        && props[0].kind() == prop.kind()
                        && (a, b) == (&from, &to)
                };
                match told.iter_mut().find(is_like) {
                    Some((props, ..)) => props.push(prop),
                    None => told.push((vec![prop], from, to)),
                }
            }
            for (props, from, to) in told {
                let name = name_of(&props);
                self.add(&mut *new, is, What::Look, &name, Some(from), Some(to));
            }
        }
    }

    /// Views with another size or place, where nothing else says why. Of those that only follow another one, none is told.
    fn sizes(&mut self, new: &mut Stage) {
        let place = |side: &Side, at: usize| match side.told[at]
            .map(|line| side.tree.lines[line].view.place)
        {
            Some(Place::At(at, size)) => Some((at, size)),
            _ => None,
        };
        let mut moved: HashMap<usize, (Point, Point)> = HashMap::new();
        let mut order = Vec::new();
        for (was, is) in self.shared() {
            if let (true, true, Some(from), Some(to)) = (
                self.old.is_told[was],
                self.new.is_told[is],
                place(self.old, was),
                place(self.new, is),
            ) {
                let by = Point::new(to.0.x - from.0.x, to.0.y - from.0.y);
                let larger = Point::new(to.1.width - from.1.width, to.1.height - from.1.height);
                moved.insert(is, (by, larger));
                order.push((is, from, to));
            }
        }
        let around = |at: usize| self.new.around(at, |at| moved.contains_key(&at));
        // Something wider makes what is in it wider, and something higher what is around it.
        let mut is_higher_inside = HashSet::new();
        for (at, (_, larger)) in &moved {
            let mut next = around(*at).filter(|_| larger.y != 0.0);
            while let Some(at) = next.filter(|at| is_higher_inside.insert(*at)) {
                next = around(at);
            }
        }
        // A view after one that has another size or place follows it.
        let mut has_other_before = HashSet::new();
        let mut told = Vec::new();
        for (at, from, to) in order {
            let (by, larger) = moved[&at];
            let outside = around(at);
            let (by_outside, larger_outside) =
                outside.map_or_else(Default::default, |at| moved[&at]);
            let is_wider = larger.x != 0.0 && larger_outside.x == 0.0;
            let is_higher = larger.y != 0.0 && !is_higher_inside.contains(&at);
            // Places are whole numbers here, so there can be a difference of one.
            let off = (by.x - by_outside.x).abs().max((by.y - by_outside.y).abs());
            let follows = has_other_before.contains(&outside)
                || larger_outside != Point::default()
                || larger != Point::default();
            if is_wider || is_higher {
                let size = |size: Size| Some(format!("{}x{}", size.width, size.height));
                told.push((at, "size", size(from.1), size(to.1)));
            } else if off > 1.0 && !follows {
                let place = |at: Point| Some(format!("{},{}", at.x, at.y));
                told.push((at, "place", place(from.0), place(to.0)));
            }
            if off > 1.0 || larger != Point::default() {
                has_other_before.insert(outside);
            }
        }
        for (at, name, from, to) in told {
            self.add(new, at, What::Size, name, from, to);
        }
    }

    /// What people have trouble with in one version only, for views that are in both.
    fn problems(&mut self, old: &mut Stage, new: &mut Stage) {
        let place = |side: &Side, view: u64| {
            let mut views = side.all.iter();
            views.position(|line| line.node.to_u64() == view)
        };
        let all = |stage: &mut Stage, side: &Side| -> Vec<_> {
            let problems = stage.notes().problems.into_iter();
            problems
                .filter_map(|problem| Some((place(side, problem.view)?, problem)))
                .collect()
        };
        let (before, after) = (all(old, self.old), all(new, self.new));
        for (is, problem) in &after {
            let was = self.pairs[*is];
            let is_known = before
                .iter()
                .any(|(at, known)| Some(*at) == was && known.kind == problem.kind);
            if !is_known {
                self.add(
                    new,
                    *is,
                    What::Problem,
                    &problem.kind,
                    None,
                    Some(problem.message.clone()),
                );
            }
        }
        for (was, problem) in &before {
            let is = self.pairs.iter().position(|pair| *pair == Some(*was));
            let Some(is) = is else { continue };
            if !after
                .iter()
                .any(|(at, other)| *at == is && other.kind == problem.kind)
            {
                self.add(
                    new,
                    is,
                    What::Problem,
                    &problem.kind,
                    Some(problem.message.clone()),
                    None,
                );
            }
        }
    }

    /// Whether the pictures are the same, for what no property says: drawings, files of pictures, and the like.
    fn picture(&mut self, old: &mut Stage, new: &mut Stage) {
        let is_slow = is_computed(old) || is_computed(new);
        let scale = new.play().around.scale * if is_slow { COARSE } else { 1.0 };
        let (before, after) = (picture(old, scale), picture(new, scale));
        if before == after || before.width() != after.width() {
            return;
        }
        // The part of the picture that is different: its first and last column and row.
        let width = after.width().max(1) as usize;
        let mut part: Option<(usize, usize, usize, usize)> = None;
        for (at, (a, b)) in before.pixels().iter().zip(after.pixels()).enumerate() {
            if a != b {
                let (x, y) = (at % width, at / width);
                let (left, top, right, bottom) = part.unwrap_or((x, y, x, y));
                part = Some((left.min(x), top.min(y), right.max(x), bottom.max(y)));
            }
        }
        let Some((left, top, right, bottom)) = part else {
            return;
        };
        let px = |at: usize| at as f32 / scale;
        // The innermost view that has all of it.
        let has_it = |at: &usize| match self.new.all[*at].place {
            Place::At(at, size) => {
                at.x <= px(left) + 1.0
                    && at.y <= px(top) + 1.0
                    && at.x + size.width >= px(right) - 1.0
                    && at.y + size.height >= px(bottom) - 1.0
            }
            _ => false,
        };
        let inside = (0..self.new.all.len())
            .filter(|at| self.new.is_told[*at])
            .rfind(has_it);
        self.add(
            new,
            inside.unwrap_or(0),
            What::Picture,
            "picture",
            None,
            None,
        );
    }
}

fn picture(stage: &mut Stage, scale: f32) -> Pixmap {
    if stage.play().is_in_cells() {
        return stage.picture(scale, None);
    }
    let session = stage.session();
    let usual = session.setup().scale;
    session.rescale(scale);
    let picture = session.picture();
    session.rescale(usual);
    picture
}

/// Whether the program has a function that computes each pixel of a drawing, which takes seconds for a whole window here.
pub(super) fn is_computed(stage: &mut Stage) -> bool {
    let mut comps = stage.session().program().comps.iter();
    comps.any(|comp| comp.pixel.is_some())
}

/// Whether the words of a view say what a property is, or nobody can see it by itself.
fn is_told_otherwise(prop: PropId) -> bool {
    use PropId as P;
    matches!(
        prop,
        P::Text
            | P::Label
            | P::Value
            | P::ValueText
            | P::Placeholder
            | P::Hint
            | P::Role
            | P::Id
            | P::Checked
            | P::Selected
            | P::Expanded
            | P::Disabled
            | P::Hidden
            | P::Theme
            | P::Source
    )
}

/// A name for properties of one kind that have the same value: `pad`, `border color`.
fn name_of(props: &[PropId]) -> String {
    let all = |sides: &[PropId]| {
        props.len() == sides.len() && props.iter().all(|prop| sides.contains(prop))
    };
    if all(&PropId::BORDER_COLORS) {
        "border color".to_owned()
    } else if all(&PropId::BORDER_STYLES) {
        "border style".to_owned()
    } else {
        names::together(props)
    }
}
